// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/engine_recipes.rs
// Responsibility:   Programs that run a saved recipe, end to end through the engine.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json, support, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programs that run a saved recipe, end to end through the engine. The
//! front end of the tests answers with fixed trees; the recipe files are real
//! files in a temporary project directory that the call names as its base.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::fs;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_contracts::value::Value;
use serde_json::json;
use support::{Programs, World, program, standard_programs, world_with};
use tempfile::TempDir;

/// Stage of the call `recipe run "<name>"`, as the binder writes it.
fn run_stage(name: &str) -> serde_json::Value {
    json!({
        "t": "stage", "name": "recipe", "effect": "process", "phase": "run",
        "args": [
            {"name": "action", "value": {"t": "enum", "v": "run"}},
            {"name": "name", "value": {"t": "text", "v": name}}
        ]
    })
}

fn count_stage() -> serde_json::Value {
    json!({
        "t": "stage", "name": "count", "effect": "read", "phase": "transform", "args": []
    })
}

/// Front end that knows the standard programs, the calls of the recipes
/// `big`, `a`, `b` and `lost`, and a call of `a` followed by a stage.
fn frontend() -> Programs {
    standard_programs()
        .with("recipe run \"big\"", program(run_stage("big"), Vec::new()))
        .with("recipe run \"a\"", program(run_stage("a"), Vec::new()))
        .with("recipe run \"b\"", program(run_stage("b"), Vec::new()))
        .with(
            "recipe run \"lost\"",
            program(run_stage("lost"), Vec::new()),
        )
        .with(
            "recipe run \"a\" |> count",
            program(run_stage("a"), vec![count_stage()]),
        )
}

/// A project directory with the given recipe file.
fn project(file: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".nurt.recipes.toml"), file).unwrap();
    dir
}

fn call(world: &World, dir: &TempDir, text: &str) -> Response {
    let options = RequestOptions {
        base: Some(dir.path().display().to_string()),
        ..support::options(false)
    };
    let response = world
        .engine
        .run(&Request::program(text).with_options(options));
    response.validate().unwrap();
    response
}

const FILE: &str = r#"format = "nurt-recipes/1"

[recipe.big]
description = "Counts the big files."
program = "find /data |> filter size > 150 |> count"

[recipe.a]
program = 'recipe run "b"'

[recipe.b]
program = 'recipe run "a"'
"#;

#[test]
fn a_recipe_runs_as_the_program_it_holds_with_a_header_line() {
    let world = world_with(frontend());
    let dir = project(FILE);
    let response = call(&world, &dir, "recipe run \"big\"");
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Ok, "{:?}", report.error);
    assert_eq!(report.kind, "find");
    let page = report.records.as_ref().unwrap();
    assert_eq!(page.rows[0].get("value"), Some(&Value::from(2_u64)));
    let text = &response.rendered.as_ref().unwrap().text;
    assert_eq!(
        text.lines().nth(1),
        Some("recipe big (project)"),
        "the header names the recipe below the verdict: {text}"
    );
    assert!(
        text.starts_with("OK find"),
        "the verdict stays first: {text}"
    );
}

#[test]
fn a_recipe_that_does_not_exist_is_not_found_with_the_names_that_do() {
    let world = world_with(frontend());
    let dir = project(FILE);
    let response = call(&world, &dir, "recipe run \"lost\"");
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound);
    let expected = error.expected.as_ref().unwrap().to_string();
    assert!(expected.contains("big"), "{expected}");
}

#[test]
fn a_recipe_that_runs_itself_through_another_is_refused_before_anything_runs() {
    let world = world_with(frontend());
    let dir = project(FILE);
    let response = call(&world, &dir, "recipe run \"a\"");
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("recipe_cycle"));
    assert!(error.message.contains("a > b > a"), "{}", error.message);
}

#[test]
fn a_run_that_is_not_the_whole_program_is_refused() {
    let world = world_with(frontend());
    let dir = project(FILE);
    let response = call(&world, &dir, "recipe run \"a\" |> count");
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code(), ErrorCode::Unsupported);
    assert_eq!(error.problem.as_deref(), Some("recipe_run_position"));
}

#[test]
fn a_recipe_file_that_is_not_valid_is_named_in_the_error() {
    let world = world_with(frontend());
    let dir = project("format = \"nurt-recipes/9\"\n");
    let response = call(&world, &dir, "recipe run \"big\"");
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code(), ErrorCode::Format);
    assert!(
        error.message.contains(".nurt.recipes.toml"),
        "{}",
        error.message
    );
}

#[test]
fn a_program_that_is_not_a_recipe_call_is_not_touched() {
    let world = world_with(frontend());
    let dir = project(FILE);
    let response = call(&world, &dir, "find /data |> filter size > 150 |> count");
    assert_eq!(response.report.status, ReportStatus::Ok);
    let text = &response.rendered.as_ref().unwrap().text;
    assert!(!text.starts_with("recipe "), "{text}");
}
