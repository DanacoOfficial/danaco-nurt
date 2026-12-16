// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/stage/tests/session.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (session).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::stage::ArgValue;

use super::*;
use crate::spawn::testing::{TestClock, TestHost};

fn ctx(state: &Path, session: Option<&str>) -> ExecCtx {
    let options = RequestOptions {
        session: session.map(str::to_owned),
        ..RequestOptions::default()
    };
    ExecCtx::builder(Arc::new(TestClock::new()), Arc::new(TestHost::current(&[])))
        .state_dir(state.to_path_buf())
        .options(Arc::new(options))
        .build()
}

fn call(ctx: &ExecCtx, items: Vec<(&str, Value)>) -> Result<Record> {
    let mut args = BoundArgs::new("session");
    for (name, value) in items {
        args.insert(name, ArgValue::Value(value), false);
    }
    let output = Session.execute(&args, StageInput::none(), ctx)?;
    let mut records = StageInput::from(output).into_records()?;
    Ok(records.next().unwrap().unwrap())
}

fn path(dir: &Path) -> Value {
    Value::Path(dir.to_string_lossy().into_owned())
}

fn env(items: &[(&str, Value)]) -> Value {
    Value::Map(
        items
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect(),
    )
}

#[test]
fn defaults_keep_the_form_of_the_results_and_reject_other_names_and_words() {
    let state = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path(), Some("s-1"));
    let record = call(
        &ctx,
        vec![(
            "defaults",
            env(&[
                ("verbosity", Value::Text("quiet".to_owned())),
                ("diff", Value::Text("stat".to_owned())),
            ]),
        )],
    )
    .unwrap();
    assert_eq!(record.get("changed"), Some(&Value::Bool(true)));
    assert_eq!(
        record.get("verbosity"),
        Some(&Value::Text("quiet".to_owned()))
    );
    let kept = session_state::load(state.path(), "s-1");
    assert_eq!(kept.output.verbosity.as_deref(), Some("quiet"));
    assert_eq!(kept.output.diff.as_deref(), Some("stat"));
    assert_eq!(kept.output.format, None);

    let removed = call(
        &ctx,
        vec![("defaults", env(&[("diff", Value::Text(String::new()))]))],
    )
    .unwrap();
    assert_eq!(removed.get("diff"), Some(&Value::Null));
    assert_eq!(
        session_state::load(state.path(), "s-1")
            .output
            .verbosity
            .as_deref(),
        Some("quiet")
    );

    let word = call(
        &ctx,
        vec![(
            "defaults",
            env(&[("verbosity", Value::Text("loud".to_owned()))]),
        )],
    )
    .unwrap_err();
    assert_eq!(word.code(), ErrorCode::InvalidValue);
    let name = call(
        &ctx,
        vec![("defaults", env(&[("limit", Value::Text("5".to_owned()))]))],
    )
    .unwrap_err();
    assert_eq!(name.code(), ErrorCode::InvalidValue);
}

#[test]
fn without_parameters_the_command_shows_the_state_and_changes_nothing() {
    let state = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path(), Some("s-1"));
    let shown = call(&ctx, Vec::new()).unwrap();
    assert_eq!(shown.get("changed"), Some(&Value::Bool(false)));
    assert_eq!(shown.get("base"), Some(&Value::Null));
    assert!(!session_state::path(state.path(), "s-1").exists());
}

#[test]
fn the_parameters_set_the_state_and_the_result_names_no_value() {
    let state = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let venv = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path(), Some("s-1"));
    let record = call(
        &ctx,
        vec![
            ("base", path(work.path())),
            ("venv", path(venv.path())),
            (
                "env",
                env(&[
                    ("TOKEN", Value::Text("s3cret".to_owned())),
                    ("GONE", Value::Text(String::new())),
                ]),
            ),
        ],
    )
    .unwrap();
    assert_eq!(record.get("changed"), Some(&Value::Bool(true)));
    assert_eq!(
        record.get("env_keys"),
        Some(&Value::List(vec![
            Value::Text("-GONE".to_owned()),
            Value::Text("TOKEN".to_owned()),
        ]))
    );
    assert!(!format!("{record:?}").contains("s3cret"));
    let kept = session_state::load(state.path(), "s-1");
    assert_eq!(kept.base.as_deref(), Some(work.path().to_str().unwrap()));
    assert_eq!(kept.venv.as_deref(), Some(venv.path().to_str().unwrap()));
    assert_eq!(kept.env["TOKEN"].as_deref(), Some("s3cret"));
    assert_eq!(kept.env["GONE"], None);
    let again = call(&ctx, Vec::new()).unwrap();
    assert_eq!(again.get("changed"), Some(&Value::Bool(false)));
    assert_eq!(again.get("base"), record.get("base"));
}

#[test]
fn a_later_call_adds_to_the_state_and_reset_clears_it() {
    let state = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path(), Some("s-1"));
    call(
        &ctx,
        vec![("env", env(&[("A", Value::Text("1".to_owned()))]))],
    )
    .unwrap();
    call(
        &ctx,
        vec![("env", env(&[("B", Value::Text("2".to_owned()))]))],
    )
    .unwrap();
    let kept = session_state::load(state.path(), "s-1");
    assert_eq!(kept.env.len(), 2);
    let cleared = call(&ctx, vec![("reset", Value::Bool(true))]).unwrap();
    assert_eq!(cleared.get("changed"), Some(&Value::Bool(true)));
    assert!(session_state::load(state.path(), "s-1").is_empty());
    assert!(!session_state::path(state.path(), "s-1").exists());
}

#[test]
fn the_state_of_a_session_does_not_reach_another_session() {
    let state = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    call(
        &ctx(state.path(), Some("s-1")),
        vec![("base", path(work.path()))],
    )
    .unwrap();
    let other = call(&ctx(state.path(), Some("s-2")), Vec::new()).unwrap();
    assert_eq!(other.get("base"), Some(&Value::Null));
}

#[test]
fn a_missing_session_directory_or_name_is_refused() {
    let state = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path(), Some("s-1"));
    let missing = state.path().join("missing");
    assert_eq!(
        call(&ctx, vec![("base", path(&missing))])
            .unwrap_err()
            .code(),
        ErrorCode::NotFound
    );
    assert_eq!(
        call(&ctx, vec![("venv", Value::Path("relative".to_owned()))])
            .unwrap_err()
            .code(),
        ErrorCode::PathRelative
    );
    assert_eq!(
        call(
            &ctx,
            vec![("env", env(&[("A=B", Value::Text("1".to_owned()))]))]
        )
        .unwrap_err()
        .code(),
        ErrorCode::InvalidValue
    );
    let no_session = self::ctx(state.path(), None);
    assert_eq!(
        call(&no_session, Vec::new()).unwrap_err().code(),
        ErrorCode::MissingParam
    );
}

#[test]
fn the_descriptor_makes_session_a_source_without_input() {
    let descriptor = Session.descriptor();
    assert_eq!(descriptor.command, "session");
    assert!(descriptor.source);
    assert_eq!(descriptor.input, InputKinds::None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
