// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ext::package
// Responsibility:   Packages of extensions: sources, registry index, digests, signatures, archives and the lock file.
// Dependencies:     flate2, hex, nurt_contracts, semver, serde, sha2, ssh_key, tar, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Packages of extensions.
//!
//! This module holds what installing an extension from a package needs and
//! does not touch the network: the forms of a source ([`Source`]), the index of
//! a registry ([`parse_index`], [`select_version`]), the SHA-256 digest of an
//! archive ([`check_sha256`]), the SSH signature of an archive and the keys
//! that may sign ([`verify_signature`], [`parse_trusted_keys`]), the unpacking
//! of an archive ([`unpack_archive`], [`install_archive`]) and the lock file
//! `.nurt.ext.lock` ([`Lock`]). Fetching the bytes is the work of the caller.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::GzDecoder;
use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::spec::is_identifier;
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ssh_key::{HashAlg, PublicKey, SshSig};

use crate::error::{error, io_error};
use crate::locations::ExtLocations;
use crate::manifest::MANIFEST_FILE;
use crate::store::{ExtStore, InstalledExt};

/// Name of the lock file in the directory of the project.
pub const LOCK_FILE: &str = ".nurt.ext.lock";

/// Value of `format` in the lock file.
pub const LOCK_FORMAT: &str = "nurt-ext-lock/1";

/// Value of `format` in the index of a registry.
pub const INDEX_FORMAT: &str = "nurt-ext-index/1";

/// Namespace of the SSH signature of an archive.
pub const SIGNATURE_NAMESPACE: &str = "nurt-ext";

/// Name of the file with the trusted keys in the extension directory.
pub const TRUSTED_KEYS_FILE: &str = "trusted-keys";

/// Prefix that names a registry in the field `source` of the lock file.
pub const REGISTRY_PREFIX: &str = "registry+";

/// Prefix of a Git source.
pub const GIT_PREFIX: &str = "git+";

/// Prefix of a local directory or archive in the field `source` of the lock
/// file.
pub const PATH_PREFIX: &str = "path:";

/// Largest archive, in bytes.
pub const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

/// Largest total size of the files of an unpacked archive, in bytes.
pub const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;

/// Largest number of entries of an archive.
pub const MAX_ENTRIES: usize = 10_000;

/// Prefix of the temporary directories of unpacked archives; the listing of
/// extensions skips names that start with it.
const UNPACK_PREFIX: &str = ".unpack-";

/// Number of the next unpacking of this process.
static UNPACKINGS: AtomicU64 = AtomicU64::new(0);

/// Where an extension comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A registry: the name and the requirement for the version.
    Registry {
        /// Name of the extension.
        name: String,
        /// Requirement text; `*` when none was given.
        requirement: String,
    },
    /// An archive at an `https` address.
    Url(String),
    /// A Git repository and the revision to take.
    Git {
        /// Address of the repository.
        url: String,
        /// Branch, tag or commit; `HEAD` when none was given.
        rev: String,
    },
    /// A local directory or archive file.
    Path(PathBuf),
}

impl Source {
    /// Reads the text of a source.
    ///
    /// `git+URL#REV` is a Git source, an `https://` address is an archive, a
    /// text of the form `NAME` or `NAME@REQUIREMENT` with an extension name is
    /// a registry entry, and any other text is a path. A text that is both a
    /// name and an existing path is a path: the caller decides that with
    /// [`Source::from_path_text`].
    ///
    /// # Errors
    ///
    /// Fails with `E_UNSUPPORTED` for an `http://` address, which carries no
    /// protection against a change on the way.
    pub fn parse(text: &str) -> Result<Self> {
        if let Some(rest) = text.strip_prefix(GIT_PREFIX) {
            let (url, rev) = match rest.split_once('#') {
                Some((url, rev)) if !rev.is_empty() => (url, rev),
                Some((url, _)) => (url, "HEAD"),
                None => (rest, "HEAD"),
            };
            if url.is_empty() {
                return Err(error(
                    ErrorCode::InvalidValue,
                    "a Git source needs an address",
                ));
            }
            return Ok(Self::Git {
                url: url.to_owned(),
                rev: rev.to_owned(),
            });
        }
        if text.starts_with("https://") {
            return Ok(Self::Url(text.to_owned()));
        }
        if text.starts_with("http://") {
            return Err(error(
                ErrorCode::Unsupported,
                "an extension is not fetched over http; use an https address",
            ));
        }
        let (name, requirement) = match text.split_once('@') {
            Some((name, requirement)) => (name, requirement),
            None => (text, "*"),
        };
        if is_identifier(name) && !requirement.is_empty() {
            return Ok(Self::Registry {
                name: name.to_owned(),
                requirement: requirement.to_owned(),
            });
        }
        Ok(Self::Path(PathBuf::from(text)))
    }

    /// The source for a text that names an existing path.
    #[must_use]
    pub fn from_path_text(text: &str) -> Self {
        Self::Path(PathBuf::from(text))
    }
}

/// One version of an extension in the index of a registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    /// Version of the extension.
    pub version: Version,
    /// Address of the archive, absolute or relative to the index.
    pub url: String,
    /// SHA-256 digest of the archive in lowercase hexadecimal digits.
    pub sha256: String,
    /// Armored SSH signature of the archive.
    pub signature: Option<String>,
}

impl IndexEntry {
    /// Whether `text` names the version of this entry.
    #[must_use]
    pub fn is_version(&self, text: &str) -> bool {
        Version::parse(text).is_ok_and(|version| version == self.version)
    }
}

/// Whether the version `candidate` is higher than the version `known`; a text
/// that is not a version is never higher.
#[must_use]
pub fn is_newer(candidate: &str, known: &str) -> bool {
    match (Version::parse(candidate), Version::parse(known)) {
        (Ok(candidate), Ok(known)) => candidate > known,
        _ => false,
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndexFile {
    format: String,
    name: String,
    #[serde(default, rename = "version")]
    versions: Vec<IndexVersion>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndexVersion {
    number: String,
    url: String,
    sha256: String,
    #[serde(default)]
    signature: Option<String>,
}

/// Reads the index of the extension `name`.
///
/// # Errors
///
/// Fails with `E_CATALOG` when the text is not an index of the extension, a
/// version number is not a Semantic Versioning 2.0.0 version or a digest is not
/// 64 hexadecimal digits.
pub fn parse_index(text: &str, name: &str) -> Result<Vec<IndexEntry>> {
    let invalid = |detail: String| {
        error(
            ErrorCode::Catalog,
            format!("the index of `{name}`: {detail}"),
        )
    };
    let file: IndexFile = toml::from_str(text).map_err(|problem| invalid(problem.to_string()))?;
    if file.format != INDEX_FORMAT {
        return Err(invalid(format!(
            "the format is `{}`, expected `{INDEX_FORMAT}`",
            file.format
        )));
    }
    if file.name != name {
        return Err(invalid(format!("it describes `{}`", file.name)));
    }
    let mut entries = Vec::with_capacity(file.versions.len());
    for version in file.versions {
        let number = Version::parse(&version.number)
            .map_err(|problem| invalid(format!("version `{}`: {problem}", version.number)))?;
        let sha256 = normalise_digest(&version.sha256)
            .ok_or_else(|| invalid(format!("version `{}` has no valid sha256", version.number)))?;
        entries.push(IndexEntry {
            version: number,
            url: version.url,
            sha256,
            signature: version.signature,
        });
    }
    Ok(entries)
}

/// The highest version that satisfies `requirement`.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when the requirement is not a requirement of
/// Semantic Versioning 2.0.0.
pub fn select_version<'a>(
    entries: &'a [IndexEntry],
    requirement: &str,
) -> Result<Option<&'a IndexEntry>> {
    let requirement = if requirement.trim().is_empty() {
        VersionReq::STAR
    } else {
        VersionReq::parse(requirement).map_err(|problem| {
            error(
                ErrorCode::InvalidValue,
                format!("`{requirement}` is not a version requirement: {problem}"),
            )
        })?
    };
    Ok(entries
        .iter()
        .filter(|entry| requirement.matches(&entry.version))
        .max_by(|left, right| left.version.cmp(&right.version)))
}

/// Address of the index of `name` in the registry at `base`.
#[must_use]
pub fn index_url(base: &str, name: &str) -> String {
    format!("{}/{name}/index.toml", base.trim_end_matches('/'))
}

/// Address of an archive named by an index at `index`: an absolute address is
/// kept, a relative one is joined to the directory of the index.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` for a relative address with a `..` segment, and
/// with `E_UNSUPPORTED` for an address that is not `https`.
pub fn resolve_url(index: &str, url: &str) -> Result<String> {
    if url.starts_with("https://") {
        return Ok(url.to_owned());
    }
    if url.contains("://") {
        return Err(error(
            ErrorCode::Unsupported,
            format!("`{url}` is not an https address"),
        ));
    }
    if url.split('/').any(|segment| segment == "..") || url.starts_with('/') {
        return Err(error(
            ErrorCode::InvalidValue,
            format!("`{url}` leaves the directory of the index"),
        ));
    }
    let directory = index
        .rsplit_once('/')
        .map_or(index, |(directory, _)| directory);
    Ok(format!("{directory}/{url}"))
}

/// Normalises the digest text to the lower-case hexadecimal form.
fn normalise_digest(text: &str) -> Option<String> {
    let digits = text.strip_prefix("sha256:").unwrap_or(text);
    (digits.len() == 64 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| digits.to_ascii_lowercase())
}

/// SHA-256 digest of `bytes` in lowercase hexadecimal digits.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Checks the SHA-256 digest of `bytes` against `expected`, which may start
/// with `sha256:`.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when `expected` is not a digest and with
/// `E_PERMISSION` when the digest differs.
pub fn check_sha256(bytes: &[u8], expected: &str) -> Result<()> {
    let expected = normalise_digest(expected).ok_or_else(|| {
        error(
            ErrorCode::InvalidValue,
            format!("`{expected}` is not a SHA-256 digest of 64 hexadecimal digits"),
        )
    })?;
    let actual = sha256_hex(bytes);
    if actual == expected {
        Ok(())
    } else {
        Err(error(
            ErrorCode::Permission,
            format!("the digest of the package is sha256:{actual}, expected sha256:{expected}"),
        ))
    }
}

/// Reads the public keys of a file of trusted keys: one OpenSSH public key per
/// line; empty lines and lines that start with `#` are ignored.
///
/// # Errors
///
/// Fails with `E_CONFIG` for a line that is not a public key.
pub fn parse_trusted_keys(text: &str) -> Result<Vec<PublicKey>> {
    let mut keys = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let key = PublicKey::from_openssh(line).map_err(|problem| {
            error(
                ErrorCode::Config,
                format!("{TRUSTED_KEYS_FILE}, line {}: {problem}", index + 1),
            )
        })?;
        keys.push(key);
    }
    Ok(keys)
}

/// Path of the file of trusted keys.
#[must_use]
pub fn trusted_keys_path(locations: &ExtLocations) -> PathBuf {
    locations.dir().join(TRUSTED_KEYS_FILE)
}

/// The trusted keys of the extension directory; none for a missing file.
///
/// # Errors
///
/// Fails with `E_IO` when the file cannot be read and as [`parse_trusted_keys`].
pub fn read_trusted_keys(locations: &ExtLocations) -> Result<Vec<PublicKey>> {
    let path = trusted_keys_path(locations);
    match fs::read_to_string(&path) {
        Ok(text) => parse_trusted_keys(&text),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(io_error("read", &path, &source)),
    }
}

/// A trusted key as shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedKey {
    /// SHA-256 fingerprint, `SHA256:` and the digest in base64.
    pub fingerprint: String,
    /// Algorithm of the key, for example `ssh-ed25519`.
    pub algorithm: String,
}

/// The fingerprint and the algorithm of every trusted key.
///
/// # Errors
///
/// Fails as [`read_trusted_keys`].
pub fn list_trusted_keys(locations: &ExtLocations) -> Result<Vec<TrustedKey>> {
    Ok(read_trusted_keys(locations)?
        .iter()
        .map(|key| TrustedKey {
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
            algorithm: key.algorithm().to_string(),
        })
        .collect())
}

/// Adds the public key `line` to the trusted keys and returns its
/// fingerprint; a key that is listed is not added again.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when `line` is not an OpenSSH public key and
/// with `E_IO` when the file cannot be written.
pub fn add_trusted_key(locations: &ExtLocations, line: &str) -> Result<String> {
    let line = line.trim();
    let key = PublicKey::from_openssh(line).map_err(|problem| {
        error(
            ErrorCode::InvalidValue,
            format!("not an OpenSSH public key: {problem}"),
        )
    })?;
    let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
    let present = read_trusted_keys(locations)?
        .iter()
        .any(|known| known.key_data() == key.key_data());
    if present {
        return Ok(fingerprint);
    }
    let path = trusted_keys_path(locations);
    let root = locations.dir();
    fs::create_dir_all(root).map_err(|source| io_error("create", root, &source))?;
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    fs::write(&path, text).map_err(|source| io_error("write", &path, &source))?;
    Ok(fingerprint)
}

/// Verifies the armored SSH signature of `bytes` against the trusted keys and
/// returns the fingerprint of the key that signed.
///
/// # Errors
///
/// Fails with `E_PERMISSION` when the signature cannot be read, belongs to
/// another namespace, is made by a key that is not trusted or does not verify.
pub fn verify_signature(bytes: &[u8], armored: &str, trusted: &[PublicKey]) -> Result<String> {
    let refused = |detail: String| error(ErrorCode::Permission, format!("signature: {detail}"));
    let signature = SshSig::from_pem(armored).map_err(|problem| refused(problem.to_string()))?;
    if signature.namespace() != SIGNATURE_NAMESPACE {
        return Err(refused(format!(
            "the namespace is `{}`, expected `{SIGNATURE_NAMESPACE}`",
            signature.namespace()
        )));
    }
    let signer = PublicKey::from(signature.public_key().clone());
    let fingerprint = signer.fingerprint(HashAlg::Sha256).to_string();
    if !trusted
        .iter()
        .any(|known| known.key_data() == signer.key_data())
    {
        return Err(refused(format!("the key {fingerprint} is not trusted")));
    }
    signer
        .verify(SIGNATURE_NAMESPACE, bytes, &signature)
        .map_err(|_| refused(format!("it does not verify for the key {fingerprint}")))?;
    Ok(fingerprint)
}

/// Creates the error of an archive that cannot be unpacked.
fn unpack_error(detail: impl std::fmt::Display) -> nurt_contracts::error::Error {
    error(ErrorCode::Unsupported, format!("archive: {detail}"))
}

/// Unpacks a `.tar.gz` or `.tar` archive into the existing directory
/// `destination`.
///
/// Only regular files and directories are unpacked; the path of every entry
/// must be relative and free of `..`.
///
/// # Errors
///
/// Fails with `E_LIMIT` above [`MAX_ARCHIVE_BYTES`], [`MAX_UNPACKED_BYTES`] or
/// [`MAX_ENTRIES`], with `E_UNSUPPORTED` for an entry that is not a regular
/// file or directory or whose path leaves the directory, and with `E_IO` when
/// a file cannot be written.
pub fn unpack_archive(bytes: &[u8], destination: &Path) -> Result<()> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_ARCHIVE_BYTES {
        return Err(error(
            ErrorCode::Limit,
            format!("the archive is larger than {MAX_ARCHIVE_BYTES} bytes"),
        ));
    }
    let gzip = bytes.starts_with(&[0x1f, 0x8b]);
    let reader: Box<dyn Read + '_> = if gzip {
        Box::new(GzDecoder::new(bytes))
    } else {
        Box::new(bytes)
    };
    let mut archive = tar::Archive::new(reader);
    let entries = archive.entries().map_err(unpack_error)?;
    let mut count = 0usize;
    let mut total = 0u64;
    for entry in entries {
        let mut entry = entry.map_err(unpack_error)?;
        count += 1;
        if count > MAX_ENTRIES {
            return Err(error(
                ErrorCode::Limit,
                format!("the archive has more than {MAX_ENTRIES} entries"),
            ));
        }
        let kind = entry.header().entry_type();
        let relative = clean_entry_path(&entry.path().map_err(unpack_error)?)?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        let target = destination.join(&relative);
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(|source| io_error("create", &target, &source))?;
        } else if kind.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|source| io_error("create", parent, &source))?;
            }
            let budget = MAX_UNPACKED_BYTES - total;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(|source| io_error("create", &target, &source))?;
            let written = std::io::copy(&mut (&mut entry).take(budget + 1), &mut file)
                .map_err(|source| io_error("write", &target, &source))?;
            if written > budget {
                return Err(error(
                    ErrorCode::Limit,
                    format!("the archive unpacks to more than {MAX_UNPACKED_BYTES} bytes"),
                ));
            }
            total += written;
        } else {
            return Err(unpack_error(format!(
                "`{}` is not a regular file or a directory",
                relative.display()
            )));
        }
    }
    Ok(())
}

/// The relative path of an archive entry without `.` components.
fn clean_entry_path(path: &Path) -> Result<PathBuf> {
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => {
                return Err(unpack_error(format!(
                    "`{}` is not a relative path inside the archive",
                    path.display()
                )));
            }
        }
    }
    Ok(clean)
}

/// The directory that holds the manifest of an unpacked extension: `dir`
/// itself, or its only subdirectory.
///
/// # Errors
///
/// Fails with `E_NOT_FOUND` when neither holds a manifest, and with `E_IO` when
/// a directory cannot be read.
pub fn find_extension_root(dir: &Path) -> Result<PathBuf> {
    if dir.join(MANIFEST_FILE).is_file() {
        return Ok(dir.to_path_buf());
    }
    let mut directories = Vec::new();
    let entries = fs::read_dir(dir).map_err(|source| io_error("list", dir, &source))?;
    for entry in entries {
        let entry = entry.map_err(|source| io_error("list", dir, &source))?;
        if entry.path().is_dir() {
            directories.push(entry.path());
        }
    }
    match directories.as_slice() {
        [only] if only.join(MANIFEST_FILE).is_file() => Ok(only.clone()),
        _ => Err(error(
            ErrorCode::NotFound,
            format!("the package holds no {MANIFEST_FILE} at its root or in its only directory"),
        )),
    }
}

/// Installs the extension in an archive into `store`.
///
/// The archive is unpacked into a temporary directory of the extension
/// directory and installed as a directory is; the temporary directory is
/// removed in every case.
///
/// # Errors
///
/// Fails as [`unpack_archive`], [`find_extension_root`] and
/// [`ExtStore::install`].
pub fn install_archive(store: &ExtStore, bytes: &[u8], replace: bool) -> Result<InstalledExt> {
    let root = store.locations().dir();
    fs::create_dir_all(root).map_err(|source| io_error("create", root, &source))?;
    let unique = UNPACKINGS.fetch_add(1, Ordering::Relaxed);
    let temporary = root.join(format!("{UNPACK_PREFIX}{}-{unique}", std::process::id()));
    fs::create_dir(&temporary).map_err(|source| io_error("create", &temporary, &source))?;
    let installed = unpack_archive(bytes, &temporary)
        .and_then(|()| find_extension_root(&temporary))
        .and_then(|found| store.install(&found, replace));
    fs::remove_dir_all(&temporary).ok();
    installed
}

/// One package of the lock file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockedPackage {
    /// Name of the extension.
    pub name: String,
    /// Installed version.
    pub version: String,
    /// The source as given; a registry is `registry+` and its address.
    pub source: String,
    /// Requirement for the version, for a registry package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirement: Option<String>,
    /// Address of the archive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// SHA-256 digest of the archive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Commit of a Git source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// Fingerprint of the key whose signature was verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
}

/// The lock file `.nurt.ext.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    /// Format of the file, [`LOCK_FORMAT`].
    pub format: String,
    /// Packages in name order.
    #[serde(default, rename = "package")]
    pub packages: Vec<LockedPackage>,
}

impl Default for Lock {
    /// Returns the empty lock file.
    fn default() -> Self {
        Self {
            format: LOCK_FORMAT.to_owned(),
            packages: Vec::new(),
        }
    }
}

impl Lock {
    /// Reads a lock file.
    ///
    /// # Errors
    ///
    /// Fails with `E_CONFIG` when the text is not a lock file of this format.
    pub fn parse(text: &str) -> Result<Self> {
        let lock: Self = toml::from_str(text)
            .map_err(|problem| error(ErrorCode::Config, format!("{LOCK_FILE}: {problem}")))?;
        if lock.format != LOCK_FORMAT {
            return Err(error(
                ErrorCode::Config,
                format!(
                    "{LOCK_FILE}: the format is `{}`, expected `{LOCK_FORMAT}`",
                    lock.format
                ),
            ));
        }
        Ok(lock)
    }

    /// The text of the lock file.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the lock cannot be written as TOML.
    pub fn render(&self) -> Result<String> {
        toml::to_string(self).map_err(|problem| {
            error(
                ErrorCode::Io,
                format!("{LOCK_FILE}: cannot render: {problem}"),
            )
        })
    }

    /// The package `name`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&LockedPackage> {
        self.packages.iter().find(|package| package.name == name)
    }

    /// Records `package`, replacing the package of the same name, and keeps
    /// the packages in name order.
    pub fn set(&mut self, package: LockedPackage) {
        self.packages.retain(|known| known.name != package.name);
        self.packages.push(package);
        self.packages
            .sort_by(|left, right| left.name.cmp(&right.name));
    }

    /// Removes the package `name`; `true` when it was recorded.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.packages.len();
        self.packages.retain(|package| package.name != name);
        self.packages.len() != before
    }

    /// Reads the lock file at `path`; a missing file is an empty lock.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the file cannot be read and as [`Lock::parse`].
    pub fn read(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(io_error("read", path, &source)),
        }
    }

    /// Writes the lock file at `path` through a temporary file and a rename.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the file cannot be written.
    pub fn write(&self, path: &Path) -> Result<()> {
        let text = self.render()?;
        let temporary = path.with_extension("lock.tmp");
        fs::write(&temporary, text).map_err(|source| io_error("write", &temporary, &source))?;
        fs::rename(&temporary, path).map_err(|source| io_error("write", path, &source))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// Returns the index entry of the version for the tests.
    fn entry(version: &str) -> IndexEntry {
        IndexEntry {
            version: Version::parse(version).unwrap(),
            url: format!("acme-{version}.tar.gz"),
            sha256: "0".repeat(64),
            signature: None,
        }
    }

    /// Covers the case: a source is read from its form.
    #[test]
    fn a_source_is_read_from_its_form() {
        assert_eq!(
            Source::parse("git+https://example.org/acme.git#v1.2").unwrap(),
            Source::Git {
                url: "https://example.org/acme.git".to_owned(),
                rev: "v1.2".to_owned()
            }
        );
        assert_eq!(
            Source::parse("git+https://example.org/acme.git").unwrap(),
            Source::Git {
                url: "https://example.org/acme.git".to_owned(),
                rev: "HEAD".to_owned()
            }
        );
        assert_eq!(
            Source::parse("https://example.org/acme.tar.gz").unwrap(),
            Source::Url("https://example.org/acme.tar.gz".to_owned())
        );
        assert_eq!(
            Source::parse("acme").unwrap(),
            Source::Registry {
                name: "acme".to_owned(),
                requirement: "*".to_owned()
            }
        );
        assert_eq!(
            Source::parse("acme@^1.2").unwrap(),
            Source::Registry {
                name: "acme".to_owned(),
                requirement: "^1.2".to_owned()
            }
        );
        assert_eq!(
            Source::parse("./pack").unwrap(),
            Source::Path(PathBuf::from("./pack"))
        );
        assert_eq!(
            Source::parse("/srv/pack.tar.gz").unwrap(),
            Source::Path(PathBuf::from("/srv/pack.tar.gz"))
        );
    }

    /// Covers the case: versions are compared as versions.
    #[test]
    fn versions_are_compared_as_versions() {
        assert!(is_newer("1.10.0", "1.2.0"));
        assert!(!is_newer("1.2.0", "1.2.0"));
        assert!(!is_newer("1.2.0-rc.1", "1.2.0"));
        assert!(!is_newer("one", "1.0.0"));
        assert!(entry("1.2.0").is_version("1.2.0"));
        assert!(!entry("1.2.0").is_version("1.2.1"));
        assert!(!entry("1.2.0").is_version("x"));
    }

    /// Covers the case: plain http and an empty git address are refused.
    #[test]
    fn plain_http_and_an_empty_git_address_are_refused() {
        assert_eq!(
            Source::parse("http://example.org/a.tar.gz")
                .unwrap_err()
                .code(),
            ErrorCode::Unsupported
        );
        assert_eq!(
            Source::parse("git+#main").unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: the index is read and the highest matching version is chosen.
    #[test]
    fn the_index_is_read_and_the_highest_matching_version_is_chosen() {
        let digest = "a".repeat(64);
        let text = format!(
            "format = \"nurt-ext-index/1\"\nname = \"acme\"\n\n\
             [[version]]\nnumber = \"1.2.0\"\nurl = \"acme-1.2.0.tar.gz\"\nsha256 = \"{digest}\"\n\n\
             [[version]]\nnumber = \"1.10.0\"\nurl = \"acme-1.10.0.tar.gz\"\nsha256 = \"sha256:{digest}\"\n\n\
             [[version]]\nnumber = \"2.0.0\"\nurl = \"acme-2.0.0.tar.gz\"\nsha256 = \"{digest}\"\n\n\
             [[version]]\nnumber = \"2.1.0-rc.1\"\nurl = \"acme-2.1.0-rc.1.tar.gz\"\nsha256 = \"{digest}\"\n"
        );
        let entries = parse_index(&text, "acme").unwrap();
        assert_eq!(entries.len(), 4);
        let chosen = |requirement: &str| {
            select_version(&entries, requirement)
                .unwrap()
                .map(|entry| entry.version.to_string())
        };
        assert_eq!(chosen("^1.2").as_deref(), Some("1.10.0"));
        assert_eq!(chosen("*").as_deref(), Some("2.0.0"));
        assert_eq!(chosen("").as_deref(), Some("2.0.0"));
        assert_eq!(chosen("=1.2.0").as_deref(), Some("1.2.0"));
        assert_eq!(chosen(">=3"), None);
        assert_eq!(
            select_version(&entries, "not a requirement")
                .unwrap_err()
                .code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: an index of another name or format or with a bad digest is refused.
    #[test]
    fn an_index_of_another_name_or_format_or_with_a_bad_digest_is_refused() {
        let good = "format = \"nurt-ext-index/1\"\nname = \"acme\"\n";
        assert!(parse_index(good, "acme").unwrap().is_empty());
        assert_eq!(
            parse_index(good, "other").unwrap_err().code(),
            ErrorCode::Catalog
        );
        assert_eq!(
            parse_index("format = \"x\"\nname = \"acme\"\n", "acme")
                .unwrap_err()
                .code(),
            ErrorCode::Catalog
        );
        let bad_digest =
            format!("{good}\n[[version]]\nnumber = \"1.0.0\"\nurl = \"a\"\nsha256 = \"abc\"\n");
        assert_eq!(
            parse_index(&bad_digest, "acme").unwrap_err().code(),
            ErrorCode::Catalog
        );
        let bad_version = format!(
            "{good}\n[[version]]\nnumber = \"one\"\nurl = \"a\"\nsha256 = \"{}\"\n",
            "a".repeat(64)
        );
        assert_eq!(
            parse_index(&bad_version, "acme").unwrap_err().code(),
            ErrorCode::Catalog
        );
        let unknown_key = format!("{good}extra = 1\n");
        assert_eq!(
            parse_index(&unknown_key, "acme").unwrap_err().code(),
            ErrorCode::Catalog
        );
    }

    /// Covers the case: an address in an index is resolved against the index.
    #[test]
    fn an_address_in_an_index_is_resolved_against_the_index() {
        let index = index_url("https://example.org/ext/", "acme");
        assert_eq!(index, "https://example.org/ext/acme/index.toml");
        assert_eq!(
            resolve_url(&index, "acme-1.0.0.tar.gz").unwrap(),
            "https://example.org/ext/acme/acme-1.0.0.tar.gz"
        );
        assert_eq!(
            resolve_url(&index, "https://cdn.example.org/a.tar.gz").unwrap(),
            "https://cdn.example.org/a.tar.gz"
        );
        for bad in [
            "../a.tar.gz",
            "/etc/passwd",
            "ftp://example.org/a",
            "http://example.org/a",
        ] {
            assert!(resolve_url(&index, bad).is_err(), "{bad}");
        }
    }

    /// Covers the case: the digest of a package is checked.
    #[test]
    fn the_digest_of_a_package_is_checked() {
        let digest = sha256_hex(b"abc");
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(check_sha256(b"abc", &digest).is_ok());
        assert!(check_sha256(b"abc", &format!("sha256:{}", digest.to_uppercase())).is_ok());
        assert_eq!(
            check_sha256(b"abd", &digest).unwrap_err().code(),
            ErrorCode::Permission
        );
        assert_eq!(
            check_sha256(b"abc", "abc").unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Builds a tar archive of the entries for the tests.
    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (path, content) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, path, *content).unwrap();
        }
        let tarball = builder.into_inner().unwrap();
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &tarball).unwrap();
        encoder.finish().unwrap()
    }

    const MANIFEST: &str = "[ext]\nname = \"acme\"\nversion = \"1.0.0\"\napi = \"nurt:ext@1.0\"\nkind = \"wasm\"\nwasm = \"acme.wasm\"\n\n[[stage]]\nname = \"lint\"\nsource = true\n";

    /// Covers the case: an archive is unpacked with its directories.
    #[test]
    fn an_archive_is_unpacked_with_its_directories() {
        let bytes = archive(&[
            ("pack/nurt-ext.toml", MANIFEST.as_bytes()),
            ("pack/acme.wasm", b"\0asm"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        unpack_archive(&bytes, dir.path()).unwrap();
        assert!(dir.path().join("pack/acme.wasm").is_file());
        let root = find_extension_root(dir.path()).unwrap();
        assert_eq!(root, dir.path().join("pack"));
    }

    /// Covers the case: an archive with the manifest at its root is found there.
    #[test]
    fn an_archive_with_the_manifest_at_its_root_is_found_there() {
        let bytes = archive(&[
            ("nurt-ext.toml", MANIFEST.as_bytes()),
            ("acme.wasm", b"\0asm"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        unpack_archive(&bytes, dir.path()).unwrap();
        assert_eq!(find_extension_root(dir.path()).unwrap(), dir.path());
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            find_extension_root(empty.path()).unwrap_err().code(),
            ErrorCode::NotFound
        );
    }

    /// Covers the case: a path that leaves the directory is refused.
    #[test]
    fn a_path_that_leaves_the_directory_is_refused() {
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o644);
        let name = b"../escape.txt";
        header.as_old_mut().name[..name.len()].copy_from_slice(name);
        header.set_cksum();
        builder.append(&header, &b"x"[..]).unwrap();
        let bytes = builder.into_inner().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let error = unpack_archive(&bytes, dir.path()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Unsupported);
        assert!(!dir.path().join("../escape.txt").exists());
    }

    /// Covers the case: a link in an archive is refused.
    #[test]
    fn a_link_in_an_archive_is_refused() {
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        builder
            .append_link(&mut header, "link", "/etc/passwd")
            .unwrap();
        let bytes = builder.into_inner().unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            unpack_archive(&bytes, dir.path()).unwrap_err().code(),
            ErrorCode::Unsupported
        );
    }

    /// Covers the case: an archive is installed and the temporary directory is removed.
    #[test]
    fn an_archive_is_installed_and_the_temporary_directory_is_removed() {
        let bytes = archive(&[
            ("nurt-ext.toml", MANIFEST.as_bytes()),
            ("acme.wasm", b"\0asm"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let store = ExtStore::new(ExtLocations::new(dir.path().join("ext")), BTreeSet::new());
        let installed = install_archive(&store, &bytes, false).unwrap();
        assert_eq!(installed.name(), "acme");
        assert!(dir.path().join("ext/acme/acme.wasm").is_file());
        let hidden: Vec<_> = fs::read_dir(dir.path().join("ext"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with('.'))
            .collect();
        assert!(hidden.is_empty(), "{hidden:?}");
        assert_eq!(
            install_archive(&store, &bytes, false).unwrap_err().code(),
            ErrorCode::Exists
        );
        assert!(install_archive(&store, &bytes, true).is_ok());
    }

    /// Covers the case: the lock file round trips and keeps the name order.
    #[test]
    fn the_lock_file_round_trips_and_keeps_the_name_order() {
        let mut lock = Lock::default();
        lock.set(LockedPackage {
            name: "zeta".to_owned(),
            version: "1.0.0".to_owned(),
            source: "https://example.org/zeta.tar.gz".to_owned(),
            requirement: None,
            url: None,
            sha256: Some("b".repeat(64)),
            rev: None,
            signer: None,
        });
        lock.set(LockedPackage {
            name: "acme".to_owned(),
            version: "1.2.3".to_owned(),
            source: "registry+https://example.org/ext".to_owned(),
            requirement: Some("^1.2".to_owned()),
            url: Some("https://example.org/ext/acme/acme-1.2.3.tar.gz".to_owned()),
            sha256: Some("a".repeat(64)),
            rev: None,
            signer: Some("SHA256:abc".to_owned()),
        });
        let names: Vec<&str> = lock
            .packages
            .iter()
            .map(|package| package.name.as_str())
            .collect();
        assert_eq!(names, ["acme", "zeta"]);
        let text = lock.render().unwrap();
        assert!(text.starts_with("format = \"nurt-ext-lock/1\"\n"), "{text}");
        assert_eq!(Lock::parse(&text).unwrap(), lock);
        lock.set(LockedPackage {
            version: "1.3.0".to_owned(),
            ..lock.find("acme").unwrap().clone()
        });
        assert_eq!(lock.packages.len(), 2);
        assert_eq!(lock.find("acme").unwrap().version, "1.3.0");
        assert!(lock.remove("zeta"));
        assert!(!lock.remove("zeta"));
    }

    /// Covers the case: a lock file of another format or with unknown keys is refused.
    #[test]
    fn a_lock_file_of_another_format_or_with_unknown_keys_is_refused() {
        assert_eq!(
            Lock::parse("format = \"nurt-ext-lock/9\"\n")
                .unwrap_err()
                .code(),
            ErrorCode::Config
        );
        assert_eq!(
            Lock::parse("format = \"nurt-ext-lock/1\"\nextra = 1\n")
                .unwrap_err()
                .code(),
            ErrorCode::Config
        );
        assert_eq!(
            Lock::parse("format = \"nurt-ext-lock/1\"\n").unwrap(),
            Lock::default()
        );
    }

    /// Covers the case: the lock file is written atomically and a missing file is empty.
    #[test]
    fn the_lock_file_is_written_atomically_and_a_missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOCK_FILE);
        assert_eq!(Lock::read(&path).unwrap(), Lock::default());
        let mut lock = Lock::default();
        lock.set(LockedPackage {
            name: "acme".to_owned(),
            version: "1.0.0".to_owned(),
            source: "path:/srv/acme".to_owned(),
            requirement: None,
            url: None,
            sha256: None,
            rev: None,
            signer: None,
        });
        lock.write(&path).unwrap();
        assert_eq!(Lock::read(&path).unwrap(), lock);
        assert!(!dir.path().join(".nurt.ext.lock.tmp").exists());
    }

    /// Covers the case: trusted keys are read from lines and a bad line is refused.
    #[test]
    fn trusted_keys_are_read_from_lines_and_a_bad_line_is_refused() {
        assert!(parse_trusted_keys("# keys\n\n").unwrap().is_empty());
        assert_eq!(
            parse_trusted_keys("not a key\n").unwrap_err().code(),
            ErrorCode::Config
        );
    }

    /// Covers the case: a signature that is not armored is refused.
    #[test]
    fn a_signature_that_is_not_armored_is_refused() {
        assert_eq!(
            verify_signature(b"x", "garbage", &[]).unwrap_err().code(),
            ErrorCode::Permission
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
