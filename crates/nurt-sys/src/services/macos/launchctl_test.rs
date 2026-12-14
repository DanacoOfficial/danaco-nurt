// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::services::macos::launchctl::tests
// Responsibility:   Tests of the parsers of the output of `launchctl print` and `launchctl print-disabled` on recorded outputs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-09
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the parsers of the output of `launchctl print` and
//! `launchctl print-disabled` on recorded outputs.

use super::*;

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/system/launchctl/",
            $name
        ))
    };
}

/// Returns the listed service with the label `label`; the test fails when it is absent.
fn row(listing: &DomainListing, label: &str) -> ListedService {
    listing
        .services
        .as_ref()
        .unwrap()
        .iter()
        .find(|service| service.label == label)
        .unwrap()
        .clone()
}

/// Reads the services section of recorded `launchctl print` domain outputs.
#[test]
fn launchd_parse_print_domain_services_section() {
    let fixtures = [
        fixture!("print-system-macos13.txt"),
        fixture!("print-system-macos14.txt"),
        fixture!("print-system-macos15.txt"),
    ];
    for text in fixtures {
        let listing = parse_domain(text);
        assert_eq!(listing.skipped, 0);
        assert_eq!(listing.services.as_ref().unwrap().len(), 4);
        let running = row(&listing, "com.openssh.sshd");
        assert_eq!(running.pid, Some(412));
        assert_eq!(
            listed_state(&running),
            (ServiceState::Running, STATE_RUNNING)
        );
        let idle = row(&listing, "org.example.backup");
        assert_eq!(idle.pid, None);
        assert_eq!(idle.last_exit, LastExit::Never);
        assert_eq!(listed_state(&idle).0, ServiceState::Stopped);
        let failed = row(&listing, "org.example.agentd");
        assert_eq!(failed.last_exit, LastExit::Code(78));
        assert_eq!(listed_state(&failed).0, ServiceState::Failed);
        let killed = row(&listing, "com.apple.example.killed");
        assert_eq!(killed.last_exit, LastExit::Signal("9".to_owned()));
        assert_eq!(listed_state(&killed).0, ServiceState::Stopped);
    }
    let disabled = parse_disabled(fixture!("print-system-macos13.txt"));
    assert_eq!(disabled.get("com.apple.ftpd"), Some(&true));
}

/// Reads the overrides of `launchctl print-disabled`.
#[test]
fn launchd_parse_print_disabled_overrides() {
    let overrides = parse_disabled(fixture!("print-disabled-system.txt"));
    assert_eq!(overrides.get("org.example.backup"), Some(&true));
    assert_eq!(overrides.get("com.openssh.sshd"), Some(&false));
    assert_eq!(overrides.get("org.example.legacy"), Some(&true));
    assert_eq!(overrides.get("org.example.unknown"), None);
    assert!(parse_disabled("").is_empty());
}

/// Reads the state, the process identifier and the last exit code of one service.
#[test]
fn launchd_parse_print_service_state_pid_exit_code() {
    let running = parse_service(fixture!("print-service-running.txt"));
    assert_eq!(running.state_raw.as_deref(), Some(STATE_RUNNING));
    assert_eq!(running.pid, Some(412));
    assert_eq!(running.last_exit, LastExit::Never);
    assert_eq!(
        running.path.as_deref(),
        Some("/System/Library/LaunchDaemons/ssh.plist")
    );
    assert_eq!(
        running.program.as_deref(),
        Some("/usr/libexec/sshd-keygen-wrapper")
    );
    assert_eq!(
        map_state(STATE_RUNNING, &running.last_exit),
        ServiceState::Running
    );

    let failed = parse_service(fixture!("print-service-failed.txt"));
    assert_eq!(failed.pid, None);
    assert_eq!(failed.last_exit, LastExit::Code(78));
    assert_eq!(failed.last_exit.describe().as_deref(), Some("78"));
    assert_eq!(
        map_state(failed.state_raw.as_deref().unwrap(), &failed.last_exit),
        ServiceState::Failed
    );

    let stopped = parse_service(fixture!("print-service-signal.txt"));
    assert_eq!(
        stopped.last_exit,
        LastExit::Signal("Terminated: 15".to_owned())
    );
    assert_eq!(
        map_state(stopped.state_raw.as_deref().unwrap(), &stopped.last_exit),
        ServiceState::Stopped
    );
}

/// Maps the pending and unknown launchd states to service states.
#[test]
fn launchd_map_state_pending_and_unknown_states() {
    assert_eq!(
        map_state("spawn scheduled", &LastExit::Never),
        ServiceState::Starting
    );
    assert_eq!(
        map_state("waiting", &LastExit::Never),
        ServiceState::Starting
    );
    assert_eq!(map_state("exited", &LastExit::Never), ServiceState::Unknown);
    assert_eq!(LastExit::Never.describe(), None);
    assert_eq!(
        LastExit::Other("?".to_owned()).describe().as_deref(),
        Some("?")
    );
}

/// Tolerates stray braces, quoted labels and rows that cannot be read.
#[test]
fn launchd_parse_tolerates_stray_braces_quoted_labels_and_unreadable_rows() {
    let overrides = parse_disabled(
        "}\ndisabled services = {\n\t\"org.example.a\" => disabled\n\t\"org.example.b\" => enabled\n\t\"org.example.c\" => later\n\tnot a pair\n}\n}\n",
    );
    assert_eq!(overrides.len(), 2);
    assert_eq!(overrides.get("org.example.a"), Some(&true));
    assert_eq!(overrides.get("org.example.b"), Some(&false));

    let listing = parse_domain(
        "}\nsystem = {\n\tservices = {\n\t\t-5 0 org.example.negative\n\t\t   7   -9   org.example.signal\n\t\t   0   -   org.example.zero\n\t}\n}\n}\n",
    );
    assert_eq!(listing.skipped, 1);
    assert_eq!(listing.services.as_ref().unwrap().len(), 2);
    let signalled = row(&listing, "org.example.signal");
    assert_eq!(signalled.pid, Some(7));
    assert_eq!(signalled.last_exit, LastExit::Signal("9".to_owned()));
    let zero = row(&listing, "org.example.zero");
    assert_eq!(zero.pid, None);
    assert_eq!(zero.last_exit, LastExit::Never);
    assert_eq!(
        LastExit::Signal("9".to_owned()).describe().as_deref(),
        Some("signal 9")
    );
}

/// Tolerates unknown keys of a service block.
#[test]
fn launchd_parse_unknown_keys_tolerated_warns() {
    let text = "gui/501 = {\n\tfuture key = 7\n\tnested future = {\n\t\tx = 1\n\t}\n}\n";
    assert_eq!(parse_domain(text).services, None);

    let odd = "system = {\n\tservices = {\n\t\t     12      -     org.example.a\n\t\tgarbage\n\t\tx y\n\t\tcolumns = 3\n\t}\n\tunknown = {\n";
    let listing = parse_domain(odd);
    assert_eq!(listing.services.as_ref().unwrap().len(), 1);
    assert_eq!(listing.skipped, 3);

    let detail = parse_service(
        "svc = {\n\tstate = brand new\n\tpid = none\n\tlast exit code = 1: EPERM\n}\n",
    );
    assert_eq!(detail.state_raw.as_deref(), Some("brand new"));
    assert_eq!(detail.pid, None);
    assert_eq!(detail.last_exit, LastExit::Code(1));
    let other = parse_service("svc = {\n\tlast exit code = (unknown)\n}\n}\n");
    assert_eq!(other.last_exit, LastExit::Other("(unknown)".to_owned()));
    assert_eq!(other.state_raw, None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
