// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/tests/admin_native_root.rs
// Responsibility:   Tests of the native interfaces of the administration commands against the real system, run with no program on the search path.
// Dependencies:     admin_support, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the native interfaces of the administration commands against the
//! real system.
//!
//! They change the system and need root, so they are `#[ignore]` and run by
//! the script `tools/ci/native-admin-vm.sh` on the disposable Debian machine.
//! The script starts the test binary with `PATH` pointing to an empty
//! directory: a command that still started a program would fail with
//! `E_EXTERNAL_MISSING`, so a passing test proves that the command used the
//! system call, netlink or D-Bus. The state is read from `/proc` and `/sys`
//! with the standard library only. The script creates the interface named by
//! `NURT_TEST_LINK` and the directory named by `NURT_TEST_MOUNT`.
#![cfg(target_os = "linux")]
// Test code asserts with unwrap, expect and panic.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
#![allow(
    clippy::indexing_slicing,
    reason = "tests index data whose shape they build or check; an index out of range fails the test"
)]
use nurt_contracts::error::ErrorCode;
use nurt_contracts::value::Value;
use nurt_sys::admin::clock::ClockCommand;
use nurt_sys::admin::network::{DnsSet, RouteChange};
use nurt_sys::admin::stages;

mod admin_support;

use admin_support::{args, context, run, text, word};

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("the script sets {name}"))
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// The administration command `name` of the catalog.
fn command(name: &str) -> std::sync::Arc<dyn nurt_contracts::stage::StageImpl> {
    stages()
        .into_iter()
        .find(|stage| stage.descriptor().command == name)
        .unwrap_or_else(|| panic!("the command {name} exists"))
}

fn run_command(name: &str, values: &[(&str, Value)]) {
    let stage = command(name);
    let effect = stage.as_effect().expect("an effect stage");
    run(effect, &args(name, values), &context());
}

struct Restore<F: FnMut()>(F);

impl<F: FnMut()> Drop for Restore<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

#[test]
#[ignore = "needs root on the disposable Debian machine"]
fn a_kernel_parameter_is_written_through_proc_sys() {
    let path = "/proc/sys/vm/swappiness";
    let original = read(path);
    let _restore = Restore(|| {
        std::fs::write(path, format!("{original}\n")).ok();
    });
    let wanted = if original == "33" { "34" } else { "33" };
    run_command(
        "sysctl.set",
        &[("key", text("vm.swappiness")), ("value", text(wanted))],
    );
    assert_eq!(read(path), wanted);
    run_command(
        "sysctl.set",
        &[("key", text("vm.swappiness")), ("value", text(&original))],
    );
    assert_eq!(read(path), original);
}

#[test]
#[ignore = "needs root on the disposable Debian machine"]
fn a_file_system_is_mounted_and_unmounted_through_system_calls() {
    let target = variable("NURT_TEST_MOUNT");
    let mounted = |table: &str| {
        table
            .lines()
            .any(|line| line.contains(&format!(" {target} ")))
    };
    let _restore = Restore(|| {
        std::process::Command::new("/bin/umount")
            .arg(&target)
            .output()
            .ok();
    });
    run_command(
        "mount",
        &[
            ("device", text("nurt_tmp")),
            ("target", text(&target)),
            ("type", text("tmpfs")),
            (
                "options",
                Value::List(vec![text("size=1m"), text("nosuid"), text("noexec")]),
            ),
        ],
    );
    let table = read("/proc/self/mountinfo");
    assert!(mounted(&table), "{table}");
    let line = table
        .lines()
        .find(|line| line.contains(&format!(" {target} ")))
        .expect("the mount line");
    assert!(line.contains("nosuid") && line.contains("noexec"), "{line}");
    assert!(line.contains("size=1024k"), "{line}");
    run_command("unmount", &[("target", text(&target))]);
    assert!(!mounted(&read("/proc/self/mountinfo")));
}

#[test]
#[ignore = "needs root on the disposable Debian machine"]
fn a_kernel_module_is_loaded_and_unloaded_through_system_calls() {
    let module = "dummy";
    let loaded = || {
        read("/proc/modules")
            .lines()
            .any(|line| line.split_whitespace().next() == Some(module))
    };
    if loaded() {
        return;
    }
    let _restore = Restore(|| {
        std::process::Command::new("/sbin/rmmod")
            .arg(module)
            .output()
            .ok();
    });
    run_command("modules.load", &[("name", text(module))]);
    assert!(loaded());
    run_command("modules.unload", &[("name", text(module))]);
    assert!(!loaded());
}

/// The destination `198.51.100.0` in `/proc/net/route`: the four bytes
/// `C6 33 64 00` read as a number of the little-endian machine.
const ROUTE_DESTINATION: &str = "006433C6";

/// The interface and the metric of the routes to the destination of the test
/// that `/proc/net/route` lists.
fn listed_routes() -> Vec<(String, String)> {
    read("/proc/net/route")
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            (fields.len() > 6 && fields[1] == ROUTE_DESTINATION)
                .then(|| (fields[0].to_owned(), fields[6].to_owned()))
        })
        .collect()
}

#[test]
#[ignore = "needs root and the interface that the script creates"]
fn a_route_is_added_and_removed_through_netlink() {
    let link = variable("NURT_TEST_LINK");
    let _restore = Restore(|| {
        std::process::Command::new("/sbin/ip")
            .args(["route", "del", "198.51.100.0/24"])
            .output()
            .ok();
    });
    run(
        &RouteChange::ADD,
        &args(
            "network.route_add",
            &[
                ("destination", text("198.51.100.0/24")),
                ("gateway", text("192.0.2.1")),
                ("interface", text(&link)),
                ("metric", Value::Int(321)),
            ],
        ),
        &context(),
    );
    assert_eq!(listed_routes(), [(link.clone(), "321".to_owned())]);
    run(
        &RouteChange::REMOVE,
        &args(
            "network.route_remove",
            &[("destination", text("198.51.100.0/24"))],
        ),
        &context(),
    );
    assert!(listed_routes().is_empty());
}

#[test]
#[ignore = "needs root and systemd-timedated on the disposable Debian machine"]
fn the_time_zone_and_network_time_are_changed_through_timedated() {
    let zone = read("/etc/timezone");
    let current = std::fs::read_link("/etc/localtime")
        .map(|target| target.to_string_lossy().into_owned())
        .unwrap_or_default();
    let _restore = Restore(|| {
        std::process::Command::new("/usr/bin/timedatectl")
            .args(["set-timezone", if zone.is_empty() { "UTC" } else { &zone }])
            .output()
            .ok();
    });
    let other = if current.ends_with("Pacific/Auckland") {
        "UTC"
    } else {
        "Pacific/Auckland"
    };
    run(
        &ClockCommand::TIMEZONE,
        &args("clock.timezone_set", &[("zone", text(other))]),
        &context(),
    );
    let linked = std::fs::read_link("/etc/localtime")
        .map(|target| target.to_string_lossy().into_owned())
        .unwrap_or_default();
    assert!(linked.ends_with(other), "{linked}");
    run(
        &ClockCommand::NTP,
        &args("clock.ntp", &[("state", word("off"))]),
        &context(),
    );
}

#[test]
#[ignore = "needs root and systemd-resolved on the disposable Debian machine"]
fn name_servers_are_set_through_resolved() {
    let link = variable("NURT_TEST_LINK");
    run(
        &DnsSet,
        &args(
            "network.dns_set",
            &[
                ("servers", Value::List(vec![text("192.0.2.53")])),
                ("interface", text(&link)),
            ],
        ),
        &context(),
    );
    let stage = DnsSet;
    let again = nurt_contracts::stage::EffectStage::plan(
        &stage,
        &args(
            "network.dns_set",
            &[
                ("servers", Value::List(vec![text("192.0.2.53")])),
                ("interface", text(&link)),
            ],
        ),
        admin_support::no_input(),
        &context(),
    )
    .expect("plan");
    assert!(again.changes.is_empty(), "the servers already hold");
    run(
        &DnsSet,
        &args(
            "network.dns_set",
            &[
                ("servers", Value::List(Vec::new())),
                ("interface", text(&link)),
            ],
        ),
        &context(),
    );
}

#[test]
#[ignore = "needs root and systemd-logind on the disposable Debian machine"]
fn a_shutdown_is_scheduled_and_cancelled_through_logind() {
    let scheduled = "/run/systemd/shutdown/scheduled";
    run_command(
        "power.shutdown",
        &[(
            "delay",
            Value::Duration(nurt_contracts::value::Duration::from_millis(1_200_000)),
        )],
    );
    assert!(std::path::Path::new(scheduled).exists());
    run_command("power.cancel", &[]);
    assert!(!std::path::Path::new(scheduled).exists());
}

#[test]
#[ignore = "needs root on the disposable Debian machine"]
fn a_missing_program_names_the_package_that_installs_it() {
    let stage = command("groups.create");
    let effect = stage.as_effect().expect("an effect stage");
    let error = nurt_contracts::stage::EffectStage::plan(
        effect,
        &args("groups.create", &[("name", text("nurt-test-grp"))]),
        admin_support::no_input(),
        &context(),
    )
    .expect_err("the programs are not on the search path");
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    assert!(!error.data().fix.is_empty(), "{error:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
