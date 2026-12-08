// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-directory/src/stages_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (stages_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::memory::MemoryDirectory;
use crate::model::Entry;
use nurt_contracts::stage::ArgValue;

const BASE: &str = "DC=corp,DC=example";

fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
    values
        .iter()
        .fold(BoundArgs::new(command), |args, (name, value)| {
            args.with(*name, ArgValue::Value(value.clone()), false)
        })
}

fn word(text: &str) -> Value {
    Value::Text(text.to_owned())
}

fn directory() -> MemoryDirectory {
    let mut dir = MemoryDirectory::new(BASE);
    dir.insert(Entry::new(format!("CN=Users,{BASE}")).with("objectClass", &["top", "container"]));
    dir.insert(
        Entry::new(format!("CN=Alice,CN=Users,{BASE}"))
            .with(
                "objectClass",
                &["top", "person", "organizationalPerson", "user"],
            )
            .with("sAMAccountName", &["alice"])
            .with("userAccountControl", &["512"]),
    );
    dir
}

#[test]
fn every_changing_command_plans_from_its_arguments() {
    let mut dir = directory();
    let create = args(CREATE, &[("kind", word("group")), ("name", word("ops"))]);
    let plan = plan_command(CREATE, &mut dir, &create, true).unwrap();
    assert_eq!(plan.operations.len(), 1);
    let account = args(
        ACCOUNT,
        &[("name", word("alice")), ("action", word("disable"))],
    );
    let plan = plan_command(ACCOUNT, &mut dir, &account, true).unwrap();
    assert_eq!(plan.states[0].after.as_deref(), Some("disabled"));
    let remove = args(REMOVE, &[("name", word("alice")), ("kind", word("user"))]);
    let plan = plan_command(REMOVE, &mut dir, &remove, true).unwrap();
    assert!(plan.irreversible.is_some());
    let error = plan_command("directory.find", &mut dir, &remove, true).unwrap_err();
    assert_eq!(error.code(), ErrorCode::StageFailed);
}

#[test]
fn a_password_command_refuses_a_plain_connection() {
    let mut dir = directory();
    let given = args(
        PASSWORD,
        &[("name", word("alice")), ("value", word("Correct-Horse-9"))],
    );
    let error = plan_command(PASSWORD, &mut dir, &given, false).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

#[test]
fn the_static_check_rejects_what_the_execution_would() {
    let bad_tls = args(
        CREATE,
        &[
            ("kind", word("user")),
            ("name", word("a")),
            ("tls", word("rot13")),
        ],
    );
    assert!(check_command(CREATE, &bad_tls).is_err());
    let missing = args(MEMBER, &[("group", word("ops"))]);
    assert!(check_command(MEMBER, &missing).is_err());
    let fine = args(ACCOUNT, &[("name", word("a")), ("action", word("enable"))]);
    assert!(check_command(ACCOUNT, &fine).is_ok());
}

#[test]
fn the_static_info_names_the_server() {
    let given = args(FIND, &[("server", word("dc1.corp.example"))]);
    let info = static_info(&given);
    assert_eq!(info.network[0].scheme, "ldaps");
    assert_eq!(info.network[0].host, "dc1.corp.example");
    assert!(static_info(&args(FIND, &[])).network.is_empty());
}

#[test]
fn the_effect_plan_names_changes_and_markers() {
    let mut dir = directory();
    let given = args(
        ACCOUNT,
        &[("name", word("alice")), ("action", word("disable"))],
    );
    let planned = plan_command(ACCOUNT, &mut dir, &given, true).unwrap();
    let mut settings = Settings::new("dc1");
    settings.bind_user = Some("u".to_owned());
    settings.bind_password = Some(crate::settings::Secret::new("p"));
    let effect = effect_plan(
        ACCOUNT,
        Prepared {
            settings,
            auth: Auth::Simple,
            plan: planned,
        },
    );
    assert_eq!(effect.changes.len(), 1);
    assert_eq!(effect.irreversible.len(), 1);
    assert!(crate::link::is_marker(&effect.irreversible[0]));
    assert!(!effect.preview.is_empty());
}

#[test]
fn an_unchanged_plan_has_a_note_and_no_marker() {
    let mut dir = directory();
    let given = args(
        ACCOUNT,
        &[("name", word("alice")), ("action", word("enable"))],
    );
    let planned = plan_command(ACCOUNT, &mut dir, &given, true).unwrap();
    let effect = effect_plan(
        ACCOUNT,
        Prepared {
            settings: Settings::new("dc1"),
            auth: Auth::Simple,
            plan: planned,
        },
    );
    assert!(effect.irreversible.is_empty());
    assert_eq!(effect.notable.len(), 1);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
