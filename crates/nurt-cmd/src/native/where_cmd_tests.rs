// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/src/native/where_cmd_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (where_cmd_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::native::testing::{Config, Outcome, run_in};

struct Layout {
    root: tempfile::TempDir,
    cwd: PathBuf,
    bin1: PathBuf,
    bin2: PathBuf,
}

fn layout() -> Layout {
    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().join("cwd");
    let bin1 = root.path().join("bin1");
    let bin2 = root.path().join("bin2");
    for directory in [&cwd, &bin1, &bin2] {
        std::fs::create_dir(directory).unwrap();
    }
    std::fs::write(cwd.join("here.exe"), "1").unwrap();
    std::fs::write(bin1.join("tool.exe"), "12").unwrap();
    std::fs::write(bin1.join("tool.cmd"), "123").unwrap();
    std::fs::write(bin2.join("tool.bat"), "1234").unwrap();
    std::fs::write(bin2.join("other.txt"), "12345").unwrap();
    Layout {
        root,
        cwd,
        bin1,
        bin2,
    }
}

fn config(layout: &Layout) -> Config {
    Config {
        env: vec![
            (
                "PATH".to_owned(),
                format!("{};{}", layout.bin1.display(), layout.bin2.display()),
            ),
            ("PATHEXT".to_owned(), ".COM;.EXE;.BAT;.CMD".to_owned()),
        ],
        ..Config::default()
    }
}

fn where_in(layout: &Layout, args: &[&str]) -> Outcome {
    run_in(run, args, b"", &layout.cwd, &config(layout))
}

fn line(path: &Path) -> String {
    format!("{}\r\n", path.display())
}

#[test]
fn finds_in_path_with_extensions_in_pathext_order() {
    let layout = layout();
    let result = where_in(&layout, &["tool"]);
    let expected = format!(
        "{}{}{}",
        line(&layout.bin1.join("tool.exe")),
        line(&layout.bin1.join("tool.cmd")),
        line(&layout.bin2.join("tool.bat"))
    );
    assert_eq!(result.out(), expected);
    assert_eq!(result.code, 0);
}

#[test]
fn current_directory_is_searched_first() {
    let layout = layout();
    let result = where_in(&layout, &["here"]);
    assert_eq!(result.out(), line(&layout.cwd.join("here.exe")));
    assert_eq!(result.code, 0);
}

#[test]
fn missing_pattern_reports_info_and_returns_one() {
    let layout = layout();
    let result = where_in(&layout, &["nothing"]);
    assert_eq!(result.out(), "");
    assert_eq!(
        result.err(),
        "INFO: Could not find files for the given pattern(s).\r\n"
    );
    assert_eq!(result.code, 1);
}

#[test]
fn quiet_mode_prints_nothing() {
    let layout = layout();
    let found = where_in(&layout, &["/Q", "tool"]);
    assert_eq!(
        (found.out(), found.err(), found.code),
        (String::new(), String::new(), 0)
    );
    let missing = where_in(&layout, &["/q", "nothing"]);
    assert_eq!(
        (missing.out(), missing.err(), missing.code),
        (String::new(), String::new(), 1)
    );
}

#[test]
fn quote_option_wraps_paths_in_double_quotes() {
    let layout = layout();
    let result = where_in(&layout, &["/F", "here"]);
    assert_eq!(
        result.out(),
        format!("\"{}\"\r\n", layout.cwd.join("here.exe").display())
    );
}

#[test]
fn wildcard_pattern_matches_names_and_extensions() {
    let layout = layout();
    let result = where_in(&layout, &["to*"]);
    let expected = format!(
        "{}{}{}",
        line(&layout.bin1.join("tool.cmd")),
        line(&layout.bin1.join("tool.exe")),
        line(&layout.bin2.join("tool.bat"))
    );
    assert_eq!(result.out(), expected);
}

#[test]
fn pattern_match_ignores_case() {
    let layout = layout();
    let result = where_in(&layout, &["TOOL.EXE"]);
    assert_eq!(result.out(), line(&layout.bin1.join("tool.exe")));
}

#[test]
fn explicit_extension_matches_only_that_file() {
    let layout = layout();
    let result = where_in(&layout, &["tool.bat"]);
    assert_eq!(result.out(), line(&layout.bin2.join("tool.bat")));
}

#[test]
fn environment_pattern_searches_the_variable() {
    let layout = layout();
    let result = where_in(&layout, &["$PATH:other.txt"]);
    assert_eq!(result.out(), line(&layout.bin2.join("other.txt")));
    assert_eq!(result.code, 0);
}

#[test]
fn unknown_environment_variable_is_an_error() {
    let layout = layout();
    let result = where_in(&layout, &["$NOPE:x"]);
    assert_eq!(result.code, 2);
    assert!(
        result
            .err()
            .starts_with("ERROR: Environment variable \"NOPE\"")
    );
}

#[test]
fn path_pattern_searches_the_listed_directories() {
    let layout = layout();
    let pattern = format!("{};{}:*.bat", layout.bin1.display(), layout.bin2.display());
    let result = where_in(&layout, &[&pattern]);
    assert_eq!(result.out(), line(&layout.bin2.join("tool.bat")));
}

#[test]
fn recursive_search_walks_the_tree() {
    let layout = layout();
    let root = layout.root.path().to_str().unwrap().to_owned();
    let result = where_in(&layout, &["/R", &root, "*.exe"]);
    let expected = format!(
        "{}{}",
        line(&layout.bin1.join("tool.exe")),
        line(&layout.cwd.join("here.exe"))
    );
    assert_eq!(result.out(), expected);
}

#[test]
fn recursive_search_in_missing_directory_is_an_error() {
    let layout = layout();
    let result = where_in(&layout, &["/R", "no-such-dir", "*.exe"]);
    assert_eq!(result.code, 2);
    assert!(
        result
            .err()
            .starts_with("ERROR: The system cannot find the path specified.")
    );
}

#[test]
fn size_option_prefixes_the_size() {
    let layout = layout();
    let result = where_in(&layout, &["/T", "other.txt", "$PATH:other.txt"]);
    let first = result.out();
    let entry = first.lines().next().unwrap();
    assert!(entry.starts_with("         5   "));
    assert!(entry.ends_with(&layout.bin2.join("other.txt").display().to_string()));
}

#[test]
fn unmatched_pattern_among_several_sets_exit_code_one() {
    let layout = layout();
    let result = where_in(&layout, &["here", "nothing"]);
    assert_eq!(result.out(), line(&layout.cwd.join("here.exe")));
    assert_eq!(result.code, 1);
}

#[test]
fn invalid_option_is_reported_with_usage_hint() {
    let layout = layout();
    let result = where_in(&layout, &["/x", "tool"]);
    assert_eq!(result.code, 2);
    assert_eq!(
        result.err(),
        "ERROR: Invalid argument or option - '/x'\r\nType \"WHERE /?\" for usage.\r\n"
    );
}

#[test]
fn missing_pattern_is_a_syntax_error() {
    let layout = layout();
    let result = where_in(&layout, &["/Q"]);
    assert_eq!(result.code, 2);
    assert!(result.err().starts_with("ERROR: Invalid syntax."));
}

#[test]
fn help_is_printed_with_exit_code_zero() {
    let layout = layout();
    let result = where_in(&layout, &["/?"]);
    assert_eq!(result.code, 0);
    assert!(
        result
            .out()
            .starts_with("\r\nWHERE [/R dir] [/Q] [/F] [/T] pattern...\r\n")
    );
}

#[test]
fn split_scope_separates_environment_and_path_forms() {
    assert_eq!(split_scope("$PATH:*.dll"), Some(("$PATH", "*.dll")));
    assert_eq!(
        split_scope("c:\\a;c:\\b:*.exe"),
        Some(("c:\\a;c:\\b", "*.exe"))
    );
    assert_eq!(split_scope("C:\\dir\\file.exe"), None);
    assert_eq!(split_scope("plain"), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
