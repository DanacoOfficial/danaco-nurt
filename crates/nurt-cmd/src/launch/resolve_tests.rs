// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/src/launch/resolve_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (resolve_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
