// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native_tests
// Responsibility:   Tests of the native interfaces of the administration commands and of their fallback to the programs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the native interfaces of the administration commands and of their
//! fallback to the programs of the system.
//!
//! The native interface is the in-memory [`FakeNative`]: a command that it
//! serves runs no program, a command that it makes unavailable runs the
//! program and leaves the note `native_fallback`, and a command that it
//! refuses ends with the error of the missing rights without a second try
//! through the program.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report failures by panicking"
)]

use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::Notable;
use nurt_contracts::stage::EffectStage;

use super::clock::{ClockCommand, set_calls};
use super::mounts::MountState;
use super::native::{MountRequest, NativeOp, PowerRequest};
use super::network::{DnsSet, Route, RouteChange};
use super::sys::{Call, CtxSys, Sys, run_ok};
use super::testing::{
    FakeNative, FakeProcess, NativeMode, RecordingTx, args, ctx, ctx_with_native, input, text,
    texts,
};
use super::testsys::{FakeSys, WithNative};
use super::{System, Tool, plan};

/// Checks that the planned calls were written for the tests.
fn written(sys: &WithNative<'_>, planned: &super::Plan) {
    for call in &planned.calls {
        run_ok(sys, call).unwrap();
    }
}

/// Covers the case: a kernel parameter is written through the native interface.
#[test]
fn a_kernel_parameter_is_written_through_the_native_interface() {
    let fake = FakeSys::linux();
    let native = FakeNative::new(NativeMode::Serving);
    let sys = WithNative::new(&fake, native.as_ref());
    let request = args(
        "sysctl.set",
        &[("key", text("vm.swappiness")), ("value", text("10"))],
    );
    let planned = plan(&sys, &request).unwrap();
    assert_eq!(
        planned.calls[0].native,
        Some(NativeOp::SysctlWrite {
            key: "vm.swappiness".to_owned(),
            value: "10".to_owned()
        })
    );
    written(&sys, &planned);
    assert_eq!(
        native.sysctl.lock().unwrap().get("vm.swappiness").cloned(),
        Some("10".to_owned())
    );
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
    assert!(sys.notes().is_empty());
}

/// Covers the case: the program runs and the report says so when the interface is not there.
#[test]
fn the_program_runs_and_the_report_says_so_when_the_interface_is_not_there() {
    let fake = FakeSys::linux();
    let native = FakeNative::new(NativeMode::Unavailable);
    let sys = WithNative::new(&fake, native.as_ref());
    let request = args(
        "sysctl.set",
        &[("key", text("vm.swappiness")), ("value", text("10"))],
    );
    let planned = plan(&sys, &request).unwrap();
    written(&sys, &planned);
    assert_eq!(
        fake.calls(),
        ["sysctl -n vm.swappiness", "sysctl -w vm.swappiness=10"]
    );
    assert_eq!(fake.snapshot().sysctl["vm.swappiness"], "10");
    let notes = sys.notes();
    assert_eq!(notes.len(), 2, "{notes:?}");
    for note in &notes {
        assert_eq!(note.code, Notable::NativeFallback);
        assert_eq!(note.path.as_deref(), Some("sysctl:vm.swappiness"));
        assert!(
            note.detail
                .as_deref()
                .is_some_and(|detail| detail.starts_with("fallback: program")),
            "{note:?}"
        );
    }
}

/// Covers the case: a refusal of the interface is an error and no program runs.
#[test]
fn a_refusal_of_the_interface_is_an_error_and_no_program_runs() {
    let fake = FakeSys::linux();
    let native = FakeNative::new(NativeMode::Denied);
    let sys = WithNative::new(&fake, native.as_ref());
    let request = args(
        "sysctl.set",
        &[("key", text("vm.swappiness")), ("value", text("10"))],
    );
    let planned = plan(&sys, &request).unwrap();
    let error = run_ok(&sys, &planned.calls[0]).expect_err("a refusal");
    assert_eq!(error.code(), ErrorCode::Permission);
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
    assert!(sys.notes().is_empty());
}

/// Covers the case: an unknown kernel parameter is not found through the interface.
#[test]
fn an_unknown_kernel_parameter_is_not_found_through_the_interface() {
    let fake = FakeSys::linux();
    let native = FakeNative::new(NativeMode::Serving);
    let sys = WithNative::new(&fake, native.as_ref());
    let request = args(
        "sysctl.set",
        &[("key", text("no.such")), ("value", text("1"))],
    );
    let error = plan(&sys, &request).expect_err("an error");
    assert_eq!(error.code(), ErrorCode::NotFound);
}

/// Covers the case: mounts are read and changed through the native interface.
#[test]
fn mounts_are_read_and_changed_through_the_native_interface() {
    let fake = FakeSys::linux();
    let native = FakeNative::new(NativeMode::Serving);
    native.mounts.lock().unwrap().insert(
        "/srv".to_owned(),
        MountState {
            device: "/dev/sdb1".to_owned(),
            fstype: "xfs".to_owned(),
            options: vec!["rw".to_owned()],
            persistent: false,
        },
    );
    let sys = WithNative::new(&fake, native.as_ref());
    let same = args(
        "mount",
        &[("device", text("/dev/sdb1")), ("target", text("/srv"))],
    );
    assert!(plan(&sys, &same).unwrap().unchanged.is_some());
    let other = args(
        "mount",
        &[("device", text("/dev/sdc1")), ("target", text("/srv"))],
    );
    assert_eq!(
        plan(&sys, &other).expect_err("in use").code(),
        ErrorCode::InUse
    );

    let fresh = args(
        "mount",
        &[
            ("device", text("/dev/sdc1")),
            ("target", text("/mnt/new")),
            ("type", text("ext4")),
            ("options", texts(&["ro", "noatime"])),
        ],
    );
    let planned = plan(&sys, &fresh).unwrap();
    assert_eq!(
        planned.calls[0].native,
        Some(NativeOp::Mount(MountRequest {
            source: "/dev/sdc1".to_owned(),
            target: "/mnt/new".to_owned(),
            fstype: "ext4".to_owned(),
            options: vec!["ro".to_owned(), "noatime".to_owned()],
        }))
    );
    written(&sys, &planned);
    assert!(native.mounts.lock().unwrap().contains_key("/mnt/new"));

    let gone = args("unmount", &[("target", text("/srv"))]);
    let planned = plan(&sys, &gone).unwrap();
    assert_eq!(
        planned.calls[0].native,
        Some(NativeOp::Unmount {
            target: "/srv".to_owned()
        })
    );
    written(&sys, &planned);
    assert!(!native.mounts.lock().unwrap().contains_key("/srv"));
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
}

/// Covers the case: kernel modules are loaded and unloaded through the native interface.
#[test]
fn kernel_modules_are_loaded_and_unloaded_through_the_native_interface() {
    let fake = FakeSys::linux();
    let native = FakeNative::new(NativeMode::Serving);
    let sys = WithNative::new(&fake, native.as_ref());
    let present = args("modules.load", &[("name", text("loop"))]);
    assert!(plan(&sys, &present).unwrap().unchanged.is_some());
    let load = args(
        "modules.load",
        &[
            ("name", text("dummy")),
            ("params", texts(&["numdummies=1"])),
        ],
    );
    let planned = plan(&sys, &load).unwrap();
    assert_eq!(
        planned.calls[0].native,
        Some(NativeOp::ModuleLoad {
            name: "dummy".to_owned(),
            params: vec!["numdummies=1".to_owned()]
        })
    );
    written(&sys, &planned);
    assert!(native.modules.lock().unwrap().contains("dummy"));
    let unload = args("modules.unload", &[("name", text("dummy"))]);
    let planned = plan(&sys, &unload).unwrap();
    assert_eq!(
        planned.calls[0].native,
        Some(NativeOp::ModuleUnload {
            name: "dummy".to_owned()
        })
    );
    written(&sys, &planned);
    assert!(!native.modules.lock().unwrap().contains("dummy"));
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
}

/// Covers the case: restart shutdown and cancel carry their native operation.
#[test]
fn restart_shutdown_and_cancel_carry_their_native_operation() {
    let fake = FakeSys::linux();
    fake.set_file("/run/systemd/shutdown/scheduled", "MODE=reboot\n");
    let native = FakeNative::new(NativeMode::Serving);
    let sys = WithNative::new(&fake, native.as_ref());
    let now = plan(&sys, &args("power.shutdown", &[])).unwrap();
    assert_eq!(
        now.calls[0].native,
        Some(NativeOp::Power(PowerRequest {
            reboot: false,
            minutes: None,
            message: None
        }))
    );
    let cancel = plan(&sys, &args("power.cancel", &[])).unwrap();
    assert_eq!(cancel.calls[0].native, Some(NativeOp::PowerCancel));
    written(&sys, &cancel);
    assert_eq!(native.operations(), [NativeOp::PowerCancel]);
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
}

/// Covers the case: a missing program is reported with the package that holds it.
#[test]
fn a_missing_program_is_reported_with_the_package_that_holds_it() {
    let process = FakeProcess::new();
    process.without("useradd");
    let context = ctx(System::Linux, &process);
    let error = CtxSys::new(&context)
        .run(&Call::new("useradd", ["alice"]))
        .expect_err("a missing program");
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    assert!(error.data().message.contains("`useradd`"), "{error:?}");
    assert!(!error.data().fix.is_empty(), "{error:?}");
    let other = Tool::from_ctx(&context).unwrap();
    process.without("parted");
    let error = other
        .run(&super::Call::new("parted", &["-l"]))
        .expect_err("a missing program");
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    assert!(!error.data().fix.is_empty(), "{error:?}");
}

/// Builds a route that is present for the tests.
fn present_route() -> Route {
    Route {
        destination: "10.20.0.0/16".to_owned(),
        gateway: Some("203.0.113.9".to_owned()),
        interface: None,
        metric: None,
    }
}

/// Builds the arguments of a route request for the tests.
fn route_request() -> nurt_contracts::stage::BoundArgs {
    args(
        "network.route_add",
        &[
            ("destination", text("10.20.0.0/16")),
            ("gateway", text("203.0.113.9")),
        ],
    )
}

/// Covers the case: a route is added through netlink and no program runs.
#[test]
fn a_route_is_added_through_netlink_and_no_program_runs() {
    let process = FakeProcess::new();
    let native = FakeNative::new(NativeMode::Serving);
    let context = ctx_with_native(&process, native.clone());
    let request = route_request();
    let plan = RouteChange::ADD.plan(&request, input(), &context).unwrap();
    assert_eq!(plan.changes[0].before, None);
    let mut tx = RecordingTx::default();
    let outcome = RouteChange::ADD
        .apply(&request, plan, &mut tx, &context)
        .unwrap();
    assert_eq!(
        outcome.changes[0].after.as_deref(),
        Some("via=203.0.113.9 dev=- metric=-")
    );
    assert_eq!(native.operations(), [NativeOp::RouteAdd(present_route())]);
    assert!(process.lines().is_empty(), "{:?}", process.lines());
    assert!(context.take_notes().is_empty());
}

/// Covers the case: an existing route is found through netlink.
#[test]
fn an_existing_route_is_found_through_netlink() {
    let process = FakeProcess::new();
    let native = FakeNative::new(NativeMode::Serving);
    let context = ctx_with_native(&process, native);
    let request = args(
        "network.route_add",
        &[
            ("destination", text("default")),
            ("gateway", text("203.0.113.1")),
        ],
    );
    let plan = RouteChange::ADD.plan(&request, input(), &context).unwrap();
    assert!(plan.changes.is_empty());
    assert_eq!(plan.notable.len(), 1);
}

/// Covers the case: a route is added by ip when netlink is not there.
#[test]
fn a_route_is_added_by_ip_when_netlink_is_not_there() {
    let process = FakeProcess::new();
    process.reply("ip -j route show", "[]");
    let native = FakeNative::new(NativeMode::Unavailable);
    let context = ctx_with_native(&process, native);
    let request = route_request();
    let plan = RouteChange::ADD.plan(&request, input(), &context).unwrap();
    let mut tx = RecordingTx::default();
    RouteChange::ADD
        .apply(&request, plan, &mut tx, &context)
        .unwrap();
    assert_eq!(
        process.lines().last().unwrap(),
        "ip route add 10.20.0.0/16 via 203.0.113.9"
    );
    let notes = context.take_notes();
    assert!(!notes.is_empty());
    assert!(
        notes
            .iter()
            .all(|note| note.code == Notable::NativeFallback)
    );
    assert!(
        notes
            .iter()
            .any(|note| note.path.as_deref() == Some("route:10.20.0.0/16"))
    );
}

/// Covers the case: a route change that the system refuses asks for rights.
#[test]
fn a_route_change_that_the_system_refuses_asks_for_rights() {
    let process = FakeProcess::new();
    let native = FakeNative::new(NativeMode::Denied);
    let context = ctx_with_native(&process, native);
    let request = route_request();
    let plan = RouteChange::ADD.plan(&request, input(), &context).unwrap();
    let mut tx = RecordingTx::default();
    let error = RouteChange::ADD
        .apply(&request, plan, &mut tx, &context)
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::Privilege);
    assert!(process.lines().is_empty(), "{:?}", process.lines());
}

/// Covers the case: the time zone and network time are changed through timedated.
#[test]
fn the_time_zone_and_network_time_are_changed_through_timedated() {
    let process = FakeProcess::new();
    let native = FakeNative::new(NativeMode::Serving);
    let context = ctx_with_native(&process, native.clone());
    let zone = args("clock.timezone_set", &[("zone", text("UTC"))]);
    let plan = ClockCommand::TIMEZONE
        .plan(&zone, input(), &context)
        .unwrap();
    assert_eq!(plan.changes[0].before.as_deref(), Some("Europe/Warsaw"));
    let mut tx = RecordingTx::default();
    ClockCommand::TIMEZONE
        .apply(&zone, plan, &mut tx, &context)
        .unwrap();
    let ntp = args("clock.ntp", &[("state", text("off"))]);
    let plan = ClockCommand::NTP.plan(&ntp, input(), &context).unwrap();
    assert_eq!(plan.changes[0].before.as_deref(), Some("on"));
    ClockCommand::NTP
        .apply(&ntp, plan, &mut tx, &context)
        .unwrap();
    assert_eq!(
        native.operations(),
        [
            NativeOp::TimezoneSet("UTC".to_owned()),
            NativeOp::NtpSet(false)
        ]
    );
    assert_eq!(*native.timezone.lock().unwrap(), "UTC");
    assert!(!*native.ntp.lock().unwrap());
    assert!(process.lines().is_empty(), "{:?}", process.lines());
}

/// Covers the case: the clock is set by the native call with date as the fallback.
#[test]
fn the_clock_is_set_by_the_native_call_with_date_as_the_fallback() {
    let calls = set_calls(System::Linux, "2026-11-21T09:12:05Z");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].line(), "date -u -s 2026-11-21 09:12:05");
    assert_eq!(
        calls[0].native,
        Some(NativeOp::ClockSet("2026-11-21T09:12:05Z".to_owned()))
    );
    assert!(
        set_calls(System::Macos, "2026-11-21T09:12:05Z")[0]
            .native
            .is_none()
    );
}

/// Covers the case: dns is changed through resolved and no program runs.
#[test]
fn dns_is_changed_through_resolved_and_no_program_runs() {
    let process = FakeProcess::new();
    let native = FakeNative::new(NativeMode::Serving);
    let context = ctx_with_native(&process, native.clone());
    let request = args(
        "network.dns_set",
        &[
            ("servers", texts(&["9.9.9.9"])),
            ("interface", text("eth0")),
        ],
    );
    let plan = DnsSet.plan(&request, input(), &context).unwrap();
    assert_eq!(
        plan.changes[0].after.as_deref(),
        Some("servers=9.9.9.9;search=")
    );
    let mut tx = RecordingTx::default();
    DnsSet.apply(&request, plan, &mut tx, &context).unwrap();
    assert_eq!(
        native.operations(),
        [NativeOp::DnsServers {
            interface: "eth0".to_owned(),
            servers: vec!["9.9.9.9".to_owned()]
        }]
    );
    assert_eq!(native.dns.lock().unwrap().servers, ["9.9.9.9"]);
    assert!(process.lines().is_empty(), "{:?}", process.lines());
}

/// Covers the case: dns is changed by resolvectl when resolved is not on the bus.
#[test]
fn dns_is_changed_by_resolvectl_when_resolved_is_not_on_the_bus() {
    let process = FakeProcess::new();
    process.reply("resolvectl dns eth0", "Link 2 (eth0): \n");
    process.reply("resolvectl domain eth0", "Link 2 (eth0): \n");
    let native = FakeNative::new(NativeMode::Unavailable);
    let context = ctx_with_native(&process, native);
    let request = args(
        "network.dns_set",
        &[
            ("servers", texts(&["9.9.9.9"])),
            ("interface", text("eth0")),
        ],
    );
    let plan = DnsSet.plan(&request, input(), &context).unwrap();
    let mut tx = RecordingTx::default();
    DnsSet.apply(&request, plan, &mut tx, &context).unwrap();
    assert!(
        process
            .lines()
            .contains(&"resolvectl dns eth0 9.9.9.9".to_owned()),
        "{:?}",
        process.lines()
    );
    assert!(
        context
            .take_notes()
            .iter()
            .all(|note| note.code == Notable::NativeFallback)
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
