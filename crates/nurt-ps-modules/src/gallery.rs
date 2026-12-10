// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::gallery
// Responsibility:   Find-Module, Install-Module and Save-Module on the PowerShell Gallery API.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Find-Module`, `Install-Module` and `Save-Module` on the PowerShell
//! Gallery API version 2.
//!
//! The cmdlets use the system gateway of the session: a feed or a package is
//! fetched with `http.download` into a temporary file, a package (a `.nupkg`
//! archive) is extracted with `archive.extract`. The functions that build
//! addresses and read feeds are public and need no network.
//!
//! The gallery is the only repository, named `PSGallery`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use nurt_ps_runtime::cmdlet::{
    Cmdlet, CmdletContext, CmdletInfo, CmdletInstance, ConfirmImpact, ParameterSpec, Platforms,
};
use nurt_ps_runtime::gateway::{GatewayOptions, SystemGateway, nurt_string};
use nurt_ps_runtime::{CommandRegistry, ErrorCategory, Platform, PsObject, RuntimeError, Value};

use crate::loader::ModuleLoaderImpl;
use crate::version::ModuleVersion;
use crate::wildcard::{has_wildcards, wildcard_match};

/// Address of the API of the PowerShell Gallery.
pub const GALLERY_API: &str = "https://www.powershellgallery.com/api/v2/";

/// Name of the only repository.
pub const REPOSITORY: &str = "PSGallery";

/// Name of the module of the cmdlets as `Get-Command` shows it.
const MODULE_NAME: &str = "PowerShellGet";

/// Counter that keeps the names of temporary files apart.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A module version offered by the gallery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryEntry {
    /// Module name.
    pub name: String,
    /// Version as the gallery writes it, such as `5.5.0` or `2.0.0-beta1`.
    pub version: String,
    /// Description.
    pub description: String,
    /// Authors.
    pub author: String,
    /// Whether the version is a prerelease.
    pub is_prerelease: bool,
}

impl GalleryEntry {
    /// The version without the prerelease suffix, as a comparable version.
    #[must_use]
    pub fn core_version(&self) -> Option<ModuleVersion> {
        ModuleVersion::parse_lenient(self.version.split('-').next().unwrap_or_default())
    }
}

/// Which versions of a module a query asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VersionQuery {
    /// The latest version; the flag admits prerelease versions.
    Latest(bool),
    /// One version.
    Exact(String),
    /// Every version.
    All,
}

/// Version limits of a command: `-RequiredVersion`, `-MinimumVersion`,
/// `-MaximumVersion` and `-AllowPrerelease`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionLimits {
    /// `-RequiredVersion`.
    pub required: Option<String>,
    /// `-MinimumVersion`.
    pub minimum: Option<String>,
    /// `-MaximumVersion`.
    pub maximum: Option<String>,
    /// `-AllowPrerelease`.
    pub allow_prerelease: bool,
}

impl VersionLimits {
    /// Whether `entry` satisfies the limits.
    #[must_use]
    pub fn admits(&self, entry: &GalleryEntry) -> bool {
        if let Some(required) = &self.required {
            let same_text = entry.version.eq_ignore_ascii_case(required);
            let same_core = !entry.is_prerelease
                && entry.core_version().is_some()
                && entry.core_version() == ModuleVersion::parse_lenient(required);
            return same_text || same_core;
        }
        if entry.is_prerelease && !self.allow_prerelease {
            return false;
        }
        let Some(version) = entry.core_version() else {
            return false;
        };
        let above_minimum = self
            .minimum
            .as_deref()
            .and_then(ModuleVersion::parse_lenient)
            .is_none_or(|minimum| version >= minimum);
        let below_maximum = self
            .maximum
            .as_deref()
            .and_then(ModuleVersion::parse_lenient)
            .is_none_or(|maximum| version <= maximum);
        above_minimum && below_maximum
    }

    /// The query that fetches the versions the limits can admit.
    #[must_use]
    pub fn query(&self, all_versions: bool) -> VersionQuery {
        if let Some(required) = &self.required {
            VersionQuery::Exact(required.clone())
        } else if all_versions || self.minimum.is_some() || self.maximum.is_some() {
            VersionQuery::All
        } else {
            VersionQuery::Latest(self.allow_prerelease)
        }
    }
}

/// The entry with the highest version that satisfies `limits`; a release
/// ranks above a prerelease of the same version.
#[must_use]
pub fn select_entry<'a>(
    entries: &'a [GalleryEntry],
    limits: &VersionLimits,
) -> Option<&'a GalleryEntry> {
    entries
        .iter()
        .filter(|entry| limits.admits(entry))
        .max_by_key(|entry| (entry.core_version(), !entry.is_prerelease))
}

/// Encodes `text` for a query string: every byte but the unreserved
/// characters `A-Z a-z 0-9 - . _ ~` becomes `%XX`.
#[must_use]
pub fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Returns the API address with a trailing slash.
fn with_slash(api: &str) -> String {
    if api.ends_with('/') {
        api.to_owned()
    } else {
        format!("{api}/")
    }
}

/// The address of the feed of the versions of module `name`.
#[must_use]
pub fn find_url(api: &str, name: &str, query: &VersionQuery) -> String {
    let api = with_slash(api);
    let id = percent_encode(name);
    match query {
        VersionQuery::Latest(false) => {
            format!("{api}Packages()?$filter=Id%20eq%20'{id}'%20and%20IsLatestVersion")
        }
        VersionQuery::Latest(true) => {
            format!("{api}Packages()?$filter=Id%20eq%20'{id}'%20and%20IsAbsoluteLatestVersion")
        }
        VersionQuery::Exact(version) => {
            let version = percent_encode(version);
            format!(
                "{api}Packages()?$filter=Id%20eq%20'{id}'%20and%20NormalizedVersion%20eq%20'{version}'"
            )
        }
        VersionQuery::All => format!("{api}FindPackagesById()?id='{id}'"),
    }
}

/// The address of the feed of the modules that match `term`.
#[must_use]
pub fn search_url(api: &str, term: &str, prerelease: bool) -> String {
    let api = with_slash(api);
    let term = percent_encode(term);
    let filter = if prerelease {
        "IsAbsoluteLatestVersion"
    } else {
        "IsLatestVersion"
    };
    format!(
        "{api}Search()?searchTerm='{term}'&targetFramework=''&includePrerelease={prerelease}&$filter={filter}"
    )
}

/// The address of the package `name` in `version`.
#[must_use]
pub fn package_url(api: &str, name: &str, version: &str) -> String {
    format!(
        "{}package/{}/{}",
        with_slash(api),
        percent_encode(name),
        percent_encode(version)
    )
}

/// Replaces the XML entities of the text with the characters.
fn decode_entities(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The text of the first element named `tag` in `block`; an empty element
/// gives an empty text.
fn tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let mut from = 0usize;
    loop {
        let at = block[from..].find(&open)? + from;
        let after = at + open.len();
        if matches!(
            block[after..].chars().next(),
            Some('>' | ' ' | '/' | '\t' | '\r' | '\n')
        ) {
            let end = block[after..].find('>')? + after;
            if block[..end].ends_with('/') {
                return Some(String::new());
            }
            let close = format!("</{tag}>");
            let stop = block[end + 1..].find(&close)? + end + 1;
            return Some(decode_entities(block[end + 1..stop].trim()));
        }
        from = after;
    }
}

/// Reads the entries of an Atom feed of the gallery.
#[must_use]
pub fn parse_feed(xml: &str) -> Vec<GalleryEntry> {
    let mut entries = Vec::new();
    for block in xml.split("<entry").skip(1) {
        let block = block.split("</entry>").next().unwrap_or(block);
        let (Some(name), Some(version)) = (tag_text(block, "title"), tag_text(block, "d:Version"))
        else {
            continue;
        };
        if name.is_empty() || version.is_empty() {
            continue;
        }
        let flagged = tag_text(block, "d:IsPrerelease").is_some_and(|text| text == "true");
        entries.push(GalleryEntry {
            is_prerelease: flagged || version.contains('-'),
            description: tag_text(block, "d:Description").unwrap_or_default(),
            author: tag_text(block, "d:Authors").unwrap_or_default(),
            name,
            version,
        });
    }
    entries
}

/// Directories and addresses the gallery cmdlets use.
#[derive(Clone, Debug)]
pub struct GalleryConfig {
    /// Address of the API.
    pub api_url: String,
    /// Directory of `-Scope CurrentUser`; `None` without a home directory.
    pub user_dir: Option<PathBuf>,
    /// Directory of `-Scope AllUsers`.
    pub shared_dir: PathBuf,
    /// Directory for the downloaded feeds and packages.
    pub temp_dir: PathBuf,
}

impl GalleryConfig {
    /// The configuration that matches the directories of `loader`.
    #[must_use]
    pub fn from_loader(loader: &ModuleLoaderImpl) -> GalleryConfig {
        GalleryConfig {
            api_url: GALLERY_API.to_owned(),
            user_dir: loader.user_modules_dir(),
            shared_dir: loader.shared_modules_dir(),
            temp_dir: std::env::temp_dir(),
        }
    }

    /// Returns the path of a new temporary file with the extension, numbered by a counter.
    fn temp_file(&self, extension: &str) -> PathBuf {
        let number = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        self.temp_dir.join(format!(
            "nurt-ps-gallery-{}-{number}.{extension}",
            std::process::id()
        ))
    }
}

/// Adds `Find-Module`, `Install-Module` and `Save-Module` to `registry` for
/// `platform`, with the directories of the running process.
pub fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_with(
        registry,
        platform,
        GalleryConfig::from_loader(&ModuleLoaderImpl::new()),
    );
}

/// As [`register`], with an explicit configuration.
pub fn register_with(registry: &mut CommandRegistry, platform: Platform, config: GalleryConfig) {
    let config = Arc::new(config);
    for (info, operation) in [
        (find_info(), Operation::Find),
        (install_info(), Operation::Install),
        (save_info(), Operation::Save),
    ] {
        registry.register(
            Arc::new(GalleryCmdlet {
                info,
                operation,
                config: Arc::clone(&config),
            }),
            platform,
        );
    }
}

/// Returns the parameters that limit the version.
fn version_parameters() -> Vec<ParameterSpec> {
    vec![
        ParameterSpec::new("RequiredVersion", "string"),
        ParameterSpec::new("MinimumVersion", "string"),
        ParameterSpec::new("MaximumVersion", "string"),
        ParameterSpec::switch("AllowPrerelease"),
        ParameterSpec::new("Repository", "string[]"),
    ]
}

/// Returns the mandatory `Name` parameter at position 0.
fn name_parameter() -> ParameterSpec {
    ParameterSpec::new("Name", "string[]")
        .position(0)
        .mandatory()
        .from_property()
}

/// Returns the description of the cmdlet that finds modules.
fn find_info() -> CmdletInfo {
    let mut parameters = vec![
        ParameterSpec::new("Name", "string[]")
            .position(0)
            .from_property(),
        ParameterSpec::switch("AllVersions"),
    ];
    parameters.extend(version_parameters());
    CmdletInfo {
        name: "Find-Module",
        module: MODULE_NAME,
        aliases: &[],
        parameters,
        default_parameter_set: None,
        supports_should_process: false,
        confirm_impact: ConfirmImpact::None,
        output_types: &["System.Management.Automation.PSCustomObject"],
        platforms: Platforms::ALL,
        synopsis: "Finds modules in the PowerShell Gallery.",
    }
}

/// Returns the description of the cmdlet that installs modules.
fn install_info() -> CmdletInfo {
    let mut parameters = vec![
        name_parameter(),
        ParameterSpec::new("Scope", "string").one_of(&["CurrentUser", "AllUsers"]),
        ParameterSpec::switch("Force"),
    ];
    parameters.extend(version_parameters());
    CmdletInfo {
        name: "Install-Module",
        module: MODULE_NAME,
        aliases: &[],
        parameters,
        default_parameter_set: None,
        supports_should_process: true,
        confirm_impact: ConfirmImpact::Medium,
        output_types: &[],
        platforms: Platforms::ALL,
        synopsis: "Downloads modules from the PowerShell Gallery and installs them.",
    }
}

/// Returns the description of the cmdlet that saves modules.
fn save_info() -> CmdletInfo {
    let mut parameters = vec![
        name_parameter(),
        ParameterSpec::new("Path", "string").position(1).mandatory(),
        ParameterSpec::switch("Force"),
    ];
    parameters.extend(version_parameters());
    CmdletInfo {
        name: "Save-Module",
        module: MODULE_NAME,
        aliases: &[],
        parameters,
        default_parameter_set: None,
        supports_should_process: true,
        confirm_impact: ConfirmImpact::Medium,
        output_types: &[],
        platforms: Platforms::ALL,
        synopsis: "Saves modules from the PowerShell Gallery to a directory.",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Find,
    Install,
    Save,
}

struct GalleryCmdlet {
    info: CmdletInfo,
    operation: Operation,
    config: Arc<GalleryConfig>,
}

impl Cmdlet for GalleryCmdlet {
    /// Returns the description of the cmdlet.
    fn info(&self) -> &CmdletInfo {
        &self.info
    }

    /// Creates the instance of the cmdlet for the operation.
    fn create(&self) -> Box<dyn CmdletInstance> {
        Box::new(GalleryInstance {
            operation: self.operation,
            config: Arc::clone(&self.config),
        })
    }
}

struct GalleryInstance {
    operation: Operation,
    config: Arc<GalleryConfig>,
}

impl CmdletInstance for GalleryInstance {
    /// Runs the operation for the bound names and version limits.
    fn process(&mut self, cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
        check_repositories(cx)?;
        let names = bound_strings(cx, "Name");
        let limits = VersionLimits {
            required: bound_text(cx, "RequiredVersion"),
            minimum: bound_text(cx, "MinimumVersion"),
            maximum: bound_text(cx, "MaximumVersion"),
            allow_prerelease: flag(cx, "AllowPrerelease"),
        };
        let gateway = cx.system().ok_or_else(|| {
            RuntimeError::invalid_operation(
                "The gallery cmdlets need the system gateway of Danaco Nurt, which this session does not have.",
            )
        })?;
        let destination = self.destination(cx)?;
        for name in names {
            match self.operation {
                Operation::Find => self.find(cx, gateway.as_ref(), &name, &limits)?,
                Operation::Install | Operation::Save => {
                    self.install(cx, gateway.as_ref(), &name, &limits, &destination)?;
                }
            }
        }
        Ok(())
    }
}

impl GalleryInstance {
    /// The directory that receives the modules of `Install-Module` and
    /// `Save-Module`; unused by `Find-Module`.
    fn destination(&self, cx: &mut dyn CmdletContext) -> Result<PathBuf, RuntimeError> {
        match self.operation {
            Operation::Find => Ok(PathBuf::new()),
            Operation::Save => {
                let path = bound_text(cx, "Path").unwrap_or_default();
                Ok(cx.resolve_path(&path))
            }
            Operation::Install => {
                if bound_text(cx, "Scope")
                    .is_some_and(|scope| scope.eq_ignore_ascii_case("AllUsers"))
                {
                    Ok(self.config.shared_dir.clone())
                } else {
                    self.config.user_dir.clone().ok_or_else(|| {
                        RuntimeError::invalid_operation(
                            "The directory of the current user for modules is not known: the home directory is not set.",
                        )
                    })
                }
            }
        }
    }

    /// Finds the entries of the gallery that match the names and the limits.
    fn find(
        &self,
        cx: &mut dyn CmdletContext,
        gateway: &dyn SystemGateway,
        name: &str,
        limits: &VersionLimits,
    ) -> Result<(), RuntimeError> {
        let all = flag(cx, "AllVersions");
        let mut entries = self.query(gateway, name, limits, all)?;
        entries.retain(|entry| limits.admits(entry));
        if !all {
            let best = select_entry(&entries, limits).cloned();
            entries = best.into_iter().collect();
        }
        if entries.is_empty() {
            return cx.write_error(no_match(name));
        }
        for entry in &entries {
            cx.write_object(entry_object(entry))?;
        }
        Ok(())
    }

    /// Installs the entries of the gallery that match the names and the limits.
    fn install(
        &self,
        cx: &mut dyn CmdletContext,
        gateway: &dyn SystemGateway,
        name: &str,
        limits: &VersionLimits,
        destination: &Path,
    ) -> Result<(), RuntimeError> {
        let entries = self.query(gateway, name, limits, false)?;
        let Some(entry) = select_entry(&entries, limits) else {
            return cx.write_error(no_match(name));
        };
        let folder = entry
            .core_version()
            .map_or_else(|| entry.version.clone(), |version| version.to_string());
        let target = destination.join(&entry.name).join(folder);
        let action = if self.operation == Operation::Save {
            "Save-Module"
        } else {
            "Install-Module"
        };
        if target.exists() && !flag(cx, "Force") {
            cx.write_warning(&format!(
                "Version '{}' of module '{}' is already installed at '{}'. To install this version, use -Force.",
                entry.version,
                entry.name,
                target.display()
            ));
            return Ok(());
        }
        if !cx.should_process(&format!("{} {}", entry.name, entry.version), action)? {
            return Ok(());
        }
        self.fetch_package(gateway, entry, &target)
    }

    /// Downloads the package of the entry through the gateway.
    fn fetch_package(
        &self,
        gateway: &dyn SystemGateway,
        entry: &GalleryEntry,
        target: &Path,
    ) -> Result<(), RuntimeError> {
        let package = self.config.temp_file("nupkg");
        let url = package_url(&self.config.api_url, &entry.name, &entry.version);
        let result = download(gateway, &url, &package).and_then(|()| {
            if target.exists() {
                std::fs::remove_dir_all(target).map_err(|error| io_error(target, &error))?;
            }
            let program = format!(
                "archive.extract {} into: {}",
                nurt_string(&package.to_string_lossy()),
                nurt_string(&target.to_string_lossy())
            );
            gateway
                .run_program(&program, &GatewayOptions::default())
                .map(|_| ())
        });
        std::fs::remove_file(&package).ok();
        result?;
        remove_package_metadata(target);
        if has_module_file(target, &entry.name) {
            Ok(())
        } else {
            std::fs::remove_dir_all(target).ok();
            Err(RuntimeError::invalid_operation(format!(
                "The package of module '{}' {} does not contain a module file.",
                entry.name, entry.version
            ))
            .with_id("InvalidModulePackage"))
        }
    }

    /// Fetches the feed for `name`: a search for a wildcard name, the list
    /// of versions otherwise.
    fn query(
        &self,
        gateway: &dyn SystemGateway,
        name: &str,
        limits: &VersionLimits,
        all_versions: bool,
    ) -> Result<Vec<GalleryEntry>, RuntimeError> {
        if has_wildcards(name) {
            let term = name.replace(['*', '?'], " ");
            let url = search_url(&self.config.api_url, term.trim(), limits.allow_prerelease);
            let mut entries = parse_feed(&self.fetch_text(gateway, &url)?);
            entries.retain(|entry| wildcard_match(name, &entry.name));
            return Ok(entries);
        }
        let url = find_url(&self.config.api_url, name, &limits.query(all_versions));
        let mut entries = parse_feed(&self.fetch_text(gateway, &url)?);
        entries.retain(|entry| entry.name.eq_ignore_ascii_case(name));
        Ok(entries)
    }

    /// Downloads the URL to a temporary file and returns its text.
    fn fetch_text(&self, gateway: &dyn SystemGateway, url: &str) -> Result<String, RuntimeError> {
        let file = self.config.temp_file("xml");
        let result = download(gateway, url, &file)
            .and_then(|()| std::fs::read_to_string(&file).map_err(|error| io_error(&file, &error)));
        std::fs::remove_file(&file).ok();
        result
    }
}

/// Downloads the URL to the file through the gateway, without resuming.
fn download(gateway: &dyn SystemGateway, url: &str, file: &Path) -> Result<(), RuntimeError> {
    let program = format!(
        "http.download {} {} resume: false",
        nurt_string(url),
        nurt_string(&file.to_string_lossy())
    );
    gateway
        .run_program(&program, &GatewayOptions::default())
        .map(|_| ())
}

/// Builds the I/O exception for the path.
fn io_error(path: &Path, error: &std::io::Error) -> RuntimeError {
    RuntimeError::new(
        "System.IO.IOException",
        format!("The path '{}' cannot be used: {error}", path.display()),
    )
    .with_category(ErrorCategory::WriteError)
}

/// Removes the files a `.nupkg` archive adds to a module: the package
/// description, the relationship parts and the content type list.
fn remove_package_metadata(target: &Path) {
    let Ok(entries) = std::fs::read_dir(target) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let path = entry.path();
        if (name == "_rels" || name == "package") && path.is_dir() {
            std::fs::remove_dir_all(&path).ok();
        } else if name == "[content_types].xml" || name.ends_with(".nuspec") {
            std::fs::remove_file(&path).ok();
        }
    }
}

/// Reports whether the directory has the manifest or the script module of the name.
fn has_module_file(target: &Path, name: &str) -> bool {
    let wanted =
        [format!("{name}.psd1"), format!("{name}.psm1")].map(|file| file.to_ascii_lowercase());
    std::fs::read_dir(target).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let file = entry.file_name().to_string_lossy().to_ascii_lowercase();
            wanted.contains(&file)
        })
    })
}

/// Builds the error for a name that matches no module.
fn no_match(name: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.ItemNotFoundException",
        format!(
            "No match was found for the specified search criteria and module name '{name}'. Try Get-PSRepository to see all available registered module repositories."
        ),
    )
    .with_id("NoMatchFoundForCriteria")
    .with_category(ErrorCategory::ObjectNotFound)
    .with_target(Value::from(name))
}

/// Builds the object that describes the entry.
fn entry_object(entry: &GalleryEntry) -> Value {
    let property = |name: &str, value: &str| (name.to_owned(), Value::from(value));
    let object = PsObject::with_properties([
        property("Name", &entry.name),
        property("Version", &entry.version),
        property("Type", "Module"),
        property("Description", &entry.description),
        property("Author", &entry.author),
        property("Repository", REPOSITORY),
    ]);
    object.insert_type_name("Microsoft.PowerShell.Commands.PSRepositoryItemInfo");
    Value::Object(Arc::new(object))
}

/// Checks that only the supported repository is requested.
fn check_repositories(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    for repository in bound_strings(cx, "Repository") {
        if !repository.eq_ignore_ascii_case(REPOSITORY) {
            return Err(RuntimeError::argument(format!(
                "Unable to find the repository '{repository}'. The only repository is '{REPOSITORY}'."
            ))
            .with_id("RepositoryNotFound")
            .with_category(ErrorCategory::ObjectNotFound));
        }
    }
    Ok(())
}

/// The elements of the bound parameter `key` as text; empty when it is not
/// bound.
fn bound_strings(cx: &mut dyn CmdletContext, key: &str) -> Vec<String> {
    let Some(value) = cx.bound().get(key).cloned() else {
        return Vec::new();
    };
    match value {
        Value::Null | Value::AutomationNull => Vec::new(),
        Value::Array(array) => {
            let items = array.to_vec();
            items.iter().map(|item| cx.to_text(item)).collect()
        }
        other => vec![cx.to_text(&other)],
    }
}

/// Returns the text bound to the parameter, or `None` when it is null.
fn bound_text(cx: &mut dyn CmdletContext, key: &str) -> Option<String> {
    let value = cx.bound().get(key).cloned()?;
    if value.is_null() {
        None
    } else {
        Some(cx.to_text(&value))
    }
}

/// Reports whether the switch or the Boolean bound to the key is true.
fn flag(cx: &dyn CmdletContext, key: &str) -> bool {
    matches!(
        cx.bound().get(key),
        Some(Value::Switch(true) | Value::Bool(true))
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
