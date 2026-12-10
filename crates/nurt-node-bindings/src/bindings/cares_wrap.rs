// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/cares_wrap.rs
// Responsibility:   The internalBinding('cares_wrap') binding: dns.lookup, dns.lookupService and the resolver class with its record queries.
// Dependencies:     nurt_js, crate::dns_client, crate::environment, crate::loop_api, crate::uv, crate::bindings::fs::codec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `cares_wrap` binding.
//!
//! * `getaddrinfo(req, hostname, family, hints, order)`: resolves the name
//!   with the resolver of the system on the thread pool and calls
//!   `req.oncomplete(status, addresses)`; `family` 4 or 6 filters the
//!   addresses, `order` puts IPv4 (1) or IPv6 (2) first;
//! * `getnameinfo(req, address, port)`: asks the resolver of the system for
//!   the host name and the service name on the thread pool and calls
//!   `req.oncomplete(status, hostname, service)`; Windows reports the address
//!   and the port as they are;
//! * `convertIpv6StringToBuffer(text)`: the 16 bytes of an IPv6 address, or
//!   `null`;
//! * `strerror(code)`: the message of a lookup error;
//! * `ChannelWrap`: the class behind `dns.Resolver`. `queryA`, `queryAaaa`,
//!   `queryAny`, `queryCaa`, `queryCname`, `queryMx`, `queryNs`, `queryNaptr`,
//!   `queryPtr`, `querySoa`, `querySrv`, `queryTlsa` and `queryTxt` send one
//!   query to the servers of the channel through `crate::dns_client` on the
//!   thread pool and call `req.oncomplete(0, result[, ttls])`, or
//!   `req.oncomplete(code)` with the c-ares code of the failure (`ENOTFOUND`,
//!   `ENODATA`, `ECONNREFUSED`, `ETIMEOUT`, ...). `getHostByAddr` looks the
//!   address up in the hosts file and then asks for the pointer record.
//!   `getServers`, `setServers`, `setLocalAddress` and `cancel` act on the
//!   channel; its servers start as the ones of the system configuration.

use std::cell::RefCell;
use std::net::{IpAddr, ToSocketAddrs};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hickory_resolver::proto::rr::rdata::TXT;
use hickory_resolver::proto::rr::{Name, RData, Record, RecordType};
use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, JsResult, MemberSpec, Persistent, PropertyKey, Scope, ScopeExt, Value, native_fn,
};

use crate::dns_client::{self, Cancel, Failure, Settings};
use crate::environment::Environment;
use crate::loop_api::{WorkCompletion, WorkOutput};
use crate::uv;

/// The kind of record that a query asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Any,
    A,
    Aaaa,
    Caa,
    Cname,
    Mx,
    Ns,
    Tlsa,
    Txt,
    Srv,
    Ptr,
    Naptr,
    Soa,
}

/// The record queries of `ChannelWrap` with the kind of record of each.
const QUERIES: [(&str, Kind); 13] = [
    ("queryAny", Kind::Any),
    ("queryA", Kind::A),
    ("queryAaaa", Kind::Aaaa),
    ("queryCaa", Kind::Caa),
    ("queryCname", Kind::Cname),
    ("queryMx", Kind::Mx),
    ("queryNs", Kind::Ns),
    ("queryTlsa", Kind::Tlsa),
    ("queryTxt", Kind::Txt),
    ("querySrv", Kind::Srv),
    ("queryPtr", Kind::Ptr),
    ("queryNaptr", Kind::Naptr),
    ("querySoa", Kind::Soa),
];

impl Kind {
    /// The type that the query carries on the wire.
    fn query_type(self) -> RecordType {
        match self {
            Kind::Any => RecordType::ANY,
            Kind::A => RecordType::A,
            Kind::Aaaa => RecordType::AAAA,
            Kind::Caa => RecordType::CAA,
            Kind::Cname => RecordType::CNAME,
            Kind::Mx => RecordType::MX,
            Kind::Ns => RecordType::NS,
            Kind::Tlsa => RecordType::TLSA,
            Kind::Txt => RecordType::TXT,
            Kind::Srv => RecordType::SRV,
            Kind::Ptr => RecordType::PTR,
            Kind::Naptr => RecordType::NAPTR,
            Kind::Soa => RecordType::SOA,
        }
    }

    /// The types of the records that the result keeps.
    fn wanted(self) -> Vec<RecordType> {
        match self {
            Kind::Any => vec![
                RecordType::A,
                RecordType::AAAA,
                RecordType::CAA,
                RecordType::CNAME,
                RecordType::MX,
                RecordType::NS,
                RecordType::TLSA,
                RecordType::TXT,
                RecordType::SRV,
                RecordType::PTR,
                RecordType::NAPTR,
                RecordType::SOA,
            ],
            other => vec![other.query_type()],
        }
    }
}

/// The state of a `ChannelWrap`: the servers and limits of the channel and
/// the counter that `cancel` advances.
struct ChannelState {
    settings: RefCell<Settings>,
    epoch: Arc<AtomicU64>,
}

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
    let mut channel = ClassSpec::new("ChannelWrap", 3, native_fn(construct_channel))
        .with_member(MemberSpec::method("getServers", native_fn(get_servers)))
        .with_member(MemberSpec::method("setServers", native_fn(set_servers)))
        .with_member(MemberSpec::method("setLocalAddress", native_fn(set_local_address)))
        .with_member(MemberSpec::method("cancel", native_fn(cancel)))
        .with_member(MemberSpec::method("getHostByAddr", native_fn(host_by_addr)));
    for (name, kind) in QUERIES {
        channel = channel.with_member(MemberSpec::method(name, native_fn(move |scope, call| query(scope, call, kind))));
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
        let code = num_traits::AsPrimitive::<i32>::as_(scope.to_number(code)?);
        scope.string(&uv::message(code))
    })?;
    Ok(())
}

/// Returns the number of the named error.
fn error_number(scope: &mut dyn Scope, name: &str) -> Value {
    scope.number(f64::from(uv::code_of_name(name).unwrap_or(uv::UV_UNKNOWN)))
}

/// Returns the channel of the value.
fn channel_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<ChannelState>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<ChannelState>().ok())
        .ok_or_else(|| crate::errors::invalid_this("ChannelWrap"))
}

/// `new ChannelWrap(timeout, tries, maxTimeout)`.
fn construct_channel(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mut limits = [-1.0_f64, 0.0, 0.0];
    for (index, limit) in limits.iter_mut().enumerate() {
        let value = call.arg(scope, index);
        if let Some(number) = scope.as_number(value) {
            *limit = number;
        }
    }
    let settings = Settings::new(num_traits::AsPrimitive::<i64>::as_(limits[0]), num_traits::AsPrimitive::<i64>::as_(limits[1]), num_traits::AsPrimitive::<i64>::as_(limits[2]));
    let state = ChannelState { settings: RefCell::new(settings), epoch: Arc::new(AtomicU64::new(0)) };
    scope.wrap(call.this, Rc::new(state))?;
    Ok(call.this)
}

/// `getServers()`: the list of `[address, port]` pairs.
fn get_servers(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let channel = channel_of(scope, call.this)?;
    let servers = channel.settings.borrow().servers.clone();
    let mut pairs = Vec::with_capacity(servers.len());
    for server in servers {
        let address = scope.string(&server.ip().to_string())?;
        let port = scope.number(f64::from(server.port()));
        pairs.push(scope.new_array_from(&[address, port])?);
    }
    scope.new_array_from(&pairs)
}

/// `setServers(list)`: the list holds `[family, address, port]` triples.
fn set_servers(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let channel = channel_of(scope, call.this)?;
    let list = call.arg(scope, 0);
    let count = scope.array_length(list)?;
    let mut servers = Vec::with_capacity(count as usize);
    for index in 0..count {
        let item = scope.get(list, PropertyKey::Index(index))?;
        let address = scope.get(item, PropertyKey::Index(1))?;
        let address = scope.to_rust_string(address)?;
        let port = scope.get(item, PropertyKey::Index(2))?;
        let port = num_traits::AsPrimitive::<u16>::as_(scope.to_number(port)?);
        match address.parse::<IpAddr>() {
            Ok(ip) => servers.push(std::net::SocketAddr::new(ip, port)),
            Err(_) => return Ok(error_number(scope, "EINVAL")),
        }
    }
    channel.settings.borrow_mut().servers = servers;
    Ok(scope.number(0.0))
}

/// `setLocalAddress(ipv4, ipv6)`: the source addresses of the queries.
fn set_local_address(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let channel = channel_of(scope, call.this)?;
    let v4 = call.arg(scope, 0);
    let v4 = scope.to_rust_string(v4)?;
    let Ok(v4) = v4.parse::<std::net::Ipv4Addr>() else {
        return Err(crate::errors::node_error(ErrorKind::TypeError, "ERR_INVALID_ARG_VALUE", "Invalid IPv4 address."));
    };
    let v6 = call.arg(scope, 1);
    let v6 = if scope.as_string(v6).is_some() {
        let text = scope.to_rust_string(v6)?;
        let Ok(parsed) = text.parse::<std::net::Ipv6Addr>() else {
            return Err(crate::errors::node_error(ErrorKind::TypeError, "ERR_INVALID_ARG_VALUE", "Invalid IPv6 address."));
        };
        Some(parsed)
    } else {
        None
    };
    let mut settings = channel.settings.borrow_mut();
    settings.local_v4 = Some(v4).filter(|address| !address.is_unspecified());
    settings.local_v6 = v6.filter(|address| !address.is_unspecified());
    Ok(scope.undefined())
}

/// `cancel()`: queries that are running end with `ECANCELLED`.
fn cancel(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let channel = channel_of(scope, call.this)?;
    channel.epoch.fetch_add(1, Ordering::SeqCst);
    Ok(scope.undefined())
}

/// The records that a query of `kind` for `name` yields. An `ANY` query whose
/// answer holds no record of a described type succeeds with an empty list, as
/// the parser of Node treats every type separately.
fn run_query(settings: &Settings, cancel: &Cancel, name: &str, kind: Kind) -> Result<Vec<Record>, Failure> {
    let name = dns_client::domain_name(name)?;
    let message = dns_client::lookup(settings, &name, kind.query_type(), cancel)?;
    match dns_client::answers(&message, &kind.wanted()) {
        Err(Failure::NoData) if kind == Kind::Any => Ok(Vec::new()),
        other => other,
    }
}

/// `queryX(req, name)`: starts the query and returns 0.
fn query(scope: &mut dyn Scope, call: &CallInfo<'_>, kind: Kind) -> JsResult<Value> {
    let channel = channel_of(scope, call.this)?;
    let request = call.arg(scope, 0);
    let request = scope.persist(request, 1)?;
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let settings = channel.settings.borrow().clone();
    let cancel = Cancel::new(&channel.epoch);
    let environment = Environment::from_scope(scope)?;
    environment.loop_core().submit_work(
        Box::new(move || -> WorkOutput { Box::new(run_query(&settings, &cancel, &name, kind)) }),
        Box::new(move |scope: &mut dyn Scope, completion: WorkCompletion| {
            let outcome = match completion {
                WorkCompletion::Done(output) => output
                    .downcast::<Result<Vec<Record>, Failure>>()
                    .map(|boxed| *boxed)
                    .unwrap_or(Err(Failure::BadResp)),
                WorkCompletion::Canceled => Err(Failure::Cancelled),
            };
            let reply = outcome.and_then(|records| convert(scope, kind, &records).map_err(|_| Failure::BadResp));
            complete(scope, request, reply)
        }),
    );
    Ok(scope.number(0.0))
}

/// The result values that `oncomplete` receives after the status.
struct Reply {
    result: Value,
    ttls: Option<Value>,
}

/// Calls `req.oncomplete` with the reply, or with the code of the failure.
fn complete(scope: &mut dyn Scope, request: Persistent, outcome: Result<Reply, Failure>) -> JsResult<()> {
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
        Err(failure) => {
            let code = scope.string(failure.code())?;
            scope.call(callback, request, &[code])?;
        }
        Ok(reply) => {
            let status = scope.number(0.0);
            match reply.ttls {
                Some(ttls) => scope.call(callback, request, &[status, reply.result, ttls])?,
                None => scope.call(callback, request, &[status, reply.result])?,
            };
        }
    }
    Ok(())
}

/// The text of a name without the final dot, as c-ares reports names.
fn name_text(name: &Name) -> String {
    name.to_ascii().trim_end_matches('.').to_owned()
}

/// Converts the bytes to text, replacing invalid sequences.
fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The value of a record that holds one text: an address or the name of a
/// target. A plain query gives the text; `typed` (`resolveAny`) gives an
/// object with the text under `key`, the lifetime of an address, and `type`.
fn text_entry(scope: &mut dyn Scope, typed: bool, kind: &str, key: &str, text: &str, ttl: Option<u32>) -> JsResult<Value> {
    if !typed {
        return scope.string(text);
    }
    let object = scope.new_object()?;
    scope.set_string(object, key, text)?;
    if let Some(ttl) = ttl {
        scope.set_number(object, "ttl", f64::from(ttl))?;
    }
    scope.set_string(object, "type", kind)?;
    Ok(object)
}

/// The value of a text record: the array of its chunks, or the object of
/// `resolveAny`.
fn chunks_entry(scope: &mut dyn Scope, txt: &TXT, typed: bool) -> JsResult<Value> {
    let mut chunks = Vec::with_capacity(txt.txt_data.len());
    for chunk in txt.txt_data.iter() {
        chunks.push(scope.string(&lossy(chunk))?);
    }
    let chunks = scope.new_array_from(&chunks)?;
    if !typed {
        return Ok(chunks);
    }
    let object = scope.new_object()?;
    scope.set_named(object, "entries", chunks)?;
    scope.set_string(object, "type", "TXT")?;
    Ok(object)
}

/// The object of a record with several fields; `None` for a type that the
/// binding does not describe. `typed` adds the member `type`.
fn structured_entry(scope: &mut dyn Scope, data: &RData, typed: bool) -> JsResult<Option<Value>> {
    let object = scope.new_object()?;
    let kind = match data {
        RData::MX(mx) => {
            scope.set_number(object, "priority", f64::from(mx.preference))?;
            scope.set_string(object, "exchange", &name_text(&mx.exchange))?;
            "MX"
        }
        RData::SRV(srv) => {
            scope.set_string(object, "name", &name_text(&srv.target))?;
            scope.set_number(object, "port", f64::from(srv.port))?;
            scope.set_number(object, "priority", f64::from(srv.priority))?;
            scope.set_number(object, "weight", f64::from(srv.weight))?;
            "SRV"
        }
        RData::SOA(soa) => {
            scope.set_string(object, "nsname", &name_text(&soa.mname))?;
            scope.set_string(object, "hostmaster", &name_text(&soa.rname))?;
            scope.set_number(object, "serial", f64::from(soa.serial))?;
            scope.set_number(object, "refresh", f64::from(soa.refresh))?;
            scope.set_number(object, "retry", f64::from(soa.retry))?;
            scope.set_number(object, "expire", f64::from(soa.expire))?;
            scope.set_number(object, "minttl", f64::from(soa.minimum))?;
            "SOA"
        }
        RData::NAPTR(naptr) => {
            scope.set_string(object, "flags", &lossy(&naptr.flags))?;
            scope.set_string(object, "service", &lossy(&naptr.services))?;
            scope.set_string(object, "regexp", &lossy(&naptr.regexp))?;
            scope.set_string(object, "replacement", &name_text(&naptr.replacement))?;
            scope.set_number(object, "order", f64::from(naptr.order))?;
            scope.set_number(object, "preference", f64::from(naptr.preference))?;
            "NAPTR"
        }
        RData::CAA(caa) => {
            scope.set_number(object, "critical", f64::from(caa.flags()))?;
            scope.set_string(object, &caa.tag, &lossy(&caa.value))?;
            "CAA"
        }
        RData::TLSA(tlsa) => {
            scope.set_number(object, "certUsage", f64::from(u8::from(tlsa.cert_usage)))?;
            scope.set_number(object, "selector", f64::from(u8::from(tlsa.selector)))?;
            scope.set_number(object, "match", f64::from(u8::from(tlsa.matching)))?;
            let data = scope.new_array_buffer_from_vec(tlsa.cert_data.clone())?;
            scope.set_named(object, "data", data)?;
            "TLSA"
        }
        _ => return Ok(None),
    };
    if typed {
        scope.set_string(object, "type", kind)?;
    }
    Ok(Some(object))
}

/// The JavaScript value of one record. `typed` adds the member `type`, which
/// `resolveAny` uses to tell the records apart; a record of a type that the
/// binding does not describe gives `None`.
fn entry(scope: &mut dyn Scope, record: &Record, typed: bool) -> JsResult<Option<Value>> {
    let value = match &record.data {
        RData::A(address) => text_entry(scope, typed, "A", "address", &address.0.to_string(), Some(record.ttl))?,
        RData::AAAA(address) => text_entry(scope, typed, "AAAA", "address", &address.0.to_string(), Some(record.ttl))?,
        RData::CNAME(target) => text_entry(scope, typed, "CNAME", "value", &name_text(&target.0), None)?,
        RData::NS(target) => text_entry(scope, typed, "NS", "value", &name_text(&target.0), None)?,
        RData::PTR(target) => text_entry(scope, typed, "PTR", "value", &name_text(&target.0), None)?,
        RData::TXT(txt) => chunks_entry(scope, txt, typed)?,
        other => return structured_entry(scope, other, typed),
    };
    Ok(Some(value))
}

/// The reply of a query of `kind` for `records`: an array of the entries,
/// the single object of `SOA`, and the lifetimes of the addresses of `A` and
/// `AAAA`.
fn convert(scope: &mut dyn Scope, kind: Kind, records: &[Record]) -> JsResult<Reply> {
    let typed = kind == Kind::Any;
    let mut items = Vec::with_capacity(records.len());
    for record in records {
        if let Some(item) = entry(scope, record, typed)? {
            items.push(item);
        }
    }
    if kind == Kind::Soa {
        let result = match items.first() {
            Some(first) => *first,
            None => scope.undefined(),
        };
        return Ok(Reply { result, ttls: None });
    }
    let result = scope.new_array_from(&items)?;
    let ttls = if matches!(kind, Kind::A | Kind::Aaaa) {
        let values: Vec<Value> = records.iter().map(|record| scope.number(f64::from(record.ttl))).collect();
        Some(scope.new_array_from(&values)?)
    } else {
        None
    };
    Ok(Reply { result, ttls })
}

/// The host names of `address`: the hosts file first, then the pointer
/// records of the reverse tree.
fn reverse_lookup(settings: &Settings, cancel: &Cancel, address: IpAddr) -> Result<Vec<String>, Failure> {
    let known = dns_client::hosts_names(&dns_client::system_hosts_path(), address);
    if !known.is_empty() {
        return Ok(known);
    }
    let name = dns_client::reverse_name(address)?;
    let message = dns_client::lookup(settings, &name, RecordType::PTR, cancel)?;
    let records = dns_client::answers(&message, &[RecordType::PTR])?;
    Ok(records
        .iter()
        .filter_map(|record| match &record.data {
            RData::PTR(target) => Some(name_text(&target.0)),
            _ => None,
        })
        .collect())
}

/// `getHostByAddr(req, address)`: the method behind `dns.reverse`.
fn host_by_addr(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let channel = channel_of(scope, call.this)?;
    let request = call.arg(scope, 0);
    let address = call.arg(scope, 1);
    let address = scope.to_rust_string(address)?;
    let Ok(address) = address.parse::<IpAddr>() else {
        return Ok(error_number(scope, "EINVAL"));
    };
    let request = scope.persist(request, 1)?;
    let settings = channel.settings.borrow().clone();
    let cancel = Cancel::new(&channel.epoch);
    let environment = Environment::from_scope(scope)?;
    environment.loop_core().submit_work(
        Box::new(move || -> WorkOutput { Box::new(reverse_lookup(&settings, &cancel, address)) }),
        Box::new(move |scope: &mut dyn Scope, completion: WorkCompletion| {
            let outcome = match completion {
                WorkCompletion::Done(output) => output
                    .downcast::<Result<Vec<String>, Failure>>()
                    .map(|boxed| *boxed)
                    .unwrap_or(Err(Failure::BadResp)),
                WorkCompletion::Canceled => Err(Failure::Cancelled),
            };
            let reply = outcome.and_then(|names| {
                let mut items = Vec::with_capacity(names.len());
                for name in &names {
                    items.push(scope.string(name).map_err(|_| Failure::BadResp)?);
                }
                let result = scope.new_array_from(&items).map_err(|_| Failure::BadResp)?;
                Ok(Reply { result, ttls: None })
            });
            complete(scope, request, reply)
        }),
    );
    Ok(scope.number(0.0))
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

/// Resolves the host name to addresses.
fn getaddrinfo(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let request = call.arg(scope, 0);
    let request = scope.persist(request, 1)?;
    let host = call.arg(scope, 1);
    let host = scope.to_rust_string(host)?;
    let family = call.arg(scope, 2);
    let family = num_traits::AsPrimitive::<u8>::as_(scope.to_number(family).unwrap_or(0.0));
    let order = call.arg(scope, 4);
    let order = num_traits::AsPrimitive::<u8>::as_(scope.to_number(order).unwrap_or(0.0));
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

/// The host name and the service name of `address` and `port`, from the
/// resolver of the system (`getnameinfo`).
#[cfg(unix)]
#[allow(unsafe_code, reason = "getnameinfo takes a socket address and writes into two caller-owned buffers")]
fn name_info(address: &str, port: u16) -> Result<(String, String), i32> {
    use std::ffi::CStr;
    let ip: IpAddr = address.parse().map_err(|_| uv::code_of_name("EINVAL").unwrap_or(uv::UV_UNKNOWN))?;
    let raw = crate::sockets::RawAddress::of(&std::net::SocketAddr::new(ip, port));
    let (pointer, length) = raw.as_raw();
    let mut host = [0 as libc::c_char; 1025];
    let mut service = [0 as libc::c_char; 64];
    // SAFETY: the address points to an initialized socket address of `length`
    // bytes and both buffers are writable for the lengths that are passed.
    let status = unsafe {
        libc::getnameinfo(
            pointer,
            length,
            host.as_mut_ptr(),
            num_traits::AsPrimitive::<libc::socklen_t>::as_(host.len()),
            service.as_mut_ptr(),
            num_traits::AsPrimitive::<libc::socklen_t>::as_(service.len()),
            0,
        )
    };
    if status != 0 {
        let name = match status {
            libc::EAI_AGAIN => "EAI_AGAIN",
            libc::EAI_BADFLAGS => "EAI_BADFLAGS",
            libc::EAI_FAMILY => "EAI_FAMILY",
            libc::EAI_MEMORY => "EAI_MEMORY",
            libc::EAI_NONAME => "EAI_NONAME",
            libc::EAI_OVERFLOW => "EAI_OVERFLOW",
            libc::EAI_SERVICE => "EAI_SERVICE",
            libc::EAI_SOCKTYPE => "EAI_SOCKTYPE",
            _ => "EAI_FAIL",
        };
        return Err(uv::code_of_name(name).unwrap_or(uv::UV_UNKNOWN));
    }
    // SAFETY: on success getnameinfo wrote NUL-terminated strings into both buffers.
    let (host, service) = unsafe {
        (
            CStr::from_ptr(host.as_ptr()).to_string_lossy().into_owned(),
            CStr::from_ptr(service.as_ptr()).to_string_lossy().into_owned(),
        )
    };
    Ok((host, service))
}

/// The address and the port as they are: Windows has no `getnameinfo` binding
/// in this crate.
#[cfg(not(unix))]
fn name_info(address: &str, port: u16) -> Result<(String, String), i32> {
    Ok((address.to_owned(), port.to_string()))
}

/// Resolves the address to a host name and a service.
fn getnameinfo(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let request = call.arg(scope, 0);
    let request = scope.persist(request, 1)?;
    let host = call.arg(scope, 1);
    let host = scope.to_rust_string(host)?;
    let port = call.arg(scope, 2);
    let port = num_traits::AsPrimitive::<u16>::as_(scope.to_number(port)?);
    let environment = Environment::from_scope(scope)?;
    environment.loop_core().submit_work(
        Box::new(move || -> WorkOutput { Box::new(name_info(&host, port)) }),
        Box::new(move |scope: &mut dyn Scope, completion: WorkCompletion| {
            let outcome = match completion {
                WorkCompletion::Done(output) => output
                    .downcast::<Result<(String, String), i32>>()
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
                Ok((hostname, service)) => {
                    let status = scope.number(0.0);
                    let hostname = scope.string(&hostname)?;
                    let service = scope.string(&service)?;
                    scope.call(callback, request, &[status, hostname, service])?;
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

/// Converts the IPv6 address.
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

    /// Covers the case: literal addresses resolve to themselves.
    #[test]
    fn literal_addresses_resolve_to_themselves() {
        assert_eq!(lookup("127.0.0.1", 0, 0).unwrap(), ["127.0.0.1"]);
        assert_eq!(lookup("::1", 6, 0).unwrap(), ["::1"]);
        assert!(lookup("127.0.0.1", 6, 0).is_err());
    }

    /// Covers the case: localhost resolves.
    #[test]
    fn localhost_resolves() {
        assert!(!lookup("localhost", 0, 1).unwrap().is_empty());
    }

    /// Covers the case: query kinds name their wire types.
    #[test]
    fn query_kinds_name_their_wire_types() {
        assert_eq!(Kind::Mx.query_type(), RecordType::MX);
        assert_eq!(Kind::Any.query_type(), RecordType::ANY);
        assert!(Kind::Any.wanted().contains(&RecordType::TXT));
        assert_eq!(Kind::Soa.wanted(), [RecordType::SOA]);
    }

    /// Covers the case: name info of loopback has a name and a service.
    #[cfg(unix)]
    #[test]
    fn name_info_of_loopback_has_a_name_and_a_service() {
        let (host, service) = name_info("127.0.0.1", 80).unwrap();
        assert!(!host.is_empty());
        assert!(!service.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
