// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/shell_notice_once.rs
// Responsibility:   The note `deprecated_shell` is given once for a session, in one short line.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A run that uses a shell carries the note `deprecated_shell` in the first
//! report of a session and in no later report of it; the detail of the note is
//! one line of at most 120 characters, even when the replacement program of
//! the line is longer.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::report::Notable;
use nurt_core::config::ConfigSources;
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

fn engine(dir: &Path) -> Engine {
    let space = nurt_core::config::toml_table("[space]\nreserve = \"1mib\"\n", "test")
        .expect("the space of the test is a table");
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(ConfigSources::isolated().with_embedded(space))
        .with_state_dir(dir.join("state"))
        .with_system_journal()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

fn run(engine: &Engine, program: &str, session: &str) -> Response {
    let options = RequestOptions {
        session: Some(session.to_owned()),
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(program).with_options(options));
    response.validate().unwrap();
    response
}

fn shell_notes(response: &Response) -> Vec<String> {
    response
        .report
        .notable
        .iter()
        .filter(|note| note.code == Notable::DeprecatedShell)
        .map(|note| note.detail.clone().unwrap_or_default())
        .collect()
}

const SHELL: &str = "run [\"bash\", \"-c\", \"echo one\"]";

#[test]
fn the_note_comes_once_for_a_session() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let first = shell_notes(&run(&engine, SHELL, "s-one"));
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].starts_with("deprecated: shell"), "{first:?}");
    assert!(shell_notes(&run(&engine, SHELL, "s-one")).is_empty());
    assert_eq!(shell_notes(&run(&engine, SHELL, "s-two")).len(), 1);
}

#[test]
fn a_program_with_several_shell_runs_has_one_note_of_one_short_line() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let long = "for f in a b c d e f g h; do echo $f | tr a-z A-Z | sort | uniq; done";
    let program = format!("steps {{\n    run [\"bash\", \"-c\", \"{long}\"]\n    {SHELL}\n}}");
    let response = run(&engine, &program, "s-long");
    let notes = shell_notes(&response);
    assert_eq!(notes.len(), 1, "{notes:?} {:?}", response.report.error);
    assert!(notes[0].chars().count() <= 120, "{}", notes[0]);
    assert!(!notes[0].contains('\n'), "{}", notes[0]);
}
