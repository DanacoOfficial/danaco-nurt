// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::netlink
// Responsibility:   Reads, adds and removes routes through rtnetlink.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reads, adds and removes routes through rtnetlink.
//!
//! The messages are built and read as bytes by pure functions, so that the
//! tests need no privileges: [`dump_request`] and [`route_message`] build a
//! request, [`split_messages`] cuts a reply, and [`routes_from_dump`] turns
//! the answer of `RTM_GETROUTE` into the routes of the main table, as
//! `ip route show` lists them. Only the socket calls touch the system.

use std::ffi::{CStr, CString};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use libc::{c_char, c_void};
use nurt_contracts::error::{Error, ErrorCode};

use super::{NativeError, NativeResult};
use crate::admin::network::Route;

const RTM_NEWROUTE: u16 = 24;
const RTM_DELROUTE: u16 = 25;
const RTM_GETROUTE: u16 = 26;

const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;

const NLM_F_REQUEST: u16 = 0x1;
const NLM_F_ACK: u16 = 0x4;
const NLM_F_DUMP: u16 = 0x300;
const NLM_F_EXCL: u16 = 0x200;
const NLM_F_CREATE: u16 = 0x400;

const RTA_DST: u16 = 1;
const RTA_OIF: u16 = 4;
const RTA_GATEWAY: u16 = 5;
const RTA_PRIORITY: u16 = 6;
const RTA_TABLE: u16 = 15;

const RT_TABLE_MAIN: u8 = 254;
const RTPROT_BOOT: u8 = 3;
const RT_SCOPE_UNIVERSE: u8 = 0;
const RT_SCOPE_LINK: u8 = 253;
const RT_SCOPE_NOWHERE: u8 = 255;
const RTN_UNICAST: u8 = 1;
const RTM_F_CLONED: u32 = 0x200;

const AF_INET: u8 = 2;
const AF_INET6: u8 = 10;

const HEADER_LEN: usize = 16;
const RTMSG_LEN: usize = 12;
/// Seconds to wait for the answer of the kernel.
const REPLY_TIMEOUT_SECONDS: i64 = 5;
/// Bytes read from the socket at once.
const RECEIVE_BUFFER: usize = 32 * 1024;

/// Rounds a length up to a multiple of four, the alignment of netlink.
const fn align(length: usize) -> usize {
    (length + 3) & !3
}

/// Appends an attribute to `body`.
fn push_attr(body: &mut Vec<u8>, kind: u16, payload: &[u8]) {
    let length = u16::try_from(4 + payload.len()).unwrap_or(u16::MAX);
    body.extend_from_slice(&length.to_ne_bytes());
    body.extend_from_slice(&kind.to_ne_bytes());
    body.extend_from_slice(payload);
    while !body.len().is_multiple_of(4) {
        body.push(0);
    }
}

/// The 12 bytes of `struct rtmsg`.
fn rtmsg(family: u8, prefix: u8, protocol: u8, scope: u8, kind: u8) -> Vec<u8> {
    vec![
        family,
        prefix,
        0,
        0,
        RT_TABLE_MAIN,
        protocol,
        scope,
        kind,
        0,
        0,
        0,
        0,
    ]
}

/// A netlink message: header, then `body`.
fn message(kind: u16, flags: u16, seq: u32, body: &[u8]) -> Vec<u8> {
    let length = u32::try_from(HEADER_LEN + body.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(&length.to_ne_bytes());
    out.extend_from_slice(&kind.to_ne_bytes());
    out.extend_from_slice(&flags.to_ne_bytes());
    out.extend_from_slice(&seq.to_ne_bytes());
    out.extend_from_slice(&0u32.to_ne_bytes());
    out.extend_from_slice(body);
    out
}

/// The request that lists the routes of one address family.
pub(super) fn dump_request(v6: bool, seq: u32) -> Vec<u8> {
    let family = if v6 { AF_INET6 } else { AF_INET };
    let mut body = rtmsg(family, 0, 0, 0, 0);
    if let Some(byte) = body.get_mut(4) {
        *byte = 0;
    }
    message(RTM_GETROUTE, NLM_F_REQUEST | NLM_F_DUMP, seq, &body)
}

/// A destination as the kernel takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Destination {
    /// `AF_INET` or `AF_INET6`.
    pub family: u8,
    /// Bytes of the address; empty for the default route.
    pub address: Vec<u8>,
    /// Length of the prefix.
    pub prefix: u8,
}

/// Returns the family and the bytes of the address.
fn address_bytes(address: IpAddr) -> (u8, Vec<u8>) {
    match address {
        IpAddr::V4(v4) => (AF_INET, v4.octets().to_vec()),
        IpAddr::V6(v6) => (AF_INET6, v6.octets().to_vec()),
    }
}

/// The destination of `text`: `default`, an address or a network in CIDR form.
/// `gateway` decides the family of `default`.
pub(super) fn parse_destination(text: &str, gateway: Option<&str>) -> Result<Destination, String> {
    if text == "default" {
        let v6 = gateway.is_some_and(|gateway| gateway.contains(':'));
        return Ok(Destination {
            family: if v6 { AF_INET6 } else { AF_INET },
            address: Vec::new(),
            prefix: 0,
        });
    }
    let (address_text, prefix_text) = match text.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (text, None),
    };
    let address: IpAddr = address_text
        .parse()
        .map_err(|_| format!("`{text}` is not an address or a network"))?;
    let (family, bytes) = address_bytes(address);
    let longest = if family == AF_INET { 32 } else { 128 };
    let prefix = match prefix_text {
        None => longest,
        Some(prefix) => prefix
            .parse::<u8>()
            .ok()
            .filter(|prefix| *prefix <= longest)
            .ok_or_else(|| format!("`{text}` has no valid prefix length"))?,
    };
    Ok(Destination {
        family,
        address: bytes,
        prefix,
    })
}

/// Parses the text of a gateway for the family.
fn parse_gateway(text: &str, family: u8) -> Result<Vec<u8>, String> {
    let address: IpAddr = text
        .parse()
        .map_err(|_| format!("`{text}` is not a gateway address"))?;
    let (found, bytes) = address_bytes(address);
    if found == family {
        Ok(bytes)
    } else {
        Err(format!(
            "the gateway `{text}` is not of the address family of the destination"
        ))
    }
}

/// The request that adds or removes `route`; `ifindex` is the index of its
/// interface. Adding fails when the route exists; removing needs every
/// field that the route has.
pub(super) fn route_message(
    add: bool,
    route: &Route,
    ifindex: Option<u32>,
    seq: u32,
) -> Result<Vec<u8>, String> {
    let destination = parse_destination(&route.destination, route.gateway.as_deref())?;
    let gateway = match &route.gateway {
        Some(text) => Some(parse_gateway(text, destination.family)?),
        None => None,
    };
    let (protocol, scope, kind) = if add {
        let universe = gateway.is_some() || destination.family == AF_INET6;
        let scope = if universe {
            RT_SCOPE_UNIVERSE
        } else {
            RT_SCOPE_LINK
        };
        (RTPROT_BOOT, scope, RTN_UNICAST)
    } else {
        (0, RT_SCOPE_NOWHERE, 0)
    };
    let mut body = rtmsg(
        destination.family,
        destination.prefix,
        protocol,
        scope,
        kind,
    );
    if !destination.address.is_empty() {
        push_attr(&mut body, RTA_DST, &destination.address);
    }
    if let Some(index) = ifindex {
        push_attr(&mut body, RTA_OIF, &index.to_ne_bytes());
    }
    if let Some(bytes) = &gateway {
        push_attr(&mut body, RTA_GATEWAY, bytes);
    }
    if let Some(metric) = route.metric {
        push_attr(&mut body, RTA_PRIORITY, &metric.to_ne_bytes());
    }
    let (kind, flags) = if add {
        (
            RTM_NEWROUTE,
            NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE | NLM_F_EXCL,
        )
    } else {
        (RTM_DELROUTE, NLM_F_REQUEST | NLM_F_ACK)
    };
    Ok(message(kind, flags, seq, &body))
}

/// Reads a 16-bit number at the offset.
fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_ne_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// Reads a 32-bit number at the offset.
fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A message of a reply: its type, its flags and what follows the header.
pub(super) type Part<'a> = (u16, u16, &'a [u8]);

/// Cuts a reply into its messages.
pub(super) fn split_messages(buffer: &[u8]) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let mut at = 0;
    while at + HEADER_LEN <= buffer.len() {
        let Some(length) = u32_at(buffer, at).and_then(|length| usize::try_from(length).ok())
        else {
            break;
        };
        if length < HEADER_LEN || at + length > buffer.len() {
            break;
        }
        let kind = u16_at(buffer, at + 4).unwrap_or_default();
        let flags = u16_at(buffer, at + 6).unwrap_or_default();
        parts.push((
            kind,
            flags,
            buffer.get(at + HEADER_LEN..at + length).unwrap_or_default(),
        ));
        at += align(length);
    }
    parts
}

/// The attributes that follow the first `skip` bytes of `payload`.
pub(super) fn attributes(payload: &[u8], skip: usize) -> Vec<(u16, &[u8])> {
    let mut found = Vec::new();
    let mut at = skip;
    while at + 4 <= payload.len() {
        let Some(length) = u16_at(payload, at).map(usize::from) else {
            break;
        };
        let kind = u16_at(payload, at + 2).unwrap_or_default();
        if length < 4 || at + length > payload.len() {
            break;
        }
        found.push((kind, payload.get(at + 4..at + length).unwrap_or_default()));
        at += align(length);
    }
    found
}

/// Returns the text of the address of the family.
fn address_text(family: u8, bytes: &[u8]) -> Option<String> {
    match family {
        AF_INET => Some(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?).to_string()),
        AF_INET6 => Some(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?).to_string()),
        _ => None,
    }
}

/// Returns the 32-bit number of the attribute of the kind.
fn attribute_u32(attributes: &[(u16, &[u8])], kind: u16) -> Option<u32> {
    attributes
        .iter()
        .find(|(found, _)| *found == kind)
        .and_then(|(_, bytes)| u32_at(bytes, 0))
}

/// Returns the bytes of the attribute of the kind.
fn attribute_bytes<'a>(attributes: &[(u16, &'a [u8])], kind: u16) -> Option<&'a [u8]> {
    attributes
        .iter()
        .find(|(found, _)| *found == kind)
        .map(|(_, bytes)| *bytes)
}

/// The text of the destination of a route as `ip` prints it.
fn destination_text(family: u8, prefix: u8, address: Option<&[u8]>) -> Option<String> {
    let longest = if family == AF_INET { 32 } else { 128 };
    match address {
        None if prefix == 0 => Some("default".to_owned()),
        None => None,
        Some(bytes) => {
            let text = address_text(family, bytes)?;
            if prefix == longest {
                Some(text)
            } else if prefix == 0 && bytes.iter().all(|byte| *byte == 0) {
                Some("default".to_owned())
            } else {
                Some(format!("{text}/{prefix}"))
            }
        }
    }
}

/// The route of one `RTM_NEWROUTE` message of a dump; `None` for a route of
/// another table, a cached route and a message that cannot be read.
pub(super) fn parse_route(payload: &[u8], names: &dyn Fn(u32) -> Option<String>) -> Option<Route> {
    if payload.len() < RTMSG_LEN {
        return None;
    }
    let &[family, prefix, _, _, table, ..] = payload else {
        return None;
    };
    let flags = u32_at(payload, 8).unwrap_or_default();
    let found = attributes(payload, RTMSG_LEN);
    let table = attribute_u32(&found, RTA_TABLE).unwrap_or(u32::from(table));
    if table != u32::from(RT_TABLE_MAIN) || flags & RTM_F_CLONED != 0 {
        return None;
    }
    let destination = destination_text(family, prefix, attribute_bytes(&found, RTA_DST))?;
    Some(Route {
        destination,
        gateway: attribute_bytes(&found, RTA_GATEWAY).and_then(|bytes| address_text(family, bytes)),
        interface: attribute_u32(&found, RTA_OIF).and_then(names),
        metric: attribute_u32(&found, RTA_PRIORITY),
    })
}

/// The routes of the main table in the answer to a dump request.
pub(super) fn routes_from_dump(reply: &[u8], names: &dyn Fn(u32) -> Option<String>) -> Vec<Route> {
    split_messages(reply)
        .into_iter()
        .filter(|(kind, _, _)| *kind == RTM_NEWROUTE)
        .filter_map(|(_, _, payload)| parse_route(payload, names))
        .collect()
}

/// The errno of an `NLMSG_ERROR` message, 0 for an acknowledgement.
pub(super) fn error_number(payload: &[u8]) -> Option<i32> {
    let raw = payload.get(..4)?;
    let value = i32::from_ne_bytes(raw.try_into().ok()?);
    Some(value.saturating_abs())
}

/// The name of the interface with `index`.
fn interface_name(index: u32) -> Option<String> {
    let mut buffer: [c_char; libc::IF_NAMESIZE] = [0; libc::IF_NAMESIZE];
    // SAFETY: `buffer` holds `IF_NAMESIZE` bytes, the size that
    // `if_indextoname` requires.
    let name = unsafe { libc::if_indextoname(index, buffer.as_mut_ptr()) };
    if name.is_null() {
        return None;
    }
    // SAFETY: on success the buffer holds a NUL-terminated name.
    let text = unsafe { CStr::from_ptr(buffer.as_ptr()) };
    text.to_str().ok().map(str::to_owned)
}

/// The index of the interface called `name`.
pub(super) fn interface_index(name: &str) -> Option<u32> {
    let name_c = CString::new(name).ok()?;
    // SAFETY: `name_c` is a NUL-terminated string that outlives the call.
    let index = unsafe { libc::if_nametoindex(name_c.as_ptr()) };
    (index != 0).then_some(index)
}

/// A netlink socket of the family `NETLINK_ROUTE`.
struct Socket {
    descriptor: OwnedFd,
}

impl Socket {
    /// Opens the socket of the kernel.
    fn open() -> NativeResult<Self> {
        // SAFETY: `socket` takes three integers and returns a descriptor or -1.
        let raw = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                libc::NETLINK_ROUTE,
            )
        };
        if raw < 0 {
            let error = std::io::Error::last_os_error();
            return Err(NativeError::unavailable(format!(
                "no netlink socket: {error}"
            )));
        }
        // SAFETY: the kernel returned a new descriptor that nothing else owns.
        let descriptor = unsafe { OwnedFd::from_raw_fd(raw) };
        let socket = Self { descriptor };
        socket.limit_wait()?;
        Ok(socket)
    }

    /// Limits the time of a wait on the socket.
    fn limit_wait(&self) -> NativeResult<()> {
        let timeout = libc::timeval {
            tv_sec: REPLY_TIMEOUT_SECONDS,
            tv_usec: 0,
        };
        // SAFETY: the option value is a `timeval` and the length passed is its
        // size; both live until the call returns.
        let code = unsafe {
            libc::setsockopt(
                self.descriptor.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&raw const timeout).cast::<c_void>(),
                num_traits::AsPrimitive::<libc::socklen_t>::as_(size_of::<libc::timeval>()),
            )
        };
        if code == 0 {
            Ok(())
        } else {
            Err(NativeError::unavailable(format!(
                "cannot set the timeout of the netlink socket: {}",
                std::io::Error::last_os_error()
            )))
        }
    }

    /// Sends the request to the kernel.
    fn send(&self, request: &[u8]) -> NativeResult<()> {
        // SAFETY: a zeroed `sockaddr_nl` is valid; the family is set below.
        let mut kernel: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        kernel.nl_family = num_traits::AsPrimitive::<libc::sa_family_t>::as_(libc::AF_NETLINK);
        // SAFETY: `request` is readable for its length, `kernel` is a valid
        // `sockaddr_nl` and the length passed is its size.
        let sent = unsafe {
            libc::sendto(
                self.descriptor.as_raw_fd(),
                request.as_ptr().cast::<c_void>(),
                request.len(),
                0,
                (&raw const kernel).cast::<libc::sockaddr>(),
                num_traits::AsPrimitive::<libc::socklen_t>::as_(size_of::<libc::sockaddr_nl>()),
            )
        };
        if sent < 0 {
            return Err(NativeError::unavailable(format!(
                "cannot send to the kernel: {}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(())
    }

    /// Receives a message of the kernel into the buffer.
    fn receive(&self, buffer: &mut [u8]) -> NativeResult<usize> {
        // SAFETY: `buffer` is writable for its whole length, which is the size
        // passed to `recv`.
        let count = unsafe {
            libc::recv(
                self.descriptor.as_raw_fd(),
                buffer.as_mut_ptr().cast::<c_void>(),
                buffer.len(),
                0,
            )
        };
        usize::try_from(count).map_err(|_| {
            NativeError::Failed(Error::new(
                ErrorCode::StageFailed,
                format!(
                    "the kernel did not answer the netlink request: {}",
                    std::io::Error::last_os_error()
                ),
            ))
        })
    }

    /// Sends `request` and returns the data messages of the answer. A dump
    /// ends with `NLMSG_DONE`; a change ends with its acknowledgement.
    fn exchange(&self, request: &[u8], dump: bool) -> NativeResult<Vec<u8>> {
        self.send(request)?;
        let mut data: Vec<u8> = Vec::new();
        let mut buffer = vec![0u8; RECEIVE_BUFFER];
        loop {
            let count = self.receive(&mut buffer)?;
            let chunk = buffer.get(..count).unwrap_or_default();
            if dump {
                data.extend_from_slice(chunk);
            }
            for (kind, _, payload) in split_messages(chunk) {
                match kind {
                    NLMSG_DONE => return Ok(data),
                    NLMSG_ERROR => return acknowledged(payload, data),
                    _ => {}
                }
            }
            if count == 0 {
                return Ok(data);
            }
        }
    }
}

/// The end of an exchange: an acknowledgement or the error of the kernel.
fn acknowledged(payload: &[u8], data: Vec<u8>) -> NativeResult<Vec<u8>> {
    match error_number(payload) {
        Some(0) => Ok(data),
        Some(number) => Err(kernel_error(number)),
        None => Err(NativeError::Failed(Error::new(
            ErrorCode::StageFailed,
            "the kernel sent a netlink error without a number",
        ))),
    }
}

/// Builds the error of a code of the kernel.
fn kernel_error(number: i32) -> NativeError {
    let error = std::io::Error::from_raw_os_error(number);
    match number {
        libc::EPERM | libc::EACCES => NativeError::denied(format!("the kernel refused: {error}")),
        libc::EPROTONOSUPPORT | libc::EAFNOSUPPORT => {
            NativeError::unavailable(format!("the kernel has no such route family: {error}"))
        }
        _ => NativeError::Failed(Error::new(
            ErrorCode::StageFailed,
            format!("the kernel refused the route: {error}"),
        )),
    }
}

/// The routes of the main table of one address family.
pub(super) fn routes(v6: bool) -> NativeResult<Vec<Route>> {
    let socket = Socket::open()?;
    let reply = socket.exchange(&dump_request(v6, 1), true)?;
    Ok(routes_from_dump(&reply, &interface_name))
}

/// Adds or removes the route.
fn change(add: bool, route: &Route) -> NativeResult<()> {
    let ifindex = match &route.interface {
        Some(name) => Some(interface_index(name).ok_or_else(|| {
            NativeError::Failed(Error::new(
                ErrorCode::NotFound,
                format!("there is no interface `{name}`"),
            ))
        })?),
        None => None,
    };
    let request = route_message(add, route, ifindex, 2)
        .map_err(|message| NativeError::Failed(Error::new(ErrorCode::InvalidValue, message)))?;
    let socket = Socket::open()?;
    socket.exchange(&request, false).map(drop)
}

/// Adds `route` to the main table.
pub(super) fn add(route: &Route) -> NativeResult<()> {
    change(true, route)
}

/// Removes `route` from the main table.
pub(super) fn remove(route: &Route) -> NativeResult<()> {
    change(false, route)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a route for the tests.
    fn route(destination: &str, gateway: Option<&str>, interface: Option<&str>) -> Route {
        Route {
            destination: destination.to_owned(),
            gateway: gateway.map(str::to_owned),
            interface: interface.map(str::to_owned),
            metric: None,
        }
    }

    /// Returns the name of the interface with the index for the tests.
    fn names(index: u32) -> Option<String> {
        match index {
            2 => Some("eth0".to_owned()),
            3 => Some("wlan0".to_owned()),
            _ => None,
        }
    }

    /// One `RTM_NEWROUTE` message as the kernel sends it in a dump.
    fn dumped(
        family: u8,
        prefix: u8,
        table: u8,
        flags: u32,
        attributes: &[(u16, Vec<u8>)],
    ) -> Vec<u8> {
        let mut body = rtmsg(family, prefix, 3, 0, 1);
        body[4] = table;
        body[8..12].copy_from_slice(&flags.to_ne_bytes());
        for (kind, payload) in attributes {
            push_attr(&mut body, *kind, payload);
        }
        message(RTM_NEWROUTE, 0x2, 1, &body)
    }

    /// Covers the case: a dump request has the layout of the kernel.
    #[test]
    fn a_dump_request_has_the_layout_of_the_kernel() {
        let request = dump_request(false, 7);
        assert_eq!(request.len(), 28);
        assert_eq!(&request[0..4], &28u32.to_ne_bytes());
        assert_eq!(&request[4..6], &26u16.to_ne_bytes());
        assert_eq!(&request[6..8], &0x301u16.to_ne_bytes());
        assert_eq!(&request[8..12], &7u32.to_ne_bytes());
        assert_eq!(&request[12..16], &[0, 0, 0, 0]);
        assert_eq!(request[16], 2);
        assert_eq!(&request[17..28], &[0; 11]);
        assert_eq!(dump_request(true, 1)[16], 10);
    }

    /// Covers the case: an added route carries destination interface gateway and metric.
    #[test]
    fn an_added_route_carries_destination_interface_gateway_and_metric() {
        let mut wanted = route("10.9.0.0/16", Some("192.0.2.1"), Some("eth0"));
        wanted.metric = Some(321);
        let request = route_message(true, &wanted, Some(2), 2).expect("a request");
        assert_eq!(request.len(), 60);
        let parts = split_messages(&request);
        assert_eq!(parts.len(), 1);
        let (kind, flags, payload) = parts[0];
        assert_eq!(kind, RTM_NEWROUTE);
        assert_eq!(flags, 0x605);
        assert_eq!(
            &payload[..RTMSG_LEN],
            &[2, 16, 0, 0, 254, 3, 0, 1, 0, 0, 0, 0]
        );
        let found = attributes(payload, RTMSG_LEN);
        assert_eq!(found.len(), 4);
        assert_eq!(attribute_bytes(&found, RTA_DST), Some(&[10, 9, 0, 0][..]));
        assert_eq!(
            attribute_bytes(&found, RTA_GATEWAY),
            Some(&[192, 0, 2, 1][..])
        );
        assert_eq!(attribute_u32(&found, RTA_OIF), Some(2));
        assert_eq!(attribute_u32(&found, RTA_PRIORITY), Some(321));
    }

    /// Covers the case: a route on the link has the scope link.
    #[test]
    fn a_route_on_the_link_has_the_scope_link() {
        let wanted = route("192.168.7.0/24", None, Some("eth0"));
        let request = route_message(true, &wanted, Some(2), 1).expect("a request");
        let (_, _, payload) = split_messages(&request)[0];
        assert_eq!(payload[6], RT_SCOPE_LINK);
        assert_eq!(attributes(payload, RTMSG_LEN).len(), 2);
    }

    /// Covers the case: a default route has no destination attribute.
    #[test]
    fn a_default_route_has_no_destination_attribute() {
        let wanted = route("default", Some("203.0.113.1"), None);
        let request = route_message(true, &wanted, None, 1).expect("a request");
        let (_, _, payload) = split_messages(&request)[0];
        assert_eq!(payload[0], 2);
        assert_eq!(payload[1], 0);
        assert!(attribute_bytes(&attributes(payload, RTMSG_LEN), RTA_DST).is_none());
    }

    /// Covers the case: the family of a default route follows its gateway.
    #[test]
    fn the_family_of_a_default_route_follows_its_gateway() {
        let wanted = route("default", Some("fe80::1"), Some("eth0"));
        let request = route_message(true, &wanted, Some(2), 1).expect("a request");
        let (_, _, payload) = split_messages(&request)[0];
        assert_eq!(payload[0], 10);
        let gateway = attribute_bytes(&attributes(payload, RTMSG_LEN), RTA_GATEWAY);
        assert_eq!(gateway.map(<[u8]>::len), Some(16));
    }

    /// Covers the case: a host route has the longest prefix.
    #[test]
    fn a_host_route_has_the_longest_prefix() {
        let destination = parse_destination("198.51.100.5", None).expect("a destination");
        assert_eq!(destination.prefix, 32);
        let destination = parse_destination("2001:db8::5", None).expect("a destination");
        assert_eq!(destination.prefix, 128);
        assert_eq!(destination.family, AF_INET6);
    }

    /// Covers the case: a removed route matches by its fields.
    #[test]
    fn a_removed_route_matches_by_its_fields() {
        let mut wanted = route("10.9.0.0/16", Some("192.0.2.1"), Some("eth0"));
        wanted.metric = Some(100);
        let request = route_message(false, &wanted, Some(2), 3).expect("a request");
        let (kind, flags, payload) = split_messages(&request)[0];
        assert_eq!(kind, RTM_DELROUTE);
        assert_eq!(flags, 0x5);
        assert_eq!(payload[5], 0);
        assert_eq!(payload[6], RT_SCOPE_NOWHERE);
        assert_eq!(payload[7], 0);
        assert_eq!(attributes(payload, RTMSG_LEN).len(), 4);
    }

    /// Covers the case: invalid routes are refused with a reason.
    #[test]
    fn invalid_routes_are_refused_with_a_reason() {
        let wrong_prefix = route("10.0.0.0/33", None, Some("eth0"));
        assert!(route_message(true, &wrong_prefix, Some(2), 1).is_err());
        let wrong_text = route("not-an-address", None, Some("eth0"));
        assert!(route_message(true, &wrong_text, Some(2), 1).is_err());
        let mixed = route("10.0.0.0/8", Some("fe80::1"), Some("eth0"));
        let reason = route_message(true, &mixed, Some(2), 1).expect_err("an error");
        assert!(reason.contains("address family"), "{reason}");
    }

    /// Covers the case: a dump becomes the routes of the main table.
    #[test]
    fn a_dump_becomes_the_routes_of_the_main_table() {
        let mut reply = Vec::new();
        reply.extend(dumped(
            2,
            0,
            254,
            0,
            &[
                (RTA_GATEWAY, vec![203, 0, 113, 1]),
                (RTA_OIF, 2u32.to_ne_bytes().to_vec()),
                (RTA_PRIORITY, 100u32.to_ne_bytes().to_vec()),
            ],
        ));
        reply.extend(dumped(
            2,
            16,
            254,
            0,
            &[
                (RTA_DST, vec![10, 9, 0, 0]),
                (RTA_GATEWAY, vec![203, 0, 113, 5]),
                (RTA_OIF, 2u32.to_ne_bytes().to_vec()),
            ],
        ));
        reply.extend(dumped(
            2,
            24,
            254,
            0,
            &[
                (RTA_DST, vec![192, 168, 1, 0]),
                (RTA_OIF, 3u32.to_ne_bytes().to_vec()),
            ],
        ));
        reply.extend(dumped(
            2,
            32,
            254,
            0,
            &[
                (RTA_DST, vec![198, 51, 100, 5]),
                (RTA_OIF, 2u32.to_ne_bytes().to_vec()),
            ],
        ));
        let routes = routes_from_dump(&reply, &names);
        assert_eq!(routes.len(), 4);
        assert_eq!(
            routes[0],
            Route {
                destination: "default".to_owned(),
                gateway: Some("203.0.113.1".to_owned()),
                interface: Some("eth0".to_owned()),
                metric: Some(100),
            }
        );
        assert_eq!(routes[1].destination, "10.9.0.0/16");
        assert_eq!(routes[1].gateway.as_deref(), Some("203.0.113.5"));
        assert_eq!(routes[1].metric, None);
        assert_eq!(routes[2].destination, "192.168.1.0/24");
        assert_eq!(routes[2].gateway, None);
        assert_eq!(routes[2].interface.as_deref(), Some("wlan0"));
        assert_eq!(routes[3].destination, "198.51.100.5");
    }

    /// Covers the case: other tables and cached routes are left out.
    #[test]
    fn other_tables_and_cached_routes_are_left_out() {
        let mut reply = Vec::new();
        reply.extend(dumped(2, 8, 255, 0, &[(RTA_DST, vec![127, 0, 0, 0])]));
        reply.extend(dumped(
            2,
            8,
            252,
            0,
            &[
                (RTA_DST, vec![10, 0, 0, 0]),
                (RTA_TABLE, 100u32.to_ne_bytes().to_vec()),
            ],
        ));
        reply.extend(dumped(
            2,
            8,
            254,
            RTM_F_CLONED,
            &[(RTA_DST, vec![10, 1, 0, 0])],
        ));
        reply.extend(dumped(
            2,
            8,
            252,
            0,
            &[
                (RTA_DST, vec![10, 2, 0, 0]),
                (RTA_TABLE, 254u32.to_ne_bytes().to_vec()),
            ],
        ));
        let routes = routes_from_dump(&reply, &names);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].destination, "10.2.0.0/8");
    }

    /// Covers the case: an ipv6 dump is read with compressed addresses.
    #[test]
    fn an_ipv6_dump_is_read_with_compressed_addresses() {
        let mut destination = vec![0u8; 16];
        destination[0] = 0xfe;
        destination[1] = 0x80;
        let mut gateway = vec![0u8; 16];
        gateway[0] = 0xfe;
        gateway[1] = 0x80;
        gateway[15] = 1;
        let mut reply = dumped(
            10,
            64,
            254,
            0,
            &[
                (RTA_DST, destination),
                (RTA_OIF, 2u32.to_ne_bytes().to_vec()),
                (RTA_PRIORITY, 256u32.to_ne_bytes().to_vec()),
            ],
        );
        reply.extend(dumped(
            10,
            0,
            254,
            0,
            &[
                (RTA_GATEWAY, gateway),
                (RTA_OIF, 2u32.to_ne_bytes().to_vec()),
            ],
        ));
        let routes = routes_from_dump(&reply, &names);
        assert_eq!(routes.len(), 2);
        assert_eq!(routes[0].destination, "fe80::/64");
        assert_eq!(routes[0].metric, Some(256));
        assert_eq!(routes[1].destination, "default");
        assert_eq!(routes[1].gateway.as_deref(), Some("fe80::1"));
    }

    /// Covers the case: a truncated reply yields what is complete.
    #[test]
    fn a_truncated_reply_yields_what_is_complete() {
        let one = dumped(2, 16, 254, 0, &[(RTA_DST, vec![10, 9, 0, 0])]);
        let mut reply = one.clone();
        reply.extend_from_slice(&one[..one.len() - 5]);
        assert_eq!(routes_from_dump(&reply, &names).len(), 1);
        assert!(routes_from_dump(&[1, 2, 3], &names).is_empty());
        assert!(routes_from_dump(&[], &names).is_empty());
    }

    /// Covers the case: done and error messages are recognised.
    #[test]
    fn done_and_error_messages_are_recognised() {
        let done = message(NLMSG_DONE, 0x2, 1, &0i32.to_ne_bytes());
        assert_eq!(split_messages(&done)[0].0, NLMSG_DONE);
        let mut body = (-17i32).to_ne_bytes().to_vec();
        body.extend_from_slice(&[0; 16]);
        let error = message(NLMSG_ERROR, 0, 2, &body);
        let (kind, _, payload) = split_messages(&error)[0];
        assert_eq!(kind, NLMSG_ERROR);
        assert_eq!(error_number(payload), Some(17));
        assert_eq!(error_number(&[1, 2]), None);
        assert_eq!(error_number(&0i32.to_ne_bytes()), Some(0));
    }

    /// Covers the case: errors of the kernel are sorted by cause.
    #[test]
    fn errors_of_the_kernel_are_sorted_by_cause() {
        assert!(matches!(kernel_error(libc::EPERM), NativeError::Denied(_)));
        assert!(matches!(
            kernel_error(libc::EAFNOSUPPORT),
            NativeError::Unavailable(_)
        ));
        match kernel_error(libc::EEXIST) {
            NativeError::Failed(error) => assert!(error.data().message.contains("exists")),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: attributes are padded to four bytes.
    #[test]
    fn attributes_are_padded_to_four_bytes() {
        let mut body = Vec::new();
        push_attr(&mut body, RTA_DST, &[1, 2, 3]);
        assert_eq!(body.len(), 8);
        assert_eq!(&body[0..2], &7u16.to_ne_bytes());
        let found = attributes(&body, 0);
        assert_eq!(found, vec![(RTA_DST, &[1u8, 2, 3][..])]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
