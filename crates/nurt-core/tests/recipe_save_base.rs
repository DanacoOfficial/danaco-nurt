// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/recipe_save_base.rs
// Responsibility:   The base of the call when a recipe with a relative path is saved.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `recipe save` compiles the program of the recipe before it keeps it. A
//! relative path of the program resolves against the call parameter `base`,
//! as it does when the program runs.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// Program that saves a recipe whose program holds the relative path `src`.
const SAVE: &str = "recipe save name: \"relative\" program: r#\"list \"src\" depth: 1\"#\n";

/// The engine over a temporary state directory, and the project directory.
fn world() -> (tempfile::TempDir, std::path::PathBuf, Engine) {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(root.join("src")).unwrap();
    let scope = nurt_core::config::toml_table(
        &format!(
            "[scope]\nproject_roots = [{:?}]\n[space]\nreserve = \"1mib\"\n",
            root.to_string_lossy()
        ),
        "test",
    )
    .unwrap();
    let engine = Engine::open(
        EngineConfig::system()
            .with_sources(ConfigSources::isolated().with_embedded(scope))
            .with_state_dir(temp.path().join("state"))
            .with_frontend(Arc::new(LanguageFrontend::new().unwrap())),
    )
    .unwrap();
    (temp, root, engine)
}

/// Runs the saving of the recipe as a preview, with `base` as the call base.
fn preview(engine: &Engine, base: Option<&std::path::Path>) -> Response {
    let options = RequestOptions {
        preview: Some(true),
        base: base.map(|base| base.to_string_lossy().into_owned()),
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(SAVE).with_options(options));
    response.validate().unwrap();
    response
}

/// Checks that a relative path is accepted when the call gives `base`.
#[test]
fn a_recipe_with_a_relative_path_is_saved_when_the_call_gives_a_base() {
    let (_temp, root, engine) = world();
    let response = preview(&engine, Some(&root));
    assert_eq!(
        response.report.status,
        ReportStatus::Planned,
        "{:?}",
        response.report.error
    );
}

/// Checks that a relative path is still refused without a base.
#[test]
fn a_recipe_with_a_relative_path_is_refused_without_a_base() {
    let (_temp, _root, engine) = world();
    let response = preview(&engine, None);
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code(), ErrorCode::PathRelative);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
