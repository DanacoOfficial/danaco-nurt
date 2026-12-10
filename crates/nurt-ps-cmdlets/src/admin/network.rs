// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::network
// Responsibility:   The cmdlets of the NetTCPIP, NetAdapter and DnsClient modules on the network.* and ports commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of the `NetTCPIP`, `NetAdapter` and `DnsClient` modules.
//!
//! `network.interfaces`, `ports`, `network.resolve`, `network.ping`,
//! `network.route_add`, `network.route_remove` and `network.dns_set` exist
//! in the engine. `Get-NetRoute` and `Get-DnsClientServerAddress` read
//! through `network.routes` and `network.dns`, which the engine does not have
//! yet; they report `E_NOT_IMPLEMENTED` with that name.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Field, Kind, Prog, add_all, change, emit, emit_matching, execute, f, flag, int,
    invalid_parameters, json_text, list, object_cim, p, query_cim, record_text, records, shape,
    shape_cim, sw, text, wildcard,
};

const NAMESPACE: &str = "root/StandardCimv2";

const ADAPTER_STATES: &[(&str, &str)] = &[
    ("up", "Up"),
    ("down", "Disconnected"),
    ("unknown", "Not Present"),
];

const ADAPTER_FIELDS: &[Field] = &[
    f("Name", &["name"], Kind::Text),
    f("InterfaceDescription", &["description", "name"], Kind::Text),
    f("InterfaceIndex", &["index", "if_index"], Kind::Int),
    f("Status", &["state", "status"], Kind::Map(ADAPTER_STATES)),
    f("MacAddress", &["mac", "mac_address"], Kind::Text),
    f("LinkSpeed", &["speed"], Kind::Text),
    f("MediaType", &["kind"], Kind::Title),
    f("MtuSize", &["mtu"], Kind::Int),
];

const TCP_STATES: &[(&str, &str)] = &[
    ("listen", "Listen"),
    ("established", "Established"),
    ("syn_sent", "SynSent"),
    ("syn_received", "SynReceived"),
    ("fin_wait", "FinWait1"),
    ("close_wait", "CloseWait"),
    ("closing", "Closing"),
    ("last_ack", "LastAck"),
    ("time_wait", "TimeWait"),
    ("closed", "Closed"),
];

const TCP_FIELDS: &[Field] = &[
    f("LocalAddress", &["local_address"], Kind::Text),
    f("LocalPort", &["local_port"], Kind::Int),
    f("RemoteAddress", &["remote_address"], Kind::Text),
    f("RemotePort", &["remote_port"], Kind::Int),
    f("State", &["state"], Kind::Map(TCP_STATES)),
    f("OwningProcess", &["pid"], Kind::Int),
];

const UDP_FIELDS: &[Field] = &[
    f("LocalAddress", &["local_address"], Kind::Text),
    f("LocalPort", &["local_port"], Kind::Int),
    f("RemoteAddress", &["remote_address"], Kind::Text),
    f("RemotePort", &["remote_port"], Kind::Int),
    f("OwningProcess", &["pid"], Kind::Int),
];

const ROUTE_FIELDS: &[Field] = &[
    f("DestinationPrefix", &["destination"], Kind::Text),
    f("NextHop", &["gateway"], Kind::Text),
    f("InterfaceAlias", &["interface"], Kind::Text),
    f("RouteMetric", &["metric"], Kind::Int),
];

const DNS_FIELDS: &[Field] = &[
    f("InterfaceAlias", &["interface", "name"], Kind::Text),
    f("InterfaceIndex", &["index", "if_index"], Kind::Int),
    f("ServerAddresses", &["servers"], Kind::Raw),
];

const RESOLVE_FIELDS: &[Field] = &[
    f("Name", &["name"], Kind::Text),
    f("Type", &["type"], Kind::Title),
    f("TTL", &["ttl"], Kind::Int),
    f("Section", &[], Kind::Const("Answer")),
    f("IPAddress", &["address", "value", "data"], Kind::Text),
];

/// Registers the cmdlets of the modules.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    let defs = vec![
        Def::new(
            "Get-NetAdapter",
            "NetAdapter",
            "Gets the basic network adapter properties.",
            get_net_adapter,
        )
        .params(vec![p("Name", "string[]").position(0).from_property()]),
        Def::new(
            "Get-NetIPAddress",
            "NetTCPIP",
            "Gets information about IP address configuration.",
            get_net_ip_address,
        )
        .params(vec![
            p("IPAddress", "string[]").position(0),
            p("InterfaceAlias", "string[]"),
            p("AddressFamily", "string").one_of(&["IPv4", "IPv6"]),
        ]),
        Def::new(
            "Get-NetRoute",
            "NetTCPIP",
            "Gets the IP route information from the IP routing table.",
            get_net_route,
        )
        .params(vec![
            p("DestinationPrefix", "string[]"),
            p("InterfaceAlias", "string[]"),
        ]),
        Def::new(
            "New-NetRoute",
            "NetTCPIP",
            "Creates a route in the IP routing table.",
            new_net_route,
        )
        .params(vec![
            p("DestinationPrefix", "string").position(0).mandatory(),
            p("InterfaceAlias", "string"),
            p("NextHop", "string"),
            p("RouteMetric", "int"),
        ])
        .changes(ConfirmImpact::Low),
        Def::new(
            "Remove-NetRoute",
            "NetTCPIP",
            "Removes IP routes from the IP routing table.",
            remove_net_route,
        )
        .params(vec![
            p("DestinationPrefix", "string").position(0),
            p("InterfaceAlias", "string"),
            p("NextHop", "string"),
            p("RouteMetric", "int"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Get-NetTCPConnection",
            "NetTCPIP",
            "Gets TCP connections.",
            get_net_tcp_connection,
        )
        .params(vec![
            p("LocalPort", "int[]"),
            p("RemotePort", "int[]"),
            p("LocalAddress", "string[]"),
            p("State", "string").one_of(&[
                "Listen",
                "Established",
                "SynSent",
                "SynReceived",
                "FinWait1",
                "CloseWait",
                "Closing",
                "LastAck",
                "TimeWait",
                "Closed",
            ]),
            p("OwningProcess", "int[]"),
        ]),
        Def::new(
            "Get-NetUDPEndpoint",
            "NetTCPIP",
            "Gets UDP endpoint statistics.",
            get_net_udp_endpoint,
        )
        .params(vec![p("LocalPort", "int[]"), p("OwningProcess", "int[]")]),
        Def::new(
            "Get-DnsClientServerAddress",
            "DnsClient",
            "Gets DNS server IP addresses from the TCP/IP properties on an interface.",
            get_dns_client_server_address,
        )
        .params(vec![p("InterfaceAlias", "string[]")]),
        Def::new(
            "Set-DnsClientServerAddress",
            "DnsClient",
            "Sets DNS server addresses associated with the TCP/IP properties on an interface.",
            set_dns_client_server_address,
        )
        .params(vec![
            p("InterfaceAlias", "string"),
            p("ServerAddresses", "string[]"),
            sw("ResetServerAddresses"),
        ])
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Resolve-DnsName",
            "DnsClient",
            "Performs a DNS query for the specified name.",
            resolve_dns_name,
        )
        .params(vec![
            p("Name", "string[]")
                .position(0)
                .mandatory()
                .from_pipeline(),
            p("Type", "string").position(1),
            p("Server", "string[]"),
        ]),
        Def::new(
            "Test-Connection",
            "Microsoft.PowerShell.Management",
            "Sends ICMP echo request packets to one or more computers.",
            test_connection,
        )
        .params(vec![
            p("TargetName", "string[]")
                .position(0)
                .aliases(&["ComputerName"])
                .mandatory(),
            p("Count", "int"),
            sw("Quiet"),
        ]),
    ];
    add_all(registry, platform, defs);
}

/// Implements the Get-NetAdapter cmdlet.
fn get_net_adapter(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let patterns = list(cx, "Name");
    query_cim(
        cx,
        "network.interfaces",
        &Prog::new("network.interfaces").build(),
        ADAPTER_FIELDS,
        NAMESPACE,
        "MSFT_NetAdapter",
        "Name",
        &["name"],
        &patterns,
    )
}

/// Address and prefix length of an address of an interface record.
fn split_address(value: &serde_json::Value) -> Option<(String, Option<i64>)> {
    match value {
        serde_json::Value::String(text) => {
            let (address, prefix) = match text.split_once('/') {
                Some((address, prefix)) => (address.to_owned(), prefix.parse::<i64>().ok()),
                None => (text.clone(), None),
            };
            Some((address, prefix))
        }
        serde_json::Value::Object(map) => {
            let address = ["address", "ip", "addr"]
                .iter()
                .find_map(|key| map.get(*key))
                .map(json_text)?;
            let prefix = ["prefix", "prefix_length", "prefix_len"]
                .iter()
                .find_map(|key| map.get(*key))
                .and_then(serde_json::Value::as_i64);
            Some((address, prefix))
        }
        _ => None,
    }
}

/// Implements the Get-NetIPAddress cmdlet.
fn get_net_ip_address(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let addresses = list(cx, "IPAddress");
    let aliases = list(cx, "InterfaceAlias");
    let family = text(cx, "AddressFamily");
    let result = execute(
        cx,
        "network.interfaces",
        &Prog::new("network.interfaces").build(),
        false,
    )?;
    let mut items = Vec::new();
    for record in records(&result) {
        let alias = record_text(record, &["name"]);
        if !aliases.is_empty() && !aliases.iter().any(|pattern| wildcard(pattern, &alias)) {
            continue;
        }
        let index = record
            .get("index")
            .or_else(|| record.get("if_index"))
            .and_then(serde_json::Value::as_i64)
            .map_or(Value::Null, Value::Int64);
        let Some(serde_json::Value::Array(entries)) =
            record.get("addresses").or_else(|| record.get("ips"))
        else {
            continue;
        };
        for entry in entries {
            let Some((address, prefix)) = split_address(entry) else {
                continue;
            };
            let is_v6 = address.contains(':');
            let family_name = if is_v6 { "IPv6" } else { "IPv4" };
            if family
                .as_deref()
                .is_some_and(|wanted| !wanted.eq_ignore_ascii_case(family_name))
            {
                continue;
            }
            let default_prefix = if is_v6 { 64 } else { 24 };
            let object = object_cim(
                vec![
                    ("IPAddress", Value::from(address.as_str())),
                    ("InterfaceIndex", index.clone()),
                    ("InterfaceAlias", Value::from(alias.as_str())),
                    ("AddressFamily", Value::from(family_name)),
                    (
                        "PrefixLength",
                        Value::Int64(prefix.unwrap_or(default_prefix)),
                    ),
                    ("Type", Value::from("Unicast")),
                ],
                NAMESPACE,
                "MSFT_NetIPAddress",
            );
            items.push((address, object));
        }
    }
    emit_matching(cx, &addresses, "IPAddress", "MSFT_NetIPAddress", items)
}

/// Implements the Get-NetRoute cmdlet.
fn get_net_route(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let destinations = list(cx, "DestinationPrefix");
    let aliases = list(cx, "InterfaceAlias");
    let result = execute(
        cx,
        "network.routes",
        &Prog::new("network.routes").build(),
        false,
    )?;
    let mut out = Vec::new();
    for record in records(&result) {
        let destination = record_text(record, &["destination"]);
        let alias = record_text(record, &["interface"]);
        if !super::support::matches_any(&destinations, &destination)
            || !super::support::matches_any(&aliases, &alias)
        {
            continue;
        }
        out.push(shape_cim(record, ROUTE_FIELDS, NAMESPACE, "MSFT_NetRoute"));
    }
    emit(cx, out)
}

/// `default` for the prefixes of the default route.
fn destination_word(prefix: &str) -> String {
    match prefix.trim() {
        "0.0.0.0/0" | "::/0" => "default".to_owned(),
        other => other.to_owned(),
    }
}

/// Builds the program of the route command from the parameters.
fn route_program(cx: &mut dyn CmdletContext, command: &str) -> Result<String, RuntimeError> {
    let destination = text(cx, "DestinationPrefix")
        .ok_or_else(|| invalid_parameters("-DestinationPrefix is required."))?;
    let mut program = Prog::new(command).pos(&destination_word(&destination));
    if let Some(next_hop) = text(cx, "NextHop") {
        program = program.str("gateway", &next_hop);
    }
    if let Some(alias) = text(cx, "InterfaceAlias") {
        program = program.str("interface", &alias);
    }
    if let Some(metric) = int(cx, "RouteMetric") {
        program = program.int("metric", metric);
    }
    Ok(program.build())
}

/// Implements the New-NetRoute cmdlet.
fn new_net_route(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let program = route_program(cx, "network.route_add")?;
    let target = text(cx, "DestinationPrefix").unwrap_or_default();
    change(cx, &target, "New-NetRoute", "network.route_add", &program)?;
    Ok(())
}

/// Implements the Remove-NetRoute cmdlet.
fn remove_net_route(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let program = route_program(cx, "network.route_remove")?;
    let target = text(cx, "DestinationPrefix").unwrap_or_default();
    change(
        cx,
        &target,
        "Remove-NetRoute",
        "network.route_remove",
        &program,
    )?;
    Ok(())
}

/// Returns whether the ports of the record match the filter.
fn filter_ports(cx: &mut dyn CmdletContext, record: &serde_json::Value) -> bool {
    let local_ports = list(cx, "LocalPort");
    let remote_ports = list(cx, "RemotePort");
    let local_addresses = list(cx, "LocalAddress");
    let owners = list(cx, "OwningProcess");
    let matches_list = |wanted: &[String], key: &str| {
        wanted.is_empty() || wanted.contains(&record_text(record, &[key]))
    };
    matches_list(&local_ports, "local_port")
        && matches_list(&remote_ports, "remote_port")
        && matches_list(&local_addresses, "local_address")
        && matches_list(&owners, "pid")
}

/// Implements the Get-NetTCPConnection cmdlet.
fn get_net_tcp_connection(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let state = text(cx, "State");
    let selector = if state
        .as_deref()
        .is_some_and(|value| value.eq_ignore_ascii_case("listen"))
    {
        "listen"
    } else {
        "all"
    };
    let program = Prog::new("ports")
        .word("state", selector)
        .word("protocol", "tcp")
        .build();
    let result = execute(cx, "ports", &program, false)?;
    let mut out = Vec::new();
    for record in records(&result) {
        if !filter_ports(cx, record) {
            continue;
        }
        if let Some(wanted) = &state {
            let actual = record_text(record, &["state"]).to_ascii_lowercase();
            let name = TCP_STATES
                .iter()
                .find(|(key, _)| *key == actual)
                .map_or(actual.as_str(), |(_, mapped)| *mapped);
            if !name.eq_ignore_ascii_case(wanted) {
                continue;
            }
        }
        out.push(shape_cim(
            record,
            TCP_FIELDS,
            NAMESPACE,
            "MSFT_NetTCPConnection",
        ));
    }
    emit(cx, out)
}

/// Implements the Get-NetUDPEndpoint cmdlet.
fn get_net_udp_endpoint(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let program = Prog::new("ports")
        .word("state", "all")
        .word("protocol", "udp")
        .build();
    let result = execute(cx, "ports", &program, false)?;
    let mut out = Vec::new();
    for record in records(&result) {
        if filter_ports(cx, record) {
            out.push(shape_cim(
                record,
                UDP_FIELDS,
                NAMESPACE,
                "MSFT_NetUDPEndpoint",
            ));
        }
    }
    emit(cx, out)
}

/// Implements the Get-DnsClientServerAddress cmdlet.
fn get_dns_client_server_address(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let patterns = list(cx, "InterfaceAlias");
    query_cim(
        cx,
        "network.dns",
        &Prog::new("network.dns").build(),
        DNS_FIELDS,
        "root/StandardCimv2",
        "MSFT_DNSClientServerAddress",
        "InterfaceAlias",
        &["interface", "name"],
        &patterns,
    )
}

/// Implements the Set-DnsClientServerAddress cmdlet.
fn set_dns_client_server_address(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let alias = text(cx, "InterfaceAlias");
    let servers = list(cx, "ServerAddresses");
    let reset = flag(cx, "ResetServerAddresses");
    if servers.is_empty() && !reset {
        return Err(invalid_parameters(
            "-ServerAddresses or -ResetServerAddresses is required.",
        ));
    }
    let literal = if reset || servers.is_empty() {
        "[]".to_owned()
    } else {
        let parts: Vec<String> = servers.iter().map(|server| nurt_string(server)).collect();
        format!("[{}]", parts.join(", "))
    };
    let mut program = Prog::new("network.dns_set").arg(&literal);
    if let Some(name) = &alias {
        program = program.str("interface", name);
    }
    let built = program.build();
    let target = alias.unwrap_or_else(|| "default interface".to_owned());
    change(
        cx,
        &target,
        "Set-DnsClientServerAddress",
        "network.dns_set",
        &built,
    )?;
    Ok(())
}

/// Implements the Resolve-DnsName cmdlet.
fn resolve_dns_name(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let kind = text(cx, "Type").map(|value| value.to_ascii_lowercase());
    let server = list(cx, "Server").into_iter().next();
    let mut out = Vec::new();
    for name in names {
        let mut program = Prog::new("network.resolve").pos(&name);
        if let Some(kind) = &kind {
            program = program.word("type", kind);
        }
        if let Some(server) = &server {
            program = program.str("server", server);
        }
        let result = execute(cx, "network.resolve", &program.build(), false)?;
        for record in records(&result) {
            let mut shaped = record.clone();
            if let Some(object) = shaped.as_object_mut() {
                object
                    .entry("name")
                    .or_insert_with(|| serde_json::Value::String(name.clone()));
            }
            out.push(shape(
                &shaped,
                RESOLVE_FIELDS,
                &["Microsoft.DnsClient.Commands.DnsRecord"],
            ));
        }
    }
    emit(cx, out)
}

/// Implements the Test-Connection cmdlet.
fn test_connection(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let targets = list(cx, "TargetName");
    let count = int(cx, "Count");
    let quiet = flag(cx, "Quiet");
    let mut out = Vec::new();
    for target in targets {
        let mut program = Prog::new("network.ping").pos(&target);
        if let Some(count) = count {
            program = program.int("count", count);
        }
        let result = execute(cx, "network.ping", &program.build(), false)?;
        let mut reachable = false;
        for record in records(&result) {
            let received = record
                .get("received")
                .and_then(serde_json::Value::as_i64)
                .or_else(|| {
                    record
                        .get("loss")
                        .and_then(serde_json::Value::as_f64)
                        .map(|loss| i64::from(loss < 100.0))
                })
                .unwrap_or(0);
            reachable = reachable || received > 0;
            if !quiet {
                out.push(object_cim(
                    vec![
                        ("Destination", Value::from(target.as_str())),
                        (
                            "Status",
                            Value::from(if received > 0 { "Success" } else { "TimedOut" }),
                        ),
                        (
                            "Latency",
                            record
                                .get("rtt_avg")
                                .map_or(Value::Null, super::support::json_to_value),
                        ),
                    ],
                    "root/StandardCimv2",
                    "PingStatus",
                ));
            }
        }
        if quiet {
            out.push(Value::Bool(reachable));
        }
    }
    emit(cx, out)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
