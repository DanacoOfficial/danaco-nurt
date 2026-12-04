// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native
// Responsibility:   System calls, netlink and D-Bus used by the administration commands instead of system programs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! System calls, netlink and D-Bus used by the administration commands
//! instead of system programs.
//!
//! On Linux a command asks [`NativeAdmin`] first and runs the program of the
//! system only when the interface is not there:
//!
//! | Operation | Native interface | Program that remains the fallback |
//! |---|---|---|
//! | `sysctl.set` | files below `/proc/sys` | `sysctl` |
//! | `mount`, `unmount` | `fsopen(2)`, `fsconfig(2)`, `fsmount(2)`, `move_mount(2)`, `mount(2)`, `umount2(2)`, `/proc/self/mountinfo` | `mount`, `umount`, `findmnt` |
//! | `modules.load`, `modules.unload` | `finit_module(2)`, `init_module(2)`, `delete_module(2)`, `/proc/modules` | `modprobe`, `lsmod` |
//! | `network.route_add`, `network.route_remove` | rtnetlink | `ip` |
//! | `network.dns_set` | `org.freedesktop.resolve1` | `resolvectl` |
//! | `clock.timezone_set`, `clock.ntp` | `org.freedesktop.timedate1` | `timedatectl` |
//! | `clock.set` | `clock_settime(2)` | `date` |
//! | `power.restart`, `power.shutdown`, `power.cancel` | `org.freedesktop.login1` | `shutdown` |
//!
//! The interface is detected when the operation starts. A system without it
//! (no `/proc`, no system bus, a module that the configuration of `modprobe`
//! changes, a file system that needs a mount helper) is not an error: the
//! command runs the program and the report carries the note `native_fallback`
//! with the detail `fallback: program`. A refusal of the interface itself (no
//! rights, a value that the kernel does not accept) ends the command like the
//! refusal of the program would, without a second attempt through the program.
//!
//! On Windows the native interface sets the clock (`clock.set` calls
//! `SetSystemTime` with the privilege enabled), reads an account
//! (`NetUserGetInfo`, `NetUserGetLocalGroups`) and sets its password
//! (`accounts.password` calls `NetUserSetInfo`); `cmd` (`date` and `time`) and
//! `net user` remain the fallback. Every other operation runs the programs of
//! the system (`netsh`, `reg`, `sc`, `ipconfig`, `diskpart`, `format`); no
//! operation of the Windows administration starts PowerShell.
//!
//! Accounts, groups, partitions, file systems, the firewall and the package
//! managers stay with the programs of the system; [`hints`] builds the error
//! of a program that is not installed.

pub(crate) mod hints;

#[cfg(target_os = "linux")]
mod clocksys;
#[cfg(target_os = "linux")]
mod dbus;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod modsys;
#[cfg(target_os = "linux")]
mod mountsys;
#[cfg(target_os = "linux")]
mod netlink;
#[cfg(target_os = "linux")]
mod procsys;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

use nurt_contracts::error::{Error, Result};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::ExecCtx;

use super::accounts::AccountState;
use super::mounts::MountState;
use super::network::{DnsState, Route};

/// Why a native operation did not complete.
#[derive(Debug)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux interfaces construct these")
)]
pub(crate) enum NativeError {
    /// The interface is not there; the program of the system takes over.
    Unavailable(String),
    /// The interface refused the call for lack of rights.
    Denied(String),
    /// The interface took the call and the operation failed.
    Failed(Error),
}

#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux interfaces construct these")
)]
impl NativeError {
    /// The interface is not there.
    pub(crate) fn unavailable(reason: impl Into<String>) -> Self {
        Self::Unavailable(reason.into())
    }

    /// The call lacks rights.
    pub(crate) fn denied(message: impl Into<String>) -> Self {
        Self::Denied(message.into())
    }

    /// The system has no native interface for the operation.
    fn none() -> Self {
        Self::Unavailable("the system has no native interface for it".to_owned())
    }
}

/// Result of a native operation.
pub(crate) type NativeResult<T> = std::result::Result<T, NativeError>;

/// A mount as `mount(8)` takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux interfaces construct these")
)]
pub(crate) struct MountRequest {
    /// Device, `UUID=`, `LABEL=` or a directory to bind.
    pub source: String,
    /// Mount point.
    pub target: String,
    /// File system type; empty when the system detects it.
    pub fstype: String,
    /// Options, one per element, as given to `-o`.
    pub options: Vec<String>,
}

/// A restart or a shutdown.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux interfaces construct these")
)]
pub(crate) struct PowerRequest {
    /// Restart instead of power off.
    pub reboot: bool,
    /// Minutes until the action; `None` for an immediate one.
    pub minutes: Option<u64>,
    /// Message shown to the users.
    pub message: Option<String>,
}

/// A secret text; its `Debug` form does not show it.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only the Windows interface reads it")
)]
pub(crate) struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// An operation that a native interface performs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux interfaces construct these")
)]
pub(crate) enum NativeOp {
    /// Writes a kernel parameter.
    SysctlWrite {
        /// Name of the parameter.
        key: String,
        /// New value.
        value: String,
    },
    /// Mounts a file system.
    Mount(MountRequest),
    /// Unmounts a mount point.
    Unmount {
        /// Mount point.
        target: String,
    },
    /// Loads a kernel module and the modules it needs.
    ModuleLoad {
        /// Name of the module.
        name: String,
        /// Parameters of the module.
        params: Vec<String>,
    },
    /// Unloads a kernel module and the modules that nothing uses afterwards.
    ModuleUnload {
        /// Name of the module.
        name: String,
    },
    /// Restarts or powers off the system.
    Power(PowerRequest),
    /// Cancels a scheduled restart or shutdown.
    PowerCancel,
    /// Adds a route.
    RouteAdd(Route),
    /// Removes a route.
    RouteRemove(Route),
    /// Sets the DNS servers of an interface; no server returns it to the
    /// automatic ones.
    DnsServers {
        /// Interface name.
        interface: String,
        /// Servers; empty for the automatic ones.
        servers: Vec<String>,
    },
    /// Sets the search domains of an interface.
    DnsDomains {
        /// Interface name.
        interface: String,
        /// Search domains.
        search: Vec<String>,
    },
    /// Sets the time zone.
    TimezoneSet(String),
    /// Switches network time.
    NtpSet(bool),
    /// Sets the clock to the instant `YYYY-MM-DDTHH:MM:SSZ`.
    ClockSet(String),
    /// Sets the password of a local account.
    PasswordSet {
        /// Name of the account.
        account: String,
        /// The new password.
        secret: Secret,
    },
}

impl NativeOp {
    /// The target of the change in reports, as the commands name it.
    #[must_use]
    pub(crate) fn target(&self) -> String {
        match self {
            Self::SysctlWrite { key, .. } => format!("sysctl:{key}"),
            Self::Mount(request) => format!("mount:{}", request.target),
            Self::Unmount { target } => format!("mount:{target}"),
            Self::ModuleLoad { name, .. } | Self::ModuleUnload { name } => format!("module:{name}"),
            Self::Power(request) if request.minutes.is_none() => "power:now".to_owned(),
            Self::Power(_) | Self::PowerCancel => "power:schedule".to_owned(),
            Self::RouteAdd(route) | Self::RouteRemove(route) => route.target(),
            Self::DnsServers { interface, .. } | Self::DnsDomains { interface, .. } => {
                format!("dns:{interface}")
            }
            Self::TimezoneSet(_) => "clock:timezone".to_owned(),
            Self::NtpSet(_) => "clock:ntp".to_owned(),
            Self::ClockSet(_) => "clock:time".to_owned(),
            Self::PasswordSet { account, .. } => format!("account:{account}"),
        }
    }
}

/// The native interfaces of the system.
///
/// Every method answers [`NativeError::Unavailable`] by default, which is the
/// answer of a system without native interfaces.
pub(crate) trait NativeAdmin: Send + Sync {
    /// Value of a kernel parameter, `None` when the kernel has no such one.
    fn sysctl_read(&self, _key: &str) -> NativeResult<Option<String>> {
        Err(NativeError::none())
    }

    /// The mount at `target`, `None` when nothing is mounted there.
    fn mount_state(&self, _target: &str) -> NativeResult<Option<MountState>> {
        Err(NativeError::none())
    }

    /// Whether the kernel module is loaded.
    fn module_loaded(&self, _name: &str) -> NativeResult<bool> {
        Err(NativeError::none())
    }

    /// The routes of the main routing table of an address family.
    fn routes(&self, _v6: bool) -> NativeResult<Vec<Route>> {
        Err(NativeError::none())
    }

    /// Whether systemd-resolved answers on the system bus.
    fn resolver_available(&self) -> bool {
        false
    }

    /// The DNS servers and search domains of an interface.
    fn dns_state(&self, _interface: &str) -> NativeResult<DnsState> {
        Err(NativeError::none())
    }

    /// The time zone of the system.
    fn timezone(&self) -> NativeResult<String> {
        Err(NativeError::none())
    }

    /// Whether network time is switched on.
    fn ntp(&self) -> NativeResult<bool> {
        Err(NativeError::none())
    }

    /// The local account `name` with its comment, home directory, groups and
    /// the flag that disables it; `None` when there is no such account.
    fn account(&self, _name: &str) -> NativeResult<Option<AccountState>> {
        Err(NativeError::none())
    }

    /// Performs `op`.
    fn perform(&self, _op: &NativeOp) -> NativeResult<()> {
        Err(NativeError::none())
    }
}

/// The system without native interfaces: the programs do all the work.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct NoNative;

impl NativeAdmin for NoNative {}

/// The native interfaces of the system that runs the engine.
#[must_use]
pub(crate) fn system() -> Arc<dyn NativeAdmin> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(linux::SystemNative::new())
    }
    #[cfg(windows)]
    {
        Arc::new(windows::SystemNative)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Arc::new(NoNative)
    }
}

/// The native interfaces for the commands of `ctx`: the object registered
/// in the extensions of the context, otherwise the interfaces of the system.
#[must_use]
pub(crate) fn backend(ctx: &ExecCtx) -> Arc<dyn NativeAdmin> {
    ctx.extensions()
        .get::<dyn NativeAdmin>()
        .unwrap_or_else(system)
}

/// The note that a program ran instead of a native interface.
#[must_use]
pub(crate) fn fallback_note(target: &str, reason: &str) -> NotableEntry {
    let mut entry = NotableEntry::new(Notable::NativeFallback);
    entry.path = Some(target.to_owned());
    entry.detail = Some(format!("fallback: program ({reason})"));
    entry
}

/// Settles the outcome of a native attempt for `target`.
///
/// `Some` is the result of the native operation; `None` means the interface
/// is not there, `note` received the fallback note and the caller runs the
/// program. A refusal for lack of rights becomes the error built by `deny`; a
/// failure is returned as it is.
///
/// # Errors
///
/// The error of a refused or failed native operation.
pub(crate) fn settle<T>(
    target: &str,
    outcome: NativeResult<T>,
    deny: impl FnOnce(String) -> Error,
    note: impl FnOnce(NotableEntry),
) -> Result<Option<T>> {
    match outcome {
        Ok(value) => Ok(Some(value)),
        Err(NativeError::Unavailable(reason)) => {
            note(fallback_note(target, &reason));
            Ok(None)
        }
        Err(NativeError::Denied(message)) => Err(deny(message)),
        Err(NativeError::Failed(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_contracts::error::ErrorCode;

    #[test]
    fn the_default_interface_is_unavailable_everywhere() {
        let none = NoNative;
        assert!(matches!(
            none.sysctl_read("vm.swappiness"),
            Err(NativeError::Unavailable(_))
        ));
        assert!(matches!(
            none.perform(&NativeOp::PowerCancel),
            Err(NativeError::Unavailable(_))
        ));
        assert!(!none.resolver_available());
    }

    #[test]
    fn an_unavailable_interface_leaves_a_note_and_no_result() {
        let mut notes = Vec::new();
        let settled = settle(
            "sysctl:vm.swappiness",
            Err::<(), _>(NativeError::unavailable("no /proc/sys")),
            |message| Error::new(ErrorCode::Permission, message),
            |entry| notes.push(entry),
        )
        .expect("settled");
        assert_eq!(settled, None);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].code, Notable::NativeFallback);
        assert_eq!(notes[0].path.as_deref(), Some("sysctl:vm.swappiness"));
        assert_eq!(
            notes[0].detail.as_deref(),
            Some("fallback: program (no /proc/sys)")
        );
    }

    #[test]
    fn a_completed_operation_leaves_no_note() {
        let mut notes = Vec::new();
        let settled = settle(
            "mount:/srv",
            Ok(5),
            |message| Error::new(ErrorCode::Permission, message),
            |entry| notes.push(entry),
        )
        .expect("settled");
        assert_eq!(settled, Some(5));
        assert!(notes.is_empty());
    }

    #[test]
    fn a_refusal_is_an_error_and_not_a_fallback() {
        let mut notes = Vec::new();
        let error = settle(
            "mount:/srv",
            Err::<(), _>(NativeError::denied("Operation not permitted")),
            |message| Error::new(ErrorCode::Permission, message),
            |entry| notes.push(entry),
        )
        .expect_err("an error");
        assert_eq!(error.code(), ErrorCode::Permission);
        assert!(notes.is_empty());
    }

    #[test]
    fn a_failure_is_returned_as_it_is() {
        let error = settle(
            "sysctl:x",
            Err::<(), _>(NativeError::Failed(Error::new(ErrorCode::NotFound, "gone"))),
            |message| Error::new(ErrorCode::Permission, message),
            |_| {},
        )
        .expect_err("an error");
        assert_eq!(error.code(), ErrorCode::NotFound);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
