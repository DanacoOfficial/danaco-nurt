// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::engine::source
// Responsibility:   The local file of the temporary engine: its source, its check and its compressed copy.
// Dependencies:     nurt_contracts, flate2, hex, sha2, tar
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The local file of the temporary engine: where it comes from, its check and
//! its compressed copy for the transfer.
//!
//! The rules are tried in order:
//!
//! | Rule | Source | Condition |
//! |---|---|---|
//! | 1 | `engine_file` | the file is an executable or a release archive `.tar.gz` |
//! | 2 | `self` | the running `nurt` is a static build (musl) of the target of the host, or a macOS build of the same target |
//! | 3 | `remote.engine_dir` | the directory holds `nurt-<version>-<target>.tar.gz` and `checksums.txt` that lists its SHA-256 |
//! | 4 | none | `E_EXTERNAL_MISSING`, `problem = engine_not_available` |

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use nurt_contracts::error::{Error, ErrorCode, Result};
use sha2::{Digest, Sha256};

use super::target_triple;

/// Version of the running engine, which a temporary engine from `self` or
/// from `remote.engine_dir` has too.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where the engine of a transfer comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The file of the parameter `engine_file`.
    File,
    /// The running program.
    Own,
    /// A release archive of `remote.engine_dir`.
    Directory,
}

impl Origin {
    /// Name of the source in the report.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "engine_file",
            Self::Own => "self",
            Self::Directory => "engine_dir",
        }
    }
}

/// Where to look for the engine and how large it may be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceOptions {
    /// The parameter `engine_file`.
    pub file: Option<PathBuf>,
    /// The key `remote.engine_dir`.
    pub dir: Option<PathBuf>,
    /// The key `remote.engine_max_bytes`: the largest engine after unpacking.
    pub max_bytes: u64,
}

/// The engine ready for a transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// The engine compressed with gzip.
    pub gzip: Vec<u8>,
    /// SHA-256 of the engine, in lowercase hexadecimal digits.
    pub sha256: String,
    /// Size of the engine in bytes.
    pub bytes: u64,
    /// Where the engine came from.
    pub origin: Origin,
    /// The target triple of the host.
    pub triple: &'static str,
    /// Version of the engine when it is known before the run.
    pub version: Option<String>,
}

/// The target triple of the running program when it can run as a temporary
/// engine: a static Linux build or a macOS build.
#[must_use]
pub fn own_triple() -> Option<&'static str> {
    let os = if cfg!(all(target_os = "linux", target_env = "musl")) {
        "Linux"
    } else if cfg!(target_os = "macos") {
        "Darwin"
    } else {
        return None;
    };
    target_triple(os, std::env::consts::ARCH).ok()
}

/// Finds the engine for the target of the host by the rules of the module
/// and prepares it for the transfer.
///
/// Fails with `E_EXTERNAL_MISSING` and `problem = engine_not_available` when
/// no rule gives an engine, with `E_NOT_FOUND` or `E_PERMISSION` for a file
/// that cannot be read, with `E_HASH_MISMATCH` for an archive that differs
/// from its listed sum, with `E_INVALID_VALUE` for a file that is no engine
/// and with `E_LIMIT` for an engine larger than `max_bytes`.
pub fn prepare(triple: &'static str, options: &SourceOptions) -> Result<Prepared> {
    if let Some(file) = &options.file {
        let bytes = if is_archive(file) {
            unpack(
                &read_limited(file, options.max_bytes.saturating_mul(4))?,
                options.max_bytes,
            )?
        } else {
            read_limited(file, options.max_bytes)?
        };
        return finish(bytes, Origin::File, triple, None);
    }
    if own_triple() == Some(triple) {
        let path = std::env::current_exe().map_err(|error| {
            Error::new(
                ErrorCode::ExternalMissing,
                format!("the file of the running engine is unknown: {error}"),
            )
        })?;
        let bytes = read_limited(&path, options.max_bytes)?;
        return finish(bytes, Origin::Own, triple, Some(VERSION.to_owned()));
    }
    if let Some(dir) = &options.dir {
        let bytes = from_release_dir(dir, triple, options.max_bytes)?;
        return finish(bytes, Origin::Directory, triple, Some(VERSION.to_owned()));
    }
    Err(not_available(triple))
}

/// The error when no rule gives an engine for `triple`.
fn not_available(triple: &str) -> Error {
    let archive = archive_name(triple);
    Error::new(
        ErrorCode::ExternalMissing,
        format!(
            "no engine for {triple} is at hand and the host has no `nurt`; download {archive} and checksums.txt of the release and name their directory in the key remote.engine_dir, pass the file in engine_file, or install `nurt` on the host"
        ),
    )
    .with_problem("engine_not_available")
    .with_detail("target", serde_json::json!(triple))
}

/// Name of the release archive of the running version for `triple`.
#[must_use]
pub fn archive_name(triple: &str) -> String {
    format!("nurt-{VERSION}-{triple}.tar.gz")
}

/// Whether `path` names a compressed tar archive.
fn is_archive(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.ends_with(".tar.gz") || name.ends_with(".tgz")
}

/// The error of a local file that cannot be read.
fn read_error(path: &Path, error: &std::io::Error) -> Error {
    let code = match error.kind() {
        std::io::ErrorKind::NotFound => ErrorCode::NotFound,
        std::io::ErrorKind::PermissionDenied => ErrorCode::Permission,
        _ => ErrorCode::Io,
    };
    Error::new(
        code,
        format!("`{}` cannot be read: {error}", path.display()),
    )
    .with_detail("path", serde_json::json!(path.display().to_string()))
}

/// The error of an engine larger than the limit.
fn too_large(path: &Path, limit: u64) -> Error {
    Error::new(
        ErrorCode::Limit,
        format!(
            "`{}` is larger than remote.engine_max_bytes ({limit} bytes)",
            path.display()
        ),
    )
    .with_detail("limit", serde_json::json!(limit))
}

/// Reads the file at `path`, at most `limit` bytes.
fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(|error| read_error(path, &error))?;
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| read_error(path, &error))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
        return Err(too_large(path, limit));
    }
    Ok(bytes)
}

/// Takes the program `nurt` out of a release archive.
fn unpack(archive: &[u8], limit: u64) -> Result<Vec<u8>> {
    let invalid = |message: String| Error::new(ErrorCode::InvalidValue, message);
    let mut entries = tar::Archive::new(GzDecoder::new(archive));
    let list = entries
        .entries()
        .map_err(|error| invalid(format!("the archive cannot be read: {error}")))?;
    for entry in list {
        let mut entry =
            entry.map_err(|error| invalid(format!("the archive cannot be read: {error}")))?;
        let is_engine = entry.header().entry_type().is_file()
            && entry
                .path()
                .ok()
                .and_then(|path| path.file_name().map(|name| name == "nurt"))
                .unwrap_or(false);
        if !is_engine {
            continue;
        }
        let mut bytes = Vec::new();
        (&mut entry)
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|error| invalid(format!("the archive cannot be read: {error}")))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
            return Err(too_large(Path::new("nurt"), limit));
        }
        return Ok(bytes);
    }
    Err(invalid(
        "the archive holds no program `nurt`; use a release archive for Linux or macOS".to_owned(),
    ))
}

/// SHA-256 of `bytes` in lowercase hexadecimal digits.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Takes the engine of `triple` out of the release archive of `dir` after it
/// is checked against `checksums.txt`.
fn from_release_dir(dir: &Path, triple: &str, limit: u64) -> Result<Vec<u8>> {
    let name = archive_name(triple);
    let listing = read_limited(&dir.join("checksums.txt"), 1 << 20)?;
    let listing = String::from_utf8_lossy(&listing);
    let expected = listing
        .lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .find(|(_, file)| file.trim().trim_start_matches('*') == name)
        .map(|(sum, _)| sum.trim().to_lowercase())
        .ok_or_else(|| {
            Error::new(
                ErrorCode::NotFound,
                format!("checksums.txt of `{}` does not list {name}", dir.display()),
            )
            .with_detail("path", serde_json::json!(dir.display().to_string()))
        })?;
    let archive = read_limited(&dir.join(&name), limit.saturating_mul(4))?;
    let actual = sha256_hex(&archive);
    if actual != expected {
        return Err(Error::new(
            ErrorCode::HashMismatch,
            format!("{name} differs from checksums.txt"),
        )
        .with_detail("expected", serde_json::json!(expected))
        .with_detail("actual", serde_json::json!(actual)));
    }
    unpack(&archive, limit)
}

/// Checks that `bytes` start like a program and compresses them.
fn finish(
    bytes: Vec<u8>,
    origin: Origin,
    triple: &'static str,
    version: Option<String>,
) -> Result<Prepared> {
    if !looks_executable(&bytes) {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "the engine is not a program of Linux or macOS (no ELF or Mach-O header)",
        ));
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::new(6));
    encoder
        .write_all(&bytes)
        .and_then(|()| encoder.try_finish())
        .map_err(|error| {
            Error::new(
                ErrorCode::Io,
                format!("the engine cannot be compressed: {error}"),
            )
        })?;
    let gzip = encoder.finish().map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!("the engine cannot be compressed: {error}"),
        )
    })?;
    Ok(Prepared {
        gzip,
        sha256: sha256_hex(&bytes),
        bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        origin,
        triple,
        version,
    })
}

/// Whether `bytes` start with the header of an ELF or a Mach-O program, or
/// with `#!` of a script.
#[must_use]
pub fn looks_executable(bytes: &[u8]) -> bool {
    const HEADERS: [&[u8]; 6] = [
        b"\x7fELF",
        b"\xcf\xfa\xed\xfe",
        b"\xce\xfa\xed\xfe",
        b"\xfe\xed\xfa\xcf",
        b"\xca\xfe\xba\xbe",
        b"#!",
    ];
    HEADERS.iter().any(|header| bytes.starts_with(header))
}

#[cfg(test)]
#[path = "../tests/engine_source.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
