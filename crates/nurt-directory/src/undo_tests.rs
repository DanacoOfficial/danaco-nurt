// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-directory/src/undo_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (undo_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::link::{Link, marker};
use crate::plan::{attributes_state, object_target};
use nurt_contracts::record::ChangeAction;

fn link() -> Link {
    Link {
        server: "dc1".to_owned(),
        tls: "ldaps".to_owned(),
        auth: "kerberos".to_owned(),
        bind_user: None,
        verify: true,
        base: None,
    }
}

fn markers(kind: &str) -> Vec<IrreversibleEntry> {
    vec![marker(kind, "directory:x", &link())]
}

fn change(target: &str, before: Option<&str>, after: Option<&str>) -> Change {
    let mut change = Change::new(target.to_owned(), ChangeAction::State);
    change.before = before.map(str::to_owned);
    change.after = after.map(str::to_owned);
    change
}

#[allow(clippy::panic, reason = "a test fails by panicking")]
fn programs(undo: Option<Undo>) -> Vec<String> {
    match undo {
        Some(Undo::Programs(programs)) => programs,
        other => panic!("expected programs, got {other:?}"),
    }
}

const TAIL: &str = " server: \"dc1\" tls: ldaps auth: kerberos";

#[test]
fn a_created_object_is_removed() {
    let changes = [change(&object_target("CN=a,DC=b"), None, Some("{}"))];
    let undo = derive("directory.create", &changes, &markers("directory.create"));
    assert_eq!(
        programs(undo),
        [format!("directory.remove \"CN=a,DC=b\"{TAIL}")]
    );
}

#[test]
fn a_modification_restores_values_name_and_container() {
    let before = attributes_state(
        "CN=Old,OU=A,DC=b",
        &[
            ("title".to_owned(), Some(vec!["Engineer".to_owned()])),
            ("mail".to_owned(), None),
        ],
    );
    let after = attributes_state(
        "CN=New,OU=B,DC=b",
        &[
            ("title".to_owned(), Some(vec!["Lead".to_owned()])),
            ("mail".to_owned(), Some(vec!["a@b".to_owned()])),
        ],
    );
    let changes = [change(
        &object_target("CN=Old,OU=A,DC=b"),
        Some(&before),
        Some(&after),
    )];
    let undo = derive("directory.modify", &changes, &markers("directory.modify"));
    assert_eq!(
        programs(undo),
        [format!(
            "directory.modify \"CN=New,OU=B,DC=b\" set: {{\"title\": [\"Engineer\"], \"mail\": null}} rename: \"Old\" move: \"OU=A,DC=b\"{TAIL}"
        )]
    );
}

#[test]
fn a_rename_alone_does_not_move_back() {
    let before = attributes_state("CN=Old,OU=A,DC=b", &[]);
    let after = attributes_state("CN=New,OU=A,DC=b", &[]);
    let changes = [change(
        "directory:CN=Old,OU=A,DC=b",
        Some(&before),
        Some(&after),
    )];
    let undo = derive("directory.modify", &changes, &markers("directory.modify"));
    assert_eq!(
        programs(undo),
        [format!(
            "directory.modify \"CN=New,OU=A,DC=b\" rename: \"Old\"{TAIL}"
        )]
    );
}

#[test]
fn membership_is_undone_by_the_opposite_action_per_group() {
    let changes = [
        change(
            "directory:CN=g,DC=b/member:CN=u1,DC=b",
            Some("absent"),
            Some("present"),
        ),
        change(
            "directory:CN=g,DC=b/member:CN=u2,DC=b",
            Some("absent"),
            Some("present"),
        ),
        change(
            "directory:CN=g,DC=b/member:CN=u3,DC=b",
            Some("present"),
            Some("absent"),
        ),
    ];
    let undo = derive("directory.member", &changes, &markers("directory.member"));
    assert_eq!(
        programs(undo),
        [
            format!(
                "directory.member \"CN=g,DC=b\" [\"CN=u1,DC=b\", \"CN=u2,DC=b\"] action: remove{TAIL}"
            ),
            format!("directory.member \"CN=g,DC=b\" [\"CN=u3,DC=b\"] action: add{TAIL}"),
        ]
    );
}

#[test]
fn an_account_is_switched_back_and_an_unlock_is_irreversible() {
    let changes = [change(
        "directory:CN=a,DC=b/account",
        Some("enabled"),
        Some("disabled"),
    )];
    let undo = derive("directory.account", &changes, &markers("directory.account"));
    assert_eq!(
        programs(undo),
        [format!(
            "directory.account \"CN=a,DC=b\" action: enable{TAIL}"
        )]
    );
    let unlock = [change(
        "directory:CN=a,DC=b/account",
        Some("locked"),
        Some("unlocked"),
    )];
    assert!(matches!(
        derive("directory.account", &unlock, &markers("directory.account")),
        Some(Undo::Irreversible(_))
    ));
}

#[test]
fn removal_and_password_are_irreversible_and_other_commands_are_not_ours() {
    assert!(matches!(
        derive("directory.remove", &[], &[]),
        Some(Undo::Irreversible(_))
    ));
    assert!(matches!(
        derive("directory.password", &[], &[]),
        Some(Undo::Irreversible(_))
    ));
    assert!(derive("directory.find", &[], &[]).is_none());
    assert!(derive("clock.set", &[], &[]).is_none());
    assert!(matches!(
        derive("directory.create", &[], &[]),
        Some(Undo::Irreversible(_))
    ));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
