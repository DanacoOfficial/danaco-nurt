// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::registry_tests
// Responsibility:   Tests of the `registry:` paths in the file commands, on a registry in memory.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `registry:` paths in the file commands, on a registry in
//! memory.

use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::record::ChangeAction;
use nurt_contracts::stage::{
    ArgValue, BoundArgs, EffectStage, ExecCtx, ReadStage, RecordStream, StageInput,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::host::TestHost;

use crate::commands::copy::Copy;
use crate::commands::find::Find;
use crate::commands::info::Info;
use crate::commands::list::List;
use crate::commands::move_entries::Move;
use crate::commands::read::Read;
use crate::commands::remove::Remove;
use crate::registry::testing::MemRegistry;

const KEY: &str = "registry:/HKCU/Software/Nurt";

/// Builds the arguments of the command for the tests.
fn call(command: &str, given: &[(&str, Value)]) -> BoundArgs {
    given
        .iter()
        .fold(BoundArgs::new(command), |args, (name, value)| {
            args.with(*name, ArgValue::Value(value.clone()), false)
        })
}

/// Creates a path value for the tests.
fn path(text: &str) -> Value {
    Value::Path(text.to_owned())
}

/// Creates a list of path values for the tests.
fn paths(texts: &[&str]) -> Value {
    Value::List(texts.iter().map(|text| path(text)).collect())
}

/// Creates the context of a Windows host for the tests.
fn windows() -> TestContext {
    TestContext::with_host(TestHost::windows())
}

/// Context that reaches a registry with `HKCU/Software/Nurt`, its value
/// `Mode`, and below it the key `Sub` with the value `Leaf`.
fn with_registry(test: &TestContext) -> ExecCtx {
    let registry = MemRegistry::new(
        &[
            "HKCU",
            "HKLM",
            "HKCU/Software",
            "HKCU/Software/Nurt",
            "HKCU/Software/Nurt/Sub",
        ],
        &[
            ("HKCU/Software/Nurt/Mode", "3"),
            ("HKCU/Software/Nurt/Sub/Leaf", "x"),
        ],
    );
    test.builder().extensions(registry.extensions()).build()
}

/// Runs the stage and returns its records for the tests.
fn records(stage: &dyn ReadStage, args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<Record>> {
    let output = stage.execute(args, StageInput::none(), ctx)?;
    StageInput::from(output).into_records()?.collect()
}

/// Returns the paths of the records for the tests.
fn paths_of(records: &[Record]) -> Vec<String> {
    records
        .iter()
        .map(|record| match record.get("path") {
            Some(Value::Path(text) | Value::Text(text)) => {
                let name = match record.get("name") {
                    Some(Value::Text(name)) if record.kind == RecordKind::RegistryValue => {
                        format!("/{name}")
                    }
                    _ => String::new(),
                };
                format!("{}{name}", text.as_str())
            }
            _ => String::new(),
        })
        .collect()
}

/// Covers the case: a host without a registry rejects registry paths.
#[test]
fn a_host_without_a_registry_rejects_registry_paths() {
    // A Linux host has no registry; the native host of a test on Windows has.
    let test = TestContext::with_host(nurt_testkit::host::TestHost::linux());
    let ctx = test.ctx();
    let read = Read::default();
    let stages: [(&dyn ReadStage, &str); 4] = [
        (&read, "read"),
        (&Info, "info"),
        (&List, "list"),
        (&Find, "find"),
    ];
    for (stage, command) in stages {
        let args = call(command, &[("path", path(KEY))]);
        let error = records(stage, &args, &ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::OsOnly);
    }
    let error = Remove
        .plan(
            &call("remove", &[("path", path(KEY))]),
            StageInput::none(),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::OsOnly);
}

/// Covers the case: a command without registry support names the commands that have it.
#[test]
fn a_command_without_registry_support_names_the_commands_that_have_it() {
    let test = windows();
    let ctx = test.ctx();
    let error = crate::common::path::resolve(&ctx, "registry:/HKCU/Software/Nurt").unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert!(error.message.contains("`list`"), "{}", error.message);
}

/// Covers the case: read returns the record of a value and refuses a key.
#[test]
fn read_returns_the_record_of_a_value_and_refuses_a_key() {
    let test = windows();
    let ctx = with_registry(&test);
    let value = format!("{KEY}/Mode");
    let found = records(
        &Read::default(),
        &call("read", &[("path", path(&value))]),
        &ctx,
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, RecordKind::RegistryValue);
    assert_eq!(found[0].get("value"), Some(&Value::Text("3".to_owned())));
    let error = records(
        &Read::default(),
        &call("read", &[("path", path(KEY))]),
        &ctx,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Io);
}

/// Covers the case: registry and file paths are not mixed.
#[test]
fn registry_and_file_paths_are_not_mixed() {
    let test = windows();
    let ctx = with_registry(&test);
    let given = call("read", &[("path", paths(&[KEY, "/data/a.txt"]))]);
    let error = records(&Read::default(), &given, &ctx).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

/// Covers the case: info describes keys and marks missing paths.
#[test]
fn info_describes_keys_and_marks_missing_paths() {
    let test = windows();
    let ctx = with_registry(&test);
    let missing = format!("{KEY}/Absent");
    let given = call("info", &[("path", paths(&[KEY, &missing]))]);
    let found = records(&Info, &given, &ctx).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].get("exists"), Some(&Value::Bool(true)));
    assert_eq!(found[1].get("exists"), Some(&Value::Bool(false)));
}

/// Covers the case: list shows keys before values to the requested depth.
#[test]
fn list_shows_keys_before_values_to_the_requested_depth() {
    let test = windows();
    let ctx = with_registry(&test);
    let shallow = records(&List, &call("list", &[("path", path(KEY))]), &ctx).unwrap();
    assert_eq!(shallow.len(), 2);
    assert_eq!(shallow[0].kind, RecordKind::Entry);
    assert_eq!(shallow[1].kind, RecordKind::RegistryValue);
    let deep = call("list", &[("path", path(KEY)), ("depth", Value::Int(2))]);
    assert_eq!(records(&List, &deep, &ctx).unwrap().len(), 3);
}

/// Covers the case: find selects values by name and includes the root for any type.
#[test]
fn find_selects_values_by_name_and_includes_the_root_for_any_type() {
    let test = windows();
    let ctx = with_registry(&test);
    let by_name = call(
        "find",
        &[
            ("path", path(KEY)),
            ("glob", Value::Glob("lea*".to_owned())),
        ],
    );
    let found = records(&Find, &by_name, &ctx).unwrap();
    assert_eq!(paths_of(&found), ["registry:/hkcu/software/nurt/sub/leaf"]);
    let any = call(
        "find",
        &[("path", path(KEY)), ("type", Value::Enum("any".to_owned()))],
    );
    let all = records(&Find, &any, &ctx).unwrap();
    assert_eq!(all.len(), 4, "the root, the subkey and two values");
}

/// Covers the case: remove declares one delete target for the outermost paths.
#[test]
fn remove_declares_one_delete_target_for_the_outermost_paths() {
    let test = windows();
    let ctx = with_registry(&test);
    let value = format!("{KEY}/Mode");
    let sub = format!("{KEY}/Sub");
    let plan = Remove
        .plan(
            &call("remove", &[("path", paths(&[&value, &sub, KEY]))]),
            StageInput::none(),
            &ctx,
        )
        .unwrap();
    assert_eq!(
        plan.changes.len(),
        1,
        "the key holds the value and the subkey"
    );
    assert_eq!(plan.changes[0].action, ChangeAction::Delete);
    assert_eq!(plan.changes[0].path.as_str(), KEY);
    assert_eq!(plan.changes[0].flags, Some(vec!["recursive".to_owned()]));

    let two = Remove
        .plan(
            &call("remove", &[("path", paths(&[&value, &sub]))]),
            StageInput::none(),
            &ctx,
        )
        .unwrap();
    assert_eq!(two.changes.len(), 2);
}

/// Covers the case: remove takes value records from the pipeline.
#[test]
fn remove_takes_value_records_from_the_pipeline() {
    let test = windows();
    let ctx = with_registry(&test);
    let value = Record::new(RecordKind::RegistryValue)
        .with("path", path(KEY))
        .with("name", Value::Text("Mode".to_owned()));
    let plan = Remove
        .plan(
            &call("remove", &[]),
            StageInput::records(RecordStream::from_records(vec![value])),
            &ctx,
        )
        .unwrap();
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, ChangeAction::Delete);
    assert_eq!(
        plan.changes[0].path.as_str(),
        "registry:/HKCU/Software/Nurt/Mode"
    );
}

/// Covers the case: a value record names its path with an escaped name or the default.
#[test]
fn a_value_record_names_its_path_with_an_escaped_name_or_the_default() {
    let record = |name: &str| {
        Record::new(RecordKind::RegistryValue)
            .with("path", path(KEY))
            .with("name", Value::Text(name.to_owned()))
    };
    let text = |name: &str| crate::registry::record_text(&record(name)).unwrap();
    assert_eq!(text(""), format!("{KEY}/(default)"));
    assert_eq!(text("a/b%"), format!("{KEY}/a%2Fb%25"));
}

/// Covers the case: remove skips missing paths and refuses root keys.
#[test]
fn remove_skips_missing_paths_and_refuses_root_keys() {
    let test = windows();
    let ctx = with_registry(&test);
    let missing = format!("{KEY}/Absent");
    let skipped = Remove
        .plan(
            &call("remove", &[("path", path(&missing))]),
            StageInput::none(),
            &ctx,
        )
        .unwrap();
    assert!(skipped.changes.is_empty());
    let strict = call(
        "remove",
        &[
            ("path", path(&missing)),
            ("on_missing", Value::Enum("error".to_owned())),
        ],
    );
    assert_eq!(
        Remove
            .plan(&strict, StageInput::none(), &ctx)
            .unwrap_err()
            .code(),
        ErrorCode::NotFound
    );
    let root = call("remove", &[("path", path("registry:/HKCU"))]);
    assert_eq!(
        Remove
            .plan(&root, StageInput::none(), &ctx)
            .unwrap_err()
            .code(),
        ErrorCode::Permission
    );
}

/// Covers the case: copy declares a created destination that names its source.
#[test]
fn copy_declares_a_created_destination_that_names_its_source() {
    let test = windows();
    let ctx = with_registry(&test);
    let copy = call(
        "copy",
        &[
            ("from", path(KEY)),
            ("to", path("registry:/HKCU/Software/Backup")),
        ],
    );
    let plan = Copy.plan(&copy, StageInput::none(), &ctx).unwrap();
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, ChangeAction::Create);
    assert_eq!(
        plan.changes[0].path.as_str(),
        "registry:/HKCU/Software/Backup"
    );
    assert_eq!(
        plan.changes[0].from.as_ref().map(|from| from.as_str()),
        Some(KEY)
    );
}

/// Covers the case: copy into a key keeps the name of the source.
#[test]
fn copy_into_a_key_keeps_the_name_of_the_source() {
    let test = windows();
    let ctx = with_registry(&test);
    let value = format!("{KEY}/Mode");
    let sub = format!("{KEY}/Sub");
    let copy = call(
        "copy",
        &[
            ("from", paths(&[&value, &sub])),
            ("into", path("registry:/HKCU/Software/Other")),
        ],
    );
    let plan = Copy.plan(&copy, StageInput::none(), &ctx).unwrap();
    let targets: Vec<&str> = plan
        .changes
        .iter()
        .map(|change| change.path.as_str())
        .collect();
    assert_eq!(
        targets,
        [
            "registry:/HKCU/Software/Other/Mode",
            "registry:/HKCU/Software/Other/Sub"
        ]
    );
}

/// Input of the stage form that `copy "<key>" to: "<key>"` is expanded to:
/// the `entry` record of `info "<key>"`.
fn entry_of(text: &str) -> StageInput<'static> {
    let record = Record::new(RecordKind::Entry).with("path", path(text));
    StageInput::records(RecordStream::from_records(vec![record]))
}

/// Covers the case: copy and move take registry sources from the input records.
#[test]
fn copy_and_move_take_registry_sources_from_the_input_records() {
    let test = windows();
    let ctx = with_registry(&test);
    for (command, stage) in [
        ("copy", &Copy as &dyn EffectStage),
        ("move", &Move as &dyn EffectStage),
    ] {
        let args = BoundArgs::new(command)
            .with("from", ArgValue::Absent, false)
            .with(
                "to",
                ArgValue::Value(path("registry:/HKCU/Software/Backup")),
                false,
            );
        let plan = stage.plan(&args, entry_of(KEY), &ctx).unwrap();
        let created: Vec<&str> = plan
            .changes
            .iter()
            .filter(|change| change.action == ChangeAction::Create)
            .map(|change| change.path.as_str())
            .collect();
        assert_eq!(created, ["registry:/HKCU/Software/Backup"], "{command}");
    }
}

/// Covers the case: a file record cannot be copied into the registry.
#[test]
fn a_file_record_cannot_be_copied_into_the_registry() {
    let test = windows();
    let ctx = with_registry(&test);
    let args = BoundArgs::new("copy").with(
        "to",
        ArgValue::Value(path("registry:/HKCU/Software/Backup")),
        false,
    );
    let error = Copy
        .plan(&args, entry_of("C:/data/a.txt"), &ctx)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

/// Covers the case: several sources need into and files do not mix with the registry.
#[test]
fn several_sources_need_into_and_files_do_not_mix_with_the_registry() {
    let test = windows();
    let ctx = with_registry(&test);
    let value = format!("{KEY}/Mode");
    let several = call(
        "copy",
        &[
            ("from", paths(&[&value, KEY])),
            ("to", path("registry:/HKCU/Software/Backup")),
        ],
    );
    assert_eq!(
        Copy.plan(&several, StageInput::none(), &ctx)
            .unwrap_err()
            .code(),
        ErrorCode::ParamConflict
    );
    let across = call("copy", &[("from", path(KEY)), ("to", path("/data/out"))]);
    assert_eq!(
        Copy.plan(&across, StageInput::none(), &ctx)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidValue
    );
}

/// Covers the case: move copies then removes the source in one plan.
#[test]
fn move_copies_then_removes_the_source_in_one_plan() {
    let test = windows();
    let ctx = with_registry(&test);
    let sub = format!("{KEY}/Sub");
    let moved = call(
        "move",
        &[
            ("from", path(&sub)),
            ("to", path("registry:/HKCU/Software/Moved")),
        ],
    );
    let plan = Move.plan(&moved, StageInput::none(), &ctx).unwrap();
    let actions: Vec<ChangeAction> = plan.changes.iter().map(|change| change.action).collect();
    assert_eq!(actions, [ChangeAction::Create, ChangeAction::Delete]);
    assert_eq!(plan.changes[1].path.as_str(), sub);

    let root = call(
        "move",
        &[
            ("from", path("registry:/HKCU")),
            ("to", path("registry:/HKLM/Copy")),
        ],
    );
    assert_eq!(
        Move.plan(&root, StageInput::none(), &ctx)
            .unwrap_err()
            .code(),
        ErrorCode::Permission
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
