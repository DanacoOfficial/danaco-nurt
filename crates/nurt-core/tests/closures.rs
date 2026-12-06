// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/closures.rs
// Responsibility:   A function defined in a function and the call of a function by name.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A function defined in the body of a function sees the names of the
//! enclosing function with the values they had when it was defined, and
//! `call(name, …)` calls a function through a text that holds its name.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, Response};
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
    fn at(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().replace('\\', "/")
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.root.join(name)).ok()
    }

    fn run(&self, program: &str) -> Response {
        let response = self.engine.run(&Request::program(program));
        response.validate().unwrap();
        response
    }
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
fn a_function_defined_in_a_function_keeps_the_names_of_the_outer_one() {
    let world = world();
    let response = world.run(&format!(
        "define adder(k: int): text {{\n    define add_k(n: int): int {{\n        return @n + @k\n    }}\n    return \"add_k\"\n}}\nwhen call(adder(5), 10) == 15 {{\n    write \"{out}\" \"15\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("15"));
}

#[test]
fn a_function_is_the_parameter_of_another_one_by_its_name() {
    let world = world();
    let response = world.run(&format!(
        "define double(x: int): int {{\n    return @x * 2\n}}\ndefine apply(f: text, x: int): int {{\n    return call(@f, @x)\n}}\nwhen apply(\"double\", 21) == 42 {{\n    write \"{out}\" \"42\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("42"));
}

#[test]
fn a_name_that_no_function_has_is_an_unknown_name() {
    let world = world();
    let response = world.run("when call(\"missing\", 1) == 1 {\n    evaluate 1\n}\n");
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert_eq!(
        response.report.error.as_ref().map(|error| error.code),
        Some(ErrorCode::UnknownName)
    );
}

#[test]
fn a_function_that_changes_the_world_is_not_called_by_name_in_an_expression() {
    let world = world();
    let response = world.run(&format!(
        "define touch(): text {{\n    write \"{marker}\" \"x\" mode: overwrite\n}}\nwhen call(\"touch\") == \"x\" {{\n    evaluate 1\n}}\n",
        marker = world.at("marker"),
    ));
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert!(world.read("marker").is_none());
}

#[test]
fn a_define_is_refused_inside_a_block_that_is_not_the_body_of_a_function() {
    let world = world();
    let response =
        world.run("when 1 == 1 {\n    define inner(): int {\n        return 1\n    }\n}\n");
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert_eq!(
        response.report.error.as_ref().map(|error| error.code),
        Some(ErrorCode::Arg)
    );
}
