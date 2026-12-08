// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/admin/undo_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (undo_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_contracts::record::ChangeAction;

fn change(path: &str, before: Option<&str>, after: Option<&str>) -> Change {
    let mut change = Change::new(path.to_owned(), ChangeAction::State);
    change.before = before.map(str::to_owned);
    change.after = after.map(str::to_owned);
    change
}

fn marker(detail: &str) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.detail = Some(format!("{MARKER_PREFIX}{detail}"));
    entry
}

fn programs(undo: Option<Undo>) -> Vec<String> {
    match undo {
        Some(Undo::Programs(programs)) => programs,
        other => panic!("{other:?}"),
    }
}

#[test]
fn firewall_add_is_undone_by_remove_in_the_same_backend() {
    let undo = derive(
        "firewall.allow",
        &[change(
            "firewall:allow tcp 22 in any -",
            Some("absent"),
            Some("present"),
        )],
        &[marker("firewall:nftables:nurt")],
    );
    assert_eq!(
        programs(undo),
        [
            "firewall.remove \"22\" protocol: tcp direction: inbound action: allow backend: nftables table: \"nurt\""
        ]
    );
}

#[test]
fn firewall_remove_is_undone_by_the_verdict_of_the_rule() {
    let undo = derive(
        "firewall.remove",
        &[change(
            "firewall:deny udp 53 out 198.51.100.1 -",
            Some("present"),
            Some("absent"),
        )],
        &[marker("firewall:ufw:nurt")],
    );
    assert_eq!(
        programs(undo),
        [
            "firewall.deny \"53\" protocol: udp direction: outbound source: \"198.51.100.1\" backend: ufw"
        ]
    );
}

#[test]
fn routes_are_undone_by_the_opposite_command() {
    let state = "via=203.0.113.5 dev=eth0 metric=20";
    assert_eq!(
        programs(derive(
            "network.route_add",
            &[change("route:10.9.0.0/16", None, Some(state))],
            &[]
        )),
        [
            "network.route_remove \"10.9.0.0/16\" gateway: \"203.0.113.5\" interface: \"eth0\" metric: 20"
        ]
    );
    assert_eq!(
        programs(derive(
            "network.route_remove",
            &[change("route:10.9.0.0/16", Some(state), None)],
            &[]
        )),
        [
            "network.route_add \"10.9.0.0/16\" gateway: \"203.0.113.5\" interface: \"eth0\" metric: 20"
        ]
    );
}

#[test]
fn dns_clock_and_ntp_restore_the_previous_value() {
    assert_eq!(
        programs(derive(
            "network.dns_set",
            &[change(
                "dns:eth0",
                Some("servers=198.51.100.1;search=a.org"),
                Some("servers=1.1.1.1;search=a.org")
            )],
            &[],
        )),
        ["network.dns_set [\"198.51.100.1\"] search: [\"a.org\"] interface: \"eth0\""]
    );
    assert_eq!(
        programs(derive(
            "clock.timezone_set",
            &[change("clock:timezone", Some("Europe/Warsaw"), Some("UTC"))],
            &[]
        )),
        ["clock.timezone_set \"Europe/Warsaw\""]
    );
    assert_eq!(
        programs(derive(
            "clock.ntp",
            &[change("clock:ntp", Some("on"), Some("off"))],
            &[]
        )),
        ["clock.ntp state: on"]
    );
}

#[test]
fn setting_the_clock_is_irreversible() {
    assert!(matches!(
        derive(
            "clock.set",
            &[change("clock:time", None, Some("2026-11-21T09:12:00Z"))],
            &[]
        ),
        Some(Undo::Irreversible(_))
    ));
}

#[test]
fn cim_methods_with_an_opposite_are_undone() {
    let state = "namespace=root/cimv2;where=Name='Spooler'";
    assert_eq!(
        programs(derive(
            "windows.cim",
            &[change("cim:Win32_Service.StopService", None, Some(state))],
            &[],
        )),
        [
            "windows.cim \"Win32_Service\" where: \"Name='Spooler'\" namespace: \"root/cimv2\" invoke: \"StartService\""
        ]
    );
    assert!(matches!(
        derive(
            "windows.cim",
            &[change("cim:Win32_Process.Create", None, Some(state))],
            &[]
        ),
        Some(Undo::Irreversible(_))
    ));
    assert!(matches!(
        derive(
            "windows.cim",
            &[change(
                "cim:Win32_Service.StopService",
                None,
                Some("namespace=root/cimv2;where=")
            )],
            &[]
        ),
        Some(Undo::Irreversible(_))
    ));
}

#[test]
fn other_commands_are_not_handled() {
    assert_eq!(derive("start", &[], &[]), None);
    assert!(is_marker(&marker("clock.set")));
    assert!(!is_marker(&IrreversibleEntry::new(
        Irreversible::ExternalEffect
    )));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
