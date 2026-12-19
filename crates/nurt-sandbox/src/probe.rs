// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::probe
// Responsibility:   The probe of the host: the modes of a layer and the reasons that stop it.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The probe of the host: which layers it can build and why it cannot.
//!
//! [`Facts`] are the readings of the host that decide the layers: the
//! system, the kernel, the account, the switches of user namespaces, the
//! file systems and the programs of `fuse-overlayfs`. [`evaluate`] turns
//! them into a [`Probe`] without touching the host, so every rule is tested
//! with sample facts; the readings themselves are taken by `gather` of the
//! module of the system.
//!
//! | Check | Value | Reason when it fails |
//! |---|---|---|
//! | `userns` | `ok`, `disabled`, `restricted` | `userns_disabled`, `apparmor_userns_restricted` |
//! | `overlay` | `ok`, `missing` | `overlay_missing` |
//! | `overlay_in_userns` | `ok`, `kernel_too_old` | `overlay_in_userns` |
//! | `tmpfs_user_xattr` | `ok`, `kernel_too_old` | `tmpfs_xattr` |
//! | `seccomp_notify` | `ok`, `missing` | `seccomp_missing` |
//! | `fuse_overlayfs` | `ok`, `missing` | `no_fuse` |

use nurt_contracts::config::{SandboxConfig, SandboxMode};

/// Oldest kernel whose overlay file system mounts in a user namespace.
pub const OVERLAY_IN_USERNS: (u32, u32) = (5, 11);

/// Oldest kernel whose memory file system keeps the attributes `user.*`
/// that the overlay file system writes in a user namespace.
pub const TMPFS_USER_XATTR: (u32, u32) = (6, 6);

/// Variable set inside a layer, so that a layer is not opened in a layer.
pub const NESTED_VARIABLE: &str = "NURT_SANDBOX";

/// Readings of the host that decide the layers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    /// Name of the operating system, as `std::env::consts::OS` gives it.
    pub os: String,
    /// Release of the kernel, such as `7.0.0-38-generic`; empty when it is
    /// unknown.
    pub kernel: String,
    /// The effective user identifier is 0.
    pub administrator: bool,
    /// Value of `kernel.unprivileged_userns_clone`; `None` when the kernel
    /// has no such switch, which allows the namespaces.
    pub userns_clone: Option<u64>,
    /// Value of `user.max_user_namespaces`; `None` when it is unknown.
    pub max_user_namespaces: Option<u64>,
    /// Value of `kernel.apparmor_restrict_unprivileged_userns`; `None` when
    /// the kernel has no such switch.
    pub apparmor_restrict: Option<u64>,
    /// `/proc/filesystems` lists `overlay`.
    pub overlay: bool,
    /// `/proc/sys/kernel/seccomp/actions_avail` lists `user_notif`.
    pub seccomp_notify: bool,
    /// Path of `fuse-overlayfs` in the search path.
    pub fuse_overlayfs: Option<String>,
    /// Path of `fusermount3` or `fusermount` in the search path.
    pub fusermount: Option<String>,
    /// The call runs inside a layer.
    pub nested: bool,
}

/// State of one check of the probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The host has what the layers need.
    Ok,
    /// The feature is turned off.
    Disabled,
    /// A security module restricts the feature.
    Restricted,
    /// The host lacks the feature.
    Missing,
    /// The kernel is older than the feature.
    KernelTooOld,
    /// The check does not apply to the host.
    NotApplicable,
}

impl State {
    /// Name of the state in records.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Disabled => "disabled",
            State::Restricted => "restricted",
            State::Missing => "missing",
            State::KernelTooOld => "kernel_too_old",
            State::NotApplicable => "not_applicable",
        }
    }
}

/// Mode in which a layer would be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// User namespace with the identity of the account mapped.
    Rootless,
    /// Mount namespace of the administrator with the real identities.
    Identity,
    /// `fuse-overlayfs` in a user namespace.
    Fuse,
}

impl Mode {
    /// Name of the mode in records and in the configuration.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Mode::Rootless => "rootless",
            Mode::Identity => "identity",
            Mode::Fuse => "fuse",
        }
    }
}

/// A reason why a layer cannot be built, with the way to remove it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    /// Code of the reason, the value of `details.reason` of `E_UNSUPPORTED`.
    pub code: &'static str,
    /// What the host lacks.
    pub message: String,
    /// What removes the reason.
    pub fix: String,
}

/// Result of the probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// Name of the operating system.
    pub os: String,
    /// Release of the kernel.
    pub kernel: String,
    /// Value of `sandbox.enabled`.
    pub enabled: bool,
    /// Mode that a layer would use; `None` when no mode is possible.
    pub mode: Option<Mode>,
    /// User namespaces of an account without privileges.
    pub userns: State,
    /// The overlay file system.
    pub overlay: State,
    /// The overlay file system in a user namespace.
    pub overlay_in_userns: State,
    /// Attributes `user.*` on the memory file system.
    pub tmpfs_user_xattr: State,
    /// Notifications of system calls to a supervisor.
    pub seccomp_notify: State,
    /// The program `fuse-overlayfs`.
    pub fuse_overlayfs: State,
    /// Path of `fusermount3` or `fusermount`.
    pub fusermount: Option<String>,
    /// Reasons that stop a layer, in the order of the checks.
    pub reasons: Vec<Reason>,
}

impl Probe {
    /// Whether a layer can be built: the layers are turned on, a mode is
    /// possible and nothing stops it.
    #[must_use]
    pub fn available(&self) -> bool {
        self.mode.is_some() && self.reasons.is_empty()
    }
}

/// Reads the major and minor version of a kernel release such as
/// `7.0.0-38-generic`.
///
/// ```
/// use nurt_sandbox::probe::kernel_version;
///
/// assert_eq!(kernel_version("7.0.0-38-generic"), Some((7, 0)));
/// assert_eq!(kernel_version("5.15.167.4-microsoft-standard-WSL2"), Some((5, 15)));
/// assert_eq!(kernel_version(""), None);
/// ```
/// The example shows the use of `kernel_version`.
#[must_use]
pub fn kernel_version(release: &str) -> Option<(u32, u32)> {
    let mut parts = release.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// Whether the kernel `release` is at least `version`; an unknown release
/// is taken as new enough, so the probe does not deny what it cannot read.
fn at_least(release: &str, version: (u32, u32)) -> bool {
    kernel_version(release).is_none_or(|found| found >= version)
}

/// State of the user namespaces of an account without privileges.
fn userns_state(facts: &Facts) -> State {
    if facts.userns_clone == Some(0) || facts.max_user_namespaces == Some(0) {
        State::Disabled
    } else if facts.apparmor_restrict.is_some_and(|value| value != 0) {
        State::Restricted
    } else {
        State::Ok
    }
}

/// Builds a reason.
fn reason(code: &'static str, message: &str, fix: &str) -> Reason {
    Reason {
        code,
        message: message.to_owned(),
        fix: fix.to_owned(),
    }
}

/// The checks of the host, without the choice of the mode.
struct Checks {
    userns: State,
    overlay: State,
    overlay_in_userns: State,
    tmpfs_user_xattr: State,
    seccomp_notify: State,
    fuse_overlayfs: State,
}

/// Runs the checks of the host on the facts.
fn checks(facts: &Facts) -> Checks {
    let present = |found: bool| if found { State::Ok } else { State::Missing };
    let kernel = |version| {
        if at_least(&facts.kernel, version) {
            State::Ok
        } else {
            State::KernelTooOld
        }
    };
    Checks {
        userns: userns_state(facts),
        overlay: present(facts.overlay),
        overlay_in_userns: kernel(OVERLAY_IN_USERNS),
        tmpfs_user_xattr: kernel(TMPFS_USER_XATTR),
        seccomp_notify: present(facts.seccomp_notify),
        fuse_overlayfs: present(facts.fuse_overlayfs.is_some()),
    }
}

/// Reasons that stop the mode `mode` on a host with `found`.
fn mode_reasons(mode: Mode, found: &Checks) -> Vec<Reason> {
    let mut reasons = Vec::new();
    if mode != Mode::Identity {
        match found.userns {
            State::Disabled => reasons.push(reason(
                "userns_disabled",
                "user namespaces of an account without privileges are turned off",
                "set the kernel parameter kernel.unprivileged_userns_clone=1 and user.max_user_namespaces above 0, or run as the administrator",
            )),
            State::Restricted => reasons.push(reason(
                "apparmor_userns_restricted",
                "AppArmor restricts user namespaces of an account without privileges",
                "set the kernel parameter kernel.apparmor_restrict_unprivileged_userns=0, or run as the administrator",
            )),
            _ => {}
        }
    }
    if mode == Mode::Fuse {
        if found.fuse_overlayfs != State::Ok {
            reasons.push(reason(
                "no_fuse",
                "the program fuse-overlayfs is not installed",
                "install the package fuse-overlayfs",
            ));
        }
        return reasons;
    }
    if found.overlay != State::Ok {
        reasons.push(reason(
            "overlay_missing",
            "the kernel has no overlay file system",
            "load the module overlay with modprobe overlay",
        ));
    } else if mode == Mode::Rootless {
        if found.overlay_in_userns != State::Ok {
            reasons.push(reason(
                "overlay_in_userns",
                "the kernel does not mount the overlay file system in a user namespace (it needs 5.11 or later)",
                "update the kernel, install fuse-overlayfs, or run as the administrator",
            ));
        }
        if found.tmpfs_user_xattr != State::Ok {
            reasons.push(reason(
                "tmpfs_xattr",
                "the memory file system of the kernel keeps no user.* attributes (it needs 6.6 or later)",
                "update the kernel, or set sandbox.store = \"disk\"",
            ));
        }
    }
    reasons
}

/// Mode chosen by `sandbox.mode = "auto"`: `identity` for the administrator,
/// otherwise `rootless` when nothing stops it, otherwise `fuse` when nothing
/// stops it; without a possible mode, `rootless` with its reasons.
fn auto_mode(facts: &Facts, found: &Checks) -> (Mode, Vec<Reason>) {
    if facts.administrator {
        return (Mode::Identity, mode_reasons(Mode::Identity, found));
    }
    let rootless = mode_reasons(Mode::Rootless, found);
    if rootless.is_empty() {
        return (Mode::Rootless, rootless);
    }
    let fuse = mode_reasons(Mode::Fuse, found);
    if fuse.is_empty() {
        return (Mode::Fuse, fuse);
    }
    (Mode::Rootless, rootless)
}

/// Evaluates the facts of the host against the configuration.
///
/// The reasons name everything that stops a layer, in this order: another
/// system, the layers turned off, a call inside a layer, and the reasons of
/// the mode. `identity` needs the administrator.
#[must_use]
pub fn evaluate(facts: &Facts, config: &SandboxConfig) -> Probe {
    let found = checks(facts);
    let mut reasons = Vec::new();
    let mut mode = None;
    if facts.os == "linux" {
        if !config.enabled {
            reasons.push(reason(
                "disabled",
                "the layers are turned off by sandbox.enabled",
                "set sandbox.enabled = true in the configuration of the user",
            ));
        }
        if facts.nested {
            reasons.push(reason(
                "nested",
                "the call runs inside a layer",
                "run the program in the layer that holds the call",
            ));
        }
        let (chosen, mode_found) = match config.mode {
            SandboxMode::Rootless => (Mode::Rootless, mode_reasons(Mode::Rootless, &found)),
            SandboxMode::Fuse => (Mode::Fuse, mode_reasons(Mode::Fuse, &found)),
            SandboxMode::Identity => {
                let mut list = mode_reasons(Mode::Identity, &found);
                if !facts.administrator {
                    list.insert(
                        0,
                        reason(
                            "identity_needs_administrator",
                            "the mode identity needs the administrator",
                            "run with privilege: elevated, or set sandbox.mode = \"auto\"",
                        ),
                    );
                }
                (Mode::Identity, list)
            }
            _ => auto_mode(facts, &found),
        };
        if mode_found.is_empty() {
            mode = Some(chosen);
        }
        reasons.extend(mode_found);
    } else {
        reasons.push(reason(
            "os",
            "copy-on-write layers need Linux",
            "run the program on Linux, or in a Linux virtual machine",
        ));
    }
    let linux = facts.os == "linux";
    let applicable = |state: State| if linux { state } else { State::NotApplicable };
    Probe {
        os: facts.os.clone(),
        kernel: facts.kernel.clone(),
        enabled: config.enabled,
        mode,
        userns: applicable(found.userns),
        overlay: applicable(found.overlay),
        overlay_in_userns: applicable(found.overlay_in_userns),
        tmpfs_user_xattr: applicable(found.tmpfs_user_xattr),
        seccomp_notify: applicable(found.seccomp_notify),
        fuse_overlayfs: applicable(found.fuse_overlayfs),
        fusermount: facts.fusermount.clone(),
        reasons,
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
