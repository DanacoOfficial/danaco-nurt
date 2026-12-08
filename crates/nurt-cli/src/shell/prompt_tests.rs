// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/shell/prompt_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (prompt_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn facts() -> PromptFacts {
    PromptFacts {
        dir: "/home/user/src/nurt".to_owned(),
        home: Some("/home/user".to_owned()),
        branch: Some("main".to_owned()),
        code: 2,
        unix_seconds: 3 * 3600 + 4 * 60 + 5,
        user: "user".to_owned(),
        host: "box".to_owned(),
        jobs: 0,
        administrator: false,
    }
}

#[test]
fn placeholders_are_replaced() {
    let text = render(
        "{user}@{host}:{dir} {dirname}{git: (|)}{code: [|]} {time} {sigil} {shell}",
        &facts(),
        false,
    );
    assert_eq!(text, "user@box:~/src/nurt nurt (main) [2] 03:04:05 $ nurt");
}

#[test]
fn conditional_fields_are_empty_without_a_value() {
    let mut quiet = facts();
    quiet.branch = None;
    quiet.code = 0;
    assert_eq!(
        render("a{git: (|)}{code:[|]}{jobs:+|}b", &quiet, false),
        "ab"
    );
    quiet.jobs = 3;
    assert_eq!(render("{jobs}{jobs:+|}", &quiet, false), "3+3");
}

#[test]
fn colours_need_a_colour_output() {
    assert_eq!(render("{red}x{reset}", &facts(), true), "\x1b[31mx\x1b[0m");
    assert_eq!(render("{red}x{reset}", &facts(), false), "x");
}

#[test]
fn time_takes_a_fixed_offset() {
    assert_eq!(render("{time:+02:30}", &facts(), false), "05:34:05");
    assert_eq!(render("{time:-04:00}", &facts(), false), "23:04:05");
    assert_eq!(render("{time:zz}", &facts(), false), "03:04:05");
}

#[test]
fn braces_are_written_doubled() {
    assert_eq!(render("{{{shell}}}", &facts(), false), "{nurt}");
}

#[test]
fn invalid_formats_are_reported() {
    assert!(
        validate("{nope}")
            .unwrap_err()
            .contains("unknown placeholder")
    );
    assert!(
        validate("{user:x}")
            .unwrap_err()
            .contains("takes no argument")
    );
    assert!(validate("a } b").is_err());
    assert!(validate("{dir} > ").is_ok());
    assert_eq!(render("{nope}", &facts(), false), "{nope}");
}

#[test]
fn home_and_root_are_shown_short() {
    assert_eq!(display_dir("/home/user", Some("/home/user")), "~");
    let sibling = format!("/home/{}", "users");
    assert_eq!(display_dir(&sibling, Some("/home/user")), sibling);
    assert_eq!(dir_name("/"), "/");
    assert_eq!(dir_name("C:\\work\\x\\"), "x");
}

#[test]
fn branch_is_read_from_head() {
    let root = tempfile::tempdir().unwrap();
    let git = root.path().join(".git");
    std::fs::create_dir_all(&git).unwrap();
    std::fs::write(git.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
    let inside = root.path().join("a/b");
    std::fs::create_dir_all(&inside).unwrap();
    assert_eq!(git_branch(&inside).as_deref(), Some("feat/x"));
    std::fs::write(git.join("HEAD"), "0123456789abcdef\n").unwrap();
    assert_eq!(git_branch(&inside).as_deref(), Some("0123456"));
}

#[test]
fn linked_worktree_points_to_its_git_directory() {
    let root = tempfile::tempdir().unwrap();
    let real = root.path().join("real");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("HEAD"), "ref: refs/heads/side\n").unwrap();
    let tree = root.path().join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();
    assert_eq!(git_branch(&tree).as_deref(), Some("side"));
}

#[test]
fn facts_come_from_the_environment() {
    let env = |name: &str| match name {
        "USER" => Some("root".to_owned()),
        "HOSTNAME" => Some("h".to_owned()),
        "HOME" => Some("/root".to_owned()),
        _ => None,
    };
    let facts = collect(None, 1, 2, 0, &env);
    assert!(facts.administrator);
    assert_eq!((facts.host.as_str(), facts.jobs, facts.code), ("h", 2, 1));
    assert_eq!(facts.branch, None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
