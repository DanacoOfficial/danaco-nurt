// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/cares_wrap.rs
// Responsibility:   The internalBinding('cares_wrap') binding: name lookups of dns.lookup and the resolver class.
// Dependencies:     nurt_js, crate::environment, crate::loop_api, crate::uv, crate::bindings::fs::codec
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `cares_wrap` binding.
//!
//! * `getaddrinfo(req, hostname, family, hints, order)`: resolves the name
//!   with the resolver of the system on the thread pool and calls
//!   `req.oncomplete(status, addresses)`; `family` 4 or 6 filters the
//!   addresses, `order` puts IPv4 (1) or IPv6 (2) first;
//! * `getnameinfo(req, address, port)`: calls `req.oncomplete(status,
//!   hostname, service)` with the address itself and the port;
//! * `convertIpv6StringToBuffer(text)`: the 16 bytes of an IPv6 address, or
//!   `null`;
//! * `strerror(code)`: the message of a lookup error;
//! * `ChannelWrap`: the class behind `dns.Resolver`; `getServers()` is empty
//!   and the record queries (`queryA`, `queryMx`, ...) return
//!   `UV_ENOTSUP`, because Nurt has no DNS client.

use std::net::{IpAddr, ToSocketAddrs};

use nurt_js::{CallInfo, ClassSpec, JsResult, MemberSpec, PropertyKey, Scope, ScopeExt, Value, native_fn};

use crate::environment::Environment;
use crate::loop_api::{WorkCompletion, WorkOutput};
use crate::uv;

/// The record queries of `ChannelWrap`.
const QUERIES: [&str; 13] = [
    "queryAny", "queryA", "queryAaaa", "queryCaa", "queryCname", "queryMx", "queryNs", "queryTlsa",
    "queryTxt", "querySrv", "queryPtr", "queryNaptr", "querySoa",
];

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    for (name, value) in [
        ("AI_ADDRCONFIG", 1024.0),
        ("AI_ALL", 256.0),
        ("AI_V4MAPPED", 2048.0),
        ("DNS_ORDER_VERBATIM", 0.0),
        ("DNS_ORDER_IPV4_FIRST", 1.0),
        ("DNS_ORDER_IPV6_FIRST", 2.0),
    ] {
        scope.set_number(exports, name, value)?;
    }
    for name in ["GetAddrInfoReqWrap", "GetNameInfoReqWrap", "QueryReqWrap"] {
        let class = scope.new_class(ClassSpec::new(name, 0, native_fn(|_scope, call| Ok(call.this))))?;
        scope.set_named(exports, name, class)?;
    }
    let mut channel = ClassSpec::new("ChannelWrap", 3, native_fn(|_scope, call| Ok(call.this)))
        .with_member(MemberSpec::method("getServers", native_fn(|scope, _call| scope.new_array())))
        .with_member(MemberSpec::method("setServers", native_fn(|scope, _call| Ok(scope.number(0.0)))))
        .with_member(MemberSpec::method("setLocalAddress", native_fn(|scope, _call| Ok(scope.undefined()))))
        .with_member(MemberSpec::method("cancel", native_fn(|scope, _call| Ok(scope.undefined()))))
        .with_member(MemberSpec::method("getHostByAddr", native_fn(not_supported)));
    for name in QUERIES {
        channel = channel.with_member(MemberSpec::method(name, native_fn(not_supported)));
    }
    let channel = scope.new_class(channel)?;
    scope.set_named(exports, "ChannelWrap", channel)?;
    scope.set_method(exports, "getaddrinfo", 5, getaddrinfo)?;
    scope.set_method(exports, "getnameinfo", 3, getnameinfo)?;
    scope.set_method(exports, "convertIpv6StringToBuffer", 1, convert_ipv6)?;
    // The canonical text of an IP address, which `tls.checkServerIdentity` compares.
    scope.set_method(exports, "canonicalizeIP", 1, |scope, call| {
        let value = call.arg(scope, 0);
        let text = scope.to_rust_string(value)?;
        match text.parse::<std::net::IpAddr>() {
            Ok(address) => scope.string(&address.to_string()),
            Err(_) => Ok(scope.undefined()),
        }
    })?;
    scope.set_method(exports, "strerror", 1, |scope, call| {
        let code = call.arg(scope, 0);
        let code = scope.to_number(code)? as i32;
        scope.string(&uv::message(code))
    })?;
    Ok(())
}

fn not_supported(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(f64::from(uv::code_of_name("ENOTSUP").unwrap_or(uv::UV_UNKNOWN))))
}

/// The addresses of `host` for the family `family` (0 for both) in the order
/// `order`.
fn lookup(host: &str, family: u8, order: u8) -> Result<Vec<String>, i32> {
    let not_found = || uv::code_of_name("EAI_NONAME").unwrap_or(uv::UV_UNKNOWN);
    let addresses: Vec<IpAddr> = if let Ok(ip) = host.parse::<IpAddr>() {
        vec![ip]
    } else {
        (host, 0)
            .to_socket_addrs()
            .map_err(|_| not_found())?
            .map(|address| address.ip())
            .collect()
    };
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<IpAddr> = addresses
        .into_iter()
        .filter(|ip| match family {
            4 => ip.is_ipv4(),
            6 => ip.is_ipv6(),
            _ => true,
        })
        .filter(|ip| seen.insert(*ip))
        .collect();
    match order {
        1 => out.sort_by_key(|ip| u8::from(ip.is_ipv6())),
        2 => out.sort_by_key(|ip| u8::from(ip.is_ipv4())),
        _ => {}
    }
    if out.is_empty() {
        return Err(not_found());
    }
    Ok(out.into_iter().map(|ip| ip.to_string()).collect())
}

fn getaddrinfo(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let request = call.arg(scope, 0);
    let request = scope.persist(request, 1)?;
    let host = call.arg(scope, 1);
    let host = scope.to_rust_string(host)?;
    let family = call.arg(scope, 2);
    let family = scope.to_number(family).unwrap_or(0.0) as u8;
    let order = call.arg(scope, 4);
    let order = scope.to_number(order).unwrap_or(0.0) as u8;
    let environment = Environment::from_scope(scope)?;
    environment.loop_core().submit_work(
        Box::new(move || -> WorkOutput { Box::new(lookup(&host, family, order)) }),
        Box::new(move |scope: &mut dyn Scope, completion: WorkCompletion| {
            let outcome = match completion {
                WorkCompletion::Done(output) => output
                    .downcast::<Result<Vec<String>, i32>>()
                    .map(|boxed| *boxed)
                    .unwrap_or(Err(uv::UV_UNKNOWN)),
                WorkCompletion::Canceled => Err(uv::code_of_name("ECANCELED").unwrap_or(uv::UV_UNKNOWN)),
            };
            let found = scope.persistent_get(request);
            scope.persistent_delete(request);
            let Some(request) = found else {
                return Ok(());
            };
            let callback = scope.get(request, PropertyKey::Name("oncomplete"))?;
            if !scope.is_callable(callback) {
                return Ok(());
            }
            match outcome {
                Ok(addresses) => {
                    let mut items = Vec::with_capacity(addresses.len());
                    for address in &addresses {
                        items.push(scope.string(address)?);
                    }
                    let list = scope.new_array_from(&items)?;
                    let status = scope.number(0.0);
                    scope.call(callback, request, &[status, list])?;
                }
                Err(code) => {
                    let status = scope.number(f64::from(code));
                    scope.call(callback, request, &[status])?;
                }
            }
            Ok(())
        }),
    );
    Ok(scope.number(0.0))
}

fn getnameinfo(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let request = call.arg(scope, 0);
    let request = scope.persist(request, 1)?;
    let host = call.arg(scope, 1);
    let host = scope.to_rust_string(host)?;
    let port = call.arg(scope, 2);
    let port = scope.to_number(port)? as u16;
    let environment = Environment::from_scope(scope)?;
    environment.loop_core().post_pending(Box::new(move |scope: &mut dyn Scope| {
        let found = scope.persistent_get(request);
        scope.persistent_delete(request);
        let Some(request) = found else {
            return Ok(());
        };
        let callback = scope.get(request, PropertyKey::Name("oncomplete"))?;
        if scope.is_callable(callback) {
            let status = scope.number(0.0);
            let hostname = scope.string(&host)?;
            let service = scope.string(&port.to_string())?;
            scope.call(callback, request, &[status, hostname, service])?;
        }
        Ok(())
    }));
    Ok(scope.number(0.0))
}

fn convert_ipv6(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let text = call.arg(scope, 0);
    let text = scope.to_rust_string(text)?;
    match text.parse::<std::net::Ipv6Addr>() {
        Ok(address) => crate::bindings::fs::codec::make_buffer(scope, address.octets().to_vec()),
        Err(_) => Ok(scope.null()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_addresses_resolve_to_themselves() {
        assert_eq!(lookup("127.0.0.1", 0, 0).unwrap(), ["127.0.0.1"]);
        assert_eq!(lookup("::1", 6, 0).unwrap(), ["::1"]);
        assert!(lookup("127.0.0.1", 6, 0).is_err());
    }

    #[test]
    fn localhost_resolves() {
        assert!(!lookup("localhost", 0, 1).unwrap().is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
