// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::integrations::ext_packages
// Responsibility:   Installation of extension packages from archives, addresses, Git repositories and registries, with the lock file.
// Dependencies:     nurt_contracts, nurt_core, nurt_ext
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Installation of extension packages from archives, addresses, Git
//! repositories and registries, with the lock file.
//!
//! The rules of the sources, of the digests, of the signatures and of the lock
//! file are in `docs/reference/extensions.md`; the pure parts are in
//! [`nurt_ext::package`]. This module fetches the bytes: an address is
//! downloaded by the command `http.download` of the engine, a Git repository
//! by the program `git`.

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use nurt_contracts::envelope::Request;
use nurt_ext::package::{
    GIT_PREFIX, LOCK_FILE, Lock, LockedPackage, MAX_ARCHIVE_BYTES, PATH_PREFIX, REGISTRY_PREFIX,
    Source, check_sha256, find_extension_root, index_url, install_archive, is_newer, parse_index,
    read_trusted_keys, resolve_url, select_version, sha256_hex, verify_signature,
};
use nurt_ext::store::{ExtStore, InstalledExt};

use crate::app::{CliError, Context, EngineSource, Terminal};
use crate::exit;

/// Environment variable with the address of the registry.
pub const REGISTRY_ENV: &str = "NURT_EXT_REGISTRY";

/// Largest index file, in bytes.
const MAX_INDEX_BYTES: u64 = 4 * 1024 * 1024;

/// Protocols that `git` may use for a Git source.
const GIT_PROTOCOLS: &str = "https:ssh";

/// Arguments of `ext install`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallArgs {
    /// The source; without one the packages of the lock file are installed.
    pub source: Option<String>,
    /// Replace an installed version.
    pub replace: bool,
    /// Expected SHA-256 digest of an archive.
    pub sha256: Option<String>,
    /// File with the armored signature of an archive.
    pub signature: Option<PathBuf>,
    /// Address of the registry.
    pub registry: Option<String>,
    /// Record the package in the lock file.
    pub lock: bool,
}

/// Fetches the bytes of an address.
pub trait Fetch {
    /// The body of the response to a `GET` request, at most `max_bytes` long.
    ///
    /// # Errors
    ///
    /// Returns the reason the address could not be read.
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, CliError>;
}

/// A fetcher for the entry point without an engine: it reads no address.
#[derive(Debug, Clone, Copy, Default)]
pub struct Offline;

impl Fetch for Offline {
    /// Reports that fetching is not available in this build.
    fn get(&self, url: &str, _max_bytes: u64) -> Result<Vec<u8>, CliError> {
        Err(CliError::Failure(format!(
            "cannot read {url}: this entry point downloads nothing"
        )))
    }
}

/// A fetcher that downloads with the command `http.download` of an engine,
/// which it opens at the first address.
pub struct EngineFetch<'a> {
    terminal: Terminal,
    source: &'a dyn EngineSource,
    context: RefCell<Option<Context>>,
}

impl<'a> EngineFetch<'a> {
    /// A fetcher over the engine that `source` opens.
    #[must_use]
    pub fn new(terminal: Terminal, source: &'a dyn EngineSource) -> Self {
        Self {
            terminal,
            source,
            context: RefCell::new(None),
        }
    }
}

/// Quotes the text for the program, which rejects control characters.
fn quote(text: &str) -> Result<String, CliError> {
    if text.chars().any(char::is_control) || text.contains("{@") {
        return Err(CliError::Failure(format!(
            "`{text}` cannot be written as a text of the language"
        )));
    }
    Ok(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// Returns the path in the form that the language uses.
fn language_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Creates a temporary directory of the kind.
fn temporary_directory(kind: &str) -> Result<PathBuf, CliError> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let path = std::env::temp_dir().join(format!("nurt-ext-{kind}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&path)
        .map_err(|error| CliError::Failure(format!("cannot create {}: {error}", path.display())))?;
    Ok(path)
}

impl Fetch for EngineFetch<'_> {
    /// Downloads the URL with the size limit.
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, CliError> {
        let mut slot = self.context.borrow_mut();
        if slot.is_none() {
            *slot = Some(Context::open(self.terminal, self.source)?);
        }
        let Some(context) = slot.as_ref() else {
            return Err(CliError::Failure("the engine is not open".to_owned()));
        };
        let directory = temporary_directory("download")?;
        let file = directory.join("download");
        let program = format!(
            "http.download {} {}",
            quote(url)?,
            quote(&language_path(&file))?
        );
        let response = context.engine.run(&Request::program(program));
        let outcome = if exit::for_report(&response.report) == exit::SUCCESS {
            read_limited(&file, max_bytes, url)
        } else {
            let reason = response.report.error.as_ref().map_or_else(
                || "the download did not end".to_owned(),
                |error| format!("{}: {}", error.code, error.message),
            );
            Err(CliError::Failure(format!("cannot read {url}: {reason}")))
        };
        std::fs::remove_dir_all(&directory).ok();
        outcome
    }
}

/// Reads the file within the size limit.
fn read_limited(file: &Path, max_bytes: u64, url: &str) -> Result<Vec<u8>, CliError> {
    let length = std::fs::metadata(file)
        .map_err(|error| CliError::Failure(format!("cannot read {url}: {error}")))?
        .len();
    if length > max_bytes {
        return Err(CliError::Failure(format!(
            "{url} is larger than {max_bytes} bytes"
        )));
    }
    std::fs::read(file).map_err(|error| CliError::Failure(format!("cannot read {url}: {error}")))
}

/// Returns the path of the lock file.
fn lock_path() -> Result<PathBuf, CliError> {
    std::env::current_dir()
        .map(|directory| directory.join(LOCK_FILE))
        .map_err(|error| CliError::Failure(format!("no current directory: {error}")))
}

/// Returns the base URL of the registry.
fn registry_base(args_registry: Option<&str>) -> Result<String, CliError> {
    args_registry
        .map(str::to_owned)
        .or_else(|| std::env::var(REGISTRY_ENV).ok())
        .filter(|base| !base.trim().is_empty())
        .ok_or_else(|| {
            CliError::Usage(format!(
                "a registry source needs `--registry URL` or the variable {REGISTRY_ENV}"
            ))
        })
}

/// Reads the signature file.
fn read_signature(path: &Path) -> Result<String, CliError> {
    std::fs::read_to_string(path).map_err(|error| {
        CliError::Failure(format!(
            "cannot read the signature {}: {error}",
            path.display()
        ))
    })
}

/// Builds the error for the failed Git command.
fn git_failure(detail: &str) -> CliError {
    CliError::Failure(format!("git: {detail}"))
}

/// Runs Git in the directory with the arguments.
fn run_git(directory: &Path, arguments: &[&str]) -> Result<String, CliError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(["-c", "advice.detachedHead=false"])
        .args(arguments)
        .env("GIT_ALLOW_PROTOCOL", GIT_PROTOCOLS)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|error| git_failure(&format!("cannot start git: {error}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(git_failure(stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Checks out `rev` of the repository `url` into a new directory and returns
/// the directory and the commit.
fn git_checkout(url: &str, rev: &str) -> Result<(PathBuf, String), CliError> {
    if !(url.starts_with("https://") || url.starts_with("ssh://")) {
        return Err(CliError::Usage(
            "a Git source is `git+https://…` or `git+ssh://…`".to_owned(),
        ));
    }
    if rev.starts_with('-') || url.starts_with('-') {
        return Err(CliError::Usage(
            "the address and the revision of a Git source do not start with `-`".to_owned(),
        ));
    }
    let directory = temporary_directory("git")?;
    let outcome = run_git(&directory, &["init", "--quiet"])
        .and_then(|_| run_git(&directory, &["fetch", "--quiet", "--depth", "1", url, rev]))
        .and_then(|_| {
            run_git(
                &directory,
                &["checkout", "--quiet", "--detach", "FETCH_HEAD"],
            )
        })
        .and_then(|_| run_git(&directory, &["rev-parse", "HEAD"]));
    match outcome {
        Ok(commit) => {
            std::fs::remove_dir_all(directory.join(".git")).ok();
            Ok((directory, commit))
        }
        Err(error) => {
            std::fs::remove_dir_all(&directory).ok();
            Err(error)
        }
    }
}

/// Converts the error to an error of the command line.
fn to_cli(error: nurt_contracts::error::Error) -> CliError {
    CliError::from(error)
}

/// The text that says how a package was verified.
fn verdict(signer: Option<&str>) -> String {
    signer.map_or_else(|| "unsigned".to_owned(), |key| format!("signed by {key}"))
}

/// Writes the result of the installation.
fn finish(
    out: &mut dyn Write,
    installed: &InstalledExt,
    signer: Option<&str>,
    package: bool,
) -> Result<(), CliError> {
    let note = if package {
        format!(" ({})", verdict(signer))
    } else {
        String::new()
    };
    writeln!(
        out,
        "installed {} {} in {}{note}",
        installed.name(),
        installed.manifest.ext.version,
        installed.dir.display()
    )?;
    Ok(())
}

/// A package that was installed and the entry that records it.
struct Installation {
    installed: InstalledExt,
    entry: LockedPackage,
    signer: Option<String>,
    package: bool,
}

/// Builds the lock entry of the installed extension.
fn entry_of(installed: &InstalledExt, source: String) -> LockedPackage {
    LockedPackage {
        name: installed.name().to_owned(),
        version: installed.manifest.ext.version.clone(),
        source,
        requirement: None,
        url: None,
        sha256: None,
        rev: None,
        signer: None,
    }
}

/// Verifies the archive against the checksum.
fn verify_archive(
    store: &ExtStore,
    bytes: &[u8],
    sha256: Option<&str>,
    signature: Option<&Path>,
) -> Result<Option<String>, CliError> {
    if let Some(expected) = sha256 {
        check_sha256(bytes, expected).map_err(to_cli)?;
    }
    let Some(path) = signature else {
        return Ok(None);
    };
    let trusted = read_trusted_keys(store.locations()).map_err(to_cli)?;
    if trusted.is_empty() {
        return Err(CliError::Failure(
            "a signature is given but no key is trusted; add one with `ext trust`".to_owned(),
        ));
    }
    let armored = read_signature(path)?;
    verify_signature(bytes, &armored, &trusted)
        .map(Some)
        .map_err(to_cli)
}

/// Installs the extension from the path.
fn install_from_path(
    store: &ExtStore,
    path: &Path,
    args: &InstallArgs,
) -> Result<Installation, CliError> {
    let absolute = std::fs::canonicalize(path)
        .map_err(|error| CliError::Failure(format!("cannot read {}: {error}", path.display())))?;
    let source = format!("{PATH_PREFIX}{}", language_path(&absolute));
    if absolute.is_dir() {
        let installed = store.install(&absolute, args.replace).map_err(to_cli)?;
        let entry = entry_of(&installed, source);
        return Ok(Installation {
            installed,
            entry,
            signer: None,
            package: false,
        });
    }
    let bytes = std::fs::read(&absolute).map_err(|error| {
        CliError::Failure(format!("cannot read {}: {error}", absolute.display()))
    })?;
    let signer = verify_archive(
        store,
        &bytes,
        args.sha256.as_deref(),
        args.signature.as_deref(),
    )?;
    let installed = install_archive(store, &bytes, args.replace).map_err(to_cli)?;
    let mut entry = entry_of(&installed, source);
    entry.sha256 = Some(sha256_hex(&bytes));
    entry.signer.clone_from(&signer);
    Ok(Installation {
        installed,
        entry,
        signer,
        package: true,
    })
}

/// Installs the extension from the URL.
fn install_from_url(
    store: &ExtStore,
    fetch: &dyn Fetch,
    url: &str,
    args: &InstallArgs,
) -> Result<Installation, CliError> {
    let Some(expected) = args.sha256.as_deref() else {
        return Err(CliError::Usage(
            "an address needs `--sha256 DIGEST` of the archive".to_owned(),
        ));
    };
    let bytes = fetch.get(url, MAX_ARCHIVE_BYTES)?;
    let signer = verify_archive(store, &bytes, Some(expected), args.signature.as_deref())?;
    let installed = install_archive(store, &bytes, args.replace).map_err(to_cli)?;
    let mut entry = entry_of(&installed, url.to_owned());
    entry.url = Some(url.to_owned());
    entry.sha256 = Some(sha256_hex(&bytes));
    entry.signer.clone_from(&signer);
    Ok(Installation {
        installed,
        entry,
        signer,
        package: true,
    })
}

/// Installs the extension from the Git repository.
fn install_from_git(
    store: &ExtStore,
    url: &str,
    rev: &str,
    replace: bool,
) -> Result<Installation, CliError> {
    let (directory, commit) = git_checkout(url, rev)?;
    let installed = find_extension_root(&directory)
        .and_then(|root| store.install(&root, replace))
        .map_err(to_cli);
    std::fs::remove_dir_all(&directory).ok();
    let installed = installed?;
    let mut entry = entry_of(&installed, format!("{GIT_PREFIX}{url}#{rev}"));
    entry.rev = Some(commit);
    Ok(Installation {
        installed,
        entry,
        signer: None,
        package: true,
    })
}

/// Installs the extension from the registry.
fn install_from_registry(
    store: &ExtStore,
    fetch: &dyn Fetch,
    base: &str,
    name: &str,
    requirement: &str,
    replace: bool,
) -> Result<Installation, CliError> {
    let index = index_url(base, name);
    let text = String::from_utf8(fetch.get(&index, MAX_INDEX_BYTES)?)
        .map_err(|_| CliError::Failure(format!("the index {index} is not text")))?;
    let entries = parse_index(&text, name).map_err(to_cli)?;
    let Some(chosen) = select_version(&entries, requirement).map_err(to_cli)? else {
        return Err(CliError::Failure(format!(
            "the registry has no version of `{name}` that satisfies `{requirement}`"
        )));
    };
    let url = resolve_url(&index, &chosen.url).map_err(to_cli)?;
    let bytes = fetch.get(&url, MAX_ARCHIVE_BYTES)?;
    check_sha256(&bytes, &chosen.sha256).map_err(to_cli)?;
    let trusted = read_trusted_keys(store.locations()).map_err(to_cli)?;
    let signer = if trusted.is_empty() {
        None
    } else {
        let armored = chosen.signature.as_deref().ok_or_else(|| {
            CliError::Failure(format!(
                "`{name}` {} has no signature and the extension directory lists trusted keys",
                chosen.version
            ))
        })?;
        Some(verify_signature(&bytes, armored, &trusted).map_err(to_cli)?)
    };
    let installed = install_archive(store, &bytes, replace).map_err(to_cli)?;
    if !chosen.is_version(&installed.manifest.ext.version) {
        store.remove(name).ok();
        return Err(CliError::Failure(format!(
            "the archive holds version {} of `{name}`, the index names {}",
            installed.manifest.ext.version, chosen.version
        )));
    }
    let mut entry = entry_of(&installed, format!("{REGISTRY_PREFIX}{base}"));
    entry.requirement = Some(if requirement == "*" {
        format!("^{}", chosen.version)
    } else {
        requirement.to_owned()
    });
    entry.url = Some(url);
    entry.sha256 = Some(sha256_hex(&bytes));
    entry.signer.clone_from(&signer);
    Ok(Installation {
        installed,
        entry,
        signer,
        package: true,
    })
}

/// Records the entry in the lock.
fn record(lock: &mut Lock, entry: LockedPackage, keep: bool) -> Result<(), CliError> {
    if !keep {
        return Ok(());
    }
    lock.set(entry);
    lock.write(&lock_path()?).map_err(to_cli)
}

/// Installs one source and records it in the lock file.
///
/// # Errors
///
/// Returns a usage error for a source that needs an option, and the reason the
/// package could not be fetched, verified or installed.
pub fn install_source(
    store: &ExtStore,
    fetch: &dyn Fetch,
    out: &mut dyn Write,
    source_text: &str,
    args: &InstallArgs,
) -> Result<(), CliError> {
    let source = match Source::parse(source_text).map_err(to_cli)? {
        Source::Registry { .. } if Path::new(source_text).exists() => {
            Source::from_path_text(source_text)
        }
        other => other,
    };
    let installation = match source {
        Source::Path(path) => install_from_path(store, &path, args)?,
        Source::Url(url) => install_from_url(store, fetch, &url, args)?,
        Source::Git { url, rev } => install_from_git(store, &url, &rev, args.replace)?,
        Source::Registry { name, requirement } => {
            let base = registry_base(args.registry.as_deref())?;
            install_from_registry(store, fetch, &base, &name, &requirement, args.replace)?
        }
    };
    finish(
        out,
        &installation.installed,
        installation.signer.as_deref(),
        installation.package,
    )?;
    let mut lock = Lock::read(&lock_path()?).map_err(to_cli)?;
    record(&mut lock, installation.entry, args.lock)
}

/// Returns the installed version of the extension.
fn installed_version(store: &ExtStore, name: &str) -> Option<String> {
    store
        .get(name)
        .ok()
        .map(|installed| installed.manifest.ext.version)
}

/// Installs the package that is recorded in the lock.
fn install_locked_package(
    store: &ExtStore,
    fetch: &dyn Fetch,
    package: &LockedPackage,
) -> Result<InstalledExt, CliError> {
    let source = package.source.as_str();
    if let Some(path) = source.strip_prefix(PATH_PREFIX) {
        let args = InstallArgs {
            source: None,
            replace: true,
            sha256: package.sha256.clone(),
            signature: None,
            registry: None,
            lock: false,
        };
        return Ok(install_from_path(store, Path::new(path), &args)?.installed);
    }
    if let Some(rest) = source.strip_prefix(GIT_PREFIX) {
        let url = rest.split('#').next().unwrap_or(rest);
        let Some(commit) = package.rev.as_deref() else {
            return Err(CliError::Failure(format!(
                "the lock of `{}` has no commit",
                package.name
            )));
        };
        let installation = install_from_git(store, url, commit, true)?;
        if installation.entry.rev.as_deref() != Some(commit) {
            store.remove(&package.name).ok();
            return Err(CliError::Failure(format!(
                "`{}` is at another commit than the lock file names",
                package.name
            )));
        }
        return Ok(installation.installed);
    }
    let Some(url) = package
        .url
        .as_deref()
        .or_else(|| source.starts_with("https://").then_some(source))
    else {
        return Err(CliError::Failure(format!(
            "the lock of `{}` has no address",
            package.name
        )));
    };
    let Some(expected) = package.sha256.as_deref() else {
        return Err(CliError::Failure(format!(
            "the lock of `{}` has no digest",
            package.name
        )));
    };
    let bytes = fetch.get(url, MAX_ARCHIVE_BYTES)?;
    check_sha256(&bytes, expected).map_err(to_cli)?;
    install_archive(store, &bytes, true).map_err(to_cli)
}

/// Installs the packages of the lock file exactly as it records them.
///
/// # Errors
///
/// Returns the reason a package could not be fetched, verified or installed.
pub fn install_locked(
    store: &ExtStore,
    fetch: &dyn Fetch,
    out: &mut dyn Write,
) -> Result<(), CliError> {
    let lock = Lock::read(&lock_path()?).map_err(to_cli)?;
    if lock.packages.is_empty() {
        writeln!(out, "{LOCK_FILE} lists no packages")?;
        return Ok(());
    }
    for package in &lock.packages {
        if installed_version(store, &package.name).as_deref() == Some(package.version.as_str()) {
            writeln!(out, "up to date {} {}", package.name, package.version)?;
            continue;
        }
        let installed = install_locked_package(store, fetch, package)?;
        finish(out, &installed, package.signer.as_deref(), true)?;
    }
    Ok(())
}

/// Resolves the registry packages of the lock file again within their
/// requirements, installs the newer versions and rewrites the lock file.
///
/// # Errors
///
/// Returns a failure for a name that is not in the lock file, and the reason a
/// package could not be fetched, verified or installed.
pub fn update(
    store: &ExtStore,
    fetch: &dyn Fetch,
    out: &mut dyn Write,
    name: Option<&str>,
    registry: Option<&str>,
) -> Result<(), CliError> {
    let path = lock_path()?;
    let mut lock = Lock::read(&path).map_err(to_cli)?;
    if let Some(wanted) = name
        && lock.find(wanted).is_none()
    {
        return Err(CliError::Failure(format!(
            "`{wanted}` is not in {LOCK_FILE}"
        )));
    }
    let packages: Vec<LockedPackage> = lock
        .packages
        .iter()
        .filter(|package| name.is_none_or(|wanted| package.name == wanted))
        .cloned()
        .collect();
    for package in packages {
        let Some(base) = package.source.strip_prefix(REGISTRY_PREFIX) else {
            writeln!(out, "skipped {} (not from a registry)", package.name)?;
            continue;
        };
        let base = registry.unwrap_or(base);
        let requirement = package.requirement.as_deref().unwrap_or("*");
        let installation =
            install_from_registry(store, fetch, base, &package.name, requirement, true)?;
        if is_newer(&installation.entry.version, &package.version) {
            writeln!(
                out,
                "updated {} {} to {}",
                package.name, package.version, installation.entry.version
            )?;
        } else {
            writeln!(out, "up to date {} {}", package.name, package.version)?;
        }
        lock.set(installation.entry);
    }
    lock.write(&path).map_err(to_cli)
}

/// Removes the entry of `name` from the lock file when it is there.
///
/// # Errors
///
/// Returns the reason the lock file could not be read or written.
pub fn forget(name: &str) -> Result<(), CliError> {
    let path = lock_path()?;
    if !path.is_file() {
        return Ok(());
    }
    let mut lock = Lock::read(&path).map_err(to_cli)?;
    if lock.remove(name) {
        lock.write(&path).map_err(to_cli)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a text for the language is quoted and refuses what it cannot hold.
    #[test]
    fn a_text_for_the_language_is_quoted_and_refuses_what_it_cannot_hold() {
        assert_eq!(
            quote("https://example.org/a").unwrap(),
            "\"https://example.org/a\""
        );
        assert_eq!(quote("a\"b\\c").unwrap(), "\"a\\\"b\\\\c\"");
        assert!(quote("a\nb").is_err());
        assert!(quote("{@x}").is_err());
    }

    /// Covers the case: the registry comes from the option or the variable.
    #[test]
    fn the_registry_comes_from_the_option_or_the_variable() {
        assert_eq!(
            registry_base(Some("https://example.org/ext")).unwrap(),
            "https://example.org/ext"
        );
        assert!(matches!(registry_base(Some(" ")), Err(CliError::Usage(_))));
    }

    /// Covers the case: the offline fetcher reads nothing.
    #[test]
    fn the_offline_fetcher_reads_nothing() {
        assert!(matches!(
            Offline.get("https://example.org/a", 10),
            Err(CliError::Failure(_))
        ));
    }

    /// Covers the case: a git source with another protocol or an option is refused.
    #[test]
    fn a_git_source_with_another_protocol_or_an_option_is_refused() {
        for (url, rev) in [
            ("file:///srv/repo", "main"),
            ("ext::sh -c id", "main"),
            ("https://example.org/r.git", "--upload-pack=x"),
            ("-ohttps://example.org/r.git", "main"),
        ] {
            assert!(
                matches!(git_checkout(url, rev), Err(CliError::Usage(_))),
                "{url} {rev}"
            );
        }
    }

    /// Covers the case: the verdict names the signer or says unsigned.
    #[test]
    fn the_verdict_names_the_signer_or_says_unsigned() {
        assert_eq!(verdict(None), "unsigned");
        assert_eq!(verdict(Some("SHA256:abc")), "signed by SHA256:abc");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
