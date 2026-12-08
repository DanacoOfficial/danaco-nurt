// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/repo/error_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (error_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn quote_escapes_control_characters() {
    assert_eq!(quote("a\tb\n"), r#""a\tb\n""#);
    assert_eq!(quote("\u{1}"), r#""\u{1}""#);
}

#[cfg(windows)]
#[test]
fn quote_path_uses_forward_slashes() {
    assert_eq!(quote_path(Path::new(r"C:\repo\x")), r#""C:/repo/x""#);
}

#[cfg(not(windows))]
#[test]
fn quote_path_keeps_a_backslash_in_a_name() {
    assert_eq!(quote_path(Path::new(r"/r/a\b")), r#""/r/a\\b""#);
    assert_eq!(quote_path(Path::new("/r/a/b")), r#""/r/a/b""#);
}

#[test]
fn not_repository_offers_nearby_repositories_as_calls() {
    let error = not_repository(
        Path::new("/work"),
        &["/work/app".into(), "/work/lib".into()],
        "git.log",
    );
    assert_eq!(error.code, ErrorCode::GitNotRepository);
    assert_eq!(error.candidates.len(), 2);
    assert_eq!(error.candidates[0].program, r#"git.log "/work/app""#);
    assert_eq!(error.candidates[1].rank, 2);
}

#[test]
fn not_repository_uses_status_outside_the_git_group() {
    let error = not_repository(Path::new("/w"), &["/w/a".into()], "find");
    assert_eq!(error.candidates[0].program, r#"git.status "/w/a""#);
}

#[test]
fn locked_offers_explicit_removal() {
    let error = locked(Path::new("/r/.git/index.lock"));
    assert_eq!(error.code, ErrorCode::GitLocked);
    assert_eq!(error.fix, vec![r#"remove "/r/.git/index.lock""#.to_owned()]);
}

#[test]
fn revision_lists_candidates_as_log_calls() {
    let error = revision(
        RevisionProblem::NotFound,
        "mian",
        Path::new("/r"),
        &[("main".to_owned(), "branch".to_owned())],
        "",
    );
    assert_eq!(error.problem.as_deref(), Some("not_found"));
    assert_eq!(
        error.candidates[0].program,
        r#"git.log "/r" revision: "main" count: 1"#
    );
    assert_eq!(error.expected, Some(json!(["main"])));
}

#[test]
fn io_maps_error_kinds_to_codes() {
    let missing = io(Path::new("/x"), &io::Error::from(io::ErrorKind::NotFound));
    assert_eq!(missing.code, ErrorCode::NotFound);
    let denied = io(
        Path::new("/x"),
        &io::Error::from(io::ErrorKind::PermissionDenied),
    );
    assert_eq!(denied.code, ErrorCode::Permission);
    let other = io(Path::new("/x"), &io::Error::other("broken"));
    assert_eq!(other.code, ErrorCode::Io);
}

#[test]
fn unsafe_repository_offers_safe_directory_entry() {
    let error = unsafe_repository(
        Path::new("/srv/r"),
        Some(Path::new("/home/user/.gitconfig")),
    );
    assert_eq!(error.problem.as_deref(), Some("unsafe_repository"));
    assert_eq!(
        error.fix[0],
        r#"set "/home/user/.gitconfig" key: "safe.directory[+]" value: "/srv/r" format: ini"#
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
