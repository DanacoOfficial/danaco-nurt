// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::net
// Responsibility:   System.Net: IPAddress, Dns, WebUtility, HttpUtility, TcpClient, Ping, ServicePointManager.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Net` types other than HTTP (see `http.rs`).
//!
//! Name resolution and ping go through the system gateway as the `network.resolve` and
//! `network.ping` commands of the engine, so zones and consent apply as they
//! do for the cmdlets. Without a gateway name resolution uses the system
//! resolver and ping reports that it is unavailable. `TcpClient` has no engine
//! command to go through: it resolves the host through the gateway and then
//! opens the socket itself.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::LazyLock;
use std::time::Duration;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::gateway::{GatewayOptions, GatewayResult, nurt_string};
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::diag::completed_task;
use crate::util::{
    arg_null, byte_array, enum_value, format_error, no_ctor, set_ref, text_arg, to_bytes, to_i32,
    to_usize, typed_array,
};

const NET: &str = "System.Net";

/// Runs `program` through the gateway; `None` when the session has none.
pub(crate) fn run_gateway(
    cx: &mut dyn CallContext,
    program: &str,
) -> Result<Option<GatewayResult>, RuntimeError> {
    match cx.system() {
        Some(gateway) => {
            let options = GatewayOptions {
                preview: false,
                base: Some(cx.process_directory()),
                environment: cx.environment(),
            };
            Ok(Some(gateway.run_program(program, &options)?))
        }
        None => Ok(None),
    }
}

/// Builds the socket error with the message.
fn socket_error(message: &str) -> RuntimeError {
    RuntimeError::new("System.Net.Sockets.SocketException", message)
}

// ---------------------------------------------------------------------------
// ServicePointManager
// ---------------------------------------------------------------------------

struct ServicePointState {
    protocol: i128,
    accept_any_certificate: bool,
    expect_100: bool,
    connection_limit: i32,
    check_revocation: bool,
}

static SERVICE_POINT: LazyLock<Mutex<ServicePointState>> = LazyLock::new(|| {
    Mutex::new(ServicePointState {
        protocol: 0,
        accept_any_certificate: false,
        expect_100: true,
        connection_limit: 2,
        check_revocation: false,
    })
});

/// Whether a script asked to accept every server certificate, through
/// `ServicePointManager.ServerCertificateValidationCallback`.
pub(crate) fn accept_any_certificate() -> bool {
    SERVICE_POINT.lock().accept_any_certificate
}

/// `System.Net.ServicePointManager`.
pub(crate) struct ServicePointModule;

impl Module for ServicePointModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let state = SERVICE_POINT.lock();
        Ok(match name {
            "securityprotocol" => Some(enum_value(
                &format!("{NET}.SecurityProtocolType"),
                state.protocol,
            )),
            "expect100continue" => Some(Value::Bool(state.expect_100)),
            "defaultconnectionlimit" => Some(Value::Int32(state.connection_limit)),
            "checkcertificaterevocationlist" => Some(Value::Bool(state.check_revocation)),
            "servercertificatevalidationcallback" => Some(Value::Null),
            _ => None,
        })
    }

    /// Sets the static member with the name to the value.
    fn static_set(
        &self,
        _ty: &BclType,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        match name {
            "securityprotocol" => {
                let found = crate::util::enum_arg(&value, crate::enums::SECURITY_PROTOCOL)
                    .ok_or_else(|| crate::util::arg_range("value"))?;
                SERVICE_POINT.lock().protocol = found;
                Ok(true)
            }
            "expect100continue" => {
                let flag = crate::util::to_bool(cx, &value);
                SERVICE_POINT.lock().expect_100 = flag;
                Ok(true)
            }
            "defaultconnectionlimit" => {
                let limit = to_i32(cx, &value)?;
                SERVICE_POINT.lock().connection_limit = limit;
                Ok(true)
            }
            "checkcertificaterevocationlist" => {
                let flag = crate::util::to_bool(cx, &value);
                SERVICE_POINT.lock().check_revocation = flag;
                Ok(true)
            }
            "servercertificatevalidationcallback" => {
                SERVICE_POINT.lock().accept_any_certificate =
                    matches!(value, Value::ScriptBlock(_));
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "SecurityProtocol",
                    "System.Net.SecurityProtocolType SecurityProtocol {get;set;}",
                ),
                ("Expect100Continue", "bool Expect100Continue {get;set;}"),
                (
                    "DefaultConnectionLimit",
                    "int DefaultConnectionLimit {get;set;}",
                ),
                (
                    "CheckCertificateRevocationList",
                    "bool CheckCertificateRevocationList {get;set;}",
                ),
                (
                    "ServerCertificateValidationCallback",
                    "object ServerCertificateValidationCallback {get;set;}",
                ),
            ],
            true,
        )
    }
}

// ---------------------------------------------------------------------------
// IPAddress
// ---------------------------------------------------------------------------

/// State of an `IPAddress`.
pub(crate) struct IpData(pub(crate) IpAddr);

/// Builds the IP address value.
pub(crate) fn ip_value(address: IpAddr) -> ValueResult {
    make(&format!("{NET}.IPAddress"), IpData(address))
}

/// Returns the IP address held by the value.
fn ip_of(value: &Value) -> Option<IpAddr> {
    state_of::<IpData>(value).map(|d| d.0)
}

/// Parses the text into an IP address.
fn parse_address(text: &str) -> Option<IpAddr> {
    let trimmed = text.trim();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(trimmed);
    let without_scope = unbracketed.split('%').next().unwrap_or(unbracketed);
    without_scope.parse::<IpAddr>().ok()
}

/// Builds the error that reports an invalid IP address.
fn invalid_address() -> RuntimeError {
    format_error("An invalid IP address was specified.")
}

/// Builds the IP address from the bytes.
fn address_from_bytes(bytes: &[u8]) -> Result<IpAddr, RuntimeError> {
    if let Ok(octets) = <[u8; 4]>::try_from(bytes) {
        return Ok(IpAddr::V4(Ipv4Addr::from(octets)));
    }
    if let Ok(octets) = <[u8; 16]>::try_from(bytes) {
        return Ok(IpAddr::V6(Ipv6Addr::from(octets)));
    }
    Err(RuntimeError::argument(
        "An invalid IP address was specified. (Parameter 'address')",
    ))
}

/// Returns whether the address is a loopback address.
fn is_loopback(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|mapped| mapped.is_loopback())
        }
    }
}

/// `System.Net.IPAddress`.
pub(crate) struct IpModule;

impl Module for IpModule {
    /// Constructs the IP address from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [array @ Value::Array(_)] => ip_value(address_from_bytes(&to_bytes(cx, array)?)?),
            [single] => {
                let number = crate::util::to_i64(cx, single)?;
                let octets = num_traits::AsPrimitive::<u32>::as_(number).to_le_bytes();
                ip_value(IpAddr::V4(Ipv4Addr::from(octets)))
            }
            _ => Err(no_ctor(&ty.name)),
        }
    }

    /// Converts the value to an IP address.
    fn convert_from(
        &self,
        _ty: &BclType,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match value {
            Value::String(text) => match parse_address(text) {
                Some(address) => Ok(Some(ip_value(address)?)),
                None => Err(invalid_address()),
            },
            _ => Ok(None),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let address = match name {
            "any" => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            "loopback" => IpAddr::V4(Ipv4Addr::LOCALHOST),
            "broadcast" => IpAddr::V4(Ipv4Addr::BROADCAST),
            "none" => IpAddr::V4(Ipv4Addr::BROADCAST),
            "ipv6any" => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            "ipv6loopback" => IpAddr::V6(Ipv6Addr::LOCALHOST),
            "ipv6none" => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            _ => return Ok(None),
        };
        Ok(Some(ip_value(address)?))
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("parse", 1) => {
                if arg(args, 0).is_null() {
                    return Err(arg_null("ipString"));
                }
                match parse_address(&text_arg(cx, &arg(args, 0))) {
                    Some(address) => Ok(Some(ip_value(address)?)),
                    None => Err(invalid_address()),
                }
            }
            ("tryparse", 2) => {
                let text = text_arg(cx, &arg(args, 0));
                match parse_address(&text) {
                    Some(address) => {
                        set_ref(&arg(args, 1), ip_value(address)?);
                        Ok(Some(Value::Bool(true)))
                    }
                    None => {
                        set_ref(&arg(args, 1), Value::Null);
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            ("isloopback", 1) => match ip_of(&arg(args, 0)) {
                Some(address) => Ok(Some(Value::Bool(is_loopback(address)))),
                None => Err(arg_null("address")),
            },
            ("hosttonetworkorder" | "networktohostorder", 1) => {
                let number = crate::util::to_i64(cx, &arg(args, 0))?;
                Ok(Some(Value::Int64(number.swap_bytes())))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<IpData>() else {
            return Ok(None);
        };
        Ok(match (name, data.0) {
            ("addressfamily", IpAddr::V4(_)) => {
                Some(enum_value("System.Net.Sockets.AddressFamily", 2))
            }
            ("addressfamily", IpAddr::V6(_)) => {
                Some(enum_value("System.Net.Sockets.AddressFamily", 23))
            }
            ("isipv6linklocal", IpAddr::V6(v6)) => Some(Value::Bool(
                v6.segments().first().is_some_and(|s| s & 0xffc0 == 0xfe80),
            )),
            ("isipv6linklocal", IpAddr::V4(_)) => Some(Value::Bool(false)),
            ("isipv6multicast", IpAddr::V6(v6)) => Some(Value::Bool(v6.is_multicast())),
            ("isipv6multicast", IpAddr::V4(_)) => Some(Value::Bool(false)),
            ("isipv4mappedtoipv6", IpAddr::V6(v6)) => {
                Some(Value::Bool(v6.to_ipv4_mapped().is_some()))
            }
            ("isipv4mappedtoipv6", IpAddr::V4(_)) => Some(Value::Bool(false)),
            ("scopeid", IpAddr::V6(_)) => Some(Value::Int64(0)),
            ("address", IpAddr::V4(v4)) => {
                let octets = v4.octets();
                Some(Value::Int64(i64::from(u32::from_le_bytes(octets))))
            }
            _ => {
                let _ = cx;
                None
            }
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<IpData>() else {
            return Ok(None);
        };
        match (name, args.len(), data.0) {
            ("getaddressbytes", 0, IpAddr::V4(v4)) => Ok(Some(byte_array(cx, &v4.octets()))),
            ("getaddressbytes", 0, IpAddr::V6(v6)) => Ok(Some(byte_array(cx, &v6.octets()))),
            ("maptoipv6", 0, IpAddr::V4(v4)) => {
                Ok(Some(ip_value(IpAddr::V6(v4.to_ipv6_mapped()))?))
            }
            ("maptoipv6", 0, IpAddr::V6(_)) => Ok(Some(obj.this())),
            ("maptoipv4", 0, IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
                Some(v4) => Ok(Some(ip_value(IpAddr::V4(v4))?)),
                None => Err(RuntimeError::new(
                    "System.Net.Sockets.SocketException",
                    "The address is not an IPv4-mapped IPv6 address.",
                )),
            },
            ("maptoipv4", 0, IpAddr::V4(_)) => Ok(Some(obj.this())),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<IpData>()
            .map(|d| d.0.to_string())
            .unwrap_or_default()
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<IpData>(), ip_of(other)) {
            (Some(left), Some(right)) => left.0 == right,
            _ => false,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<IpData>().map(|d| format!("ip:{}", d.0))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Parse", "System.Net.IPAddress Parse(string ipString)"),
                (
                    "TryParse",
                    "bool TryParse(string ipString, [ref] System.Net.IPAddress address)",
                ),
                (
                    "IsLoopback",
                    "bool IsLoopback(System.Net.IPAddress address)",
                ),
                ("Any", "System.Net.IPAddress Any {get;}"),
                ("Loopback", "System.Net.IPAddress Loopback {get;}"),
                ("Broadcast", "System.Net.IPAddress Broadcast {get;}"),
                ("None", "System.Net.IPAddress None {get;}"),
                ("IPv6Any", "System.Net.IPAddress IPv6Any {get;}"),
                ("IPv6Loopback", "System.Net.IPAddress IPv6Loopback {get;}"),
                ("IPv6None", "System.Net.IPAddress IPv6None {get;}"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("GetAddressBytes", "byte[] GetAddressBytes()"),
                ("MapToIPv4", "System.Net.IPAddress MapToIPv4()"),
                ("MapToIPv6", "System.Net.IPAddress MapToIPv6()"),
                (
                    "AddressFamily",
                    "System.Net.Sockets.AddressFamily AddressFamily {get;}",
                ),
                ("IsIPv6LinkLocal", "bool IsIPv6LinkLocal {get;}"),
                ("IsIPv6Multicast", "bool IsIPv6Multicast {get;}"),
                ("IsIPv4MappedToIPv6", "bool IsIPv4MappedToIPv6 {get;}"),
                ("ScopeId", "long ScopeId {get;set;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// WebUtility and HttpUtility
// ---------------------------------------------------------------------------

/// Returns whether the byte is an unreserved character of a URL.
fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'*' | b'(' | b')')
}

/// Percent-encodes `text` as `WebUtility.UrlEncode` (upper-case hex) or
/// `HttpUtility.UrlEncode` (lower-case hex) does: a space becomes `+`.
pub(crate) fn url_encode(text: &str, upper: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if is_unreserved(byte) {
            out.push(char::from(byte));
        } else if byte == b' ' {
            out.push('+');
        } else if upper {
            out.push_str(&format!("%{byte:02X}"));
        } else {
            out.push_str(&format!("%{byte:02x}"));
        }
    }
    out
}

/// Returns the value of the hexadecimal digit when the byte is one.
fn hex_digit(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

/// Decodes `%XX`, `%uXXXX` and `+`; malformed sequences stay as written.
pub(crate) fn url_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'+' {
            out.push(b' ');
            at += 1;
            continue;
        }
        if byte == b'%' {
            if bytes.get(at + 1) == Some(&b'u')
                && let Some(window) = bytes.get(at + 2..at + 6)
            {
                let digits: Option<Vec<u8>> = window.iter().map(|b| hex_digit(*b)).collect();
                if let Some(d) = digits
                    && let [d0, d1, d2, d3] = d.as_slice()
                {
                    let unit = (u32::from(*d0) << 12)
                        | (u32::from(*d1) << 8)
                        | (u32::from(*d2) << 4)
                        | u32::from(*d3);
                    let character = char::from_u32(unit).unwrap_or('\u{fffd}');
                    let mut buffer = [0u8; 4];
                    out.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                    at += 6;
                    continue;
                }
            }
            let pair = (
                bytes.get(at + 1).and_then(|b| hex_digit(*b)),
                bytes.get(at + 2).and_then(|b| hex_digit(*b)),
            );
            if let (Some(high), Some(low)) = pair {
                out.push((high << 4) | low);
                at += 3;
                continue;
            }
        }
        out.push(byte);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const NAMED_ENTITIES: &[(&str, char)] = &[
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("cent", '\u{a2}'),
    ("pound", '\u{a3}'),
    ("yen", '\u{a5}'),
    ("sect", '\u{a7}'),
    ("copy", '\u{a9}'),
    ("laquo", '\u{ab}'),
    ("reg", '\u{ae}'),
    ("deg", '\u{b0}'),
    ("plusmn", '\u{b1}'),
    ("micro", '\u{b5}'),
    ("para", '\u{b6}'),
    ("middot", '\u{b7}'),
    ("raquo", '\u{bb}'),
    ("times", '\u{d7}'),
    ("divide", '\u{f7}'),
    ("euro", '\u{20ac}'),
    ("hellip", '\u{2026}'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
];

/// `WebUtility.HtmlEncode`.
pub(crate) fn html_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '&' => out.push_str("&amp;"),
            other if (0xa0..=0xff).contains(&(other as u32)) => {
                out.push_str(&format!("&#{};", other as u32));
            }
            other => out.push(other),
        }
    }
    out
}

/// `WebUtility.HtmlDecode`.
pub(crate) fn html_decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let decoded = after.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &after[..end];
            let character =
                if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else if let Some(number) = name.strip_prefix('#') {
                    number.parse::<u32>().ok().and_then(char::from_u32)
                } else {
                    NAMED_ENTITIES
                        .iter()
                        .find(|(entity, _)| *entity == name)
                        .map(|(_, c)| *c)
                };
            character.map(|c| (c, end))
        });
        match decoded {
            Some((character, end)) => {
                out.push(character);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `System.Net.WebUtility` and `System.Web.HttpUtility`.
pub(crate) struct UtilityModule {
    /// Whether percent escapes are written in upper case.
    pub(crate) upper: bool,
}

impl Module for UtilityModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if args.len() != 1 {
            return Ok(None);
        }
        if arg(args, 0).is_null() {
            return Ok(Some(Value::Null));
        }
        let text = text_arg(cx, &arg(args, 0));
        Ok(match name {
            "urlencode" => Some(Value::string(url_encode(&text, self.upper))),
            "urldecode" => Some(Value::string(url_decode(&text))),
            "htmlencode" => Some(Value::string(html_encode(&text))),
            "htmldecode" => Some(Value::string(html_decode(&text))),
            "urlencodetobytes" => {
                let encoded = url_encode(&text, self.upper);
                Some(byte_array(cx, encoded.as_bytes()))
            }
            _ => None,
        })
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("UrlEncode", "string UrlEncode(string value)"),
                ("UrlDecode", "string UrlDecode(string encodedValue)"),
                ("HtmlEncode", "string HtmlEncode(string value)"),
                ("HtmlDecode", "string HtmlDecode(string value)"),
            ],
            true,
        )
    }
}

// ---------------------------------------------------------------------------
// Dns
// ---------------------------------------------------------------------------

/// Returns the addresses listed in the result of the gateway.
fn record_addresses(result: &GatewayResult) -> Vec<IpAddr> {
    result
        .records
        .iter()
        .filter_map(|record| record.get("value").and_then(serde_json::Value::as_str))
        .filter_map(|text| text.trim().parse::<IpAddr>().ok())
        .collect()
}

/// The addresses of a host name, through the gateway when there is one.
pub(crate) fn resolve_host(
    cx: &mut dyn CallContext,
    host: &str,
) -> Result<Vec<IpAddr>, RuntimeError> {
    if let Some(address) = parse_address(host) {
        return Ok(vec![address]);
    }
    let mut found: Vec<IpAddr> = Vec::new();
    let mut gated = false;
    for record_type in ["a", "aaaa"] {
        let program = format!("network.resolve {} type: {record_type}", nurt_string(host));
        match run_gateway(cx, &program) {
            Ok(Some(result)) => {
                gated = true;
                found.extend(record_addresses(&result));
            }
            Ok(None) => break,
            Err(error) => {
                if record_type == "a" {
                    return Err(error);
                }
            }
        }
    }
    if !gated {
        found = (host, 0u16)
            .to_socket_addrs()
            .map(|iter| iter.map(|socket| socket.ip()).collect())
            .unwrap_or_default();
    }
    found.dedup();
    if found.is_empty() {
        return Err(socket_error("No such host is known."));
    }
    Ok(found)
}

struct EntryData {
    host_name: String,
    addresses: Vec<IpAddr>,
}

/// Builds the array of the addresses.
fn addresses_array(cx: &mut dyn CallContext, addresses: &[IpAddr]) -> ValueResult {
    let mut items = Vec::with_capacity(addresses.len());
    for address in addresses {
        items.push(ip_value(*address)?);
    }
    Ok(typed_array(cx, &format!("{NET}.IPAddress"), items))
}

/// Builds the host entry value for the host.
fn host_entry(cx: &mut dyn CallContext, host: &str) -> ValueResult {
    let addresses = resolve_host(cx, host)?;
    make(
        &format!("{NET}.IPHostEntry"),
        EntryData {
            host_name: host.to_owned(),
            addresses,
        },
    )
}

/// `System.Net.Dns`.
pub(crate) struct DnsModule;

impl Module for DnsModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("gethostname", 0) => Ok(Some(Value::string(crate::sys::machine_name(cx)))),
            ("gethostaddresses" | "gethostaddressesasync", 1) => {
                let host = text_arg(cx, &arg(args, 0));
                let addresses = resolve_host(cx, &host)?;
                let array = addresses_array(cx, &addresses)?;
                if name.ends_with("async") {
                    Ok(Some(completed_task(array)?))
                } else {
                    Ok(Some(array))
                }
            }
            ("gethostentry" | "gethostentryasync" | "resolve", 1) => {
                let host = match ip_of(&arg(args, 0)) {
                    Some(address) => address.to_string(),
                    None => text_arg(cx, &arg(args, 0)),
                };
                let entry = host_entry(cx, &host)?;
                if name.ends_with("async") {
                    Ok(Some(completed_task(entry)?))
                } else {
                    Ok(Some(entry))
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("GetHostName", "string GetHostName()"),
                (
                    "GetHostAddresses",
                    "System.Net.IPAddress[] GetHostAddresses(string hostNameOrAddress)",
                ),
                (
                    "GetHostEntry",
                    "System.Net.IPHostEntry GetHostEntry(string hostNameOrAddress)",
                ),
                (
                    "GetHostAddressesAsync",
                    "System.Threading.Tasks.Task GetHostAddressesAsync(string hostNameOrAddress)",
                ),
                (
                    "GetHostEntryAsync",
                    "System.Threading.Tasks.Task GetHostEntryAsync(string hostNameOrAddress)",
                ),
            ],
            true,
        )
    }
}

/// `System.Net.IPHostEntry`.
pub(crate) struct HostEntryModule;

impl Module for HostEntryModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<EntryData>() else {
            return Ok(None);
        };
        match name {
            "hostname" => Ok(Some(Value::string(data.host_name.as_str()))),
            "addresslist" => Ok(Some(addresses_array(cx, &data.addresses)?)),
            "aliases" => Ok(Some(crate::util::string_array(cx, &[]))),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("HostName", "string HostName {get;set;}"),
                (
                    "AddressList",
                    "System.Net.IPAddress[] AddressList {get;set;}",
                ),
                ("Aliases", "string[] Aliases {get;set;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// Ping
// ---------------------------------------------------------------------------

struct ReplyData {
    status: i128,
    round_trip: i64,
    address: Option<IpAddr>,
}

/// Builds the ping reply value for the host and the timeout.
fn reply_value(cx: &mut dyn CallContext, host: &str, timeout_ms: i64) -> ValueResult {
    let seconds = ((timeout_ms.max(1) + 999) / 1000).max(1);
    let program = format!(
        "network.ping {} count: 1 timeout: {seconds}s",
        nurt_string(host)
    );
    let Some(result) = run_gateway(cx, &program)? else {
        return Err(crate::util::not_supported(
            "Ping needs the Nurt engine; this session has none.",
        ));
    };
    let record = result.records.first();
    let received = record
        .and_then(|r| r.get("received"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let average = record
        .and_then(|r| r.get("rtt_avg"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let address = record
        .and_then(|r| r.get("address"))
        .and_then(serde_json::Value::as_str)
        .and_then(|text| text.parse::<IpAddr>().ok());
    make(
        &format!("{NET}.NetworkInformation.PingReply"),
        ReplyData {
            status: if received > 0 { 0 } else { 11010 },
            round_trip: num_traits::AsPrimitive::<i64>::as_(average.round()),
            address,
        },
    )
}

/// `System.Net.NetworkInformation.Ping`.
pub(crate) struct PingModule;

impl Module for PingModule {
    /// Constructs the ping object from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if args.is_empty() {
            make(&ty.name, ())
        } else {
            Err(no_ctor(&ty.name))
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        _obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("send" | "sendpingasync", 1 | 2) => {
                let host = match ip_of(&arg(args, 0)) {
                    Some(address) => address.to_string(),
                    None => text_arg(cx, &arg(args, 0)),
                };
                let timeout = match args.get(1) {
                    Some(value) => i64::from(to_i32(cx, value)?),
                    None => 5000,
                };
                let reply = reply_value(cx, &host, timeout)?;
                if name == "send" {
                    Ok(Some(reply))
                } else {
                    Ok(Some(completed_task(reply)?))
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Send",
                    "System.Net.NetworkInformation.PingReply Send(string hostNameOrAddress, int timeout)",
                ),
                (
                    "SendPingAsync",
                    "System.Threading.Tasks.Task SendPingAsync(string hostNameOrAddress)",
                ),
                ("Dispose", "void Dispose()"),
            ],
            false,
        )
    }
}

/// `System.Net.NetworkInformation.PingReply`.
pub(crate) struct ReplyModule;

impl Module for ReplyModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<ReplyData>() else {
            return Ok(None);
        };
        match name {
            "status" => Ok(Some(enum_value(
                &format!("{NET}.NetworkInformation.IPStatus"),
                data.status,
            ))),
            "roundtriptime" => Ok(Some(Value::Int64(data.round_trip))),
            "address" => match data.address {
                Some(address) => Ok(Some(ip_value(address)?)),
                None => Ok(Some(Value::Null)),
            },
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Status",
                    "System.Net.NetworkInformation.IPStatus Status {get;}",
                ),
                ("RoundtripTime", "long RoundtripTime {get;}"),
                ("Address", "System.Net.IPAddress Address {get;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// TcpClient
// ---------------------------------------------------------------------------

struct TcpState {
    stream: Option<TcpStream>,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
}

struct TcpData(Mutex<TcpState>);

struct StreamHandle(Mutex<TcpStream>);

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Builds the error that reports a failed connection to the host and the port.
fn connect_error(error: &std::io::Error, host: &str, port: u16) -> RuntimeError {
    use std::io::ErrorKind;
    let reason = match error.kind() {
        ErrorKind::ConnectionRefused => "Connection refused".to_owned(),
        ErrorKind::TimedOut => "Connection timed out".to_owned(),
        _ => error.to_string(),
    };
    socket_error(&format!("{reason} ({host}:{port})"))
}

/// Connects the client to the host and the port.
fn tcp_connect(
    cx: &mut dyn CallContext,
    state: &TcpData,
    host: &str,
    port: i32,
) -> Result<(), RuntimeError> {
    let port = u16::try_from(port).map_err(|_| crate::util::arg_range("port"))?;
    let addresses = resolve_host(cx, host)?;
    let mut last: Option<std::io::Error> = None;
    for address in addresses {
        match TcpStream::connect_timeout(&SocketAddr::new(address, port), CONNECT_TIMEOUT) {
            Ok(stream) => {
                let mut guard = state.0.lock();
                stream.set_read_timeout(guard.read_timeout).ok();
                stream.set_write_timeout(guard.write_timeout).ok();
                guard.stream = Some(stream);
                return Ok(());
            }
            Err(error) => last = Some(error),
        }
    }
    match last {
        Some(error) => Err(connect_error(&error, host, port)),
        None => Err(socket_error("No such host is known.")),
    }
}

/// Returns the timeout given by the value, when it is set.
fn timeout_of(cx: &mut dyn CallContext, value: &Value) -> Result<Option<Duration>, RuntimeError> {
    let millis = to_i32(cx, value)?;
    Ok(u64::try_from(millis)
        .ok()
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis))
}

/// `System.Net.Sockets.TcpClient`.
pub(crate) struct TcpModule;

impl Module for TcpModule {
    /// Constructs the TCP client from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let data = TcpData(Mutex::new(TcpState {
            stream: None,
            read_timeout: None,
            write_timeout: None,
        }));
        match args {
            [] => make(&ty.name, data),
            [host, port] => {
                let name = text_arg(cx, host);
                let number = to_i32(cx, port)?;
                tcp_connect(cx, &data, &name, number)?;
                make(&ty.name, data)
            }
            _ => Err(no_ctor(&ty.name)),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<TcpData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("connect" | "connectasync", 2) => {
                let host = text_arg(cx, &arg(args, 0));
                let port = to_i32(cx, &arg(args, 1))?;
                tcp_connect(cx, state, &host, port)?;
                if name == "connect" {
                    Ok(Some(Value::AutomationNull))
                } else {
                    Ok(Some(completed_task(Value::AutomationNull)?))
                }
            }
            ("getstream", 0) => {
                let clone = {
                    let guard = state.0.lock();
                    guard.stream.as_ref().map(TcpStream::try_clone)
                };
                match clone {
                    Some(Ok(stream)) => Ok(Some(make(
                        &format!("{NET}.Sockets.NetworkStream"),
                        StreamHandle(Mutex::new(stream)),
                    )?)),
                    Some(Err(error)) => Err(socket_error(&error.to_string())),
                    None => Err(RuntimeError::invalid_operation(
                        "The operation is not allowed on non-connected sockets.",
                    )),
                }
            }
            ("close" | "dispose", 0) => {
                state.0.lock().stream = None;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(state) = obj.data::<TcpData>() else {
            return Ok(None);
        };
        let guard = state.0.lock();
        let millis = |timeout: Option<Duration>| {
            Value::Int32(timeout.map_or(0, |d| i32::try_from(d.as_millis()).unwrap_or(i32::MAX)))
        };
        Ok(match name {
            "connected" => Some(Value::Bool(guard.stream.is_some())),
            "receivetimeout" => Some(millis(guard.read_timeout)),
            "sendtimeout" => Some(millis(guard.write_timeout)),
            "available" => Some(Value::Int32(0)),
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(state) = obj.data::<TcpData>() else {
            return Ok(false);
        };
        let timeout = match name {
            "receivetimeout" | "sendtimeout" => timeout_of(cx, &value)?,
            _ => return Ok(false),
        };
        let mut guard = state.0.lock();
        if name == "receivetimeout" {
            guard.read_timeout = timeout;
            if let Some(stream) = &guard.stream {
                stream.set_read_timeout(timeout).ok();
            }
        } else {
            guard.write_timeout = timeout;
            if let Some(stream) = &guard.stream {
                stream.set_write_timeout(timeout).ok();
            }
        }
        Ok(true)
    }

    /// Disposes the client and closes its connection.
    fn obj_dispose(&self, obj: &BclObject) {
        if let Some(state) = obj.data::<TcpData>() {
            state.0.lock().stream = None;
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Connect", "void Connect(string hostname, int port)"),
                (
                    "ConnectAsync",
                    "System.Threading.Tasks.Task ConnectAsync(string host, int port)",
                ),
                ("GetStream", "System.Net.Sockets.NetworkStream GetStream()"),
                ("Close", "void Close()"),
                ("Dispose", "void Dispose()"),
                ("Connected", "bool Connected {get;}"),
                ("ReceiveTimeout", "int ReceiveTimeout {get;set;}"),
                ("SendTimeout", "int SendTimeout {get;set;}"),
            ],
            false,
        )
    }
}

/// `System.Net.Sockets.NetworkStream`.
pub(crate) struct NetworkStreamModule;

impl Module for NetworkStreamModule {
    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(handle) = obj.data::<StreamHandle>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("read", 3) => {
                let target = arg(args, 0);
                let Value::Array(buffer) = &target else {
                    return Err(arg_null("buffer"));
                };
                let offset = to_usize(cx, &arg(args, 1), "offset")?;
                let count = to_usize(cx, &arg(args, 2), "count")?;
                if offset
                    .checked_add(count)
                    .is_none_or(|end| end > buffer.len())
                {
                    return Err(crate::util::arg_range("count"));
                }
                let mut chunk = vec![0u8; count];
                let read = handle
                    .0
                    .lock()
                    .read(&mut chunk)
                    .map_err(|e| RuntimeError::new("System.IO.IOException", e.to_string()))?;
                let mut items = buffer.items.write();
                for (slot, byte) in items
                    .get_mut(offset..offset + read)
                    .unwrap_or_default()
                    .iter_mut()
                    .zip(&chunk)
                {
                    *slot = Value::Byte(*byte);
                }
                Ok(Some(Value::Int32(i32::try_from(read).unwrap_or(i32::MAX))))
            }
            ("write", 3) => {
                let data = to_bytes(cx, &arg(args, 0))?;
                let offset = to_usize(cx, &arg(args, 1), "offset")?;
                let count = to_usize(cx, &arg(args, 2), "count")?;
                if offset.checked_add(count).is_none_or(|end| end > data.len()) {
                    return Err(crate::util::arg_range("count"));
                }
                handle
                    .0
                    .lock()
                    .write_all(data.get(offset..offset + count).unwrap_or_default())
                    .map_err(|e| RuntimeError::new("System.IO.IOException", e.to_string()))?;
                Ok(Some(Value::AutomationNull))
            }
            ("flush", 0) => {
                handle.0.lock().flush().ok();
                Ok(Some(Value::AutomationNull))
            }
            ("close", 0) => {
                handle.0.lock().shutdown(std::net::Shutdown::Both).ok();
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, _obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "canread" | "canwrite" => Some(Value::Bool(true)),
            "canseek" => Some(Value::Bool(false)),
            _ => None,
        })
    }

    /// Disposes the stream handle.
    fn obj_dispose(&self, obj: &BclObject) {
        if let Some(handle) = obj.data::<StreamHandle>() {
            handle.0.lock().shutdown(std::net::Shutdown::Both).ok();
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Read", "int Read(byte[] buffer, int offset, int count)"),
                ("Write", "void Write(byte[] buffer, int offset, int count)"),
                ("Flush", "void Flush()"),
                ("Close", "void Close()"),
                ("Dispose", "void Dispose()"),
                ("CanRead", "bool CanRead {get;}"),
                ("CanWrite", "bool CanWrite {get;}"),
                ("CanSeek", "bool CanSeek {get;}"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
