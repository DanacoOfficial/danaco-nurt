// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::admin_net_security
// Responsibility:   Tests of the NetSecurity cmdlets on the firewall.* commands.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `NetSecurity` cmdlets.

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

use harness::{Harness, arr, first_type, prop, unknown_command};
use nurt_ps_runtime::Platform;

fn rules() -> Harness {
    Harness::new().respond("firewall.rules", "firewall_rules.json")
}

#[test]
fn get_rules_reads_the_firewall() {
    let outcome = rules().run("Get-NetFirewallRule");
    assert_eq!(outcome.texts(), vec!["firewall.rules"]);
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn get_rules_names_the_cim_class() {
    let outcome = rules().run("Get-NetFirewallRule");
    assert_eq!(
        first_type(&outcome.outputs[0]),
        "Microsoft.Management.Infrastructure.CimInstance#root/standardcimv2/MSFT_NetFirewallRule"
    );
}

#[test]
fn get_rules_shapes_an_allow_rule() {
    let outcome = rules().run("Get-NetFirewallRule");
    let rule = &outcome.outputs[0];
    assert_eq!(prop(rule, "Name"), "web-in");
    assert_eq!(prop(rule, "DisplayName"), "Web in");
    assert_eq!(prop(rule, "Enabled"), "True");
    assert_eq!(prop(rule, "Direction"), "Inbound");
    assert_eq!(prop(rule, "Action"), "Allow");
    assert_eq!(prop(rule, "Profile"), "Public");
    assert_eq!(prop(rule, "Protocol"), "TCP");
    assert_eq!(prop(rule, "LocalPort"), "443");
    assert_eq!(prop(rule, "RemoteAddress"), "Any");
}

#[test]
fn get_rules_shapes_a_block_rule() {
    let outcome = rules().run("Get-NetFirewallRule");
    let rule = &outcome.outputs[1];
    assert_eq!(prop(rule, "Action"), "Block");
    assert_eq!(prop(rule, "Direction"), "Outbound");
    assert_eq!(prop(rule, "Profile"), "Private");
    assert_eq!(prop(rule, "RemoteAddress"), "198.51.100.0/24");
}

#[test]
fn get_rules_filters_by_name_wildcard() {
    let outcome = rules().text("Name", "web*").run("Get-NetFirewallRule");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_rules_filters_by_display_name() {
    let outcome = rules()
        .text("DisplayName", "DNS*")
        .run("Get-NetFirewallRule");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "Name"), "dns-out");
}

#[test]
fn get_rules_filters_by_direction() {
    let outcome = rules()
        .text("Direction", "Outbound")
        .run("Get-NetFirewallRule");
    assert_eq!(outcome.outputs.len(), 1);
}

#[test]
fn get_rules_filters_by_action() {
    let outcome = rules().text("Action", "Block").run("Get-NetFirewallRule");
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "Name"), "dns-out");
}

#[test]
fn get_rules_enabled_false_finds_nothing_and_asks_nothing() {
    let outcome = rules().text("Enabled", "False").run("Get-NetFirewallRule");
    assert!(outcome.outputs.is_empty());
    assert!(outcome.programs.is_empty());
}

#[test]
fn get_rules_reports_an_unknown_name() {
    let outcome = rules().text("Name", "nothing").run("Get-NetFirewallRule");
    assert!(outcome.outputs.is_empty());
    assert_eq!(outcome.errors.len(), 1);
}

#[test]
fn get_rules_works_on_linux() {
    let outcome = rules().platform(Platform::Linux).run("Get-NetFirewallRule");
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn new_rule_allows_a_port() {
    let outcome = Harness::new()
        .text("DisplayName", "Allow HTTPS")
        .text("Direction", "Inbound")
        .text("Action", "Allow")
        .text("Protocol", "TCP")
        .text("LocalPort", "443")
        .text("Profile", "Public")
        .run("New-NetFirewallRule");
    assert_eq!(
        outcome.program(),
        "firewall.allow 443 protocol: tcp direction: inbound zone: \"public\""
    );
    assert_eq!(outcome.outputs.len(), 1);
    assert_eq!(prop(&outcome.outputs[0], "DisplayName"), "Allow HTTPS");
}

#[test]
fn new_rule_blocks_a_port_from_a_network() {
    let outcome = Harness::new()
        .text("DisplayName", "Block SSH")
        .text("Action", "Block")
        .text("Protocol", "TCP")
        .text("LocalPort", "22")
        .text("RemoteAddress", "198.51.100.0/24")
        .run("New-NetFirewallRule");
    assert_eq!(
        outcome.program(),
        "firewall.deny 22 protocol: tcp direction: inbound source: \"198.51.100.0/24\""
    );
}

#[test]
fn new_rule_for_any_protocol_creates_tcp_and_udp() {
    let outcome = Harness::new()
        .text("DisplayName", "DNS")
        .text("Protocol", "Any")
        .text("LocalPort", "53")
        .run("New-NetFirewallRule");
    assert_eq!(
        outcome.program(),
        "firewall.allow 53 protocol: tcp direction: inbound\nfirewall.allow 53 protocol: udp direction: inbound"
    );
}

#[test]
fn new_rule_creates_one_rule_per_port() {
    let outcome = Harness::new()
        .text("DisplayName", "Web")
        .text("Protocol", "TCP")
        .arg("LocalPort", arr(&["80", "443"]))
        .run("New-NetFirewallRule");
    assert_eq!(
        outcome.program(),
        "firewall.allow 80 protocol: tcp direction: inbound\nfirewall.allow 443 protocol: tcp direction: inbound"
    );
    assert_eq!(outcome.outputs.len(), 2);
}

#[test]
fn new_rule_quotes_a_port_range() {
    let outcome = Harness::new()
        .text("DisplayName", "Range")
        .text("Protocol", "UDP")
        .text("LocalPort", "8000-8100")
        .text("Direction", "Outbound")
        .run("New-NetFirewallRule");
    assert_eq!(
        outcome.program(),
        "firewall.allow \"8000-8100\" protocol: udp direction: outbound"
    );
}

#[test]
fn new_rule_needs_a_port() {
    let outcome = Harness::new()
        .text("DisplayName", "NoPort")
        .run("New-NetFirewallRule");
    assert!(outcome.result.is_err());
    assert!(outcome.programs.is_empty());
}

#[test]
fn new_rule_refuses_a_disabled_rule() {
    let outcome = Harness::new()
        .text("DisplayName", "Off")
        .text("LocalPort", "80")
        .text("Enabled", "False")
        .run("New-NetFirewallRule");
    assert!(outcome.result.is_err());
}

#[test]
fn new_rule_refuses_a_protocol_without_a_counterpart() {
    let outcome = Harness::new()
        .text("DisplayName", "Ping")
        .text("Protocol", "ICMPv4")
        .text("LocalPort", "1")
        .run("New-NetFirewallRule");
    assert!(outcome.result.is_err());
    assert!(outcome.message().contains("icmpv4"));
}

#[test]
fn new_rule_under_what_if_runs_a_preview() {
    let outcome = Harness::new()
        .text("DisplayName", "Preview")
        .text("LocalPort", "8080")
        .what_if()
        .run("New-NetFirewallRule");
    assert_eq!(outcome.programs.len(), 1);
    assert!(outcome.programs[0].1);
    assert!(outcome.outputs.is_empty());
}

#[test]
fn new_rule_asks_with_the_display_name() {
    let outcome = Harness::new()
        .text("DisplayName", "Ask")
        .text("LocalPort", "8080")
        .run("New-NetFirewallRule");
    assert_eq!(
        outcome.asked,
        vec![("Ask".to_owned(), "New-NetFirewallRule".to_owned())]
    );
}

#[test]
fn remove_rule_by_name_reads_then_removes() {
    let outcome = rules().text("Name", "web-in").run("Remove-NetFirewallRule");
    assert_eq!(
        outcome.texts(),
        vec![
            "firewall.rules",
            "firewall.remove 443 protocol: tcp direction: inbound zone: \"public\" action: allow"
        ]
    );
    assert_eq!(
        outcome.asked,
        vec![("Web in".to_owned(), "Remove-NetFirewallRule".to_owned())]
    );
}

#[test]
fn remove_rule_by_display_name() {
    let outcome = rules()
        .text("DisplayName", "DNS out")
        .run("Remove-NetFirewallRule");
    assert_eq!(
        outcome.texts()[1],
        "firewall.remove 53 protocol: udp direction: outbound source: \"198.51.100.0/24\" zone: \"private\" action: deny"
    );
}

#[test]
fn remove_rule_removes_every_rule_of_a_wildcard_in_one_program() {
    let outcome = rules().text("Name", "*").run("Remove-NetFirewallRule");
    assert_eq!(outcome.programs.len(), 2);
    assert!(outcome.texts()[1].contains('\n'));
}

#[test]
fn remove_unknown_rule_reports_and_changes_nothing() {
    let outcome = rules().text("Name", "gone").run("Remove-NetFirewallRule");
    assert_eq!(outcome.texts(), vec!["firewall.rules"]);
    assert_eq!(outcome.errors.len(), 1);
}

#[test]
fn remove_rule_needs_a_selector() {
    let outcome = rules().run("Remove-NetFirewallRule");
    assert!(outcome.result.is_err());
}

#[test]
fn remove_rule_under_what_if_runs_a_preview() {
    let outcome = rules()
        .text("Name", "web-in")
        .what_if()
        .run("Remove-NetFirewallRule");
    assert!(outcome.programs[1].1);
}

#[test]
fn remove_rule_from_an_object_does_not_read_the_firewall() {
    let found = rules().run("Get-NetFirewallRule");
    let outcome = Harness::new()
        .arg("InputObject", found.outputs[0].clone())
        .run("Remove-NetFirewallRule");
    assert_eq!(
        outcome.texts(),
        vec!["firewall.remove 443 protocol: tcp direction: inbound zone: \"public\" action: allow"]
    );
}

#[test]
fn disable_rule_removes_it() {
    let outcome = rules()
        .text("Name", "web-in")
        .run("Disable-NetFirewallRule");
    assert_eq!(
        outcome.texts()[1],
        "firewall.remove 443 protocol: tcp direction: inbound zone: \"public\" action: allow"
    );
    assert_eq!(outcome.asked[0].1, "Disable-NetFirewallRule");
}

#[test]
fn enable_rule_creates_the_rule_that_is_not_listed() {
    let found = rules().run("Get-NetFirewallRule");
    let outcome = Harness::new()
        .respond_with("firewall.rules", Vec::new())
        .arg("InputObject", found.outputs[0].clone())
        .run("Enable-NetFirewallRule");
    assert_eq!(
        outcome.texts(),
        vec![
            "firewall.rules",
            "firewall.allow 443 protocol: tcp direction: inbound zone: \"public\""
        ]
    );
    assert_eq!(outcome.asked[0].1, "Enable-NetFirewallRule");
}

#[test]
fn enable_rule_creates_a_deny_rule_with_firewall_deny() {
    let found = rules().run("Get-NetFirewallRule");
    let outcome = Harness::new()
        .respond_with("firewall.rules", Vec::new())
        .arg("InputObject", found.outputs[1].clone())
        .run("Enable-NetFirewallRule");
    assert_eq!(
        outcome.texts()[1],
        "firewall.deny 53 protocol: udp direction: outbound source: \"198.51.100.0/24\" zone: \"private\""
    );
}

#[test]
fn enable_rule_that_exists_changes_nothing() {
    let found = rules().run("Get-NetFirewallRule");
    let outcome = rules()
        .arg("InputObject", found.outputs[0].clone())
        .run("Enable-NetFirewallRule");
    assert_eq!(outcome.texts(), vec!["firewall.rules"]);
    assert!(outcome.asked.is_empty());
}

#[test]
fn set_rule_removes_and_creates_in_one_program() {
    let outcome = rules()
        .text("Name", "web-in")
        .text("Action", "Block")
        .run("Set-NetFirewallRule");
    assert_eq!(outcome.programs.len(), 2);
    assert_eq!(
        outcome.texts()[1],
        "firewall.remove 443 protocol: tcp direction: inbound zone: \"public\" action: allow\nfirewall.deny 443 protocol: tcp direction: inbound zone: \"public\""
    );
}

#[test]
fn set_rule_changes_the_port() {
    let outcome = rules()
        .text("Name", "web-in")
        .text("LocalPort", "8443")
        .run("Set-NetFirewallRule");
    assert!(
        outcome.texts()[1]
            .ends_with("firewall.allow 8443 protocol: tcp direction: inbound zone: \"public\"")
    );
}

#[test]
fn set_rule_changes_the_profile() {
    let outcome = rules()
        .text("Name", "web-in")
        .text("Profile", "Private")
        .run("Set-NetFirewallRule");
    assert!(outcome.texts()[1].ends_with("zone: \"private\""));
}

#[test]
fn set_rule_enabled_false_only_removes() {
    let outcome = rules()
        .text("Name", "web-in")
        .text("Enabled", "False")
        .run("Set-NetFirewallRule");
    assert!(!outcome.texts()[1].contains('\n'));
    assert!(outcome.texts()[1].starts_with("firewall.remove"));
}

#[test]
fn set_rule_changes_the_source() {
    let outcome = rules()
        .text("Name", "web-in")
        .text("RemoteAddress", "203.0.113.0/24")
        .run("Set-NetFirewallRule");
    assert!(outcome.texts()[1].contains("source: \"203.0.113.0/24\""));
}

#[test]
fn set_rule_needs_a_selector() {
    let outcome = rules().text("Action", "Block").run("Set-NetFirewallRule");
    assert!(outcome.result.is_err());
}

#[test]
fn firewall_without_the_command_is_not_implemented() {
    let outcome = Harness::new()
        .fail("firewall.rules", unknown_command("firewall.rules"))
        .run("Get-NetFirewallRule");
    assert_eq!(outcome.code(), Some("E_NOT_IMPLEMENTED"));
    assert!(outcome.message().contains("firewall.rules"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
