// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::probe::tests
// Responsibility:   Tests of the evaluation of the facts of a host into modes and reasons.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Facts of the host danaco-kvm-rbx5: kernel 7.0, user namespaces allowed,
/// overlay and seccomp notifications present, no `fuse-overlayfs`.
fn modern_host() -> Facts {
    Facts {
        os: "linux".to_owned(),
        kernel: "7.0.0-38-generic".to_owned(),
        administrator: false,
        userns_clone: Some(1),
        max_user_namespaces: Some(476_449),
        apparmor_restrict: Some(0),
        overlay: true,
        seccomp_notify: true,
        fuse_overlayfs: None,
        fusermount: None,
        nested: false,
    }
}

/// The configuration with the layers turned on.
fn enabled() -> SandboxConfig {
    let mut config = SandboxConfig::default();
    config.enabled = true;
    config
}

/// Codes of the reasons of a probe.
fn codes(probe: &Probe) -> Vec<&'static str> {
    probe.reasons.iter().map(|reason| reason.code).collect()
}

/// Covers the case: a modern host builds rootless layers.
#[test]
fn a_modern_host_builds_rootless_layers() {
    let probe = evaluate(&modern_host(), &enabled());
    assert_eq!(probe.mode, Some(Mode::Rootless));
    assert!(probe.available(), "{:?}", probe.reasons);
    assert_eq!(probe.userns, State::Ok);
    assert_eq!(probe.tmpfs_user_xattr, State::Ok);
}

/// Covers the case: the default configuration keeps the layers off and says so.
#[test]
fn the_default_configuration_turns_the_layers_off() {
    let probe = evaluate(&modern_host(), &SandboxConfig::default());
    assert!(!probe.available());
    assert_eq!(codes(&probe), ["disabled"]);
    assert_eq!(probe.mode, Some(Mode::Rootless), "the mode stays known");
}

/// Covers the case: AppArmor of Ubuntu 24.04 restricts the namespaces and the fix names the switch.
#[test]
fn apparmor_restriction_names_the_kernel_switch() {
    let mut facts = modern_host();
    facts.apparmor_restrict = Some(1);
    let probe = evaluate(&facts, &enabled());
    assert_eq!(probe.userns, State::Restricted);
    assert_eq!(probe.mode, None);
    assert_eq!(codes(&probe), ["apparmor_userns_restricted"]);
    assert!(
        probe.reasons[0]
            .fix
            .contains("kernel.apparmor_restrict_unprivileged_userns=0")
    );
}

/// Covers the case: namespaces turned off by either switch are disabled.
#[test]
fn either_switch_turns_the_namespaces_off() {
    for (clone, max) in [(Some(0), Some(100)), (Some(1), Some(0)), (None, Some(0))] {
        let mut facts = modern_host();
        facts.userns_clone = clone;
        facts.max_user_namespaces = max;
        let probe = evaluate(&facts, &enabled());
        assert_eq!(probe.userns, State::Disabled, "{clone:?} {max:?}");
        assert_eq!(codes(&probe), ["userns_disabled"]);
    }
}

/// Covers the case: a kernel without the switches allows the namespaces.
#[test]
fn a_kernel_without_the_switches_allows_the_namespaces() {
    let mut facts = modern_host();
    facts.userns_clone = None;
    facts.apparmor_restrict = None;
    facts.max_user_namespaces = None;
    assert_eq!(evaluate(&facts, &enabled()).userns, State::Ok);
}

/// Covers the case: an old kernel names both kernel features it lacks.
#[test]
fn an_old_kernel_lacks_overlay_in_namespaces_and_tmpfs_attributes() {
    let mut facts = modern_host();
    facts.kernel = "5.4.0-200-generic".to_owned();
    let probe = evaluate(&facts, &enabled());
    assert_eq!(probe.overlay_in_userns, State::KernelTooOld);
    assert_eq!(probe.tmpfs_user_xattr, State::KernelTooOld);
    assert_eq!(codes(&probe), ["overlay_in_userns", "tmpfs_xattr"]);
}

/// Covers the case: a kernel between 5.11 and 6.6 mounts the overlay but keeps no tmpfs attributes.
#[test]
fn a_kernel_between_the_versions_lacks_only_tmpfs_attributes() {
    let mut facts = modern_host();
    facts.kernel = "6.1.0-28-amd64".to_owned();
    let probe = evaluate(&facts, &enabled());
    assert_eq!(probe.overlay_in_userns, State::Ok);
    assert_eq!(codes(&probe), ["tmpfs_xattr"]);
}

/// Covers the case: an old kernel with fuse-overlayfs uses the fuse mode.
#[test]
fn an_old_kernel_with_fuse_overlayfs_uses_fuse() {
    let mut facts = modern_host();
    facts.kernel = "5.4.0".to_owned();
    facts.fuse_overlayfs = Some("/usr/bin/fuse-overlayfs".to_owned());
    facts.fusermount = Some("/usr/bin/fusermount3".to_owned());
    let probe = evaluate(&facts, &enabled());
    assert_eq!(probe.mode, Some(Mode::Fuse));
    assert!(probe.available());
    assert_eq!(probe.fusermount.as_deref(), Some("/usr/bin/fusermount3"));
}

/// Covers the case: the administrator uses identity without user namespaces.
#[test]
fn the_administrator_uses_identity_without_namespaces() {
    let mut facts = modern_host();
    facts.administrator = true;
    facts.apparmor_restrict = Some(1);
    let probe = evaluate(&facts, &enabled());
    assert_eq!(probe.mode, Some(Mode::Identity));
    assert!(probe.available());
}

/// Covers the case: the mode identity of an account without privileges names the administrator.
#[test]
fn identity_of_an_account_names_the_administrator() {
    let mut config = enabled();
    config.mode = SandboxMode::Identity;
    let probe = evaluate(&modern_host(), &config);
    assert_eq!(probe.mode, None);
    assert_eq!(codes(&probe), ["identity_needs_administrator"]);
}

/// Covers the case: an explicit fuse mode without the program fails with no_fuse.
#[test]
fn an_explicit_fuse_mode_needs_the_program() {
    let mut config = enabled();
    config.mode = SandboxMode::Fuse;
    let probe = evaluate(&modern_host(), &config);
    assert_eq!(codes(&probe), ["no_fuse"]);
}

/// Covers the case: a host without the overlay file system names the module.
#[test]
fn a_host_without_overlay_names_the_module() {
    let mut facts = modern_host();
    facts.overlay = false;
    let probe = evaluate(&facts, &enabled());
    assert_eq!(probe.overlay, State::Missing);
    assert_eq!(codes(&probe), ["overlay_missing"]);
}

/// Covers the case: a call inside a layer cannot open another layer.
#[test]
fn a_call_inside_a_layer_is_nested() {
    let mut facts = modern_host();
    facts.nested = true;
    assert_eq!(codes(&evaluate(&facts, &enabled())), ["nested"]);
}

/// Covers the case: another system reports the reason os and no checks.
#[test]
fn another_system_reports_only_the_system() {
    let facts = Facts {
        os: "windows".to_owned(),
        ..Facts::default()
    };
    let probe = evaluate(&facts, &enabled());
    assert_eq!(codes(&probe), ["os"]);
    assert_eq!(probe.mode, None);
    assert_eq!(probe.userns, State::NotApplicable);
    assert_eq!(probe.overlay, State::NotApplicable);
}

/// Covers the case: seccomp notifications are reported without stopping the layer.
#[test]
fn missing_seccomp_notifications_do_not_stop_a_layer() {
    let mut facts = modern_host();
    facts.seccomp_notify = false;
    let probe = evaluate(&facts, &enabled());
    assert_eq!(probe.seccomp_notify, State::Missing);
    assert!(probe.available());
}

/// Covers the case: kernel versions are read from the releases of the distributions.
#[test]
fn kernel_versions_are_read_from_distribution_releases() {
    assert_eq!(kernel_version("6.6"), Some((6, 6)));
    assert_eq!(kernel_version("4.18.0-553.el8_10.x86_64"), Some((4, 18)));
    assert_eq!(kernel_version("linux"), None);
    assert!(
        at_least("", OVERLAY_IN_USERNS),
        "an unknown kernel is not denied"
    );
    assert!(!at_least("5.10.0", OVERLAY_IN_USERNS));
    assert!(at_least("5.11.0", OVERLAY_IN_USERNS));
}

/// Covers the case: every state has its name.
#[test]
fn states_and_modes_have_names() {
    let states = [
        State::Ok,
        State::Disabled,
        State::Restricted,
        State::Missing,
        State::KernelTooOld,
        State::NotApplicable,
    ];
    let names: Vec<&str> = states.iter().map(|state| state.as_str()).collect();
    assert_eq!(
        names,
        [
            "ok",
            "disabled",
            "restricted",
            "missing",
            "kernel_too_old",
            "not_applicable"
        ]
    );
    assert_eq!(Mode::Identity.as_str(), "identity");
    assert_eq!(Mode::Fuse.as_str(), "fuse");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
