// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_accounts_archive
// Responsibility:   Tests of the LocalAccounts and Archive cmdlets.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `Microsoft.PowerShell.LocalAccounts` and
//! `Microsoft.PowerShell.Archive` cmdlets.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

#[path = "admin_harness/mod.rs"]
mod harness;

use harness::{Harness, arr, first_type, prop};
use nurt_ps_runtime::Platform;
use serde_json::json;

fn users() -> Harness {
    Harness::new().respond("accounts kind: user", "accounts_users.json")
}

fn groups() -> Harness {
    Harness::new().respond("accounts kind: group", "accounts_groups.json")
}

#[test]
fn get_local_user_lists_users() {
    let outcome = users().run("Get-LocalUser");
    assert_eq!(outcome.texts(), vec!["accounts kind: user"]);
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_local_user_shapes_a_user() {
    let outcome = users().run("Get-LocalUser");
    let user = &outcome.outputs[0];
    assert_eq!(prop(user, "Name"), "alice");
    assert_eq!(prop(user, "Enabled"), "true");
    assert_eq!(prop(user, "FullName"), "Alice Example");
    assert_eq!(prop(user, "Description"), "Test account");
    assert_eq!(prop(user, "SID"), "S-1-5-21-1-2-3-1001");
    assert_eq!(prop(user, "PrincipalSource"), "Local");
    assert_eq!(prop(user, "ObjectClass"), "User");
    assert_eq!(first_type(user), "Microsoft.PowerShell.Commands.LocalUser");
}

#[test]
fn get_local_user_reports_a_disabled_account() {
    let outcome = users().run("Get-LocalUser");
    assert_eq!(prop(&outcome.outputs[1], "Enabled"), "false");
}

#[test]
fn get_local_user_filters_by_name() {
    let outcome = users().text("Name", "b*").run("Get-LocalUser");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "Name"), "bob");
}

#[test]
fn get_local_user_filters_by_sid() {
    let outcome = users()
        .text("SID", "S-1-5-21-1-2-3-1002")
        .run("Get-LocalUser");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_local_user_reports_an_unknown_name() {
    let outcome = users().text("Name", "nobody").run("Get-LocalUser");
    assert_eq!(outcome.errors.len(), 1);
}

#[test]
fn get_local_user_works_on_linux() {
    let outcome = users().platform(Platform::Linux).run("Get-LocalUser");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_local_group_lists_groups() {
    let outcome = groups().run("Get-LocalGroup");
    assert_eq!(outcome.texts(), vec!["accounts kind: group"]);
    assert_eq!(prop(&outcome.outputs[0], "Name"), "Administrators");
    assert_eq!(prop(&outcome.outputs[0], "Description"), "Full access");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.PowerShell.Commands.LocalGroup"
    );
}

#[test]
fn get_local_group_filters_by_name() {
    let outcome = groups().text("Name", "Users").run("Get-LocalGroup");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn new_local_user_creates_the_account() {
    let outcome = Harness::new().text("Name", "carol").run("New-LocalUser");
    assert_eq!(outcome.program(), "accounts.create \"carol\"");
    assert_eq!(prop(&outcome.outputs[0], "Name"), "carol");
    assert_eq!(prop(&outcome.outputs[0], "Enabled"), "true");
}

#[test]
fn new_local_user_sets_the_full_name_and_password() {
    let outcome = Harness::new()
        .text("Name", "carol")
        .text("FullName", "Carol Example")
        .text("Password", "P@ss w0rd")
        .run("New-LocalUser");
    assert_eq!(
        outcome.program(),
        "accounts.create \"carol\" comment: \"Carol Example\"\naccounts.password \"carol\" \"P@ss w0rd\""
    );
}

#[test]
fn new_local_user_uses_the_description_without_a_full_name() {
    let outcome = Harness::new()
        .text("Name", "dave")
        .text("Description", "Service account")
        .run("New-LocalUser");
    assert_eq!(
        outcome.program(),
        "accounts.create \"dave\" comment: \"Service account\""
    );
}

#[test]
fn new_local_user_disabled_locks_the_account() {
    let outcome = Harness::new()
        .text("Name", "erin")
        .switch("Disabled")
        .run("New-LocalUser");
    assert_eq!(
        outcome.program(),
        "accounts.create \"erin\"\naccounts.modify \"erin\" lock: true"
    );
    assert_eq!(prop(&outcome.outputs[0], "Enabled"), "false");
}

#[test]
fn new_local_user_refuses_a_secure_string_it_cannot_read() {
    let outcome = Harness::new()
        .text("Name", "frank")
        .text("Password", "System.Security.SecureString")
        .run("New-LocalUser");
    assert!(outcome.result.is_err());
    assert!(outcome.programs.is_empty());
}

#[test]
fn new_local_user_under_what_if_runs_a_preview() {
    let outcome = Harness::new()
        .text("Name", "gina")
        .what_if()
        .run("New-LocalUser");
    assert!(outcome.programs[0].1);
    assert!(outcome.outputs.is_empty());
}

#[test]
fn set_local_user_changes_the_comment() {
    let outcome = Harness::new()
        .text("Name", "alice")
        .text("Description", "Admin")
        .run("Set-LocalUser");
    assert_eq!(
        outcome.program(),
        "accounts.modify \"alice\" comment: \"Admin\""
    );
}

#[test]
fn set_local_user_changes_comment_and_password() {
    let outcome = Harness::new()
        .text("Name", "alice")
        .text("FullName", "Alice A")
        .text("Password", "n3w")
        .run("Set-LocalUser");
    assert_eq!(
        outcome.program(),
        "accounts.modify \"alice\" comment: \"Alice A\"\naccounts.password \"alice\" \"n3w\""
    );
}

#[test]
fn set_local_user_without_changes_runs_nothing() {
    let outcome = Harness::new().text("Name", "alice").run("Set-LocalUser");
    assert!(outcome.programs.is_empty());
}

#[test]
fn remove_local_user_removes_by_name() {
    let outcome = Harness::new().text("Name", "alice").run("Remove-LocalUser");
    assert_eq!(outcome.program(), "accounts.remove \"alice\"");
    assert_eq!(
        outcome.asked,
        vec![("alice".to_owned(), "Remove-LocalUser".to_owned())]
    );
}

#[test]
fn remove_local_user_removes_every_name() {
    let outcome = Harness::new()
        .arg("Name", arr(&["a", "b"]))
        .run("Remove-LocalUser");
    assert_eq!(
        outcome.texts(),
        vec!["accounts.remove \"a\"", "accounts.remove \"b\""]
    );
}

#[test]
fn remove_local_user_accepts_an_object() {
    let found = users().run("Get-LocalUser");
    let outcome = Harness::new()
        .arg("InputObject", found.outputs[1].clone())
        .run("Remove-LocalUser");
    assert_eq!(outcome.program(), "accounts.remove \"bob\"");
}

#[test]
fn remove_local_user_needs_a_name() {
    let outcome = Harness::new().run("Remove-LocalUser");
    assert!(outcome.result.is_err());
}

#[test]
fn enable_local_user_unlocks() {
    let outcome = Harness::new().text("Name", "bob").run("Enable-LocalUser");
    assert_eq!(outcome.program(), "accounts.modify \"bob\" lock: false");
}

#[test]
fn disable_local_user_locks() {
    let outcome = Harness::new()
        .text("Name", "alice")
        .run("Disable-LocalUser");
    assert_eq!(outcome.program(), "accounts.modify \"alice\" lock: true");
}

#[test]
fn new_local_group_creates() {
    let outcome = Harness::new()
        .text("Name", "ops")
        .text("Description", "Operators")
        .run("New-LocalGroup");
    assert_eq!(outcome.program(), "groups.create \"ops\"");
    assert_eq!(prop(&outcome.outputs[0], "Name"), "ops");
    assert_eq!(prop(&outcome.outputs[0], "Description"), "Operators");
}

#[test]
fn remove_local_group_removes() {
    let outcome = Harness::new().text("Name", "ops").run("Remove-LocalGroup");
    assert_eq!(outcome.program(), "groups.remove \"ops\"");
}

#[test]
fn add_local_group_member_adds_one_member() {
    let outcome = Harness::new()
        .text("Group", "Administrators")
        .text("Member", "alice")
        .run("Add-LocalGroupMember");
    assert_eq!(
        outcome.program(),
        "groups.add_member \"Administrators\" \"alice\""
    );
}

#[test]
fn add_local_group_member_strips_the_domain() {
    let outcome = Harness::new()
        .text("Group", "Administrators")
        .text("Member", "WS01\\alice")
        .run("Add-LocalGroupMember");
    assert_eq!(
        outcome.program(),
        "groups.add_member \"Administrators\" \"alice\""
    );
}

#[test]
fn add_local_group_member_adds_several_members() {
    let outcome = Harness::new()
        .text("Group", "Users")
        .arg("Member", arr(&["a", "b"]))
        .run("Add-LocalGroupMember");
    assert_eq!(
        outcome.program(),
        "groups.add_member \"Users\" \"a\"\ngroups.add_member \"Users\" \"b\""
    );
}

#[test]
fn add_local_group_member_accepts_a_user_object() {
    let found = users().run("Get-LocalUser");
    let outcome = Harness::new()
        .text("Group", "Users")
        .arg("Member", found.outputs[0].clone())
        .run("Add-LocalGroupMember");
    assert_eq!(outcome.program(), "groups.add_member \"Users\" \"alice\"");
}

#[test]
fn remove_local_group_member_removes() {
    let outcome = Harness::new()
        .text("Group", "Users")
        .text("Member", "alice")
        .run("Remove-LocalGroupMember");
    assert_eq!(
        outcome.program(),
        "groups.remove_member \"Users\" \"alice\""
    );
}

#[test]
fn get_local_group_member_lists_members() {
    let outcome = Harness::new()
        .respond_with(
            "accounts",
            vec![json!({"name": "Administrators", "groups": ["alice", "bob"]})],
        )
        .text("Group", "Administrators")
        .run("Get-LocalGroupMember");
    assert_eq!(
        outcome.program(),
        "accounts kind: group name: \"Administrators\""
    );
    assert_eq!(outcome.outputs.len(), 2);
    assert_eq!(prop(&outcome.outputs[0], "Name"), "alice");
}

#[test]
fn get_local_group_member_filters_members() {
    let outcome = Harness::new()
        .respond_with(
            "accounts",
            vec![json!({"name": "Administrators", "groups": ["alice", "bob"]})],
        )
        .text("Group", "Administrators")
        .text("Member", "b*")
        .run("Get-LocalGroupMember");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn compress_archive_creates_an_archive_of_a_directory() {
    let outcome = Harness::new()
        .text("Path", "/srv/app/dist")
        .text("DestinationPath", "/srv/out/dist.zip")
        .run("Compress-Archive");
    assert_eq!(
        outcome.program(),
        "find \"/srv/app/dist\" |> archive.create \"/srv/out/dist.zip\" base: \"/srv/app\""
    );
    assert_eq!(
        outcome.asked[0],
        (
            "/srv/out/dist.zip".to_owned(),
            "Compress-Archive".to_owned()
        )
    );
}

#[test]
fn compress_archive_force_removes_the_old_archive_first() {
    let outcome = Harness::new()
        .text("Path", "/srv/app/dist")
        .text("DestinationPath", "/srv/out/dist.zip")
        .switch("Force")
        .run("Compress-Archive");
    assert_eq!(
        outcome.program(),
        "remove \"/srv/out/dist.zip\"\nfind \"/srv/app/dist\" |> archive.create \"/srv/out/dist.zip\" base: \"/srv/app\""
    );
}

#[test]
fn compress_archive_appends_the_zip_extension() {
    let outcome = Harness::new()
        .text("Path", "/srv/app/dist")
        .text("DestinationPath", "/srv/out/dist")
        .run("Compress-Archive");
    assert!(
        outcome
            .program()
            .contains("archive.create \"/srv/out/dist.zip\"")
    );
}

#[test]
fn compress_archive_keeps_another_extension() {
    let outcome = Harness::new()
        .text("Path", "/srv/app/dist")
        .text("DestinationPath", "/srv/out/dist.tar.gz")
        .run("Compress-Archive");
    assert!(
        outcome
            .program()
            .contains("archive.create \"/srv/out/dist.tar.gz\"")
    );
}

#[test]
fn compress_archive_maps_the_compression_levels() {
    for (name, level) in [("NoCompression", 0), ("Fastest", 1), ("Smallest", 9)] {
        let outcome = Harness::new()
            .text("Path", "/srv/a")
            .text("DestinationPath", "/srv/a.zip")
            .text("CompressionLevel", name)
            .run("Compress-Archive");
        assert!(
            outcome
                .program()
                .ends_with(&format!("base: \"/srv\" level: {level}")),
            "{name}"
        );
    }
}

#[test]
fn compress_archive_optimal_sets_no_level() {
    let outcome = Harness::new()
        .text("Path", "/srv/a")
        .text("DestinationPath", "/srv/a.zip")
        .text("CompressionLevel", "Optimal")
        .run("Compress-Archive");
    assert!(!outcome.program().contains("level"));
}

#[test]
fn compress_archive_update_is_not_implemented() {
    let outcome = Harness::new()
        .text("Path", "/srv/a")
        .text("DestinationPath", "/srv/a.zip")
        .switch("Update")
        .run("Compress-Archive");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("archive.update"));
}

#[test]
fn compress_archive_takes_one_path() {
    let outcome = Harness::new()
        .arg("Path", arr(&["/srv/a", "/srv/b"]))
        .text("DestinationPath", "/srv/a.zip")
        .run("Compress-Archive");
    assert!(outcome.result.is_err());
}

#[test]
fn compress_archive_of_a_file_in_the_root() {
    let outcome = Harness::new()
        .text("Path", "/data.txt")
        .text("DestinationPath", "/out.zip")
        .run("Compress-Archive");
    assert!(outcome.program().contains("base: \"/\""));
}

#[test]
fn compress_archive_under_what_if_runs_a_preview() {
    let outcome = Harness::new()
        .text("Path", "/srv/a")
        .text("DestinationPath", "/srv/a.zip")
        .what_if()
        .run("Compress-Archive");
    assert!(outcome.programs[0].1);
}

#[test]
fn expand_archive_extracts_into_a_directory() {
    let outcome = Harness::new()
        .text("Path", "/srv/dl/a.zip")
        .text("DestinationPath", "/srv/x")
        .run("Expand-Archive");
    assert_eq!(
        outcome.program(),
        "archive.extract \"/srv/dl/a.zip\" into: \"/srv/x\" on_conflict: error"
    );
}

#[test]
fn expand_archive_force_overwrites() {
    let outcome = Harness::new()
        .text("Path", "/srv/dl/a.zip")
        .text("DestinationPath", "/srv/x")
        .switch("Force")
        .run("Expand-Archive");
    assert!(outcome.program().ends_with("on_conflict: overwrite"));
}

#[test]
fn expand_archive_defaults_to_the_current_location() {
    let outcome = Harness::new()
        .text("Path", "/srv/dl/a.zip")
        .run("Expand-Archive");
    assert!(outcome.program().contains("into: \"/work\""));
}

#[test]
fn expand_archive_resolves_a_relative_path() {
    let outcome = Harness::new()
        .text("LiteralPath", "a.zip")
        .text("DestinationPath", "out")
        .run("Expand-Archive");
    let program = outcome.program();
    assert!(
        program.starts_with("archive.extract \"/work/a.zip\" into: \"/work/out\""),
        "{program}"
    );
}

#[test]
fn expand_archive_needs_a_path() {
    let outcome = Harness::new().run("Expand-Archive");
    assert!(outcome.result.is_err());
}

#[test]
fn archive_cmdlets_exist_on_every_system() {
    for platform in [Platform::Windows, Platform::Linux, Platform::MacOs] {
        let outcome = Harness::new()
            .platform(platform)
            .text("Path", "/srv/dl/a.zip")
            .text("DestinationPath", "/srv/x")
            .run("Expand-Archive");
        assert!(outcome.result.is_ok(), "{platform:?}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
