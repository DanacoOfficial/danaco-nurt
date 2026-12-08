// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/commands/limits_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (limits_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::value::{self, Value};

use super::super::testing::{Env, apply, call, plan};
use super::*;

#[test]
fn reports_the_limits_without_parameters() {
    let env = Env::new();
    env.three_operations();
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[]);
    let planned = plan(&Limits, &args, &ctx).unwrap();
    assert_eq!(planned.preview.len(), 1);
    let done = apply(&env, &Limits, &args, &ctx).unwrap();
    assert_eq!(done.records.len(), 1);
    assert_eq!(
        done.records[0].kind,
        nurt_contracts::value::RecordKind::JournalState
    );
    assert!(done.irreversible.is_empty());
}

#[test]
fn lowering_the_step_limit_spares_the_operations_of_a_session_that_has_not_ended() {
    let env = Env::new();
    env.three_operations();
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[("steps", Value::Int(1))]);
    let planned = plan(&Limits, &args, &ctx).unwrap();
    assert!(planned.irreversible.is_empty());
    let done = apply(&env, &Limits, &args, &ctx).unwrap();
    assert!(done.irreversible.is_empty());
    assert_eq!(env.available(), 3);
}

#[test]
fn lowering_the_step_limit_expires_the_oldest_entry() {
    let env = Env::new();
    env.three_operations_in(None);
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[("steps", Value::Int(2))]);

    let planned = plan(&Limits, &args, &ctx).unwrap();
    assert_eq!(planned.irreversible[0].count, Some(1));
    assert_eq!(env.available(), 3);

    let done = apply(&env, &Limits, &args, &ctx).unwrap();
    let after = done.records[0].get("after").unwrap();
    assert_eq!(after.get("applied"), Some(&Value::Bool(true)));
    assert_eq!(
        after.get("expiring"),
        Some(&Value::List(vec![Value::Int(1)]))
    );
    assert_eq!(
        done.irreversible[0].reason,
        Irreversible::TrashEntriesExpired
    );
    assert_eq!(env.available(), 2);
}

#[test]
fn session_scope_needs_a_session() {
    let env = Env::new();
    let ctx = env.ctx_with(NAME, |options| options.session = None);
    let args = call(NAME, &[("steps", Value::Int(5))]);
    let error = apply(&env, &Limits, &args, &ctx).err().unwrap();
    assert_eq!(error.code, ErrorCode::InvalidValue);
}

#[test]
fn reads_unlimited_and_text_forms_of_each_limit() {
    let word = || Value::Enum("unlimited".to_owned());
    let parsed = parse(&call(
        NAME,
        &[("steps", word()), ("age", word()), ("size", word())],
    ))
    .unwrap();
    assert_eq!(parsed.steps, Some(StepLimit::Unlimited));
    assert_eq!(parsed.age, Some(AgeLimit::Unlimited));
    assert_eq!(parsed.size, Some(SizeLimit::Unlimited));
    assert_eq!(parsed.scope, Scope::Session);
    assert!(parsed.sets_limits());

    let text = parse(&call(
        NAME,
        &[
            ("steps", Value::Text("100000".to_owned())),
            ("age", Value::Text("2h".to_owned())),
            ("volume", Value::Text("/mnt/zażółć".to_owned())),
        ],
    ))
    .unwrap();
    assert_eq!(text.steps, Some(StepLimit::Limited(100_000)));
    assert_eq!(text.age, Some("2h".parse().unwrap()));
    assert_eq!(text.volume.as_deref(), Some("/mnt/zażółć"));
    assert!(!parse(&call(NAME, &[])).unwrap().sets_limits());
}

#[test]
fn size_budgets_are_accepted_from_the_minimum_upwards() {
    let at_minimum = Value::Size(Size::from_bytes(SizeLimit::MIN_BYTES));
    let parsed = parse(&call(NAME, &[("size", at_minimum)])).unwrap();
    assert_eq!(
        parsed.size,
        Some(SizeLimit::Bytes(SizeSetting::from_bytes(
            SizeLimit::MIN_BYTES
        )))
    );
    let below = Value::Size(Size::from_bytes(SizeLimit::MIN_BYTES - 1));
    let error = parse(&call(NAME, &[("size", below)])).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
}

#[test]
fn rejects_mistyped_and_out_of_range_limits() {
    let invalid = [
        ("steps", Value::Int(100_001), ErrorCode::InvalidValue),
        ("steps", Value::Int(-1), ErrorCode::InvalidValue),
        ("steps", Value::Bool(true), ErrorCode::Type),
        (
            "age",
            Value::Duration(value::Duration::from_millis(-1)),
            ErrorCode::InvalidValue,
        ),
        (
            "age",
            Value::Duration(value::Duration::from_millis(9_999)),
            ErrorCode::InvalidValue,
        ),
        ("age", Value::Bool(true), ErrorCode::Type),
        ("size", Value::Bool(true), ErrorCode::Type),
        (
            "scope",
            Value::Enum("forever".to_owned()),
            ErrorCode::InvalidValue,
        ),
    ];
    for (name, given, code) in invalid {
        let error = parse(&call(NAME, &[(name, given.clone())])).unwrap_err();
        assert_eq!(error.code, code, "{name} {given:?}");
    }
}

#[test]
fn a_report_without_limits_needs_no_session_and_changes_nothing() {
    let env = Env::new();
    env.three_operations();
    let ctx = env.ctx_with(NAME, |options| options.session = None);
    let args = call(NAME, &[]);
    let done = apply(&env, &Limits, &args, &ctx).unwrap();
    assert_eq!(done.records.len(), 1);
    assert!(done.irreversible.is_empty());
    assert_eq!(env.available(), 3);
}

#[test]
fn a_preview_reports_the_entries_that_would_expire_and_changes_nothing() {
    let env = Env::new();
    env.three_operations_in(None);
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[("steps", Value::Int(1))]);
    let planned = plan(&Limits, &args, &ctx).unwrap();
    assert_eq!(planned.irreversible[0].count, Some(2));
    assert_eq!(
        planned.preview.len(),
        2,
        "the effect and the row of the call"
    );
    assert_eq!(env.available(), 3);
}

#[test]
fn a_call_that_sets_limits_adds_a_row_with_the_limits_and_the_scope() {
    let env = Env::new();
    env.three_operations_in(None);
    let ctx = env.ctx(NAME);
    let args = call(
        NAME,
        &[
            ("steps", Value::Int(1)),
            (
                "age",
                Value::Duration(value::Duration::from_millis(7_200_000)),
            ),
        ],
    );
    let done = apply(&env, &Limits, &args, &ctx).unwrap();
    assert_eq!(done.records.len(), 2);
    let row = &done.records[1];
    assert_eq!(row.kind, nurt_contracts::value::RecordKind::Row);
    assert_eq!(row.get("steps"), Some(&Value::Text("1".to_owned())));
    assert_eq!(row.get("age"), Some(&Value::Text("2h".to_owned())));
    assert_eq!(row.get("size"), None);
    assert_eq!(row.get("scope"), Some(&Value::Enum("session".to_owned())));
    assert_eq!(row.get("expiring"), Some(&Value::Int(2)));
    assert_eq!(row.get("applied"), Some(&Value::Bool(true)));
}

#[test]
fn rejects_values_out_of_range() {
    let invalid = [
        ("steps", Value::Int(0)),
        ("age", Value::Duration(value::Duration::from_millis(1000))),
        ("size", Value::Size(Size::from_bytes(1024))),
        ("size", Value::Text("95%".to_owned())),
        ("steps", Value::Enum("forever".to_owned())),
    ];
    for (name, value) in invalid {
        let error = parse(&call(NAME, &[(name, value)])).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue, "{name}");
    }
    let parsed = parse(&call(
        NAME,
        &[
            ("size", Value::Text("50%free".to_owned())),
            ("scope", Value::Enum("user".to_owned())),
        ],
    ))
    .unwrap();
    assert_eq!(parsed.size, Some("50%free".parse().unwrap()));
    assert_eq!(parsed.scope, Scope::User);
    assert!(parsed.sets_limits());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
