// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_directory
// Responsibility:   Tests of the ActiveDirectory cmdlets on the directory.* commands.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `ActiveDirectory` cmdlets.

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

use harness::{Harness, arr, first_type, prop, table, unknown_command};
use nurt_ps_runtime::{Platform, PsTimeSpan, Value};
use serde_json::json;

fn user_records() -> Vec<serde_json::Value> {
    vec![
        json!({"properties": {
            "distinguishedName": "CN=John Smith,OU=Staff,DC=corp,DC=example",
            "userAccountControl": 512,
            "givenName": "John",
            "name": "John Smith",
            "objectClass": ["top", "person", "organizationalPerson", "user"],
            "objectGUID": "12345678-9abc-def0-1234-56789abcdef0",
            "sAMAccountName": "jsmith",
            "objectSid": "S-1-5-21-1-2-3-1105",
            "sn": "Smith",
            "userPrincipalName": "jsmith@corp.example",
            "mail": "jsmith@corp.example"
        }}),
        json!({"properties": {
            "distinguishedName": "CN=Ann Lee,OU=Staff,DC=corp,DC=example",
            "userAccountControl": 514,
            "givenName": "Ann",
            "name": "Ann Lee",
            "objectClass": ["top", "person", "organizationalPerson", "user"],
            "sAMAccountName": "alee",
            "sn": "Lee"
        }}),
    ]
}

fn users() -> Harness {
    Harness::new().respond_with("directory.find", user_records())
}

#[test]
fn get_ad_user_by_identity() {
    let outcome = users().text("Identity", "jsmith").run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find name: \"jsmith\" kind: user"
    );
}

#[test]
fn get_ad_user_returns_the_default_properties() {
    let outcome = users().text("Identity", "jsmith").run("Get-ADUser");
    let user = &outcome.outputs[0];
    assert_eq!(
        prop(user, "DistinguishedName"),
        "CN=John Smith,OU=Staff,DC=corp,DC=example"
    );
    assert_eq!(prop(user, "Enabled"), "true");
    assert_eq!(prop(user, "GivenName"), "John");
    assert_eq!(prop(user, "Name"), "John Smith");
    assert_eq!(prop(user, "ObjectClass"), "user");
    assert_eq!(
        prop(user, "ObjectGUID"),
        "12345678-9abc-def0-1234-56789abcdef0"
    );
    assert_eq!(prop(user, "SamAccountName"), "jsmith");
    assert_eq!(prop(user, "SID"), "S-1-5-21-1-2-3-1105");
    assert_eq!(prop(user, "Surname"), "Smith");
    assert_eq!(prop(user, "UserPrincipalName"), "jsmith@corp.example");
}

#[test]
fn get_ad_user_reports_a_disabled_account() {
    let outcome = users().text("Identity", "alee").run("Get-ADUser");
    assert_eq!(prop(&outcome.outputs[1], "Enabled"), "false");
}

#[test]
fn get_ad_user_type_names() {
    let outcome = users().text("Identity", "jsmith").run("Get-ADUser");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.ActiveDirectory.Management.ADUser"
    );
}

#[test]
fn get_ad_user_does_not_return_the_mail_unless_asked() {
    let outcome = users().text("Identity", "jsmith").run("Get-ADUser");
    assert_eq!(prop(&outcome.outputs[0], "mail"), "<missing>");
}

#[test]
fn get_ad_user_translates_the_filter() {
    let outcome = users()
        .text("Filter", "Name -like \"jo*\"")
        .run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user filter: \"(name=jo*)\""
    );
}

#[test]
fn get_ad_user_filter_with_enabled() {
    let outcome = users()
        .text("Filter", "Enabled -eq $true -and Surname -eq \"Smith\"")
        .run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user filter: \"(&(!(userAccountControl:1.2.840.113556.1.4.803:=2))(sn=Smith))\""
    );
}

#[test]
fn get_ad_user_filter_reads_a_variable_of_the_session() {
    let outcome = users()
        .variable("last", Value::from("Smith"))
        .text("Filter", "Surname -eq $last")
        .run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user filter: \"(sn=Smith)\""
    );
}

#[test]
fn get_ad_user_filter_reads_a_property_of_a_variable() {
    let person = table(vec![("Surname", Value::from("Lee"))]);
    let outcome = users()
        .variable("who", person)
        .text("Filter", "Surname -eq $who.Surname")
        .run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user filter: \"(sn=Lee)\""
    );
}

#[test]
fn get_ad_user_passes_an_ldap_filter_unchanged() {
    let outcome = users()
        .text("LDAPFilter", "(mail=*@corp.example)")
        .run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user filter: \"(mail=*@corp.example)\""
    );
}

#[test]
fn get_ad_user_rejects_a_bad_filter() {
    let outcome = users().text("Filter", "Name -foo a").run("Get-ADUser");
    assert!(outcome.result.is_err());
    assert!(outcome.message().contains("Error parsing query"));
    assert!(outcome.programs.is_empty());
}

#[test]
fn get_ad_user_needs_identity_or_filter() {
    let outcome = users().run("Get-ADUser");
    assert!(outcome.result.is_err());
}

#[test]
fn get_ad_user_search_base_and_scope() {
    let outcome = users()
        .text("Filter", "*")
        .text("SearchBase", "OU=Staff,DC=corp,DC=example")
        .text("SearchScope", "OneLevel")
        .run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user filter: \"(objectClass=*)\" search_scope: onelevel context: \"OU=Staff,DC=corp,DC=example\""
    );
}

#[test]
fn get_ad_user_server_and_credential() {
    let credential = table(vec![
        ("UserName", Value::from("admin")),
        ("Password", Value::from("pw")),
    ]);
    let outcome = users()
        .text("Identity", "jsmith")
        .text("Server", "dc1.corp.example")
        .arg("Credential", credential)
        .run("Get-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.find name: \"jsmith\" kind: user server: \"dc1.corp.example\" bind_user: \"admin\" bind_password: \"pw\""
    );
}

#[test]
fn get_ad_user_properties_extend_the_attributes() {
    let outcome = users()
        .text("Identity", "jsmith")
        .text("Properties", "EmailAddress")
        .run("Get-ADUser");
    assert!(outcome.program().contains("\"mail\"]"));
    assert_eq!(
        prop(&outcome.outputs[0], "EmailAddress"),
        "jsmith@corp.example"
    );
}

#[test]
fn get_ad_user_all_properties() {
    let outcome = users()
        .text("Identity", "jsmith")
        .text("Properties", "*")
        .run("Get-ADUser");
    assert!(outcome.program().ends_with("properties: [\"*\"]"));
    assert_eq!(prop(&outcome.outputs[0], "mail"), "jsmith@corp.example");
}

#[test]
fn get_ad_user_result_set_size() {
    let outcome = users()
        .text("Filter", "*")
        .arg("ResultSetSize", Value::Int32(1))
        .run("Get-ADUser");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_ad_user_accepts_a_user_object_as_identity() {
    let found = users().text("Identity", "jsmith").run("Get-ADUser");
    let outcome = users()
        .arg("Identity", found.outputs[0].clone())
        .run("Get-ADUser");
    assert!(
        outcome
            .program()
            .starts_with("directory.find name: \"CN=John Smith,OU=Staff,DC=corp,DC=example\"")
    );
}

#[test]
fn get_ad_user_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("directory.find", unknown_command("directory.find"))
        .text("Identity", "jsmith")
        .run("Get-ADUser");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("directory.find"));
}

#[test]
fn get_ad_user_works_on_linux() {
    let outcome = users()
        .platform(Platform::Linux)
        .text("Identity", "jsmith")
        .run("Get-ADUser");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_ad_group_shapes_a_group() {
    let groups = vec![json!({"properties": {
        "distinguishedName": "CN=Admins,OU=Groups,DC=corp",
        "groupType": -2147483646i64,
        "name": "Admins",
        "objectClass": ["top", "group"],
        "sAMAccountName": "Admins"
    }})];
    let outcome = Harness::new()
        .respond_with("directory.find", groups)
        .text("Identity", "Admins")
        .run("Get-ADGroup");
    assert_eq!(
        outcome.program(),
        "directory.find name: \"Admins\" kind: group"
    );
    let group = &outcome.outputs[0];
    assert_eq!(prop(group, "GroupCategory"), "Security");
    assert_eq!(prop(group, "GroupScope"), "Global");
    assert_eq!(prop(group, "ObjectClass"), "group");
    assert_eq!(
        first_type(group),
        "Microsoft.ActiveDirectory.Management.ADGroup"
    );
}

#[test]
fn get_ad_group_universal_distribution() {
    let groups = vec![
        json!({"properties": {"name": "Mail", "groupType": 8, "objectClass": ["top", "group"]}}),
    ];
    let outcome = Harness::new()
        .respond_with("directory.find", groups)
        .text("Filter", "*")
        .run("Get-ADGroup");
    assert_eq!(prop(&outcome.outputs[0], "GroupCategory"), "Distribution");
    assert_eq!(prop(&outcome.outputs[0], "GroupScope"), "Universal");
}

#[test]
fn get_ad_computer_shapes_a_computer() {
    let computers = vec![json!({"properties": {
        "name": "WS01",
        "dNSHostName": "ws01.corp.example",
        "userAccountControl": 4096,
        "objectClass": ["top", "person", "organizationalPerson", "user", "computer"],
        "sAMAccountName": "WS01$"
    }})];
    let outcome = Harness::new()
        .respond_with("directory.find", computers)
        .text("Filter", "Name -like \"WS*\"")
        .run("Get-ADComputer");
    assert_eq!(
        outcome.program(),
        "directory.find kind: computer filter: \"(name=WS*)\""
    );
    assert_eq!(
        prop(&outcome.outputs[0], "DNSHostName"),
        "ws01.corp.example"
    );
    assert_eq!(prop(&outcome.outputs[0], "Enabled"), "true");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.ActiveDirectory.Management.ADComputer"
    );
}

#[test]
fn get_ad_organizational_unit_uses_the_unit_kind() {
    let outcome = Harness::new()
        .respond_with("directory.find", vec![json!({"properties": {"name": "Staff", "objectClass": ["top", "organizationalUnit"]}})])
        .text("Filter", "*")
        .run("Get-ADOrganizationalUnit");
    assert_eq!(
        outcome.program(),
        "directory.find kind: unit filter: \"(objectClass=*)\""
    );
    assert_eq!(prop(&outcome.outputs[0], "Name"), "Staff");
}

#[test]
fn get_ad_group_member_lists_members() {
    let outcome = users().text("Identity", "Admins").run("Get-ADGroupMember");
    assert_eq!(
        outcome.program(),
        "directory.find kind: any members_of: \"Admins\""
    );
    assert_eq!(outcome.outputs.len(), 2);
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.ActiveDirectory.Management.ADPrincipal"
    );
}

#[test]
fn get_ad_group_member_recursive() {
    let outcome = users()
        .text("Identity", "Admins")
        .switch("Recursive")
        .run("Get-ADGroupMember");
    assert_eq!(
        outcome.program(),
        "directory.find kind: any members_of: \"Admins\" recursive: true"
    );
}

#[test]
fn new_ad_user_creates_with_attributes() {
    let outcome = Harness::new()
        .text("Name", "jdoe")
        .text("GivenName", "John")
        .text("Surname", "Doe")
        .text("Path", "OU=Staff,DC=corp")
        .text("AccountPassword", "pw")
        .arg("Enabled", Value::Bool(true))
        .run("New-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.create kind: user name: \"jdoe\" container: \"OU=Staff,DC=corp\" attributes: {\"givenName\": \"John\", \"sn\": \"Doe\"} password: \"pw\" enabled: true"
    );
    assert_eq!(
        outcome.asked,
        vec![("jdoe".to_owned(), "New-ADUser".to_owned())]
    );
}

#[test]
fn new_ad_user_other_attributes() {
    let outcome = Harness::new()
        .text("Name", "jdoe")
        .arg(
            "OtherAttributes",
            table(vec![("employeeNumber", Value::Int32(77))]),
        )
        .run("New-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.create kind: user name: \"jdoe\" attributes: {\"employeeNumber\": 77}"
    );
}

#[test]
fn new_ad_user_passthru_returns_the_user() {
    let outcome = Harness::new()
        .text("Name", "jdoe")
        .switch("PassThru")
        .run("New-ADUser");
    assert_eq!(prop(&outcome.outputs[0], "Name"), "jdoe");
}

#[test]
fn new_ad_user_under_what_if_is_a_preview() {
    let outcome = Harness::new()
        .text("Name", "jdoe")
        .what_if()
        .run("New-ADUser");
    assert!(outcome.programs[0].1);
}

#[test]
fn new_ad_user_needs_a_name() {
    let outcome = Harness::new().run("New-ADUser");
    assert!(outcome.result.is_err());
}

#[test]
fn set_ad_user_sets_attributes() {
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .text("Department", "IT")
        .text("EmailAddress", "j@corp.example")
        .run("Set-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.modify \"jsmith\" kind: user set: {\"mail\": \"j@corp.example\", \"department\": \"IT\"}"
    );
}

#[test]
fn set_ad_user_enabled_false_disables_in_the_same_call() {
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .text("Title", "Lead")
        .arg("Enabled", Value::Bool(false))
        .run("Set-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.modify \"jsmith\" kind: user set: {\"title\": \"Lead\"}\ndirectory.account \"jsmith\" action: disable kind: user"
    );
}

#[test]
fn set_ad_user_replace_add_remove_clear() {
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .arg("Replace", table(vec![("description", Value::from("x"))]))
        .arg(
            "Add",
            table(vec![("proxyAddresses", Value::from("smtp:a@b"))]),
        )
        .arg("Remove", table(vec![("otherTelephone", arr(&["1", "2"]))]))
        .text("Clear", "info")
        .run("Set-ADUser");
    assert_eq!(
        outcome.program(),
        "directory.modify \"jsmith\" kind: user set: {\"description\": \"x\", \"info\": null} add: {\"proxyAddresses\": \"smtp:a@b\"} remove: {\"otherTelephone\": [\"1\", \"2\"]}"
    );
}

#[test]
fn set_ad_user_without_changes_runs_nothing() {
    let outcome = Harness::new().text("Identity", "jsmith").run("Set-ADUser");
    assert!(outcome.programs.is_empty());
}

#[test]
fn set_ad_user_manager_uses_the_distinguished_name() {
    let boss = table(vec![("DistinguishedName", Value::from("CN=Boss,DC=corp"))]);
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .arg("Manager", boss)
        .run("Set-ADUser");
    assert!(
        outcome
            .program()
            .ends_with("set: {\"manager\": \"CN=Boss,DC=corp\"}")
    );
}

#[test]
fn remove_ad_user_removes() {
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .run("Remove-ADUser");
    assert_eq!(outcome.program(), "directory.remove \"jsmith\" kind: user");
    assert_eq!(
        outcome.asked,
        vec![("jsmith".to_owned(), "Remove-ADUser".to_owned())]
    );
}

#[test]
fn remove_ad_user_recursive() {
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .switch("Recursive")
        .run("Remove-ADUser");
    assert!(outcome.program().ends_with("recursive: true"));
}

#[test]
fn add_ad_group_member_adds() {
    let outcome = Harness::new()
        .text("Identity", "Admins")
        .arg("Members", arr(&["alice", "bob"]))
        .run("Add-ADGroupMember");
    assert_eq!(
        outcome.program(),
        "directory.member group: \"Admins\" members: [\"alice\", \"bob\"] action: add"
    );
}

#[test]
fn remove_ad_group_member_removes() {
    let outcome = Harness::new()
        .text("Identity", "Admins")
        .text("Members", "alice")
        .run("Remove-ADGroupMember");
    assert_eq!(
        outcome.program(),
        "directory.member group: \"Admins\" members: [\"alice\"] action: remove"
    );
}

#[test]
fn add_ad_group_member_accepts_user_objects() {
    let found = users().text("Identity", "jsmith").run("Get-ADUser");
    let outcome = Harness::new()
        .text("Identity", "Admins")
        .arg("Members", found.outputs[0].clone())
        .run("Add-ADGroupMember");
    assert!(
        outcome
            .program()
            .contains("members: [\"CN=John Smith,OU=Staff,DC=corp,DC=example\"]")
    );
}

#[test]
fn set_ad_account_password_resets() {
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .text("NewPassword", "N3w!")
        .run("Set-ADAccountPassword");
    assert_eq!(
        outcome.program(),
        "directory.password \"jsmith\" \"N3w!\" kind: any"
    );
}

#[test]
fn set_ad_account_password_needs_a_password() {
    let outcome = Harness::new()
        .text("Identity", "jsmith")
        .run("Set-ADAccountPassword");
    assert!(outcome.result.is_err());
}

#[test]
fn account_actions() {
    for (cmdlet, action) in [
        ("Unlock-ADAccount", "unlock"),
        ("Enable-ADAccount", "enable"),
        ("Disable-ADAccount", "disable"),
    ] {
        let outcome = Harness::new().text("Identity", "jsmith").run(cmdlet);
        assert_eq!(
            outcome.program(),
            format!("directory.account \"jsmith\" action: {action} kind: any"),
            "{cmdlet}"
        );
    }
}

#[test]
fn search_ad_account_locked_out() {
    let outcome = users().switch("LockedOut").run("Search-ADAccount");
    assert_eq!(outcome.program(), "directory.find kind: user state: locked");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn search_ad_account_disabled_computers() {
    let outcome = users()
        .switch("AccountDisabled")
        .switch("ComputersOnly")
        .run("Search-ADAccount");
    assert_eq!(
        outcome.program(),
        "directory.find kind: computer state: disabled"
    );
}

#[test]
fn search_ad_account_inactive_for_days() {
    let outcome = users()
        .switch("AccountInactive")
        .arg(
            "TimeSpan",
            Value::TimeSpan(PsTimeSpan::from_seconds(30 * 86_400)),
        )
        .run("Search-ADAccount");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user state: inactive inactive_days: 30"
    );
}

#[test]
fn search_ad_account_password_never_expires() {
    let outcome = users()
        .switch("PasswordNeverExpires")
        .run("Search-ADAccount");
    assert_eq!(
        outcome.program(),
        "directory.find kind: user filter: \"(userAccountControl:1.2.840.113556.1.4.803:=65536)\""
    );
}

#[test]
fn search_ad_account_runs_one_query_per_condition() {
    let outcome = users()
        .switch("LockedOut")
        .switch("PasswordExpired")
        .run("Search-ADAccount");
    assert_eq!(
        outcome.texts(),
        vec![
            "directory.find kind: user state: locked",
            "directory.find kind: user state: password_expired"
        ]
    );
}

#[test]
fn search_ad_account_needs_a_condition() {
    let outcome = users().run("Search-ADAccount");
    assert!(outcome.result.is_err());
}

#[test]
fn get_ad_domain_reads_the_domain() {
    let domain = vec![
        json!({"properties": {"name": "corp", "dnsRoot": "corp.example", "forest": "corp.example", "netBIOSName": "CORP"}}),
    ];
    let outcome = Harness::new()
        .respond_with("directory.domain", domain)
        .run("Get-ADDomain");
    assert_eq!(outcome.program(), "directory.domain");
    assert_eq!(prop(&outcome.outputs[0], "DNSRoot"), "corp.example");
    assert_eq!(prop(&outcome.outputs[0], "NetBIOSName"), "CORP");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.ActiveDirectory.Management.ADDomain"
    );
}

#[test]
fn get_ad_domain_by_identity_and_server() {
    let outcome = Harness::new()
        .text("Identity", "corp.example")
        .text("Server", "dc1")
        .run("Get-ADDomain");
    assert_eq!(
        outcome.program(),
        "directory.domain \"corp.example\" server: \"dc1\""
    );
}

#[test]
fn get_ad_forest_reads_the_forest() {
    let forest = vec![
        json!({"properties": {"name": "corp.example", "rootDomain": "corp.example", "domains": ["corp.example"]}}),
    ];
    let outcome = Harness::new()
        .respond_with("directory.forest", forest)
        .run("Get-ADForest");
    assert_eq!(outcome.program(), "directory.forest");
    assert_eq!(prop(&outcome.outputs[0], "RootDomain"), "corp.example");
}

#[test]
fn get_ad_forest_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("directory.forest", unknown_command("directory.forest"))
        .run("Get-ADForest");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("directory.forest"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
