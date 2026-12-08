// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/walk/filter_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (filter_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn globs(patterns: &[&str], case_sensitive: bool) -> GlobSet {
    let patterns: Vec<String> = patterns.iter().map(|p| (*p).to_owned()).collect();
    compile_globs(&patterns, case_sensitive)
        .expect("patterns compile")
        .expect("set is present")
}

#[test]
fn glob_without_double_star_matches_top_level_only() {
    let set = globs(&["*.rs"], true);
    assert!(glob_matches(Some(&set), Path::new("lib.rs")));
    assert!(!glob_matches(Some(&set), &Path::new("src").join("lib.rs")));
}

#[test]
fn double_star_glob_matches_any_depth() {
    let set = globs(&["**/*.rs"], true);
    assert!(glob_matches(Some(&set), Path::new("lib.rs")));
    assert!(glob_matches(
        Some(&set),
        &Path::new("a").join("b").join("c.rs")
    ));
}

#[test]
fn glob_is_case_sensitive_unless_disabled() {
    assert!(!glob_matches(
        Some(&globs(&["*.RS"], true)),
        Path::new("a.rs")
    ));
    assert!(glob_matches(
        Some(&globs(&["*.RS"], false)),
        Path::new("a.rs")
    ));
}

#[test]
fn empty_glob_list_matches_everything() {
    assert!(compile_globs(&[], true).expect("compiles").is_none());
    assert!(glob_matches(None, Path::new("anything")));
}

#[test]
fn invalid_glob_reports_pattern() {
    let error = compile_globs(&["[a-".to_owned()], true).expect_err("pattern is invalid");
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.found.as_deref(), Some("[a-"));
}

#[test]
fn invalid_decomposed_glob_reports_pattern_as_given() {
    let given = "e\u{301}[a-";
    let error = compile_globs(&[given.to_owned()], true).expect_err("pattern is invalid");
    assert_eq!(error.found.as_deref(), Some(given));
}

#[test]
fn decomposed_names_match_composed_globs() {
    let set = globs(&["caf\u{e9}.txt", "r\u{e9}sum\u{e9}/*"], true);
    assert!(glob_matches(Some(&set), Path::new("cafe\u{301}.txt")));
    assert!(glob_matches(
        Some(&set),
        &Path::new("re\u{301}sume\u{301}").join("cv.txt")
    ));
    assert!(glob_matches(Some(&set), Path::new("caf\u{e9}.txt")));
    assert!(!glob_matches(Some(&set), Path::new("cafe.txt")));
}

#[test]
fn composed_names_match_decomposed_globs() {
    let set = globs(&["cafe\u{301}.*"], true);
    assert!(glob_matches(Some(&set), Path::new("caf\u{e9}.md")));
    assert!(glob_matches(Some(&set), Path::new("cafe\u{301}.md")));
}

#[test]
fn decomposed_names_match_composed_exclusions() {
    let patterns = vec!["caf\u{e9}/".to_owned(), "*.\u{e9}t\u{e9}".to_owned()];
    let matcher = compile_exclude(&patterns, true).expect("compiles");
    assert!(excluded_by_patterns(
        matcher.as_ref(),
        Path::new("cafe\u{301}"),
        true
    ));
    assert!(excluded_by_patterns(
        matcher.as_ref(),
        Path::new("notes.e\u{301}te\u{301}"),
        false
    ));
    assert!(!excluded_by_patterns(
        matcher.as_ref(),
        Path::new("cafe"),
        true
    ));
    let decomposed = compile_exclude(&["cafe\u{301}.log".to_owned()], true).expect("compiles");
    assert!(excluded_by_patterns(
        decomposed.as_ref(),
        Path::new("caf\u{e9}.log"),
        false
    ));
}

#[test]
fn exclude_last_matching_pattern_decides() {
    let patterns = vec!["*.log".to_owned(), "!keep.log".to_owned()];
    let matcher = compile_exclude(&patterns, true).expect("compiles");
    assert!(excluded_by_patterns(
        matcher.as_ref(),
        Path::new("a.log"),
        false
    ));
    assert!(!excluded_by_patterns(
        matcher.as_ref(),
        Path::new("keep.log"),
        false
    ));
    assert!(!excluded_by_patterns(
        matcher.as_ref(),
        Path::new("a.txt"),
        false
    ));
}

#[test]
fn exclude_directory_pattern_ignores_files_of_that_name() {
    let matcher = compile_exclude(&["out/".to_owned()], true).expect("compiles");
    assert!(excluded_by_patterns(
        matcher.as_ref(),
        Path::new("out"),
        true
    ));
    assert!(!excluded_by_patterns(
        matcher.as_ref(),
        Path::new("out"),
        false
    ));
}

#[test]
fn anchored_exclude_matches_only_at_root() {
    let matcher = compile_exclude(&["/target".to_owned()], true).expect("compiles");
    assert!(excluded_by_patterns(
        matcher.as_ref(),
        Path::new("target"),
        true
    ));
    assert!(!excluded_by_patterns(
        matcher.as_ref(),
        &Path::new("a").join("target"),
        true
    ));
}

#[test]
fn presets_exclude_directories_and_git_file_only() {
    let presets = preset_list(&[ExcludePreset::Vcs, ExcludePreset::Build]);
    assert!(excluded_by_preset(&presets, OsStr::new(".git"), true));
    assert!(excluded_by_preset(&presets, OsStr::new(".git"), false));
    assert!(excluded_by_preset(&presets, OsStr::new("target"), true));
    assert!(!excluded_by_preset(&presets, OsStr::new("build"), false));
    assert!(!excluded_by_preset(&presets, OsStr::new("src"), true));
}

#[test]
fn preset_list_is_sorted_without_duplicates() {
    let presets = preset_list(&[ExcludePreset::Cache, ExcludePreset::Cache]);
    assert_eq!(presets, vec![".cache", ".pytest_cache", "__pycache__"]);
}

#[test]
fn dot_names_are_hidden() {
    assert!(is_hidden(OsStr::new(".env"), None));
    assert!(!is_hidden(OsStr::new("env"), None));
}

#[test]
fn kind_filter_uses_target_kind_of_resolved_links() {
    assert!(kind_matches(
        KindFilter::File,
        FileKind::Symlink,
        Some(FileKind::File)
    ));
    assert!(!kind_matches(
        KindFilter::Link,
        FileKind::Symlink,
        Some(FileKind::File)
    ));
    assert!(kind_matches(KindFilter::Link, FileKind::Symlink, None));
    assert!(kind_matches(
        KindFilter::Directory,
        FileKind::Directory,
        None
    ));
    assert!(!kind_matches(KindFilter::File, FileKind::Special, None));
    assert!(kind_matches(KindFilter::Any, FileKind::Special, None));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
