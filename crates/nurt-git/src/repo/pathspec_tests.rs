// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/repo/pathspec_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (pathspec_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn filter(paths: &[&str], exclude: &[&str]) -> PathFilter {
    let owned = |items: &[&str]| {
        items
            .iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>()
    };
    PathFilter::new(Path::new("/r"), &owned(paths), &owned(exclude)).unwrap()
}

#[test]
fn relative_paths_are_normalized_against_the_root() {
    let root = &nurt_testkit::paths::abs_path("/r");
    assert_eq!(relative_path(root, "a/b/../c").unwrap(), "a/c");
    assert_eq!(relative_path(root, r"a\b").unwrap(), "a/b");
    assert_eq!(relative_path(root, ".").unwrap(), "");
    assert_eq!(
        relative_path(root, nurt_testkit::paths::abs("/r").as_str()).unwrap(),
        ""
    );
    assert_eq!(
        relative_path(root, nurt_testkit::paths::abs("/r/x").as_str()).unwrap(),
        "x"
    );
}

#[test]
fn paths_outside_the_root_are_rejected() {
    let root = &nurt_testkit::paths::abs_path("/r");
    let error = relative_path(root, nurt_testkit::paths::abs("/rx/a").as_str()).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("outside_repository"));
    assert!(relative_path(root, "a/../../b").is_err());
}

#[test]
fn literal_paths_select_files_and_directory_contents() {
    let selection = filter(&["src", "README.md"], &[]);
    assert!(selection.matches("src/main.rs".into()));
    assert!(selection.matches("README.md".into()));
    assert!(!selection.matches("srcx/a".into()));
    assert!(!selection.matches("docs/a.md".into()));
}

#[test]
fn globs_match_across_directories() {
    let selection = filter(&["src/*.rs"], &[]);
    assert!(selection.matches("src/a.rs".into()));
    assert!(selection.matches("src/deep/b.rs".into()));
    assert!(!selection.matches("lib/a.rs".into()));
}

#[test]
fn root_path_selects_everything() {
    let selection = filter(&["."], &[]);
    assert!(selection.is_all());
    assert!(selection.matches("any/path".into()));
}

#[test]
fn exclude_patterns_follow_gitignore_rules() {
    let selection = filter(&[], &[".env", "build/", "/docs/*.md", "**/*.lock"]);
    assert!(selection.excluded(".env".into()));
    assert!(selection.excluded("app/.env".into()));
    assert!(selection.excluded("build/out/a.o".into()));
    assert!(selection.excluded("docs/a.md".into()));
    assert!(!selection.excluded("app/docs/a.md".into()));
    assert!(selection.excluded("x/y/Cargo.lock".into()));
    assert!(!selection.excluded("src/main.rs".into()));
    assert!(!selection.matches("app/.env".into()));
}

#[test]
fn walks_descend_only_where_selected_paths_may_be() {
    let selection = filter(&["src/net", "docs/*.md"], &["target"]);
    assert!(selection.may_contain("src".into()));
    assert!(selection.may_contain("src/net/http".into()));
    assert!(!selection.may_contain("src/fs".into()));
    assert!(selection.may_contain("docs".into()));
    assert!(!selection.may_contain("target".into()));
    assert!(filter(&["*.rs"], &[]).may_contain("anything".into()));
}

#[test]
fn literal_paths_are_listed_in_order() {
    let selection = filter(&["b", "*.x", "a"], &[]);
    let listed: Vec<&BStr> = selection.literal_paths().collect();
    assert_eq!(listed, vec![BStr::new("b"), BStr::new("a")]);
}

#[test]
fn repository_directory_names_are_unsafe_on_every_file_system() {
    assert!(!is_safe_component(".Git".into()));
    assert!(!is_safe_component("GIT~1".into()));
    assert!(!is_safe_component(".git...".into()));
    assert!(!is_safe_component(".g\u{200C}it".into()));
    assert!(!is_safe_component(".git::$INDEX_ALLOCATION".into()));
    assert!(!is_safe_component(".GIT.::$index_allocation ".into()));
    assert!(is_safe_component(".git:stream".into()));
    assert!(!is_safe_component("a\\b".into()));
    assert!(is_safe_component(".gitignore".into()));
    assert!(is_safe_path("src/.gitignore".into()));
    assert!(!is_safe_path("src/../x".into()));
    assert!(!is_safe_path("a/.git/config".into()));
    assert!(!is_safe_path("".into()));
}

#[test]
fn parent_components_are_detected() {
    assert!(has_parent_component(Path::new("a/../b")));
    assert!(!has_parent_component(Path::new("a/b")));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
