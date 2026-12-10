// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/etag_if_match.rs
// Responsibility:   `if_match` accepts the etag of records of `info` and `lines`, end to end.
// Dependencies:     nurt_contracts, nurt_core, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `if_match` accepts the etag as `info` and `lines` give it and the content
//! hash `sha256:…`; `E_STALE` reports the current etag in the form that was
//! given and proposes a program that carries it.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(
    clippy::indexing_slicing,
    reason = "tests index data whose shape they build or check; an index out of range fails the test"
)]
use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_contracts::value::Value;
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

struct World {
    _temp: tempfile::TempDir,
    root: std::path::PathBuf,
    engine: Engine,
}

fn world() -> World {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(&root).unwrap();
    let state: &Path = &temp.path().join("state");
    let frontend = LanguageFrontend::new().expect("embedded front end");
    let engine = Engine::open(
        EngineConfig::system()
            .with_sources(ConfigSources::isolated())
            .with_state_dir(state)
            .with_frontend(Arc::new(frontend)),
    )
    .expect("engine opens in a temporary directory");
    World {
        _temp: temp,
        root,
        engine,
    }
}

impl World {
    fn at(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().replace('\\', "/")
    }

    fn put(&self, name: &str, text: &str) {
        fs::write(self.root.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.root.join(name)).unwrap()
    }

    fn run(&self, program: &str) -> Response {
        let options = RequestOptions {
            approve: Some(true),
            ..RequestOptions::default()
        };
        let response = self
            .engine
            .run(&Request::program(program).with_options(options));
        response.validate().unwrap();
        response
    }

    /// The `etag` field of the first record of `program`.
    fn etag_of(&self, program: &str) -> String {
        self.field_of(program, "etag")
    }

    /// Text field `name` of the first record of `program`.
    fn field_of(&self, program: &str, name: &str) -> String {
        let response = self.run(program);
        let page = response.report.records.expect("records");
        match page.rows[0].get(name) {
            Some(Value::Text(text)) => text.clone(),
            other => panic!("no etag in {other:?}"),
        }
    }
}

fn error_code(response: &Response) -> Option<ErrorCode> {
    response.report.error.as_ref().map(|error| error.code)
}

fn assert_ok(response: &Response) {
    let error = response.report.error.as_ref();
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{}",
        error
            .map(|error| error.message.as_str())
            .unwrap_or_default()
    );
}

const PYTHON: &str = "def run():\n    return 1\n";

#[test]
fn the_etag_of_info_and_lines_is_accepted_by_every_changing_command() {
    let world = world();
    world.put("t.txt", "x\ny\n");
    world.put("c.json", "{\"a\": 1}\n");
    world.put("s.py", PYTHON);
    let text = world.at("t.txt");

    for name in ["info", "lines"] {
        let etag = world.etag_of(&format!("{name} \"{text}\""));
        let response = world.run(&format!(
            "replace /x/ \"q\" in: [\"{text}\"] if_match: \"{etag}\""
        ));
        assert_ok(&response);
        assert_eq!(world.read("t.txt"), "q\ny\n", "{name}");
        world.put("t.txt", "x\ny\n");
    }

    let current = world.etag_of(&format!("info \"{text}\""));
    assert_ok(&world.run(&format!(
        "write \"{text}\" \"z\\n\" mode: overwrite if_match: \"{current}\""
    )));
    assert_eq!(world.read("t.txt"), "z\n");

    let json = world.at("c.json");
    let json_etag = world.etag_of(&format!("info \"{json}\""));
    assert_ok(&world.run(&format!(
        "set \"{json}\" key: \"a\" value: 2 if_match: \"{json_etag}\""
    )));
    assert!(world.read("c.json").contains('2'));

    let code = world.at("s.py");
    let code_etag = world.etag_of(&format!("info \"{code}\""));
    assert_ok(&world.run(&format!(
        "code.edit \"{code}\" \"run\" action: replace_body with: \"return 2\" if_match: \"{code_etag}\""
    )));
    assert!(world.read("s.py").contains("return 2"));
}

#[test]
fn a_content_hash_is_still_accepted() {
    let world = world();
    world.put("c.json", "{\"a\": 1}\n");
    let json = world.at("c.json");
    let hash = world.field_of(&format!("info \"{json}\" hash: sha256"), "hash");
    assert!(hash.starts_with("sha256:"), "{hash}");
    assert_ok(&world.run(&format!(
        "set \"{json}\" key: \"a\" value: 3 if_match: \"{hash}\""
    )));
    assert!(world.read("c.json").contains('3'));
}

#[test]
fn a_stale_etag_reports_the_current_one_and_a_program_that_carries_it() {
    let world = world();
    world.put("c.json", "{\"a\": 1}\n");
    world.put("t.txt", "x\ny\n");
    let json = world.at("c.json");
    let text = world.at("t.txt");

    for program in [
        format!("set \"{json}\" key: \"a\" value: 2 if_match: \"1-1-1-1-1\""),
        format!("write \"{text}\" \"z\\n\" mode: overwrite if_match: \"1-1-1-1-1\""),
    ] {
        let response = world.run(&program);
        assert_eq!(error_code(&response), Some(ErrorCode::Stale), "{program}");
        let error = response.report.error.unwrap();
        let actual = error.actual.as_ref().and_then(|value| value.as_str());
        let actual = actual.expect("the current etag").to_owned();
        assert!(!actual.contains("sha256"), "{actual}");
        assert!(!error.fix.is_empty(), "{program}");
        for fix in &error.fix {
            assert!(fix.contains(&actual), "{fix}");
            assert!(!fix.contains("1-1-1-1-1"), "{fix}");
        }
        assert_eq!(world.read("c.json"), "{\"a\": 1}\n");
        assert_eq!(world.read("t.txt"), "x\ny\n");
    }

    let current = world.etag_of(&format!("info \"{json}\""));
    let response = world.run(&format!(
        "set \"{json}\" key: \"a\" value: 2 if_match: \"{current}\""
    ));
    assert_ok(&response);
}
