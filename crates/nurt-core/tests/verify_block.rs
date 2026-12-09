// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/verify_block.rs
// Responsibility:   A `verify` that ends a `steps` block or a script, end to end: one transaction, one check, one undo.
// Dependencies:     nurt_contracts, tempfile
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A `verify` that ends a `steps` block or a script, end to end over a real
//! directory.
//!
//! The steps of the block are one journal entry. A check that passes leaves
//! the entry, and one `undo` reverts every file. A check that fails, or a
//! step that fails, restores every file and the error says why and what was
//! rolled back. A preview plans every step and does not run the check.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine over `state`, with `project` declared as the project and a
/// reserve of 1 MiB, so that a write there is neither a write in the home
/// directory outside the project nor left without a journal, whatever the
/// place of the target directory of the build and the free space of its
/// volume.
fn engine(state: &Path, project: &Path) -> Engine {
    let frontend = LanguageFrontend::new().expect("embedded front end");
    let scope = nurt_core::config::toml_table(
        &format!(
            "[scope]\nproject_roots = [{:?}]\n[space]\nreserve = \"1mib\"\n",
            project.to_string_lossy()
        ),
        "test",
    )
    .expect("the scope of the test is a table");
    Engine::open(
        EngineConfig::system()
            .with_sources(ConfigSources::isolated().with_embedded(scope))
            .with_state_dir(state)
            .with_frontend(Arc::new(frontend)),
    )
    .expect("engine opens in a temporary directory")
}

/// A directory with an engine over it.
struct World {
    _temp: tempfile::TempDir,
    root: std::path::PathBuf,
    engine: Engine,
}

fn world() -> World {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(&root).unwrap();
    let engine = engine(&temp.path().join("state"), &root);
    World {
        _temp: temp,
        root,
        engine,
    }
}

impl World {
    /// A path of the work directory as program text.
    fn at(&self, name: &str) -> String {
        let path = self.root.join(name);
        path.to_string_lossy().replace('\\', "/")
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.root.join(name)).ok()
    }

    /// Content of every file below the work directory.
    fn snapshot(&self) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        let mut pending = vec![self.root.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let name = path
                        .strip_prefix(&self.root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    found.insert(name, fs::read_to_string(&path).unwrap_or_default());
                }
            }
        }
        found
    }

    fn run(&self, program: &str) -> Response {
        let response = self.engine.run(&Request::program(program));
        response.validate().unwrap();
        response
    }

    fn preview(&self, program: &str) -> Response {
        let options = RequestOptions {
            preview: Some(true),
            ..RequestOptions::default()
        };
        let response = self
            .engine
            .run(&Request::program(program).with_options(options));
        response.validate().unwrap();
        response
    }

    /// Three writes and a check that reads the second file.
    fn three_files(&self, expected: &str) -> String {
        format!(
            "steps {{\n    write \"{a}\" \"alpha\" mode: overwrite\n    write \"{b}\" \"beta\" mode: overwrite\n    write \"{c}\" \"gamma\" mode: overwrite\n    verify (lines \"{b}\" |> assert contains: \"{expected}\")\n}}\n",
            a = self.at("a.txt"),
            b = self.at("b.txt"),
            c = self.at("c.txt"),
        )
    }
}

fn code(response: &Response) -> Option<ErrorCode> {
    response.report.error.as_ref().map(|error| error.code)
}

fn assert_ok(response: &Response) {
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
}

#[test]
fn three_files_with_a_passed_check_are_one_entry_and_one_undo_restores_all() {
    let world = world();
    world.put("a.txt", "old");
    let before = world.snapshot();
    let response = world.run(&world.three_files("beta"));
    assert_ok(&response);
    assert_eq!(response.report.kind, "steps");
    assert_eq!(world.read("a.txt").as_deref(), Some("alpha"));
    assert_eq!(world.read("b.txt").as_deref(), Some("beta"));
    assert_eq!(world.read("c.txt").as_deref(), Some("gamma"));
    assert!(response.report.op.is_some(), "one number for the entry");
    let steps = response
        .report
        .parts
        .iter()
        .filter(|part| part.kind == "step")
        .count();
    assert_eq!(steps, 3, "the check is not a step");
    assert_ok(&world.run("undo"));
    assert_eq!(world.snapshot(), before);
}

#[test]
fn a_failed_check_restores_every_file_and_returns_the_cause_and_the_difference() {
    let world = world();
    world.put("a.txt", "old");
    let before = world.snapshot();
    let response = world.run(&world.three_files("not there"));
    assert_eq!(response.report.status, ReportStatus::RolledBack);
    assert_eq!(code(&response), Some(ErrorCode::RolledBack));
    assert_eq!(world.snapshot(), before, "no file is changed");
    let error = response.report.error.as_ref().unwrap();
    let cause = error.cause.as_ref().expect("the error of the check");
    assert_eq!(cause.code, ErrorCode::Assert);
    let restored = error.details["restored"].as_array().unwrap();
    assert!(!restored.is_empty(), "{:?}", error.details);
    let diff = &error.details["diff"];
    let text = diff["text"]
        .as_str()
        .expect("the difference of the changes");
    assert!(text.contains(&world.at("a.txt")), "{text}");
    assert!(diff["files"].as_u64().unwrap() >= 3, "{diff}");
}

#[test]
fn an_error_in_the_second_step_restores_the_first_and_names_the_step() {
    let world = world();
    world.put("keep.txt", "k");
    let before = world.snapshot();
    let response = world.run(&format!(
        "steps {{\n    write \"{a}\" \"1\" mode: overwrite\n    copy \"{missing}\" into: \"{dst}\"\n    write \"{c}\" \"3\" mode: overwrite\n    verify (lines \"{a}\" |> assert contains: \"1\")\n}}\n",
        a = world.at("a.txt"),
        missing = world.at("missing.txt"),
        dst = world.at("dst"),
        c = world.at("c.txt"),
    ));
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert_eq!(world.snapshot(), before, "the first step is rolled back");
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code, ErrorCode::RolledBack);
    let cause = error.cause.as_ref().expect("the error of the step");
    assert_eq!(cause.details["step"], 2);
    assert_eq!(cause.details["command"], "copy");
}

#[test]
fn a_preview_plans_every_step_and_does_not_run_the_check() {
    let world = world();
    world.put("a.txt", "old");
    let before = world.snapshot();
    let response = world.preview(&world.three_files("not there"));
    assert_eq!(response.report.status, ReportStatus::Planned);
    assert!(
        response.report.error.is_none(),
        "{:?}",
        response.report.error
    );
    assert_eq!(world.snapshot(), before, "nothing is written");
    let planned: Vec<&str> = response
        .report
        .changes
        .iter()
        .map(|change| change.path.as_str())
        .collect();
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert!(
            planned.iter().any(|path| path.ends_with(name)),
            "{name} in {planned:?}"
        );
    }
    assert!(response.report.op.is_none());
}

#[test]
fn a_script_that_ends_with_verify_is_one_transaction() {
    let world = world();
    let before = world.snapshot();
    let program = |expected: &str| {
        format!(
            "write \"{a}\" \"1\" mode: overwrite\nwrite \"{b}\" \"2\" mode: overwrite\nverify (lines \"{a}\" |> assert contains: \"{expected}\")\n",
            a = world.at("a.txt"),
            b = world.at("b.txt"),
        )
    };
    // The text is not a digit: the records of `lines` hold the path of the
    // file, which can contain any digit.
    let failed = world.run(&program("no such text"));
    assert_eq!(
        failed.report.status,
        ReportStatus::RolledBack,
        "{:?}",
        failed.report.error
    );
    assert_eq!(world.snapshot(), before);
    let passed = world.run(&program("1"));
    assert_ok(&passed);
    assert_eq!(world.read("b.txt").as_deref(), Some("2"));
    assert_ok(&world.run("undo"));
    assert_eq!(world.snapshot(), before);
}

#[test]
fn verify_without_a_step_before_it_is_an_error_before_any_change() {
    let world = world();
    let response = world.run(&format!(
        "steps {{\n    verify (lines \"{a}\" |> assert contains: \"1\")\n}}\n",
        a = world.at("a.txt")
    ));
    assert_eq!(response.report.status, ReportStatus::Failed);
    assert_eq!(code(&response), Some(ErrorCode::Arg));
}

#[test]
fn a_default_check_that_did_not_run_rolls_back_and_names_what_is_missing() {
    let world = world();
    world.put(
        "proj/package.json",
        "{\"name\": \"proj\", \"version\": \"1.0.0\"}\n",
    );
    let before = world.snapshot();
    let response = world.run(&format!(
        "steps {{\n    write \"{a}\" \"console.log(1)\\n\" mode: overwrite\n    write \"{b}\" \"console.log(2)\\n\" mode: overwrite\n    verify\n}}\n",
        a = world.at("proj/a.js"),
        b = world.at("proj/b.js"),
    ));
    assert_eq!(response.report.status, ReportStatus::RolledBack);
    assert_eq!(world.snapshot(), before);
    let error = response.report.error.as_ref().unwrap();
    let cause = error.cause.as_ref().expect("the verdict of the check");
    assert_eq!(cause.details["check"]["status"], "incomplete");
    let missing = cause.details["check"]["not_run"].as_array().unwrap();
    assert!(!missing.is_empty(), "{:?}", cause.details);
}

#[test]
fn an_incomplete_check_is_accepted_when_the_call_says_so() {
    let world = world();
    world.put(
        "proj/package.json",
        "{\"name\": \"proj\", \"version\": \"1.0.0\"}\n",
    );
    let before = world.snapshot();
    let response = world.run(&format!(
        "steps {{\n    write \"{a}\" \"console.log(1)\\n\" mode: overwrite\n    verify allow_incomplete: true\n}}\n",
        a = world.at("proj/a.js"),
    ));
    assert_ok(&response);
    assert!(world.read("proj/a.js").is_some());
    let op = response.report.op.expect("the number of the entry");
    assert_ok(&world.run(&format!("undo {op}")));
    assert_eq!(world.snapshot(), before);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
