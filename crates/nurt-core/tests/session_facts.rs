// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/session_facts.rs
// Responsibility:   The references `@last`, `@changed` and `@failed` give the facts of a session to the next call.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A call of a session records its failure, the files it changed and its
//! records; the later calls of the same session read them as `@failed`,
//! `@changed` and `@last`, and the calls of another session do not see them.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::value::Value;
use nurt_core::config::ConfigSources;
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// An engine with a state directory below `dir` and the language front end.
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

/// Runs `program` in `session` and checks the response against its schema.
fn run(engine: &Engine, program: &str, session: &str) -> Response {
    let options = RequestOptions {
        session: Some(session.to_owned()),
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(program).with_options(options));
    response.validate().unwrap();
    response
}

/// Number of records of the response.
fn rows(response: &Response) -> usize {
    response
        .report
        .records
        .as_ref()
        .map_or(0, |page| page.rows.len())
}

/// The path of `dir` in the form a program writes: with `/` separators.
fn text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A failed call is a fact, and `@failed` lists it in the next call.
#[test]
fn a_failed_call_is_read_as_failed() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let missing = text(&temp.path().join("missing.txt"));
    let failed = run(&engine, &format!("read \"{missing}\""), "s-1");
    assert!(failed.report.error.is_some());
    let facts = nurt_core::context::load(engine.state_dir().unwrap(), "s-1");
    assert_eq!(facts.failed.len(), 1, "{facts:?}");
    assert!(facts.failed[0].program.contains("missing.txt"));

    let listed = run(&engine, "@failed |> first 5", "s-1");
    assert!(listed.report.error.is_none(), "{:?}", listed.report.error);
    assert_eq!(rows(&listed), 1);
    let other = run(&engine, "@failed |> first 5", "s-2");
    assert!(other.report.error.is_none(), "{:?}", other.report.error);
    assert_eq!(rows(&other), 0);
}

/// The records of a reading call are `@last` in the next call.
#[test]
fn the_records_of_the_last_call_are_read_as_last() {
    let temp = tempfile::tempdir().unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("a.txt"), "a").unwrap();
    std::fs::write(work.join("b.txt"), "b").unwrap();
    let engine = engine(temp.path());
    let found = run(
        &engine,
        &format!("find \"{}\" glob: \"*.txt\"", text(&work)),
        "s-1",
    );
    assert_eq!(rows(&found), 2, "{:?}", found.report.error);

    let again = run(&engine, "@last |> first 10", "s-1");
    assert!(again.report.error.is_none(), "{:?}", again.report.error);
    assert_eq!(rows(&again), 2);
}

/// A file a call created is `@changed` in the next call.
#[test]
fn a_changed_file_is_read_as_changed() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let target = temp.path().join("new.txt");
    let written = run(
        &engine,
        &format!("write \"{}\" \"x\\n\"", text(&target)),
        "s-1",
    );
    assert!(written.report.error.is_none(), "{:?}", written.report.error);

    let listed = run(&engine, "@changed |> first 10", "s-1");
    assert!(listed.report.error.is_none(), "{:?}", listed.report.error);
    assert_eq!(rows(&listed), 1);
}

/// A call that omits `path` takes the file that the session changed last, and
/// `ran` shows the program with the file.
#[test]
fn an_omitted_path_is_the_file_changed_last() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let target = temp.path().join("last.txt");
    let written = run(
        &engine,
        &format!("write \"{}\" \"x\\n\"", text(&target)),
        "s-1",
    );
    assert!(written.report.error.is_none(), "{:?}", written.report.error);

    let filled = run(&engine, "info", "s-1");
    assert!(filled.report.error.is_none(), "{:?}", filled.report.error);
    let shown = &filled.rendered.as_ref().unwrap().text;
    let ran = shown
        .lines()
        .find(|line| line.starts_with("ran: "))
        .unwrap_or_default();
    assert!(ran.starts_with("ran: info path: "), "{shown}");
    assert!(ran.contains("last.txt"), "{ran}");

    let other = run(&engine, "info", "s-2");
    assert!(other.report.error.is_some());
}

/// A change that waits for approval does not join `@changed`, and a change
/// that omits `path` is not run with a path nobody wrote: its error names the
/// program with the file changed last as the next step, and the file stays.
#[test]
fn a_change_without_path_is_offered_and_not_run() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let kept = temp.path().join("kept.txt");
    std::fs::write(&kept, "keep\n").unwrap();
    let refused = run(&engine, &format!("erase \"{}\"", text(&kept)), "s-1");
    assert_eq!(
        refused
            .report
            .error
            .as_ref()
            .map(|error| error.code().as_str()),
        Some("E_APPROVAL_REQUIRED")
    );
    let facts = nurt_core::context::load(engine.state_dir().unwrap(), "s-1");
    assert!(facts.changed.is_empty(), "{facts:?}");

    let target = temp.path().join("last.txt");
    let written = run(
        &engine,
        &format!("write \"{}\" \"x\\n\"", text(&target)),
        "s-1",
    );
    assert!(written.report.error.is_none(), "{:?}", written.report.error);
    for program in ["remove", "rename to: \"other.txt\""] {
        let offered = run(&engine, program, "s-1");
        let error = offered.report.error.as_ref().expect("the path is missing");
        assert_eq!(error.code().as_str(), "E_MISSING_PARAM", "{program}");
        assert!(
            error
                .next_steps
                .iter()
                .any(|step| step.contains("last.txt")),
            "{program}: {:?}",
            error.next_steps
        );
        assert!(target.exists(), "{program} changed the file");
    }
    assert!(kept.exists());
}

/// With the verbosity `detailed`, the second call that fails with the same
/// error names the first, and offers the program that lists the failed calls;
/// the other verbosities leave the conclusions out.
#[test]
fn a_repeated_error_is_concluded_from_the_facts() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let missing = text(&temp.path().join("missing.txt"));
    let program = format!("read \"{missing}\"");
    let first = run(&engine, &program, "s-1");
    let error = first.report.error.as_ref().expect("an error");
    assert!(!error.details.contains_key("conclusions"), "{error:?}");

    let plain = run(&engine, &program, "s-1");
    let error = plain.report.error.as_ref().expect("an error");
    assert!(!error.details.contains_key("conclusions"), "{error:?}");

    let options = RequestOptions {
        session: Some("s-1".to_owned()),
        verbosity: Some(nurt_contracts::envelope::Verbosity::Detailed),
        ..RequestOptions::default()
    };
    let second = engine.run(&Request::program(program.as_str()).with_options(options));
    second.validate().unwrap();
    let error = second.report.error.as_ref().expect("an error");
    let sentences = error.details.get("conclusions").expect("conclusions");
    assert!(sentences.to_string().contains("call "), "{sentences}");
    assert!(
        error
            .next_steps
            .iter()
            .any(|step| step == "@failed |> first 5")
    );
}

/// `context` summarizes the facts of the session and is not itself a fact.
#[test]
fn context_summarizes_the_facts_and_is_not_one() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let missing = text(&temp.path().join("missing.txt"));
    assert!(
        run(&engine, &format!("read \"{missing}\""), "s-1")
            .report
            .error
            .is_some()
    );

    let summary = run(&engine, "context", "s-1");
    assert!(summary.report.error.is_none(), "{:?}", summary.report.error);
    let page = summary.report.records.as_ref().unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].get("failed"), Some(&Value::Int(1)));
    assert_eq!(page.rows[0].get("calls"), Some(&Value::Int(1)));
    let facts = nurt_core::context::load(engine.state_dir().unwrap(), "s-1");
    assert_eq!(facts.calls, 1, "{facts:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
