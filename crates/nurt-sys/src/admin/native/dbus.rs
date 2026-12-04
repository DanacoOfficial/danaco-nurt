// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::dbus
// Responsibility:   DNS, time zone, network time and power through systemd-resolved, systemd-timedated and systemd-logind.
// Dependencies:     nurt_contracts, zbus
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! DNS, time zone, network time and power through the services of systemd on
//! the system bus.
//!
//! | Service | Object | Calls |
//! |---|---|---|
//! | `org.freedesktop.resolve1` | `Manager`, `Link` | `GetLink`, `SetLinkDNS`, `SetLinkDomains`, `RevertLink`, properties `DNS` and `Domains` |
//! | `org.freedesktop.timedate1` | `timedate1` | `SetTimezone`, `SetNTP`, properties `Timezone` and `NTP` |
//! | `org.freedesktop.login1` | `Manager` | `Reboot`, `PowerOff`, `ScheduleShutdown`, `CancelScheduledShutdown`, `SetWallMessage` |
//!
//! No call asks for interactive authorization: an action that polkit would
//! grant only after a password is refused with `E_PERMISSION`. A bus that is
//! not there, or a service that is not on it, makes the interface
//! unavailable, so that the program of the system takes over.

use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zbus::DBusError as _;

use nurt_contracts::error::{Error, ErrorCode};
use zbus::connection::Builder;
use zbus::{Connection, Message, OwnedObjectPath, OwnedVariant, block_on};

use super::{NativeError, NativeResult, PowerRequest};
use crate::admin::network::DnsState;

const BUS_TIMEOUT: Duration = Duration::from_secs(10);

const BUS_DESTINATION: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

const RESOLVED: &str = "org.freedesktop.resolve1";
const RESOLVED_PATH: &str = "/org/freedesktop/resolve1";
const RESOLVED_MANAGER: &str = "org.freedesktop.resolve1.Manager";
const RESOLVED_LINK: &str = "org.freedesktop.resolve1.Link";

const TIMEDATED: &str = "org.freedesktop.timedate1";
const TIMEDATED_PATH: &str = "/org/freedesktop/timedate1";

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";

const AF_INET: i32 = 2;
const AF_INET6: i32 = 10;

/// Errors that tell the service is not there.
const ABSENT: [&str; 5] = [
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
    "org.freedesktop.DBus.Error.UnknownMethod",
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.freedesktop.DBus.Error.UnknownInterface",
];

/// Errors that tell the caller lacks the right to act.
const REFUSED: [&str; 2] = [
    "org.freedesktop.DBus.Error.AccessDenied",
    "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired",
];

/// Name and message of the error reply of a call.
fn dbus_error_parts(error: &zbus::Error) -> Option<(String, String)> {
    match error {
        zbus::Error::MethodError(name, detail, _) => {
            Some((name.as_str().to_owned(), detail.clone().unwrap_or_default()))
        }
        zbus::Error::FDO(error) => Some((
            error.name().as_str().to_owned(),
            error.description().unwrap_or_default().to_owned(),
        )),
        _ => None,
    }
}

/// Sorts an error reply named `name` of a call to `what` by cause.
fn classify(name: &str, message: &str, what: &str) -> NativeError {
    if ABSENT.contains(&name) {
        return NativeError::unavailable(format!("{what}: {name}"));
    }
    if REFUSED.contains(&name) {
        return NativeError::denied(format!("{what}: {message}"));
    }
    NativeError::Failed(Error::new(
        ErrorCode::StageFailed,
        format!("{what}: {message} ({name})"),
    ))
}

/// Sorts the error of a call to `what` by cause; an error that is not a reply
/// of the service is a failure of the transport.
fn map_error(error: &zbus::Error, what: &str) -> NativeError {
    match dbus_error_parts(error) {
        Some((name, message)) => classify(&name, &message, what),
        None => NativeError::unavailable(format!("{what}: {error}")),
    }
}

fn decode_error(what: &str, error: &zbus::Error) -> NativeError {
    NativeError::Failed(Error::new(
        ErrorCode::StageFailed,
        format!("{what}: the answer cannot be read: {error}"),
    ))
}

/// The servers as `SetLinkDNS` takes them: address family and address bytes.
pub(super) fn servers_to_wire(servers: &[String]) -> Result<Vec<(i32, Vec<u8>)>, String> {
    servers
        .iter()
        .map(|server| match server.parse::<IpAddr>() {
            Ok(IpAddr::V4(address)) => Ok((AF_INET, address.octets().to_vec())),
            Ok(IpAddr::V6(address)) => Ok((AF_INET6, address.octets().to_vec())),
            Err(_) => Err(format!("`{server}` is not an IP address of a name server")),
        })
        .collect()
}

/// The domains as `SetLinkDomains` takes them: a name and whether the domain
/// only routes queries, which `~` in front of the name says.
pub(super) fn domains_to_wire(search: &[String]) -> Vec<(String, bool)> {
    search
        .iter()
        .map(|domain| match domain.strip_prefix('~') {
            Some(name) => (name.to_owned(), true),
            None => (domain.clone(), false),
        })
        .collect()
}

/// The address of a server in the property `DNS`.
fn server_text(family: i32, bytes: &[u8]) -> Option<String> {
    match family {
        AF_INET => Some(std::net::Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?).to_string()),
        AF_INET6 => Some(std::net::Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?).to_string()),
        _ => None,
    }
}

/// Microseconds since the Unix epoch of the moment `minutes` after `now`.
pub(super) fn schedule_microseconds(now: SystemTime, minutes: u64) -> Option<u64> {
    let since = now.duration_since(UNIX_EPOCH).ok()?;
    let micros = u64::try_from(since.as_micros()).ok()?;
    micros.checked_add(minutes.checked_mul(60_000_000)?)
}

/// The system bus, opened when the first call needs it.
pub(super) struct Bus {
    connection: Mutex<Option<Connection>>,
}

impl Bus {
    /// A bus that is not connected yet.
    pub(super) fn new() -> Self {
        Self {
            connection: Mutex::new(None),
        }
    }

    fn connection(&self) -> NativeResult<Connection> {
        let mut slot = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(connection) = slot.as_ref() {
            return Ok(connection.clone());
        }
        let connection = block_on(Builder::system().method_timeout(BUS_TIMEOUT).build())
            .map_err(|error| NativeError::unavailable(format!("no system bus: {error}")))?;
        *slot = Some(connection.clone());
        Ok(connection)
    }

    fn call<B>(
        &self,
        destination: &str,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> NativeResult<Message>
    where
        B: serde::Serialize + zbus::DynamicType,
    {
        let connection = self.connection()?;
        block_on(connection.call_method(Some(destination), path, Some(interface), method, body))
            .map_err(|error| map_error(&error, method))
    }

    fn property(
        &self,
        destination: &str,
        path: &str,
        interface: &str,
        name: &str,
    ) -> NativeResult<OwnedVariant> {
        let reply = self.call(destination, path, PROPERTIES, "Get", &(interface, name))?;
        reply
            .body()
            .deserialize::<OwnedVariant>()
            .map_err(|error| decode_error(name, &error))
    }

    /// Whether `name` has an owner on the bus.
    fn has_owner(&self, name: &str) -> bool {
        let Ok(reply) = self.call(
            BUS_DESTINATION,
            BUS_PATH,
            BUS_DESTINATION,
            "NameHasOwner",
            &(name,),
        ) else {
            return false;
        };
        reply.body().deserialize::<bool>().unwrap_or(false)
    }

    /// Whether systemd-resolved answers.
    pub(super) fn resolver_available(&self) -> bool {
        self.has_owner(RESOLVED)
    }

    fn link_path(&self, index: u32) -> NativeResult<OwnedObjectPath> {
        let index = i32::try_from(index)
            .map_err(|_| NativeError::unavailable("the index of the interface is too large"))?;
        let reply = self.call(
            RESOLVED,
            RESOLVED_PATH,
            RESOLVED_MANAGER,
            "GetLink",
            &(index,),
        )?;
        reply
            .body()
            .deserialize::<OwnedObjectPath>()
            .map_err(|error| decode_error("GetLink", &error))
    }

    /// The DNS servers and search domains that systemd-resolved holds for the
    /// interface with `index`.
    pub(super) fn dns_state(&self, index: u32) -> NativeResult<DnsState> {
        let link = self.link_path(index)?;
        let servers = self.property(RESOLVED, link.as_str(), RESOLVED_LINK, "DNS")?;
        let servers = Vec::<(i32, Vec<u8>)>::try_from(servers)
            .map_err(|error| decode_error("DNS", &error))?;
        let domains = self.property(RESOLVED, link.as_str(), RESOLVED_LINK, "Domains")?;
        let domains = Vec::<(String, bool)>::try_from(domains)
            .map_err(|error| decode_error("Domains", &error))?;
        Ok(DnsState {
            servers: servers
                .iter()
                .filter_map(|(family, bytes)| server_text(*family, bytes))
                .collect(),
            search: domains
                .into_iter()
                .map(|(name, routing)| if routing { format!("~{name}") } else { name })
                .collect(),
        })
    }

    /// Sets the servers of the interface with `index`. No server returns the
    /// interface to the automatic ones.
    pub(super) fn dns_servers(&self, index: u32, servers: &[String]) -> NativeResult<()> {
        let wire = servers_to_wire(servers)
            .map_err(|message| NativeError::Failed(Error::new(ErrorCode::InvalidValue, message)))?;
        let number = i32::try_from(index)
            .map_err(|_| NativeError::unavailable("the index of the interface is too large"))?;
        if wire.is_empty() {
            self.call(
                RESOLVED,
                RESOLVED_PATH,
                RESOLVED_MANAGER,
                "RevertLink",
                &(number,),
            )?;
        } else {
            self.call(
                RESOLVED,
                RESOLVED_PATH,
                RESOLVED_MANAGER,
                "SetLinkDNS",
                &(number, wire),
            )?;
        }
        Ok(())
    }

    /// Sets the search domains of the interface with `index`.
    pub(super) fn dns_domains(&self, index: u32, search: &[String]) -> NativeResult<()> {
        let number = i32::try_from(index)
            .map_err(|_| NativeError::unavailable("the index of the interface is too large"))?;
        self.call(
            RESOLVED,
            RESOLVED_PATH,
            RESOLVED_MANAGER,
            "SetLinkDomains",
            &(number, domains_to_wire(search)),
        )?;
        Ok(())
    }

    /// The time zone that systemd-timedated reports.
    pub(super) fn timezone(&self) -> NativeResult<String> {
        let value = self.property(TIMEDATED, TIMEDATED_PATH, TIMEDATED, "Timezone")?;
        String::try_from(value).map_err(|error| decode_error("Timezone", &error))
    }

    /// Whether network time is switched on.
    pub(super) fn ntp(&self) -> NativeResult<bool> {
        let value = self.property(TIMEDATED, TIMEDATED_PATH, TIMEDATED, "NTP")?;
        bool::try_from(value).map_err(|error| decode_error("NTP", &error))
    }

    /// Sets the time zone.
    pub(super) fn set_timezone(&self, zone: &str) -> NativeResult<()> {
        self.call(
            TIMEDATED,
            TIMEDATED_PATH,
            TIMEDATED,
            "SetTimezone",
            &(zone, false),
        )
        .map(drop)
    }

    /// Switches network time.
    pub(super) fn set_ntp(&self, on: bool) -> NativeResult<()> {
        self.call(TIMEDATED, TIMEDATED_PATH, TIMEDATED, "SetNTP", &(on, false))
            .map(drop)
    }

    fn logind<B>(&self, method: &str, body: &B) -> NativeResult<Message>
    where
        B: serde::Serialize + zbus::DynamicType,
    {
        self.call(LOGIND, LOGIND_PATH, LOGIND_MANAGER, method, body)
    }

    /// Restarts or powers off the system now or after `minutes`.
    pub(super) fn power(&self, request: &PowerRequest) -> NativeResult<()> {
        if let Some(message) = &request.message {
            self.logind("SetWallMessage", &(message.as_str(), true))?;
        }
        match request.minutes {
            None => {
                let method = if request.reboot { "Reboot" } else { "PowerOff" };
                self.logind(method, &(false,))?;
            }
            Some(minutes) => {
                let when = schedule_microseconds(SystemTime::now(), minutes).ok_or_else(|| {
                    NativeError::Failed(Error::new(
                        ErrorCode::InvalidValue,
                        "the moment of the shutdown is out of range",
                    ))
                })?;
                let kind = if request.reboot { "reboot" } else { "poweroff" };
                self.logind("ScheduleShutdown", &(kind, when))?;
            }
        }
        Ok(())
    }

    /// Cancels a scheduled restart or shutdown.
    pub(super) fn cancel_power(&self) -> NativeResult<()> {
        self.logind("CancelScheduledShutdown", &())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn servers_are_sent_with_their_family() {
        let wire = servers_to_wire(&texts(&["1.1.1.1", "2606:4700:4700::1111"])).expect("servers");
        assert_eq!(wire[0], (2, vec![1, 1, 1, 1]));
        assert_eq!(wire[1].0, 10);
        assert_eq!(wire[1].1.len(), 16);
        assert_eq!(wire[1].1[0], 0x26);
        assert!(servers_to_wire(&[]).expect("no servers").is_empty());
    }

    #[test]
    fn a_name_is_not_a_server() {
        let reason = servers_to_wire(&texts(&["1.1.1.1", "dns.example"])).expect_err("an error");
        assert!(reason.contains("dns.example"), "{reason}");
    }

    #[test]
    fn a_tilde_marks_a_routing_only_domain() {
        assert_eq!(
            domains_to_wire(&texts(&["example.org", "~corp.example"])),
            vec![
                ("example.org".to_owned(), false),
                ("corp.example".to_owned(), true)
            ]
        );
        assert!(domains_to_wire(&[]).is_empty());
    }

    #[test]
    fn a_server_of_the_property_becomes_text() {
        assert_eq!(server_text(2, &[9, 9, 9, 9]).as_deref(), Some("9.9.9.9"));
        let mut address = vec![0u8; 16];
        address[0] = 0xfd;
        address[15] = 1;
        assert_eq!(server_text(10, &address).as_deref(), Some("fd00::1"));
        assert_eq!(server_text(2, &[1, 2, 3]), None);
        assert_eq!(server_text(0, &[]), None);
    }

    #[test]
    fn a_shutdown_is_scheduled_in_whole_minutes_from_now() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000);
        assert_eq!(schedule_microseconds(now, 0), Some(1_000_000_000));
        assert_eq!(
            schedule_microseconds(now, 5),
            Some(1_000_000_000 + 300_000_000)
        );
        assert_eq!(schedule_microseconds(now, u64::MAX), None);
        assert_eq!(
            schedule_microseconds(UNIX_EPOCH - Duration::from_secs(1), 1),
            None
        );
    }

    #[test]
    fn a_missing_service_is_unavailable_and_a_refusal_is_denied() {
        let absent = classify(
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "",
            "SetLinkDNS",
        );
        assert!(matches!(absent, NativeError::Unavailable(_)), "{absent:?}");
        let unowned = classify("org.freedesktop.DBus.Error.NameHasNoOwner", "", "GetLink");
        assert!(
            matches!(unowned, NativeError::Unavailable(_)),
            "{unowned:?}"
        );
        let refused = classify(
            "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired",
            "Interactive authentication required.",
            "SetNTP",
        );
        match refused {
            NativeError::Denied(message) => assert!(message.contains("SetNTP"), "{message}"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn another_error_of_the_service_is_a_failure_with_its_message() {
        let other = classify(
            "org.freedesktop.DBus.Error.InvalidArgs",
            "Invalid time zone",
            "SetTimezone",
        );
        match other {
            NativeError::Failed(error) => {
                assert_eq!(error.code(), ErrorCode::StageFailed);
                assert!(error.data().message.contains("Invalid time zone"));
            }
            unexpected => panic!("unexpected {unexpected:?}"),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
