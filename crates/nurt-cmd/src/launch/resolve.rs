// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch::resolve
// Responsibility:   Resolution of a command name to a program, a batch file or a document through PATH and PATHEXT.
// Dependencies:     builtins::core
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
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
    if !has_path_part(name) {
        if let Some(path) = context.path {
            places.extend(
                path_entries(path)
                    .into_iter()
                    .map(|entry| context.directory.join(native_path(entry))),
            );
        }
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
        let pair = bytes.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes([pair[0], pair[1]]))
    };
    let read_u32 = |at: usize| -> Option<u32> {
        let quad = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes([quad[0], quad[1], quad[2], quad[3]]))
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
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "tests report a failure by unwrapping"
    )]

    use super::*;
    use std::fs;

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"x").unwrap();
    }

    fn context<'a>(
        directory: &'a Path,
        path: Option<&'a str>,
        pathext: Option<&'a str>,
    ) -> SearchContext<'a> {
        SearchContext {
            directory,
            path,
            pathext,
        }
    }

    #[test]
    fn the_default_list_holds_the_extensions_of_windows() {
        let list = path_extensions(None);
        assert_eq!(list.first().map(String::as_str), Some(".com"));
        assert_eq!(list.len(), 11);
        assert!(list.contains(&".msc".to_owned()));
    }

    #[test]
    fn entries_are_lowered_and_given_a_dot() {
        assert_eq!(
            path_extensions(Some("EXE; cmd ;;.Bat;.")),
            vec![".exe", ".cmd", ".bat"]
        );
    }

    #[test]
    fn an_empty_list_falls_back_to_the_default() {
        assert_eq!(path_extensions(Some(" ; ;")), path_extensions(None));
    }

    #[test]
    fn extensions_are_tried_in_the_order_of_the_list() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("tool.cmd"));
        touch(&dir.path().join("tool.exe"));
        let first_exe = context(dir.path(), None, Some(".COM;.EXE;.BAT;.CMD"));
        assert_eq!(
            resolve("tool", &first_exe),
            Resolved::Program(dir.path().join("tool.exe"))
        );
        let first_cmd = context(dir.path(), None, Some(".CMD;.EXE"));
        assert_eq!(
            resolve("tool", &first_cmd),
            Resolved::Batch(dir.path().join("tool.cmd"))
        );
    }

    #[test]
    fn a_name_with_an_extension_is_tried_as_written_first() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("tool.cmd"));
        touch(&dir.path().join("tool.cmd.exe"));
        let found = resolve("tool.cmd", &context(dir.path(), None, None));
        assert_eq!(found, Resolved::Batch(dir.path().join("tool.cmd")));
    }

    #[test]
    fn the_current_directory_comes_before_path() {
        let here = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        touch(&here.path().join("t.cmd"));
        touch(&other.path().join("t.exe"));
        let path = other.path().to_string_lossy().into_owned();
        let found = resolve("t", &context(here.path(), Some(&path), None));
        assert_eq!(found, Resolved::Batch(here.path().join("t.cmd")));
    }

    #[test]
    fn the_directories_of_path_are_searched_in_order() {
        let here = tempfile::tempdir().unwrap();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        touch(&first.path().join("t.exe"));
        touch(&second.path().join("t.exe"));
        touch(&second.path().join("only.exe"));
        let path = format!(
            "{};{}",
            first.path().to_string_lossy(),
            second.path().to_string_lossy()
        );
        let context = context(here.path(), Some(&path), None);
        assert_eq!(
            resolve("t", &context),
            Resolved::Program(first.path().join("t.exe"))
        );
        assert_eq!(
            resolve("only", &context),
            Resolved::Program(second.path().join("only.exe"))
        );
    }

    #[test]
    fn a_name_with_a_path_part_does_not_use_path() {
        let here = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        touch(&here.path().join("sub").join("t.cmd"));
        touch(&other.path().join("t.cmd"));
        let path = other.path().to_string_lossy().into_owned();
        let context = context(here.path(), Some(&path), None);
        assert_eq!(
            resolve("sub\\t", &context),
            Resolved::Batch(here.path().join("sub").join("t.cmd"))
        );
        assert_eq!(resolve("nosub\\t", &context), Resolved::NotFound);
    }

    #[test]
    fn an_extension_that_pathext_does_not_list_is_a_document() {
        let dir = tempfile::tempdir().unwrap();
        touch(&dir.path().join("notes.txt"));
        touch(&dir.path().join("script.vbs"));
        let context = context(dir.path(), None, None);
        assert_eq!(
            resolve("notes.txt", &context),
            Resolved::Document(dir.path().join("notes.txt"))
        );
        assert_eq!(
            resolve("script", &context),
            Resolved::Document(dir.path().join("script.vbs"))
        );
    }

    #[test]
    fn a_missing_name_and_an_empty_name_are_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path(), None, None);
        assert_eq!(resolve("absent", &context), Resolved::NotFound);
        assert_eq!(resolve("", &context), Resolved::NotFound);
    }

    #[test]
    fn a_directory_is_not_a_program() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("tool.exe")).unwrap();
        let context = context(dir.path(), None, None);
        assert_eq!(resolve("tool", &context), Resolved::NotFound);
    }

    #[cfg(unix)]
    #[test]
    fn an_executable_file_without_an_extension_is_a_program() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("tool");
        touch(&tool);
        let context = context(dir.path(), None, None);
        assert_eq!(resolve("tool", &context), Resolved::NotFound);
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(resolve("tool", &context), Resolved::Program(tool));
    }

    #[cfg(unix)]
    #[test]
    fn path_may_be_separated_by_colons_on_unix() {
        use std::os::unix::fs::PermissionsExt;
        let here = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let tool = bin.path().join("tool");
        touch(&tool);
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("/nonexistent:{}", bin.path().to_string_lossy());
        let found = resolve("tool", &context(here.path(), Some(&path), None));
        assert_eq!(found, Resolved::Program(tool));
    }

    #[test]
    fn the_subsystem_of_a_windows_image_is_read_from_its_header() {
        let mut image = vec![0_u8; 0x200];
        image[0] = b'M';
        image[1] = b'Z';
        image[0x3C] = 0x80;
        image[0x80..0x84].copy_from_slice(b"PE\0\0");
        let subsystem = 0x80 + 24 + 68;
        image[subsystem] = 2;
        assert!(is_gui_image(&image));
        image[subsystem] = 3;
        assert!(!is_gui_image(&image));
    }

    #[test]
    fn a_file_that_is_not_an_image_is_not_gui() {
        assert!(!is_gui_image(b""));
        assert!(!is_gui_image(b"MZ"));
        assert!(!is_gui_image(b"#!/bin/sh\n"));
        let mut cut = vec![0_u8; 0x40];
        cut[0] = b'M';
        cut[1] = b'Z';
        cut[0x3C] = 0xF0;
        assert!(!is_gui_image(&cut));
    }

    #[test]
    fn a_path_part_is_a_separator_or_a_drive() {
        assert!(has_path_part("a\\b"));
        assert!(has_path_part("a/b"));
        assert!(has_path_part("c:tool"));
        assert!(!has_path_part("tool.exe"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
