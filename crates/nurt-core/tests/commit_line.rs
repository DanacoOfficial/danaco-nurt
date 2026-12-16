// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/commit_line.rs
// Responsibility:   The first line of the result of `git.commit`, before and after the commit.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The first line of the result of `git.commit` counts the files that the
//! commit records, in a preview as after the commit. The files inside `.git`
//! (the index, `COMMIT_EDITMSG`, the branch reference) that the log keeps
//! to undo the commit stay in the changes of the report and out of the count.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_core::config::ConfigSources;
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine over `dir` with a reserve of 1 MiB, so that the log keeps the
/// commit whatever the free space of the volume.
fn engine(dir: &Path) -> Engine {
    let space = nurt_core::config::toml_table("[space]\nreserve = \"1mib\"\n", "test")
        .expect("the space of the test is a table");
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(ConfigSources::isolated().with_embedded(space))
        .with_state_dir(dir.join("state"))
        .with_system_log()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A repository on the branch `main` with `files` committed, then changed.
fn repository(root: &Path, files: &[&str]) {
    git(root, &["init", "-q", "-b", "main", "."]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["config", "user.email", "test@example.com"]);
    git(root, &["config", "commit.gpgsign", "false"]);
    for name in files {
        std::fs::write(root.join(name), "one\n").unwrap();
    }
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "first"]);
    for name in files {
        std::fs::write(root.join(name), "two\n").unwrap();
    }
}

/// The commit of `root`; the path is written with `/` separators, so that a
/// Windows path in quotes holds no escape.
fn call(root: &Path, rest: &str) -> String {
    format!(
        "git.commit \"{}\" {rest}",
        root.to_string_lossy().replace('\\', "/")
    )
}

fn run(engine: &Engine, program: &str, preview: bool) -> Response {
    let options = RequestOptions {
        preview: Some(preview),
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(program).with_options(options));
    response.validate().unwrap();
    response
}

fn first_line(response: &Response) -> String {
    response
        .rendered
        .as_ref()
        .unwrap()
        .text
        .lines()
        .next()
        .unwrap()
        .to_owned()
}

fn inside_git(response: &Response) -> usize {
    response
        .report
        .changes
        .iter()
        .filter(|change| change.path.as_str().replace('\\', "/").contains("/.git/"))
        .count()
}

/// The paths of the changes of `response`, for the message of a failure.
fn changed_paths(response: &Response) -> Vec<&str> {
    response
        .report
        .changes
        .iter()
        .map(|change| change.path.as_str())
        .collect()
}

#[test]
fn a_preview_counts_the_files_of_the_commit() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    repository(&repo, &["a.txt", "b.txt"]);
    let engine = engine(temp.path());
    let response = run(&engine, &call(&repo, "message: \"second\" all: true"), true);
    assert_eq!(
        first_line(&response),
        "DECISION git.commit \u{b7} \"second\" \u{b7} main \u{b7} 2 files \u{b7} lines +2 \u{2212}2 \u{b7} next: preview: false"
    );
    assert!(
        inside_git(&response) >= 2,
        "the log keeps .git files: {:?}",
        changed_paths(&response)
    );
    assert_eq!(
        git_head_subject(&repo),
        "first",
        "a preview commits nothing"
    );
}

#[test]
fn a_preview_of_a_staged_commit_does_not_count_the_message_and_the_reference() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    repository(&repo, &["a.txt", "b.txt"]);
    git(&repo, &["add", "a.txt"]);
    let engine = engine(temp.path());
    let response = run(
        &engine,
        &call(&repo, "message: \"third\" staged: true"),
        true,
    );
    assert_eq!(
        first_line(&response),
        "DECISION git.commit \u{b7} \"third\" \u{b7} main \u{b7} 1 file \u{b7} lines +1 \u{2212}1 \u{b7} next: preview: false"
    );
    assert_eq!(inside_git(&response), 2, "COMMIT_EDITMSG and the reference");
}

#[test]
fn the_commit_counts_its_files_and_the_log_keeps_the_files_inside_git() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    repository(&repo, &["a.txt", "b.txt"]);
    let engine = engine(temp.path());
    let response = run(
        &engine,
        &call(&repo, "message: \"second\" all: true"),
        false,
    );
    let line = first_line(&response);
    let (head, tail) = line.split_once(" \"second\"").unwrap();
    let id = head.strip_prefix("OK git.commit \u{b7} ").unwrap();
    assert!(
        id.len() == 7 && id.chars().all(|digit| digit.is_ascii_hexdigit()),
        "{line}"
    );
    assert!(
        tail.starts_with(" \u{b7} main \u{b7} 2 files \u{b7} lines +2 \u{2212}2 \u{b7} undo "),
        "{line}"
    );
    assert!(
        inside_git(&response) >= 2,
        "the log keeps .git files: {:?}",
        changed_paths(&response)
    );
    assert_eq!(git_head_subject(&repo), "second");
}

fn git_head_subject(repo: &Path) -> String {
    let output = Command::new("git")
        .args(["log", "-1", "--format=%s"])
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
