// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/payload.rs
// Responsibility:   The embedded program archive: verification of its SHA-256 sum, listing, reading of texts and extraction with the sum of every file.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The embedded program archive.
//!
//! `build.rs` copies the archive named by `NURT_SETUP_PAYLOAD` to the build
//! directory and writes its SHA-256 sum; the program embeds both. The sum is
//! checked before anything is extracted. The uninstaller (the wizard without
//! the archive, `NURT_SETUP_UNINSTALLER`) is embedded the same way.

use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::error::{SetupError, SetupResult};
use crate::model::Layout;

static ARCHIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));
static EXPECTED: &str = include_str!(concat!(env!("OUT_DIR"), "/payload.sha256"));

/// The uninstaller that the setup writes as `uninstall.exe`: this wizard built without the program
/// archive; empty when the setup was built without `NURT_SETUP_UNINSTALLER`.
static UNINSTALLER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/uninstaller.exe"));

/// Icon of the program; written next to the program for shortcuts and for the list of applications.
pub(crate) static ICON: &[u8] = include_bytes!("../../../../branding/icons/windows/nurt.ico");

/// A file of the archive.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    /// Path in the archive, with forward slashes.
    pub(crate) name: String,
    /// Index in the archive.
    pub(crate) index: usize,
    /// Size of the unpacked file.
    pub(crate) size: u64,
}

/// A file that was extracted.
#[derive(Debug, Clone)]
pub(crate) struct Extracted {
    /// Path in the archive.
    pub(crate) name: String,
    /// Where the file is now.
    pub(crate) path: PathBuf,
    /// SHA-256 sum of its content.
    pub(crate) sha256: String,
    /// Size in bytes.
    pub(crate) size: u64,
}

/// An archive is embedded.
pub(crate) fn present() -> bool {
    !ARCHIVE.is_empty()
}

/// Sum that a test substitutes for the recorded one.
#[cfg(test)]
pub(crate) static TEST_SUM: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// SHA-256 sum recorded at build time.
pub(crate) fn expected_sum() -> String {
    #[cfg(test)]
    if let Ok(guard) = TEST_SUM.lock()
        && let Some(sum) = guard.as_ref()
    {
        return sum.clone();
    }
    EXPECTED.trim().to_string()
}

/// Opens the embedded program archive; `payload-missing` when the setup was
/// built without one, `payload-corrupt` when it is not a ZIP archive.
fn open() -> SetupResult<ZipArchive<Cursor<&'static [u8]>>> {
    if !present() {
        return Err(SetupError::new(
            "payload-missing",
            "the setup was built without the program archive",
        ));
    }
    ZipArchive::new(Cursor::new(ARCHIVE))
        .map_err(|error| SetupError::new("payload-corrupt", error.to_string()))
}

/// Lists the files of the archive; directories are not listed.
pub(crate) fn list() -> SetupResult<Vec<Item>> {
    let mut archive = open()?;
    let mut items = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|error| SetupError::new("payload-corrupt", error.to_string()))?;
        let Some(name) = file.enclosed_name() else {
            return Err(SetupError::new(
                "payload-corrupt",
                format!(
                    "unsafe path in the archive: {}",
                    String::from_utf8_lossy(file.name_raw())
                ),
            ));
        };
        if file.is_dir() {
            continue;
        }
        let name = name
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        items.push(Item {
            name,
            index,
            size: file.size(),
        });
    }
    Ok(items)
}

/// Texts that every installation gets next to the program, because the licenses ask for them to
/// travel with every copy: the license of the product, its notice and the licenses of the
/// third-party crates of the program.
pub(crate) const LICENSE_TEXTS: [&str; 3] = ["LICENSE", "NOTICE", "THIRD-PARTY-NOTICES"];

/// Texts of the product that a root of Nurt alone gets as well, with or without the
/// documentation: what the program is, what changed and how to report a vulnerability.
pub(crate) const PRODUCT_TEXTS: [&str; 3] = ["README.md", "CHANGELOG.md", "SECURITY.md"];

/// Folder of the images that `README.md` shows.
const README_IMAGES: &str = "branding/";

/// Whether the archive file is installed also without the documentation: the
/// program, the license and product texts, the images of the README and the
/// completions of PowerShell.
fn is_program_file(name: &str) -> bool {
    name.eq_ignore_ascii_case("nurt.exe")
        || LICENSE_TEXTS.contains(&name)
        || PRODUCT_TEXTS.contains(&name)
        || name.starts_with(README_IMAGES)
        || name == "completions/_nurt.ps1"
}

/// Size of the files that an installation puts on the disk, in bytes: every
/// file of the archive with the documentation, the program files without it.
pub(crate) fn installed_size(docs: bool) -> u64 {
    list()
        .map(|items| {
            items
                .iter()
                .filter(|item| docs || is_program_file(&item.name))
                .map(|item| item.size)
                .sum()
        })
        .unwrap_or(0)
}

/// Returns `bytes` as lowercase hexadecimal digits, two per byte.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// SHA-256 sum of a text of bytes.
pub(crate) fn sha256_of(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// SHA-256 sum of a file.
pub(crate) fn sha256_of_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Computes the SHA-256 sum of the archive and compares it with the recorded one.
///
/// `progress` receives the bytes done and the total.
pub(crate) fn verify(progress: &mut dyn FnMut(u64, u64)) -> SetupResult<String> {
    if !present() {
        return Err(SetupError::new(
            "payload-missing",
            "the setup was built without the program archive",
        ));
    }
    let mut hasher = Sha256::new();
    let total = ARCHIVE.len() as u64;
    let mut done = 0u64;
    for chunk in ARCHIVE.chunks(1 << 20) {
        hasher.update(chunk);
        done += chunk.len() as u64;
        progress(done, total);
    }
    let sum = hex(&hasher.finalize());
    let expected = expected_sum();
    if sum != expected {
        return Err(SetupError::new(
            "payload-corrupt",
            format!("expected {expected}, found {sum}"),
        ));
    }
    Ok(sum)
}

/// Reads a text file of the archive.
pub(crate) fn read_text(name: &str) -> SetupResult<String> {
    let mut archive = open()?;
    let mut file = archive
        .by_name(name)
        .map_err(|error| SetupError::new("payload-corrupt", format!("{name}: {error}")))?;
    let mut text = String::new();
    file.read_to_string(&mut text)
        .map_err(|error| SetupError::new("payload-corrupt", format!("{name}: {error}")))?;
    Ok(text)
}

/// Extracts the files below `staging`, keeping the paths of the archive.
///
/// Only the files for which `wanted` holds are extracted; the others stay in the archive.
/// `progress` receives the bytes done, the total and the file being written.
pub(crate) fn extract(
    staging: &Path,
    wanted: &dyn Fn(&str) -> bool,
    cancel: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> SetupResult<Vec<Extracted>> {
    let items: Vec<Item> = list()?
        .into_iter()
        .filter(|item| wanted(&item.name))
        .collect();
    let total: u64 = items.iter().map(|item| item.size).sum();
    let mut archive = open()?;
    let mut done = 0u64;
    let mut files = Vec::with_capacity(items.len());
    let mut buffer = vec![0u8; 256 * 1024];
    for item in &items {
        if cancel() {
            return Err(SetupError::new("cancelled", ""));
        }
        let target = staging.join(item.name.replace('/', "\\"));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| SetupError::io(parent, &error))?;
        }
        let mut source = archive
            .by_index(item.index)
            .map_err(|error| SetupError::new("payload-corrupt", error.to_string()))?;
        let mut output = File::create(&target).map_err(|error| SetupError::io(&target, &error))?;
        let mut hasher = Sha256::new();
        loop {
            let count = source.read(&mut buffer).map_err(|error| {
                SetupError::new("payload-corrupt", format!("{}: {error}", item.name))
            })?;
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
            output
                .write_all(&buffer[..count])
                .map_err(|error| SetupError::io(&target, &error))?;
            done += count as u64;
            progress(done, total, &item.name);
        }
        output
            .flush()
            .map_err(|error| SetupError::io(&target, &error))?;
        files.push(Extracted {
            name: item.name.clone(),
            path: target,
            sha256: hex(&hasher.finalize()),
            size: item.size,
        });
    }
    Ok(files)
}

/// Where a file of the archive goes in an installation; `None` when it is not installed.
///
/// `nurt.exe` goes to the folder of the program. `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES`
/// always go to the root, because the licenses ask for them to travel with every copy. A root of
/// Nurt alone (the program in a folder `bin`) gets `README.md`, `CHANGELOG.md`, `SECURITY.md` and
/// the images of the README in its root too, with or without the documentation; a folder shared
/// with other programs gets no file that another program could also name. With the documentation
/// the other files go to `doc` as `install.ps1` places them (the files of the archive folder `doc`
/// at the top of `doc`); the completions without it only when `completions` is set.
pub(crate) fn destination(name: &str, layout: &Layout, completions: bool) -> Option<PathBuf> {
    let relative = name.replace('/', "\\");
    if name.eq_ignore_ascii_case("nurt.exe") {
        return Some(layout.exe());
    }
    if LICENSE_TEXTS.contains(&name) {
        return Some(layout.root.join(&relative));
    }
    if PRODUCT_TEXTS.contains(&name) || name.starts_with(README_IMAGES) {
        return layout.dedicated.then(|| layout.root.join(&relative));
    }
    let base = if layout.docs {
        layout.doc()
    } else {
        layout.root.clone()
    };
    if name.starts_with("completions/") {
        return if layout.docs {
            Some(base.join(&relative))
        } else {
            (completions && name == "completions/_nurt.ps1").then(|| base.join(&relative))
        };
    }
    if !layout.docs {
        return None;
    }
    match name.strip_prefix("doc/") {
        Some(rest) => Some(layout.doc().join(rest.replace('/', "\\"))),
        None => Some(layout.doc().join(relative)),
    }
}

/// Copies the running executable to a path; used for the copy of the uninstaller that runs from
/// the temporary folder, and for `uninstall.exe` when the setup embeds no uninstaller.
pub(crate) fn copy_self(destination: &Path) -> io::Result<u64> {
    let exe = std::env::current_exe()?;
    fs::copy(exe, destination)
}

/// Writes `uninstall.exe`: the embedded uninstaller, which is this wizard without the program
/// archive, or a copy of the running setup when the setup was built without one. Returns the
/// number of bytes written.
pub(crate) fn write_uninstaller(destination: &Path) -> io::Result<u64> {
    if UNINSTALLER.is_empty() {
        return copy_self(destination);
    }
    fs::write(destination, UNINSTALLER)?;
    Ok(UNINSTALLER.len() as u64)
}

#[cfg(test)]
#[path = "tests/payload.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
