// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/powershell_process_links.rs
// Responsibility:   Tests of `New-Item -ItemType SymbolicLink`, `Wait-Process`, `Get-Content -Wait`, `ForEach-Object -Parallel` and `Set-Acl`.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of `New-Item -ItemType SymbolicLink`, `Wait-Process`,
//! `Get-Content -Wait`, `ForEach-Object -Parallel` and `Set-Acl`.

use nurt_contracts::error::Error;
use nurt_correct::powershell::{Mode, TranslateContext, translate_with};

/// Script mode without `base`.
fn script() -> TranslateContext<'static> {
    TranslateContext {
        mode: Mode::Script,
        ..TranslateContext::default()
    }
}

/// The text of the translation of one statement, or its error.
fn outcome(input: &str) -> Result<String, Error> {
    match translate_with(input, &script()) {
        Some(Ok(translation)) => Ok(translation.text()),
        Some(Err(error)) => Err(error),
        None => panic!("{input:?} is not a PowerShell habit"),
    }
}

#[test]
fn a_symbolic_link_is_created_with_its_target() {
    let text = outcome("New-Item -ItemType SymbolicLink -Path /srv/app/current -Value /srv/app/v2")
        .expect("a translation");
    assert!(text.starts_with("create \"/srv/app/current\""), "{text}");
    assert!(text.contains("type: link"), "{text}");
    assert!(text.contains("target: \"/srv/app/v2\""), "{text}");
    assert!(!text.contains("write"), "{text}");
}

#[test]
fn a_junction_is_created_with_its_target() {
    let text = outcome("New-Item -ItemType Junction -Path /srv/app/j -Value /srv/app/v2")
        .expect("a translation");
    assert!(text.contains("type: junction"), "{text}");
    assert!(text.contains("target: \"/srv/app/v2\""), "{text}");
}

#[test]
fn a_file_with_a_value_is_still_written() {
    let text = outcome("New-Item -ItemType File -Path /srv/app/a.txt -Value hello")
        .expect("a translation");
    assert!(text.starts_with("write \"/srv/app/a.txt\""), "{text}");
}

#[test]
fn waiting_for_a_named_process_gives_the_loop_as_the_fix() {
    let error = outcome("Wait-Process -Name nginx").expect_err("no translation");
    assert_eq!(error.problem.as_deref(), Some("wait_for_process"));
    assert_eq!(
        error.fix,
        ["while (processes name: \"nginx\" |> count) > 0 limit: 1h { sleep 1s }"]
    );
}

#[test]
fn waiting_for_a_process_identifier_names_the_loop() {
    let error = outcome("Wait-Process -Id 4132 -Timeout 30").expect_err("no translation");
    assert_eq!(error.problem.as_deref(), Some("wait_for_process"));
    assert!(
        error.message.contains("processes pid: N"),
        "{}",
        error.message
    );
}

#[test]
fn following_a_file_names_the_way_out() {
    let error = outcome("Get-Content /var/log/app.log -Tail 20 -Wait").expect_err("no translation");
    assert_eq!(error.problem.as_deref(), Some("follow_file"));
}

#[test]
fn a_parallel_loop_names_each_with_parallel() {
    let error = outcome(
        "Get-ChildItem /srv/app | ForEach-Object -Parallel { Remove-Item $_.FullName } -ThrottleLimit 4",
    )
    .expect_err("no translation");
    assert_eq!(error.problem.as_deref(), Some("parallel_loop"));
    assert!(error.message.contains("parallel: N"), "{}", error.message);
}

#[test]
fn an_access_control_object_names_the_attributes_of_each_system() {
    let error =
        outcome("Set-Acl -Path /srv/app/a.txt -AclObject $acl").expect_err("no translation");
    assert_eq!(error.problem.as_deref(), Some("acl_object"));
    assert!(
        error.message.contains("attributes acl:"),
        "{}",
        error.message
    );
    assert!(error.message.contains("readonly"), "{}", error.message);
}
