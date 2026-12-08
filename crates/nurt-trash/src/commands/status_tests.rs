// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/commands/status_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (status_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::config::DurationSetting;
use nurt_contracts::value::Value;

use super::super::testing::{Env, call, read};
use super::*;

#[test]
fn reports_the_journal_volume_with_its_limits() {
    let env = Env::new();
    env.three_operations();
    let ctx = env.ctx(NAME);
    let listed = read(&Status, &call(NAME, &[]), &ctx).unwrap();
    assert_eq!(listed.len(), 1);
    let state = &listed[0];
    assert_eq!(
        state.get("volume"),
        Some(&Value::Path(nurt_testkit::paths::abs("/home")))
    );
    assert_eq!(state.get("active"), Some(&Value::Bool(true)));
    assert_eq!(state.get("entries"), Some(&Value::Int(3)));
    assert_eq!(state.get("oldest_id"), Some(&Value::Int(1)));
    let limits = state.get("limits").and_then(Value::as_list).unwrap();
    let names: Vec<_> = limits.iter().map(|limit| limit.get("name")).collect();
    let expected = ["steps", "age", "size"].map(|name| Value::Text(name.to_owned()));
    assert_eq!(names, expected.iter().map(Some).collect::<Vec<_>>());
    assert_eq!(
        limits[0].get("source"),
        Some(&Value::Text("default".to_owned()))
    );
}

#[test]
fn the_scope_all_accounts_needs_the_privilege_elevated() {
    let env = Env::new();
    env.three_operations();
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[("scope", Value::Enum("all_accounts".to_owned()))]);
    let error = read(&Status, &args, &ctx).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Privilege, "{error}");
}

#[test]
fn an_unknown_scope_is_an_invalid_value() {
    let env = Env::new();
    env.three_operations();
    let ctx = env.ctx(NAME);
    let args = call(NAME, &[("scope", Value::Enum("everyone".to_owned()))]);
    let error = read(&Status, &args, &ctx).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue, "{error}");
}

#[test]
fn the_scopes_session_and_account_count_the_entries_of_the_account() {
    let env = Env::new();
    env.three_operations();
    let ctx = env.ctx(NAME);
    for scope in ["account", "session"] {
        let args = call(NAME, &[("scope", Value::Enum(scope.to_owned()))]);
        let listed = read(&Status, &args, &ctx).unwrap();
        assert_eq!(listed[0].get("entries"), Some(&Value::Int(3)), "{scope}");
    }
}

#[test]
fn a_volume_without_entries_reports_an_empty_journal() {
    let env = Env::new();
    let ctx = env.ctx(NAME);
    let args = call(
        NAME,
        &[("volume", Value::Path(nurt_testkit::paths::abs("/srv")))],
    );
    let listed = read(&Status, &args, &ctx).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].get("volume"),
        Some(&Value::Path(nurt_testkit::paths::abs("/")))
    );
    assert_eq!(listed[0].get("active"), Some(&Value::Bool(true)));
    assert_eq!(listed[0].get("entries"), Some(&Value::Int(0)));
}

#[test]
fn limit_values_are_shown_in_their_natural_types() {
    assert_eq!(step_value(StepLimit::Limited(30)), Value::Int(30));
    assert_eq!(
        size_value("2gib".parse().unwrap()),
        Value::Size(Size::from_bytes(2 << 30))
    );
    assert_eq!(
        size_value(SizeLimit::Unlimited),
        Value::Enum("unlimited".to_owned())
    );
    assert_eq!(
        size_value("50%free".parse().unwrap()),
        Value::Text("50%free".to_owned())
    );
    assert_eq!(
        age_value(AgeLimit::Unlimited),
        Value::Enum("unlimited".to_owned())
    );
    assert_eq!(
        age_value("1d".parse().unwrap()),
        Value::Duration(value::Duration::from_millis(86_400_000))
    );
}

#[test]
fn only_session_limits_name_a_scope_and_a_raised_limit_names_the_floor() {
    let limit = |source: ConfigLevel, raised_to_floor: bool| {
        let sourced = Sourced {
            value: StepLimit::Limited(1),
            source,
            raised_to_floor,
        };
        journal_limit("steps", Value::Int(1), &sourced, None)
    };
    assert_eq!(limit(ConfigLevel::Builtin, false).source, "default");
    assert_eq!(limit(ConfigLevel::Builtin, false).scope, None);
    assert_eq!(
        limit(ConfigLevel::User, false).source,
        ConfigLevel::User.as_str()
    );
    assert_eq!(limit(ConfigLevel::User, false).scope, None);
    assert_eq!(
        limit(ConfigLevel::Runtime, false).scope.as_deref(),
        Some("session")
    );
    for level in [
        ConfigLevel::Builtin,
        ConfigLevel::System,
        ConfigLevel::Runtime,
    ] {
        assert_eq!(limit(level, true).source, "floor");
    }
}

#[test]
fn limits_name_their_level_and_floor() {
    let runtime = Sourced {
        value: StepLimit::Limited(5),
        source: ConfigLevel::Runtime,
        raised_to_floor: false,
    };
    let limit = journal_limit(
        "steps",
        step_value(runtime.value),
        &runtime,
        Some(Value::Int(10)),
    );
    assert_eq!(limit.source, "session");
    assert_eq!(limit.scope.as_deref(), Some("session"));
    assert_eq!(limit.floor, Some(Value::Int(10)));
    let raised = Sourced {
        raised_to_floor: true,
        ..runtime
    };
    assert_eq!(
        journal_limit("steps", Value::Int(10), &raised, None).source,
        "floor"
    );
    assert_eq!(
        step_value(StepLimit::Unlimited),
        Value::Enum("unlimited".to_owned())
    );
    assert_eq!(
        age_value(AgeLimit::Limited(DurationSetting::from_secs(60))),
        Value::Duration(value::Duration::from_millis(60_000))
    );
    assert_eq!(
        size_value("10%".parse().unwrap()),
        Value::Text("10%".to_owned())
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
