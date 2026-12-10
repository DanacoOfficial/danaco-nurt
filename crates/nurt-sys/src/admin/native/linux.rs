// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::linux
// Responsibility:   The native interfaces of a Linux system behind the NativeAdmin trait.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The native interfaces of a Linux system behind the [`NativeAdmin`] trait.

use std::path::Path;

use nurt_contracts::error::{Error, ErrorCode};

use super::dbus::Bus;
use super::{
    NativeAdmin, NativeError, NativeOp, NativeResult, clocksys, modsys, mountsys, netlink, procsys,
};
use crate::admin::mounts::MountState;
use crate::admin::network::{DnsState, Route};

/// The interfaces of the running Linux kernel and of systemd.
pub(super) struct SystemNative {
    bus: Bus,
}

impl SystemNative {
    /// The interfaces of this system; nothing is opened before it is used.
    pub(super) fn new() -> Self {
        Self { bus: Bus::new() }
    }
}

fn interface_number(interface: &str) -> NativeResult<u32> {
    netlink::interface_index(interface).ok_or_else(|| {
        NativeError::Failed(Error::new(
            ErrorCode::NotFound,
            format!("there is no interface `{interface}`"),
        ))
    })
}

impl NativeAdmin for SystemNative {
    fn sysctl_read(&self, key: &str) -> NativeResult<Option<String>> {
        procsys::read(Path::new(procsys::ROOT), key)
    }

    fn mount_state(&self, target: &str) -> NativeResult<Option<MountState>> {
        mountsys::state(Path::new(mountsys::MOUNTINFO), target)
    }

    fn module_loaded(&self, name: &str) -> NativeResult<bool> {
        modsys::is_loaded(&modsys::Paths::system(), name)
    }

    fn routes(&self, v6: bool) -> NativeResult<Vec<Route>> {
        netlink::routes(v6)
    }

    fn resolver_available(&self) -> bool {
        self.bus.resolver_available()
    }

    fn dns_state(&self, interface: &str) -> NativeResult<DnsState> {
        self.bus.dns_state(interface_number(interface)?)
    }

    fn timezone(&self) -> NativeResult<String> {
        self.bus.timezone()
    }

    fn ntp(&self) -> NativeResult<bool> {
        self.bus.ntp()
    }

    fn perform(&self, op: &NativeOp) -> NativeResult<()> {
        match op {
            NativeOp::SysctlWrite { key, value } => {
                procsys::write(Path::new(procsys::ROOT), key, value)
            }
            NativeOp::Mount(request) => mountsys::mount(request),
            NativeOp::Unmount { target } => mountsys::unmount(target),
            NativeOp::ModuleLoad { name, params } => {
                modsys::load(&modsys::Paths::system(), name, params)
            }
            NativeOp::ModuleUnload { name } => modsys::unload(&modsys::Paths::system(), name),
            NativeOp::Power(request) => self.bus.power(request),
            NativeOp::PowerCancel => self.bus.cancel_power(),
            NativeOp::RouteAdd(route) => netlink::add(route),
            NativeOp::RouteRemove(route) => netlink::remove(route),
            NativeOp::DnsServers { interface, servers } => {
                self.bus.dns_servers(interface_number(interface)?, servers)
            }
            NativeOp::DnsDomains { interface, search } => {
                self.bus.dns_domains(interface_number(interface)?, search)
            }
            NativeOp::TimezoneSet(zone) => self.bus.set_timezone(zone),
            NativeOp::PasswordSet { .. } => Err(NativeError::unavailable(
                "setting a password needs the program chpasswd",
            )),
            NativeOp::NtpSet(on) => self.bus.set_ntp(*on),
            NativeOp::ClockSet(instant) => clocksys::set(instant),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
