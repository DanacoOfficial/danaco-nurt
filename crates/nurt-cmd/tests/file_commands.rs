// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::tests::file_commands
// Responsibility:   Tests of the internal file commands and of cd, pushd and popd.
// Dependencies:     tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `dir`, `type`, `copy`, `move`, `del`, `ren`, `md`, `rd`,
//! `mklink`, `cd`, `pushd` and `popd`, and of the layer of file changes that
//! a host installs.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by unwrapping"
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nurt_cmd::changes::{DirectChanges, FileChanges, LinkKind};
use nurt_cmd::env::Environment;
use nurt_cmd::interp::{Interpreter, Io};

/// The tests change the current directory of the process, so they run one at
/// a time.
static DIRECTORY: Mutex<()> = Mutex::new(());

struct Run {
    out: String,
    err: String,
    level: i32,
}

fn run_in(
    directory: &Path,
    input: &str,
    lines: &[&str],
    changes: Option<Arc<dyn FileChanges>>,
) -> Run {
    let _guard = DIRECTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let previous = std::env::current_dir().unwrap();
    std::env::set_current_dir(directory).unwrap();
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    let captured = Io::captured(input);
    let mut interpreter = Interpreter::new(Environment::new(), captured.io);
    if let Some(changes) = changes {
        interpreter.set_file_changes(changes);
    }
    let result = interpreter.run_text(&text, "demo.cmd", "");
    std::env::set_current_dir(previous).unwrap();
    Run {
        out: captured.stdout.text(),
        err: captured.stderr.text(),
        level: result.error_level,
    }
}

fn run(directory: &Path, lines: &[&str]) -> Run {
    let mut all = vec!["@echo off"];
    all.extend_from_slice(lines);
    run_in(directory, "", &all, None)
}

#[test]
fn md_creates_several_levels_and_reports_an_existing_directory() {
    let root = tempfile::tempdir().unwrap();
    let outcome = run(root.path(), &["md a\\b\\c", "md a"]);
    assert!(root.path().join("a").join("b").join("c").is_dir());
    assert_eq!(
        outcome.err.trim(),
        "A subdirectory or file a already exists."
    );
    assert_eq!(outcome.level, 1);
}

#[test]
fn copy_copies_a_file_and_counts_it() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.txt"), "alpha").unwrap();
    let outcome = run(root.path(), &["copy a.txt b.txt"]);
    assert_eq!(
        std::fs::read_to_string(root.path().join("b.txt")).unwrap(),
        "alpha"
    );
    assert_eq!(outcome.out.trim(), "1 file(s) copied.");
    assert_eq!(outcome.level, 0);
}

#[test]
fn copy_joins_files_with_plus() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.txt"), "one ").unwrap();
    std::fs::write(root.path().join("b.txt"), "two").unwrap();
    let _ = run(root.path(), &["copy a.txt+b.txt c.txt"]);
    assert_eq!(
        std::fs::read_to_string(root.path().join("c.txt")).unwrap(),
        "one two"
    );
}

#[test]
fn copy_of_a_missing_file_fails() {
    let root = tempfile::tempdir().unwrap();
    let outcome = run(root.path(), &["copy none.txt x.txt"]);
    assert_eq!(
        outcome.err.trim(),
        "The system cannot find the file specified."
    );
    assert_eq!(outcome.level, 1);
}

#[test]
fn move_and_ren_rename_files() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.txt"), "a").unwrap();
    std::fs::create_dir(root.path().join("dest")).unwrap();
    let _ = run(root.path(), &["move a.txt dest", "ren dest\\a.txt b.txt"]);
    assert!(root.path().join("dest").join("b.txt").is_file());
    assert!(!root.path().join("a.txt").exists());
}

#[test]
fn ren_with_a_wildcard_changes_the_extensions() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("x.txt"), "").unwrap();
    std::fs::write(root.path().join("y.txt"), "").unwrap();
    let _ = run(root.path(), &["ren *.txt *.bak"]);
    assert!(root.path().join("x.bak").is_file());
    assert!(root.path().join("y.bak").is_file());
}

#[test]
fn del_removes_matching_files_and_reports_none_without_errorlevel() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.log"), "").unwrap();
    std::fs::write(root.path().join("b.log"), "").unwrap();
    std::fs::write(root.path().join("keep.txt"), "").unwrap();
    let outcome = run(root.path(), &["del *.log", "del none.tmp"]);
    assert!(!root.path().join("a.log").exists());
    assert!(root.path().join("keep.txt").exists());
    assert!(outcome.err.contains("Could Not Find"), "{}", outcome.err);
    assert_eq!(outcome.level, 0);
}

#[test]
fn del_of_everything_asks_first() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a"), "").unwrap();
    let outcome = run_in(root.path(), "n\r\n", &["@echo off", "del *"], None);
    assert!(
        outcome.out.contains("Are you sure (Y/N)?"),
        "{}",
        outcome.out
    );
    assert!(root.path().join("a").exists());
}

#[test]
fn rd_removes_a_tree_with_s_and_q() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("t").join("u")).unwrap();
    std::fs::write(root.path().join("t").join("u").join("f"), "").unwrap();
    let outcome = run(root.path(), &["rd t", "rd /s /q t"]);
    assert!(
        outcome.err.contains("The directory is not empty."),
        "{}",
        outcome.err
    );
    assert!(!root.path().join("t").exists());
}

#[test]
fn type_writes_the_content() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("t.txt"), "line\r\n").unwrap();
    let outcome = run(root.path(), &["type t.txt"]);
    assert_eq!(outcome.out, "line\r\n");
}

#[test]
fn dir_bare_lists_names_and_reports_a_missing_pattern() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("b.txt"), "").unwrap();
    std::fs::write(root.path().join("a.txt"), "").unwrap();
    let outcome = run(root.path(), &["dir /b *.txt", "dir /b *.none"]);
    let lines: Vec<&str> = outcome.out.lines().collect();
    assert_eq!(lines, vec!["a.txt", "b.txt"]);
    assert_eq!(outcome.err.trim(), "File Not Found");
    assert_eq!(outcome.level, 1);
}

#[test]
fn dir_lists_sizes_and_totals() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("data.bin"), vec![0_u8; 1234]).unwrap();
    let outcome = run(root.path(), &["dir"]);
    assert!(outcome.out.contains("1,234 data.bin"), "{}", outcome.out);
    assert!(outcome.out.contains("1 File(s)"), "{}", outcome.out);
}

#[test]
fn cd_pushd_and_popd_change_the_directory() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("inner")).unwrap();
    let outcome = run(
        root.path(),
        &[
            "pushd inner",
            "cd",
            "popd",
            "cd",
            "cd missing",
            "echo %ERRORLEVEL%",
        ],
    );
    let lines: Vec<&str> = outcome.out.lines().collect();
    assert!(lines[0].ends_with("inner"), "{lines:?}");
    assert!(!lines[1].ends_with("inner"), "{lines:?}");
    assert_eq!(lines[2], "1");
    assert_eq!(
        outcome.err.trim(),
        "The system cannot find the path specified."
    );
}

#[cfg(unix)]
#[test]
fn mklink_creates_a_symbolic_link() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("target.txt"), "t").unwrap();
    let outcome = run(root.path(), &["mklink link.txt target.txt"]);
    assert_eq!(
        outcome.out.trim(),
        "symbolic link created for link.txt <<===>> target.txt"
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("link.txt")).unwrap(),
        "t"
    );
}

/// A layer of changes that records the calls and makes them directly.
#[derive(Default)]
struct Recording {
    calls: Mutex<Vec<String>>,
}

impl Recording {
    fn note(&self, text: String) {
        self.calls.lock().unwrap().push(text);
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

impl FileChanges for Recording {
    fn create_directory(&self, path: &Path) -> std::io::Result<()> {
        self.note(format!("md {}", name_of(path)));
        DirectChanges.create_directory(path)
    }
    fn remove_directory(&self, path: &Path, recursive: bool) -> std::io::Result<()> {
        self.note(format!("rd {} {recursive}", name_of(path)));
        DirectChanges.remove_directory(path, recursive)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        self.note(format!("del {}", name_of(path)));
        DirectChanges.remove_file(path)
    }
    fn write_file(&self, target: &Path, content: &[u8]) -> std::io::Result<()> {
        self.note(format!("write {}", name_of(target)));
        DirectChanges.write_file(target, content)
    }
    fn copy_file(&self, source: &Path, target: &Path) -> std::io::Result<()> {
        self.note(format!("copy {} {}", name_of(source), name_of(target)));
        DirectChanges.copy_file(source, target)
    }
    fn rename(&self, source: &Path, target: &Path) -> std::io::Result<()> {
        self.note(format!("rename {} {}", name_of(source), name_of(target)));
        DirectChanges.rename(source, target)
    }
    fn create_link(&self, link: &Path, target: &Path, kind: LinkKind) -> std::io::Result<()> {
        self.note(format!("link {} {:?}", name_of(link), kind));
        DirectChanges.create_link(link, target, kind)
    }
}

#[test]
fn every_change_goes_through_the_installed_layer() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.txt"), "a").unwrap();
    let recording = Arc::new(Recording::default());
    let _ = run_in(
        root.path(),
        "",
        &[
            "@echo off",
            "md d",
            "copy a.txt d",
            "ren a.txt b.txt",
            "del b.txt",
            "rd /s /q d",
        ],
        Some(recording.clone()),
    );
    let calls = recording.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![
            "md d",
            "copy a.txt a.txt",
            "rename a.txt b.txt",
            "del b.txt",
            "rd d true"
        ]
    );
    let left: Vec<PathBuf> = std::fs::read_dir(root.path())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
