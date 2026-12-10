// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::check
// Responsibility:   Network targets reported before execution.
// Dependencies:     indexmap, nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Network targets reported before execution.
//!
//! The static check of a network command describes every address it will
//! contact as an element of the `network` list: the address after
//! normalization, its host, port and scheme, the proxy that will be used,
//! pinned addresses, header names, the kind of body and, when resolution is
//! requested, the IP addresses with their class from the IANA registries of
//! special-purpose addresses (RFC 6890 and its updates). The entries state
//! facts only; the console allows every target, and an embedding application
//! applies its own rules to them.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use indexmap::IndexMap;
use nurt_contracts::env::Host;
use nurt_contracts::error::Result;
use nurt_contracts::stage::NetworkTarget;
use nurt_contracts::value::Value;

use crate::client::{NameResolver, Pins, ProxyChoice, Target, effective_proxy};

/// Class of an IP address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddressClass {
    /// Class: `public`, `private`, `loopback`, `link_local`, `unspecified`,
    /// `multicast`, `broadcast`, `shared`, `documentation`, `benchmarking`,
    /// `reserved`, `ietf_protocol`, `ipv4_mapped`, `ipv4_compatible`,
    /// `ipv4_translated`, `6to4`, `teredo`, `discard` or `unique_local`.
    pub class: &'static str,
    /// IPv4 address carried inside an IPv6 address, with its own class.
    pub embedded: Option<(Ipv4Addr, &'static str)>,
}

/// Classifies an IP address.
///
/// ```
/// use std::net::IpAddr;
/// use nurt_net::check::classify;
///
/// let mapped: IpAddr = "::ffff:127.0.0.1".parse().unwrap();
/// let class = classify(mapped);
/// assert_eq!(class.class, "ipv4_mapped");
/// assert_eq!(class.embedded.unwrap().1, "loopback");
/// assert_eq!(classify("203.0.113.7".parse().unwrap()).class, "documentation");
/// ```
/// The example shows the use of `classify`.
#[must_use]
pub fn classify(ip: IpAddr) -> AddressClass {
    match ip {
        IpAddr::V4(ip) => AddressClass {
            class: classify_v4(ip),
            embedded: None,
        },
        IpAddr::V6(ip) => classify_v6(ip),
    }
}

/// Returns whether the address belongs to the IPv4 network.
fn in_v4(ip: Ipv4Addr, network: [u8; 4], prefix: u32) -> bool {
    let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or(0);
    u32::from(ip) & mask == u32::from(Ipv4Addr::from(network)) & mask
}

/// Returns the class of the IPv4 address.
fn classify_v4(ip: Ipv4Addr) -> &'static str {
    const TABLE: &[([u8; 4], u32, &str)] = &[
        ([0, 0, 0, 0], 32, "unspecified"),
        ([255, 255, 255, 255], 32, "broadcast"),
        ([0, 0, 0, 0], 8, "reserved"),
        ([10, 0, 0, 0], 8, "private"),
        ([100, 64, 0, 0], 10, "shared"),
        ([127, 0, 0, 0], 8, "loopback"),
        ([169, 254, 0, 0], 16, "link_local"),
        ([172, 16, 0, 0], 12, "private"),
        ([192, 0, 0, 0], 24, "ietf_protocol"),
        ([192, 0, 2, 0], 24, "documentation"),
        ([192, 31, 196, 0], 24, "ietf_protocol"),
        ([192, 52, 193, 0], 24, "ietf_protocol"),
        ([192, 88, 99, 0], 24, "6to4"),
        ([192, 175, 48, 0], 24, "ietf_protocol"),
        ([192, 168, 0, 0], 16, "private"),
        ([198, 18, 0, 0], 15, "benchmarking"),
        ([198, 51, 100, 0], 24, "documentation"),
        ([203, 0, 113, 0], 24, "documentation"),
        ([224, 0, 0, 0], 4, "multicast"),
        ([240, 0, 0, 0], 4, "reserved"),
    ];
    TABLE
        .iter()
        .find(|(network, prefix, _)| in_v4(ip, *network, *prefix))
        .map_or("public", |(_, _, class)| class)
}

/// Returns whether the address belongs to the IPv6 network.
fn in_v6(ip: Ipv6Addr, network: [u16; 8], prefix: u32) -> bool {
    let mask = u128::MAX.checked_shl(128 - prefix).unwrap_or(0);
    u128::from(ip) & mask == u128::from(Ipv6Addr::from(network)) & mask
}

/// Returns the IPv4 address held in the low bits of the IPv6 address.
fn low_v4(ip: Ipv6Addr) -> Ipv4Addr {
    let [.., a, b, c, d] = ip.octets();
    Ipv4Addr::new(a, b, c, d)
}

/// Builds the class of the address with the embedded IPv4 address.
fn embed(class: &'static str, ip: Ipv4Addr) -> AddressClass {
    AddressClass {
        class,
        embedded: Some((ip, classify_v4(ip))),
    }
}

/// IPv4 address of a local-use NAT64 address in `64:ff9b:1::/48`: the
/// address is spread over the bits 48 to 63 and 72 to 87, as RFC 6052 section
/// 2.2 lays it out for a 48 bit prefix.
fn local_nat64_v4(ip: Ipv6Addr) -> Ipv4Addr {
    let octets = ip.octets();
    Ipv4Addr::new(octets[6], octets[7], octets[9], octets[10])
}

/// Returns the class of the IPv6 address.
fn classify_v6(ip: Ipv6Addr) -> AddressClass {
    if in_v6(ip, [0, 0, 0, 0, 0, 0xffff, 0, 0], 96) {
        return embed("ipv4_mapped", low_v4(ip));
    }
    if in_v6(ip, [0x64, 0xff9b, 0, 0, 0, 0, 0, 0], 96) {
        return embed("ipv4_translated", low_v4(ip));
    }
    if in_v6(ip, [0x64, 0xff9b, 1, 0, 0, 0, 0, 0], 48) {
        return embed("ipv4_translated", local_nat64_v4(ip));
    }
    if in_v6(ip, [0, 0, 0, 0, 0xffff, 0, 0, 0], 96) {
        return embed("ipv4_translated", low_v4(ip));
    }
    if !ip.is_unspecified() && !ip.is_loopback() && in_v6(ip, [0; 8], 96) {
        return embed("ipv4_compatible", low_v4(ip));
    }
    if in_v6(ip, [0x2001, 0, 0, 0, 0, 0, 0, 0], 32) {
        let client = !u32::from(low_v4(ip));
        return embed("teredo", Ipv4Addr::from(client));
    }
    if in_v6(ip, [0x2002, 0, 0, 0, 0, 0, 0, 0], 16) {
        let [_, _, a, b, c, d, ..] = ip.octets();
        return embed("6to4", Ipv4Addr::new(a, b, c, d));
    }
    const TABLE: &[([u16; 8], u32, &str)] = &[
        ([0, 0, 0, 0, 0, 0, 0, 0], 128, "unspecified"),
        ([0, 0, 0, 0, 0, 0, 0, 1], 128, "loopback"),
        ([0x100, 0, 0, 0, 0, 0, 0, 0], 64, "discard"),
        ([0x2001, 0x2, 0, 0, 0, 0, 0, 0], 48, "benchmarking"),
        ([0x2001, 0xdb8, 0, 0, 0, 0, 0, 0], 32, "documentation"),
        ([0x2001, 0, 0, 0, 0, 0, 0, 0], 23, "ietf_protocol"),
        ([0x3fff, 0, 0, 0, 0, 0, 0, 0], 20, "documentation"),
        ([0x5f00, 0, 0, 0, 0, 0, 0, 0], 16, "reserved"),
        ([0xfc00, 0, 0, 0, 0, 0, 0, 0], 7, "unique_local"),
        ([0xfe80, 0, 0, 0, 0, 0, 0, 0], 10, "link_local"),
        ([0xfec0, 0, 0, 0, 0, 0, 0, 0], 10, "reserved"),
        ([0xff00, 0, 0, 0, 0, 0, 0, 0], 8, "multicast"),
        ([0, 0, 0, 0, 0, 0, 0, 0], 8, "reserved"),
    ];
    let class = TABLE
        .iter()
        .find(|(network, prefix, _)| in_v6(ip, *network, *prefix))
        .map_or("public", |(_, _, class)| class);
    AddressClass {
        class,
        embedded: None,
    }
}

/// Address of a request as known before execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddressFact {
    /// An address given in the program.
    Fixed(String),
    /// An address computed during execution, with the text of its
    /// expression.
    Dynamic(String),
}

/// Facts about one request, taken from the arguments of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestFacts {
    /// Index of the stage in the pipeline.
    pub stage: u32,
    /// Command name.
    pub command: String,
    /// The request runs later, inside a scheduled action.
    pub deferred: bool,
    /// Method in lower case.
    pub method: String,
    /// Address.
    pub address: AddressFact,
    /// Redirects are followed.
    pub follow_redirects: bool,
    /// Largest number of redirects.
    pub max_redirects: u32,
    /// Retries.
    pub retries: u32,
    /// Requested proxy.
    pub proxy: ProxyChoice,
    /// Pinned addresses.
    pub pins: Pins,
    /// The certificate is verified.
    pub verify_tls: bool,
    /// Header names.
    pub header_names: Vec<String>,
    /// Kind of body: `none`, `text`, `json`, `file`, `form` or `multipart`.
    pub body: String,
    /// Path the body is saved to.
    pub save: Option<String>,
    /// Cache mode.
    pub cache: String,
}

/// Network facts of one request: the target for [`NetworkTarget`] lists and
/// the `network` entry.
#[derive(Debug, Clone, PartialEq)]
pub struct NetworkFacts {
    /// Target, absent for dynamic addresses.
    pub target: Option<NetworkTarget>,
    /// Entry of the `network` list.
    pub entry: Value,
}

/// Describes one request.
///
/// The `http.proxy` setting is passed as `configured_proxy`, and the
/// environment variables are read through `host`. Names are resolved only
/// when a resolver is given. Addresses written as IP addresses are always
/// classified.
///
/// # Errors
///
/// `E_ARG` when the address or the proxy is not valid.
pub fn describe(
    facts: &RequestFacts,
    host: &dyn Host,
    configured_proxy: Option<&str>,
    resolver: Option<&dyn NameResolver>,
) -> Result<NetworkFacts> {
    let mut entry = IndexMap::new();
    let text = |value: &str| Value::Text(value.to_owned());
    entry.insert("stage".to_owned(), Value::Int(i64::from(facts.stage)));
    entry.insert("command".to_owned(), text(&facts.command));
    entry.insert("deferred".to_owned(), Value::Bool(facts.deferred));
    entry.insert("method".to_owned(), text(&facts.method));
    let target = match &facts.address {
        AddressFact::Fixed(input) => Some(Target::parse(input)?),
        AddressFact::Dynamic(_) => None,
    };
    let proxy = match &target {
        Some(target) => effective_proxy(&facts.proxy, configured_proxy, host, target)?
            .map(|url| url.as_str().to_owned()),
        None => None,
    };
    match (&target, &facts.address) {
        (Some(target), _) => address_fields(&mut entry, target),
        (None, AddressFact::Dynamic(expr)) => {
            entry.insert("url".to_owned(), Value::Null);
            entry.insert("expr".to_owned(), text(expr));
            entry.insert("dynamic".to_owned(), Value::Bool(true));
        }
        (None, AddressFact::Fixed(_)) => {}
    }
    entry.insert(
        "follow_redirects".to_owned(),
        Value::Bool(facts.follow_redirects),
    );
    entry.insert(
        "max_redirects".to_owned(),
        Value::Int(i64::from(facts.max_redirects)),
    );
    entry.insert("retries".to_owned(), Value::Int(i64::from(facts.retries)));
    entry.insert(
        "proxy".to_owned(),
        proxy.as_deref().map_or(Value::Null, text),
    );
    entry.insert("pinned".to_owned(), Value::Bool(!facts.pins.is_empty()));
    entry.insert("verify_tls".to_owned(), Value::Bool(facts.verify_tls));
    entry.insert(
        "header_names".to_owned(),
        Value::List(
            facts
                .header_names
                .iter()
                .map(|name| text(&name.to_ascii_lowercase()))
                .collect(),
        ),
    );
    entry.insert("body".to_owned(), text(&facts.body));
    entry.insert(
        "save".to_owned(),
        facts.save.as_deref().map_or(Value::Null, text),
    );
    entry.insert("cache".to_owned(), text(&facts.cache));
    let offline = facts.cache == "only";
    entry.insert(
        "network_access".to_owned(),
        text(if offline { "no" } else { "yes" }),
    );
    let (resolved, addresses) = match (&target, offline) {
        (Some(target), false) => addresses(target, &facts.pins, resolver),
        _ => (false, Vec::new()),
    };
    entry.insert("resolved".to_owned(), Value::Bool(resolved));
    entry.insert("addresses".to_owned(), Value::List(addresses));
    Ok(NetworkFacts {
        target: target.map(|target| NetworkTarget {
            scheme: target.scheme().to_owned(),
            host: target.host(),
            port: Some(target.port()),
            url: Some(target.display_url()),
        }),
        entry: Value::Map(entry),
    })
}

/// Adds the fields of the address of the target to the entry.
fn address_fields(entry: &mut IndexMap<String, Value>, target: &Target) {
    let text = |value: &str| Value::Text(value.to_owned());
    let input = if target.has_userinfo() {
        target.display_url()
    } else {
        target.input().to_owned()
    };
    entry.insert("url".to_owned(), text(&target.display_url()));
    entry.insert("url_input".to_owned(), text(&input));
    entry.insert("scheme".to_owned(), text(target.scheme()));
    entry.insert(
        "scheme_assumed".to_owned(),
        Value::Bool(target.scheme_assumed()),
    );
    entry.insert("host".to_owned(), text(&target.host()));
    entry.insert("host_kind".to_owned(), text(target.host_kind().as_str()));
    entry.insert("port".to_owned(), Value::Int(i64::from(target.port())));
    entry.insert("userinfo".to_owned(), Value::Bool(target.has_userinfo()));
    entry.insert("dynamic".to_owned(), Value::Bool(false));
}

/// Returns the addresses of the target.
fn addresses(
    target: &Target,
    pins: &Pins,
    resolver: Option<&dyn NameResolver>,
) -> (bool, Vec<Value>) {
    let found: Option<Vec<IpAddr>> = target
        .ip()
        .map(|ip| vec![ip])
        .or_else(|| {
            pins.get(&target.host(), target.port())
                .map(<[IpAddr]>::to_vec)
        })
        .or_else(|| {
            resolver.and_then(|resolver| resolver.resolve(&target.host(), target.port()).ok())
        });
    match found {
        Some(found) => (true, found.into_iter().map(address_value).collect()),
        None => (false, Vec::new()),
    }
}

/// Builds the value that describes the address.
fn address_value(ip: IpAddr) -> Value {
    let class = classify(ip);
    let mut map = IndexMap::new();
    map.insert("ip".to_owned(), Value::Text(ip.to_string()));
    let family = if ip.is_ipv4() { "ipv4" } else { "ipv6" };
    map.insert("family".to_owned(), Value::Text(family.to_owned()));
    map.insert("class".to_owned(), Value::Text(class.class.to_owned()));
    if let Some((embedded, embedded_class)) = class.embedded {
        let mut inner = IndexMap::new();
        inner.insert("ip".to_owned(), Value::Text(embedded.to_string()));
        inner.insert("class".to_owned(), Value::Text(embedded_class.to_owned()));
        map.insert("embedded".to_owned(), Value::Map(inner));
    }
    Value::Map(map)
}

#[cfg(test)]
#[path = "tests/check.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
