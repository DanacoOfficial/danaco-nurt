// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::loader
// Responsibility:   Module discovery in PSModulePath and construction of module plans.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Module discovery in `$env:PSModulePath` and construction of module plans.
//!
//! [`ModuleLoaderImpl`] implements [`ModuleLoader`]. It looks for modules
//! in the directories of the module path:
//!
//! - `<dir>/<Name>/<Version>/<Name>.psd1` and `<Name>.psm1`;
//! - `<dir>/<Name>/<Name>.psd1` and `<Name>.psm1`.
//!
//! When several versions match, the highest version wins; between equal
//! versions the earlier directory of the path wins. A module is also loaded
//! by the path of a `.psd1`, `.psm1` or `.ps1` file or of a directory.

use std::path::{Path, PathBuf};

use nurt_ps_runtime::module::{
    ExportFilter, ModuleInfo, ModuleLoader, ModulePlan, ModuleSpec, ModuleType,
};
use nurt_ps_runtime::value::fold_case;
use nurt_ps_runtime::{Platform, RuntimeError};

use crate::errors;
use crate::manifest::Manifest;
use crate::version::ModuleVersion;
use crate::wildcard::wildcard_match;

/// Deepest nesting of `NestedModules` the loader follows.
const MAX_NESTING: usize = 8;

/// Settings of the loader that depend on the system.
#[derive(Clone, Debug)]
pub struct ModuleLoaderOptions {
    /// System the paths and the separator of the module path follow.
    pub platform: Platform,
    /// Home directory of the user; `None` leaves out the user directory.
    pub home_dir: Option<PathBuf>,
    /// `$PSHOME`: the directory of the files built into Nurt.
    pub ps_home: PathBuf,
    /// Directory of the modules shared by all users.
    pub shared_dir: PathBuf,
}

impl ModuleLoaderOptions {
    /// Options for `platform` with the standard shared directory
    /// (`/usr/local/share/powershell/Modules`, or
    /// `C:\Program Files\PowerShell\Modules` on Windows).
    #[must_use]
    pub fn for_platform(
        platform: Platform,
        home_dir: Option<PathBuf>,
        ps_home: PathBuf,
    ) -> ModuleLoaderOptions {
        let shared_dir = if platform == Platform::Windows {
            PathBuf::from(r"C:\Program Files\PowerShell\Modules")
        } else {
            PathBuf::from("/usr/local/share/powershell/Modules")
        };
        ModuleLoaderOptions {
            platform,
            home_dir,
            ps_home,
            shared_dir,
        }
    }

    /// Options of the running process: the platform of the build, the home
    /// directory from `HOME` (`USERPROFILE` on Windows) and `$PSHOME` as
    /// `<directory of the executable>/share/powershell`.
    #[must_use]
    pub fn from_environment() -> ModuleLoaderOptions {
        let platform = Platform::current();
        let variable = if platform == Platform::Windows {
            "USERPROFILE"
        } else {
            "HOME"
        };
        let home_dir = std::env::var_os(variable)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let ps_home = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("share").join("powershell")))
            .unwrap_or_else(|| PathBuf::from("share/powershell"));
        ModuleLoaderOptions::for_platform(platform, home_dir, ps_home)
    }
}

/// The module loader of the interpreter.
#[derive(Clone, Debug)]
pub struct ModuleLoaderImpl {
    options: ModuleLoaderOptions,
}

impl Default for ModuleLoaderImpl {
    /// Creates the loader with `new`.
    fn default() -> Self {
        ModuleLoaderImpl::new()
    }
}

impl ModuleLoaderImpl {
    /// A loader with the options of the running process.
    #[must_use]
    pub fn new() -> ModuleLoaderImpl {
        ModuleLoaderImpl::with_options(ModuleLoaderOptions::from_environment())
    }

    /// A loader with the given options.
    #[must_use]
    pub fn with_options(options: ModuleLoaderOptions) -> ModuleLoaderImpl {
        ModuleLoaderImpl { options }
    }

    /// The options of the loader.
    #[must_use]
    pub fn options(&self) -> &ModuleLoaderOptions {
        &self.options
    }

    /// The separator of `$env:PSModulePath`: `;` on Windows, `:` elsewhere.
    #[must_use]
    pub fn separator(&self) -> char {
        if self.options.platform == Platform::Windows {
            ';'
        } else {
            ':'
        }
    }

    /// The module directory of the user: `~/.local/share/powershell/Modules`,
    /// or `Documents\PowerShell\Modules` of the home directory on Windows;
    /// `None` without a home directory.
    #[must_use]
    pub fn user_modules_dir(&self) -> Option<PathBuf> {
        let home = self.options.home_dir.as_ref()?;
        Some(if self.options.platform == Platform::Windows {
            home.join("Documents").join("PowerShell").join("Modules")
        } else {
            home.join(".local")
                .join("share")
                .join("powershell")
                .join("Modules")
        })
    }

    /// The module directory shared by all users.
    #[must_use]
    pub fn shared_modules_dir(&self) -> PathBuf {
        self.options.shared_dir.clone()
    }

    /// `$PSHOME/Modules`, the directory of the modules built into Nurt.
    #[must_use]
    pub fn ps_home_modules_dir(&self) -> PathBuf {
        self.options.ps_home.join("Modules")
    }

    /// The directories of a module path value; empty entries are dropped and
    /// a leading `~` is replaced by the home directory.
    #[must_use]
    pub fn split_module_path(&self, module_path: &str) -> Vec<PathBuf> {
        module_path
            .split(self.separator())
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(|entry| self.expand_home(entry))
            .collect()
    }

    /// Expands a leading `~` to the home directory.
    fn expand_home(&self, text: &str) -> PathBuf {
        if let Some(home) = &self.options.home_dir {
            if text == "~" {
                return home.clone();
            }
            if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
                return home.join(rest);
            }
        }
        PathBuf::from(text)
    }

    /// Resolves a path written in a manifest or a command: backslashes
    /// become slashes outside Windows, `~` is expanded and a relative path
    /// is taken from `base`.
    fn join_relative(&self, base: &Path, text: &str) -> PathBuf {
        let normalized = if self.options.platform == Platform::Windows {
            text.to_owned()
        } else {
            text.replace('\\', "/")
        };
        let expanded = self.expand_home(&normalized);
        if expanded.is_absolute() {
            expanded
        } else {
            base.join(expanded)
        }
    }

    /// Returns the module candidates of the name in the directories of the module path.
    fn candidates_in_path(&self, name: &str, module_path: &str) -> Vec<Candidate> {
        let mut found = Vec::new();
        for dir in self.split_module_path(module_path) {
            for (entry, root) in roots_named(&dir, name) {
                found.extend(candidates_of(&root, &entry));
            }
        }
        found
    }

    /// Selects the candidate of the specification that the version limits admit.
    fn select(&self, spec: &ModuleSpec, module_path: &str, limits: &Limits) -> Option<Candidate> {
        let mut best: Option<Candidate> = None;
        for candidate in self.candidates_in_path(&spec.name, module_path) {
            if !limits.admits(candidate.version) {
                continue;
            }
            if let Some(guid) = &limits.guid
                && !manifest_guid_matches(&candidate.file, guid)
            {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|current| candidate.version > current.version)
            {
                best = Some(candidate);
            }
        }
        best
    }

    /// Resolves a module given as a path relative to the base directory to its module file.
    fn resolve_path_module(&self, name: &str, base: &Path) -> Result<PathBuf, RuntimeError> {
        let path = self.join_relative(base, name);
        if path.is_dir() {
            return module_file_of_directory(&path).ok_or_else(|| errors::not_found(name, ""));
        }
        if path.is_file() || is_module_extension(name) {
            return match extension_lower(&path).as_deref() {
                Some("psd1" | "psm1" | "ps1") if path.is_file() => Ok(path),
                Some("dll") => Err(errors::binary_module(name)),
                _ => Err(errors::not_found(name, "")),
            };
        }
        for extension in ["psd1", "psm1"] {
            let candidate = append_extension(&path, extension);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        if append_extension(&path, "dll").is_file() {
            return Err(errors::binary_module(name));
        }
        Err(errors::not_found(name, ""))
    }

    /// Plans the loading of the module of the specification.
    fn plan_spec(
        &self,
        spec: &ModuleSpec,
        module_path: &str,
        base: &Path,
        depth: usize,
    ) -> Result<ModulePlan, RuntimeError> {
        if depth > MAX_NESTING {
            return Err(errors::too_deep(&spec.name));
        }
        let limits = Limits::of(spec)?;
        let by_path = looks_like_path(&spec.name);
        let file = if by_path {
            self.resolve_path_module(&spec.name, base)?
        } else {
            self.select(spec, module_path, &limits)
                .map(|candidate| candidate.file)
                .ok_or_else(|| errors::not_found(&spec.name, &limit_detail(spec)))?
        };
        let plan = self.plan_file(&file, module_path, depth)?;
        if by_path && !limits.admits_info(&plan.info) {
            return Err(errors::not_found(&spec.name, &limit_detail(spec)));
        }
        Ok(plan)
    }

    /// Plans the loading of the module file.
    fn plan_file(
        &self,
        file: &Path,
        module_path: &str,
        depth: usize,
    ) -> Result<ModulePlan, RuntimeError> {
        if depth > MAX_NESTING {
            return Err(errors::too_deep(&file.display().to_string()));
        }
        match extension_lower(file).as_deref() {
            Some("psd1") => self.plan_manifest(file, module_path, depth),
            Some("psm1" | "ps1") => Ok(script_plan(file)),
            Some("dll") => Err(errors::binary_module(&file_name_text(file))),
            _ => Err(errors::not_found(&file.display().to_string(), "")),
        }
    }

    /// Plans the loading of the module described by the manifest file.
    fn plan_manifest(
        &self,
        file: &Path,
        module_path: &str,
        depth: usize,
    ) -> Result<ModulePlan, RuntimeError> {
        let text =
            std::fs::read_to_string(file).map_err(|error| errors::read_failed(file, &error))?;
        let manifest =
            Manifest::parse(&text).map_err(|error| errors::invalid_manifest(file, &error))?;
        let name = stem_text(file);
        check_requirements(&name, &manifest)?;
        let base = file
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let root_script = match &manifest.root_module {
            Some(root) => Some(self.resolve_script(&base, root, file, "RootModule")?),
            None => None,
        };
        let mut nested_modules = Vec::new();
        for entry in &manifest.nested_modules {
            nested_modules.push(self.plan_nested(entry, &base, module_path, depth + 1, file)?);
        }
        let module_type = if root_script.is_some() {
            ModuleType::Script
        } else {
            ModuleType::Manifest
        };
        Ok(ModulePlan {
            info: manifest_info(file, &name, &manifest, module_type),
            required_modules: manifest.required_modules.clone(),
            scripts_to_process: self.existing_files(
                &base,
                &manifest.scripts_to_process,
                file,
                "ScriptsToProcess",
            )?,
            nested_modules,
            root_script,
            exports: export_filter(&manifest),
            type_files: self.existing_files(
                &base,
                &manifest.types_to_process,
                file,
                "TypesToProcess",
            )?,
            format_files: self.existing_files(
                &base,
                &manifest.formats_to_process,
                file,
                "FormatsToProcess",
            )?,
        })
    }

    /// Resolves the script file a manifest names in `RootModule`: the name
    /// with or without extension; a `.dll` is a binary module.
    fn resolve_script(
        &self,
        base: &Path,
        reference: &str,
        manifest_file: &Path,
        key: &str,
    ) -> Result<PathBuf, RuntimeError> {
        let path = self.join_relative(base, reference);
        match extension_lower(&path).as_deref() {
            Some("dll") => return Err(errors::binary_module(reference)),
            Some("psm1" | "ps1") => {
                return if path.is_file() {
                    Ok(path)
                } else {
                    Err(errors::missing_file(manifest_file, key, reference))
                };
            }
            _ => {}
        }
        for extension in ["psm1", "ps1"] {
            let candidate = append_extension(&path, extension);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        if append_extension(&path, "dll").is_file() {
            return Err(errors::binary_module(reference));
        }
        Err(errors::missing_file(manifest_file, key, reference))
    }

    /// Plans the loading of a nested module of the manifest.
    fn plan_nested(
        &self,
        entry: &ModuleSpec,
        base: &Path,
        module_path: &str,
        depth: usize,
        manifest_file: &Path,
    ) -> Result<ModulePlan, RuntimeError> {
        let name = &entry.name;
        let path = self.join_relative(base, name);
        if looks_like_path(name) {
            return match extension_lower(&path).as_deref() {
                Some("dll") => Err(errors::binary_module(name)),
                Some("psm1" | "ps1" | "psd1") if path.is_file() => {
                    self.plan_file(&path, module_path, depth)
                }
                Some("psm1" | "ps1" | "psd1") => {
                    Err(errors::missing_file(manifest_file, "NestedModules", name))
                }
                _ => self.plan_spec(entry, module_path, base, depth),
            };
        }
        for extension in ["psm1", "psd1", "ps1"] {
            let candidate = append_extension(&path, extension);
            if candidate.is_file() {
                return self.plan_file(&candidate, module_path, depth);
            }
        }
        if append_extension(&path, "dll").is_file() {
            return Err(errors::binary_module(name));
        }
        self.plan_spec(entry, module_path, base, depth)
    }

    /// Returns the existing files among the given names under the base directory.
    fn existing_files(
        &self,
        base: &Path,
        names: &[String],
        manifest_file: &Path,
        key: &str,
    ) -> Result<Vec<PathBuf>, RuntimeError> {
        let mut files = Vec::new();
        for name in names {
            let path = self.join_relative(base, name);
            if !path.is_file() {
                return Err(errors::missing_file(manifest_file, key, name));
            }
            files.push(path);
        }
        Ok(files)
    }
}

impl ModuleLoader for ModuleLoaderImpl {
    /// Plans the loading of the module for the specification.
    fn plan(
        &self,
        spec: &ModuleSpec,
        module_path: &str,
        base: &Path,
    ) -> Result<ModulePlan, RuntimeError> {
        self.plan_spec(spec, module_path, base, 0)
    }

    /// Lists the modules of the module path whose names match the patterns.
    fn list_available(&self, module_path: &str, name_patterns: &[String]) -> Vec<ModuleInfo> {
        let mut found = Vec::new();
        for dir in self.split_module_path(module_path) {
            for (entry, root) in list_dir_sorted(&dir) {
                if !root.is_dir() || !name_matches(name_patterns, &entry) {
                    continue;
                }
                let mut candidates = candidates_of(&root, &entry);
                candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.version));
                found.extend(
                    candidates
                        .iter()
                        .filter_map(|candidate| listing_info(&candidate.file)),
                );
            }
        }
        found
    }

    /// Finds the specification of the module that exports the command.
    fn find_command(&self, module_path: &str, command_name: &str) -> Option<ModuleSpec> {
        let mut newest: Vec<ModuleInfo> = Vec::new();
        for info in self.list_available(module_path, &[]) {
            let key = fold_case(&info.name);
            let version = ModuleVersion::parse(&info.version).unwrap_or(ModuleVersion::ZERO);
            match newest.iter().position(|kept| fold_case(&kept.name) == key) {
                Some(at) => {
                    if let Some(slot) = newest.get_mut(at) {
                        let kept =
                            ModuleVersion::parse(&slot.version).unwrap_or(ModuleVersion::ZERO);
                        if version > kept {
                            *slot = info;
                        }
                    }
                }
                None => newest.push(info),
            }
        }
        newest
            .into_iter()
            .find(|info| {
                info.declared_commands.as_ref().is_some_and(|declared| {
                    declared
                        .iter()
                        .any(|pattern| wildcard_match(pattern, command_name))
                })
            })
            .map(|info| ModuleSpec {
                name: info.name,
                required_version: Some(info.version),
                ..ModuleSpec::default()
            })
    }

    /// Builds the default module path from the module directories.
    fn default_module_path(&self) -> String {
        let mut dirs: Vec<PathBuf> = Vec::new();
        dirs.extend(self.user_modules_dir());
        dirs.push(self.shared_modules_dir());
        dirs.push(self.ps_home_modules_dir());
        let separator = self.separator().to_string();
        dirs.iter()
            .map(|dir| dir.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(&separator)
    }
}

/// A module file found in a module directory.
struct Candidate {
    version: ModuleVersion,
    file: PathBuf,
}

/// Version and GUID limits of a module specification.
struct Limits {
    required: Option<ModuleVersion>,
    minimum: Option<ModuleVersion>,
    maximum: Option<ModuleVersion>,
    guid: Option<String>,
}

impl Limits {
    /// Reads the version limits of the specification.
    fn of(spec: &ModuleSpec) -> Result<Limits, RuntimeError> {
        Ok(Limits {
            required: parse_limit(spec.required_version.as_deref())?,
            minimum: parse_limit(spec.minimum_version.as_deref())?,
            maximum: parse_limit(spec.maximum_version.as_deref())?,
            guid: spec.guid.clone(),
        })
    }

    /// Reports whether no limit is set.
    fn is_empty(&self) -> bool {
        self.required.is_none()
            && self.minimum.is_none()
            && self.maximum.is_none()
            && self.guid.is_none()
    }

    /// Reports whether the version meets the limits.
    fn admits(&self, version: ModuleVersion) -> bool {
        self.required.is_none_or(|required| version == required)
            && self.minimum.is_none_or(|minimum| version >= minimum)
            && self.maximum.is_none_or(|maximum| version <= maximum)
    }

    /// Whether a module that was found by its path satisfies the limits.
    fn admits_info(&self, info: &ModuleInfo) -> bool {
        if self.is_empty() {
            return true;
        }
        let version = ModuleVersion::parse(&info.version).unwrap_or(ModuleVersion::ZERO);
        let guid_matches = self.guid.as_ref().is_none_or(|wanted| {
            info.guid
                .as_deref()
                .is_some_and(|actual| guid_equal(actual, wanted))
        });
        self.admits(version) && guid_matches
    }
}

/// Parses the version limit, where absence means no limit.
fn parse_limit(text: Option<&str>) -> Result<Option<ModuleVersion>, RuntimeError> {
    match text {
        None => Ok(None),
        Some(text) => ModuleVersion::parse_lenient(text)
            .map(Some)
            .ok_or_else(|| errors::bad_version(text)),
    }
}

/// Describes the version limits of the specification for the messages.
fn limit_detail(spec: &ModuleSpec) -> String {
    let limited = spec.required_version.is_some()
        || spec.minimum_version.is_some()
        || spec.maximum_version.is_some()
        || spec.guid.is_some();
    if limited {
        " that matches the requested version or GUID".to_owned()
    } else {
        String::new()
    }
}

/// Compares two GUIDs after normalizing them.
fn guid_equal(left: &str, right: &str) -> bool {
    let normalize = |text: &str| {
        text.trim()
            .trim_matches(|c| c == '{' || c == '}')
            .to_ascii_lowercase()
    };
    normalize(left) == normalize(right)
}

/// Reports whether the manifest file declares the GUID.
fn manifest_guid_matches(file: &Path, wanted: &str) -> bool {
    if extension_lower(file).as_deref() != Some("psd1") {
        return false;
    }
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| Manifest::parse(&text).ok())
        .and_then(|manifest| manifest.guid)
        .is_some_and(|actual| guid_equal(&actual, wanted))
}

/// Returns the extension of the path in lower case.
fn extension_lower(path: &Path) -> Option<String> {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
}

/// Appends `.extension` to the whole file name; names such as
/// `Microsoft.PowerShell.Utility` keep their dots.
fn append_extension(path: &Path, extension: &str) -> PathBuf {
    let mut text = path.as_os_str().to_owned();
    text.push(".");
    text.push(extension);
    PathBuf::from(text)
}

/// Reports whether the file name has the extension of a module.
fn is_module_extension(name: &str) -> bool {
    matches!(
        extension_lower(Path::new(name)).as_deref(),
        Some("psd1" | "psm1" | "ps1" | "dll")
    )
}

/// Whether a module name is a path: it has a directory separator, starts
/// with `~` or ends with a module file extension.
fn looks_like_path(name: &str) -> bool {
    name.contains(['/', '\\']) || name.starts_with('~') || is_module_extension(name)
}

/// Returns the file name of the path as text.
fn file_name_text(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Returns the file name of the path without the extension as text.
fn stem_text(path: &Path) -> String {
    path.file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The entry of `dir` named `name` without regard to case.
fn find_entry_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let wanted = fold_case(name);
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|entry| fold_case(&entry.file_name().to_string_lossy()) == wanted)
        .map(|entry| entry.path())
}

/// The entries of `dir` as name and path, ordered by the name without
/// regard to case.
fn list_dir_sorted(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<(String, PathBuf)> = entries
        .flatten()
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    list.sort_by_key(|(name, _)| fold_case(name));
    list
}

/// The directories of `dir` named `name` without regard to case.
fn roots_named(dir: &Path, name: &str) -> Vec<(String, PathBuf)> {
    let wanted = fold_case(name);
    list_dir_sorted(dir)
        .into_iter()
        .filter(|(entry, path)| fold_case(entry) == wanted && path.is_dir())
        .collect()
}

/// `<dir>/<name>.psd1` or, when there is none, `<dir>/<name>.psm1`.
fn module_file_in(dir: &Path, name: &str) -> Option<PathBuf> {
    ["psd1", "psm1"].iter().find_map(|extension| {
        find_entry_ci(dir, &format!("{name}.{extension}")).filter(|file| file.is_file())
    })
}

/// Reads the version of the manifest file.
fn manifest_version(file: &Path) -> Option<ModuleVersion> {
    if extension_lower(file).as_deref() != Some("psd1") {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let manifest = Manifest::parse(&text).ok()?;
    ModuleVersion::parse(&manifest.module_version)
}

/// The module files in the directory `root` of the module `name`: one per
/// version folder, and the files directly in `root`.
fn candidates_of(root: &Path, name: &str) -> Vec<Candidate> {
    let mut found = Vec::new();
    for (entry, path) in list_dir_sorted(root) {
        let Some(folder_version) = ModuleVersion::parse(&entry) else {
            continue;
        };
        if !path.is_dir() {
            continue;
        }
        if let Some(file) = module_file_in(&path, name) {
            let version = manifest_version(&file).unwrap_or(folder_version);
            found.push(Candidate { version, file });
        }
    }
    if let Some(file) = module_file_in(root, name) {
        let version = manifest_version(&file).unwrap_or(ModuleVersion::ZERO);
        found.push(Candidate { version, file });
    }
    found
}

/// The module file of the directory `dir` named like the module: the
/// highest version found.
fn module_file_of_directory(dir: &Path) -> Option<PathBuf> {
    let name = dir.file_name()?.to_string_lossy().into_owned();
    candidates_of(dir, &name)
        .into_iter()
        .max_by_key(|candidate| candidate.version)
        .map(|candidate| candidate.file)
}

/// Reports whether the name matches one of the patterns, or whether there are no patterns.
fn name_matches(patterns: &[String], name: &str) -> bool {
    patterns.is_empty() || patterns.iter().any(|pattern| wildcard_match(pattern, name))
}

/// Checks the requirements of the manifest, such as the version of PowerShell.
fn check_requirements(name: &str, manifest: &Manifest) -> Result<(), RuntimeError> {
    if let Some(required) = &manifest.powershell_version
        && ModuleVersion::parse_lenient(required)
            .is_some_and(|version| version > ModuleVersion::POWERSHELL)
    {
        return Err(errors::version_too_new(name, required));
    }
    let editions = &manifest.compatible_ps_editions;
    if !editions.is_empty()
        && !editions
            .iter()
            .any(|edition| edition.eq_ignore_ascii_case("Core"))
    {
        return Err(errors::edition_not_supported(name, editions));
    }
    Ok(())
}

/// Builds the filter of exports from the manifest.
fn export_filter(manifest: &Manifest) -> ExportFilter {
    ExportFilter {
        functions: manifest.functions_to_export.clone(),
        cmdlets: manifest.cmdlets_to_export.clone(),
        variables: manifest.variables_to_export.clone(),
        aliases: manifest.aliases_to_export.clone(),
    }
}

/// The command names the manifest declares, or `None` when the manifest
/// leaves the exports open: a missing key or `*`.
fn declared_commands(manifest: &Manifest) -> Option<Vec<String>> {
    let lists = [
        &manifest.functions_to_export,
        &manifest.cmdlets_to_export,
        &manifest.aliases_to_export,
    ];
    let mut names = Vec::new();
    for list in lists {
        for item in list.as_ref()? {
            if item == "*" {
                return None;
            }
            names.push(item.clone());
        }
    }
    Some(names)
}

/// Builds the description of the module from the manifest file.
fn manifest_info(
    file: &Path,
    name: &str,
    manifest: &Manifest,
    module_type: ModuleType,
) -> ModuleInfo {
    ModuleInfo {
        name: name.to_owned(),
        path: file.to_path_buf(),
        module_base: file.parent().map(Path::to_path_buf).unwrap_or_default(),
        version: manifest.module_version.clone(),
        module_type,
        guid: manifest.guid.clone(),
        description: manifest.description.clone(),
        author: manifest.author.clone(),
        company_name: manifest.company_name.clone(),
        copyright: manifest.copyright.clone(),
        powershell_version: manifest.powershell_version.clone(),
        compatible_ps_editions: manifest.compatible_ps_editions.clone(),
        private_data: manifest.private_data.to_value(),
        declared_commands: declared_commands(manifest),
    }
}

/// The plan of a module without a manifest: a `.psm1` or `.ps1` file.
fn script_plan(file: &Path) -> ModulePlan {
    ModulePlan {
        info: ModuleInfo {
            name: stem_text(file),
            path: file.to_path_buf(),
            module_base: file.parent().map(Path::to_path_buf).unwrap_or_default(),
            version: ModuleVersion::ZERO.to_string(),
            module_type: ModuleType::Script,
            guid: None,
            description: None,
            author: None,
            company_name: None,
            copyright: None,
            powershell_version: None,
            compatible_ps_editions: Vec::new(),
            private_data: nurt_ps_runtime::Value::Null,
            declared_commands: None,
        },
        required_modules: Vec::new(),
        scripts_to_process: Vec::new(),
        nested_modules: Vec::new(),
        root_script: Some(file.to_path_buf()),
        exports: ExportFilter::default(),
        type_files: Vec::new(),
        format_files: Vec::new(),
    }
}

/// The description of a module for `Get-Module -ListAvailable`; `None` for a
/// manifest that does not read, which the listing skips.
fn listing_info(file: &Path) -> Option<ModuleInfo> {
    if extension_lower(file).as_deref() != Some("psd1") {
        return Some(script_plan(file).info);
    }
    let text = std::fs::read_to_string(file).ok()?;
    let manifest = Manifest::parse(&text).ok()?;
    let module_type = match &manifest.root_module {
        None => ModuleType::Manifest,
        Some(root) if extension_lower(Path::new(root)).as_deref() == Some("dll") => {
            ModuleType::Binary
        }
        Some(_) => ModuleType::Script,
    };
    Some(manifest_info(
        file,
        &stem_text(file),
        &manifest,
        module_type,
    ))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
