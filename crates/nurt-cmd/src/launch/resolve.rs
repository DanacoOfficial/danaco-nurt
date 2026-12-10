// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch::resolve
// Responsibility:   Resolution of a command name to a program, a batch file or a document through PATH and PATHEXT.
// Dependencies:     builtins::core
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Resolution of a command name through `PATH` and `PATHEXT`.
//!
//! `cmd.exe` looks for a name that has no path part in the current directory
//! first and then in each directory of `PATH`; a name with a path part is
//! looked for only there. In each place it tries the name as written when it
//! has an extension, and then the name with each extension of `PATHEXT` added.
//! The first file found decides:
//!
//! | File | Result |
//! |---|---|
//! | `.bat`, `.cmd` | [`Resolved::Batch`] |
//! | `.exe`, `.com` | [`Resolved::Program`] |
//! | another extension of `PATHEXT`, or an extension that `PATHEXT` does not list | [`Resolved::Document`], which the system opens with the associated program |
//!
//! On systems other than Windows a file whose execute permission is set is a
//! program whatever its extension, a name without an extension is tried as
//! written first, and `PATH` may be separated by `:` when it holds no `;`.

use std::path::{Path, PathBuf};

use crate::builtins::core::native_path;

/// `PATHEXT` of a system on which the variable is not set.
pub(crate) const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC";

/// What a command name stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resolved {
    /// A batch file, which the interpreter runs in a frame of its own.
    Batch(PathBuf),
    /// A program that the system starts.
    Program(PathBuf),
    /// A file that the system opens with its associated program.
    Document(PathBuf),
    /// Nothing was found.
    NotFound,
}

/// Where a name is looked for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SearchContext<'a> {
    /// The current directory; a relative name and the first search place.
    pub(crate) directory: &'a Path,
    /// The value of `PATH`, when the variable is set.
    pub(crate) path: Option<&'a str>,
    /// The value of `PATHEXT`, when the variable is set.
    pub(crate) pathext: Option<&'a str>,
}

/// The extensions of `pathext` in lower case with their dot, in order. The
/// default list is used when the variable is not set or holds no extension.
pub(crate) fn path_extensions(pathext: Option<&str>) -> Vec<String> {
    let parse = |text: &str| -> Vec<String> {
        text.split(';')
            .map(|part| part.trim().to_lowercase())
            .filter(|part| !part.is_empty() && part != ".")
            .map(|part| {
                if part.starts_with('.') {
                    part
                } else {
                    format!(".{part}")
                }
            })
            .collect()
    };
    let listed = pathext.map(parse).unwrap_or_default();
    if listed.is_empty() {
        parse(DEFAULT_PATHEXT)
    } else {
        listed
    }
}

/// Whether `name` has a path part: a separator or a drive.
pub(crate) fn has_path_part(name: &str) -> bool {
    name.contains(['\\', '/']) || name.as_bytes().get(1) == Some(&b':')
}

/// The extension of the last component of `name` with its dot, in lower case,
/// or `None` when there is none.
fn extension_of(name: &str) -> Option<String> {
    let component = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let dot = component.rfind('.')?;
    if dot == 0 || dot + 1 == component.len() {
        return None;
    }
    Some(component[dot..].to_lowercase())
}

/// The names to try in one place, in order.
fn candidates(name: &str, extensions: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    if extension_of(name).is_some() || !cfg!(windows) {
        names.push(name.to_owned());
    }
    for extension in extensions {
        names.push(format!("{name}{extension}"));
    }
    names
}

/// Whether the permissions of `path` allow it to be run: the execute bit on
/// Unix systems.
#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

/// Whether the permissions of `path` allow it to be run: never on systems
/// where the extension decides.
#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    false
}

/// Classifies the file `path`, or returns `None` when it is not a regular
/// file or has no extension and cannot be run.
fn classify(path: &Path, extensions: &[String]) -> Option<Resolved> {
    if !path.is_file() {
        return None;
    }
    let extension = path
        .file_name()
        .and_then(|file| file.to_str())
        .and_then(extension_of);
    let listed = extension
        .as_deref()
        .is_some_and(|ext| extensions.iter().any(|candidate| candidate == ext));
    match extension.as_deref() {
        Some(".bat" | ".cmd") if listed => Some(Resolved::Batch(path.to_path_buf())),
        Some(".exe" | ".com") if listed => Some(Resolved::Program(path.to_path_buf())),
        Some(_) if listed => Some(Resolved::Document(path.to_path_buf())),
        _ if is_executable(path) => Some(Resolved::Program(path.to_path_buf())),
        Some(_) => Some(Resolved::Document(path.to_path_buf())),
        None => None,
    }
}

/// The directories of `path`: separated by `;`, or by `:` on systems other
/// than Windows when the value holds no `;`.
fn path_entries(path: &str) -> Vec<&str> {
    let separator = if cfg!(windows) || path.contains(';') {
        ';'
    } else {
        ':'
    };
    path.split(separator)
        .map(|entry| entry.trim().trim_matches('"'))
        .filter(|entry| !entry.is_empty())
        .collect()
}

/// Resolves `name`, a command name without its quotes.
pub(crate) fn resolve(name: &str, context: &SearchContext<'_>) -> Resolved {
    if name.is_empty() {
        return Resolved::NotFound;
    }
    let extensions = path_extensions(context.pathext);
    let names = candidates(name, &extensions);
    let mut places: Vec<PathBuf> = vec![context.directory.to_path_buf()];
    if !has_path_part(name)
        && let Some(path) = context.path
    {
        places.extend(
            path_entries(path)
                .into_iter()
                .map(|entry| context.directory.join(native_path(entry))),
        );
    }
    for place in &places {
        for candidate in &names {
            let path = place.join(native_path(candidate));
            if let Some(found) = classify(&path, &extensions) {
                return found;
            }
        }
    }
    Resolved::NotFound
}

/// Whether the executable file `bytes` begins as a Windows program of the GUI
/// subsystem. `bytes` needs to hold the DOS header, the PE signature and the
/// optional header; the first 1024 bytes of a file are enough for the files
/// that linkers produce.
pub(crate) fn is_gui_image(bytes: &[u8]) -> bool {
    const SUBSYSTEM_GUI: u16 = 2;
    const SUBSYSTEM_OFFSET: usize = 24 + 68;
    let read_u16 = |at: usize| -> Option<u16> {
        let pair: [u8; 2] = bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(u16::from_le_bytes(pair))
    };
    let read_u32 = |at: usize| -> Option<u32> {
        let quad: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_le_bytes(quad))
    };
    if !bytes.starts_with(b"MZ") {
        return false;
    }
    let Some(header) = read_u32(0x3C).and_then(|offset| usize::try_from(offset).ok()) else {
        return false;
    };
    let signature = bytes.get(header..header.saturating_add(4));
    if signature.is_none_or(|found| found != b"PE\0\0") {
        return false;
    }
    read_u16(header.saturating_add(SUBSYSTEM_OFFSET)) == Some(SUBSYSTEM_GUI)
}

/// Whether the file at `path` is a Windows program of the GUI subsystem.
pub(crate) fn is_gui_program(path: &Path) -> bool {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut bytes = Vec::with_capacity(1024);
    if file.take(1024).read_to_end(&mut bytes).is_err() {
        return false;
    }
    is_gui_image(&bytes)
}

#[cfg(test)]
#[path = "tests/resolve.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
