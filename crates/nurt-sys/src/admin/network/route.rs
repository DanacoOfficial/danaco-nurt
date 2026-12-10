// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::network::route
// Responsibility:   Routes: `network.route_add` and `network.route_remove`.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Routes: `network.route_add` and `network.route_remove`.

use crate::admin::System;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::kinds::Implementation;
use nurt_contracts::record::EffectStatus;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, ExternalProgram,
    InputKinds, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::Value;
use serde_json::Value as Json;

use super::valid_interface;
use crate::admin::effects::{effect_record, marker, state_change, unchanged};
use crate::admin::firewall::valid_source;
use crate::admin::native::NativeOp;
use crate::admin::{Call, Tool};

/// Prefix of the target of a route change.
pub const ROUTE_PREFIX: &str = "route:";

/// A route of the routing table.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Route {
    /// Destination network, a host address or `default`.
    pub destination: String,
    /// Next hop; `None` for a route on the link.
    pub gateway: Option<String>,
    /// Interface of the route.
    pub interface: Option<String>,
    /// Metric of the route.
    pub metric: Option<u32>,
}

impl Route {
    /// Target of the change in reports.
    #[must_use]
    pub fn target(&self) -> String {
        format!("{ROUTE_PREFIX}{}", self.destination)
    }

    /// State text of the route: `via=<gateway> dev=<interface> metric=<n>`
    /// with `-` for a missing part. The interface is written with `_` for
    /// spaces.
    #[must_use]
    pub fn state(&self) -> String {
        format!(
            "via={} dev={} metric={}",
            self.gateway.as_deref().unwrap_or("-"),
            self.interface
                .as_deref()
                .map_or_else(|| "-".to_owned(), |name| name.replace(' ', "\u{a0}")),
            self.metric
                .map_or_else(|| "-".to_owned(), |n| n.to_string()),
        )
    }

    /// Route of a destination and a state written by [`Route::state`].
    #[must_use]
    pub fn from_state(destination: &str, state: &str) -> Option<Self> {
        let mut words = state.split(' ');
        let gateway = words.next()?.strip_prefix("via=")?;
        let interface = words.next()?.strip_prefix("dev=")?;
        let metric = words.next()?.strip_prefix("metric=")?;
        words.next().is_none().then_some(())?;
        Some(Self {
            destination: destination.to_owned(),
            gateway: (gateway != "-").then(|| gateway.to_owned()),
            interface: (interface != "-").then(|| interface.replace('\u{a0}', " ")),
            metric: if metric == "-" {
                None
            } else {
                Some(metric.parse().ok()?)
            },
        })
    }

    /// Program that adds (`network.route_add`) or removes
    /// (`network.route_remove`) the route.
    #[must_use]
    pub fn program(&self, command: &str) -> String {
        let mut text = format!("{command} \"{}\"", self.destination);
        if let Some(gateway) = &self.gateway {
            text.push_str(&format!(" gateway: \"{gateway}\""));
        }
        if let Some(interface) = &self.interface {
            text.push_str(&format!(" interface: \"{interface}\""));
        }
        if let Some(metric) = self.metric {
            text.push_str(&format!(" metric: {metric}"));
        }
        text
    }

    /// Reports whether the route is an IPv6 route.
    fn is_v6(&self) -> bool {
        self.destination.contains(':')
    }

    /// Whether `self`, as a request, selects `route` of the table.
    #[must_use]
    pub fn selects(&self, route: &Self) -> bool {
        self.destination == route.destination
            && self
                .gateway
                .as_ref()
                .is_none_or(|gw| route.gateway.as_deref().map(without_zone) == Some(gw.as_str()))
            && self
                .interface
                .as_ref()
                .is_none_or(|name| route.interface.as_ref() == Some(name))
            && self
                .metric
                .is_none_or(|metric| route.metric == Some(metric))
    }
}

/// Routes in the JSON of `ip -j route show`.
///
/// # Errors
///
/// `E_STAGE_FAILED` when the text is not JSON.
pub fn parse_ip_json(text: &str) -> Result<Vec<Route>> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let document: Json = serde_json::from_str(text).map_err(|error| {
        Error::new(
            ErrorCode::StageFailed,
            format!("`ip -j` printed text that is not JSON: {error}"),
        )
    })?;
    let items = document.as_array().cloned().unwrap_or_default();
    Ok(items
        .iter()
        .filter_map(|item| {
            Some(Route {
                destination: item.get("dst")?.as_str()?.to_owned(),
                gateway: item
                    .get("gateway")
                    .and_then(Json::as_str)
                    .map(str::to_owned),
                interface: item.get("dev").and_then(Json::as_str).map(str::to_owned),
                metric: item
                    .get("metric")
                    .and_then(Json::as_u64)
                    .and_then(|metric| u32::try_from(metric).ok()),
            })
        })
        .collect())
}

/// Routes in the output of `netstat -rn` on macOS.
#[must_use]
pub fn parse_netstat(text: &str) -> Vec<Route> {
    text.lines()
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [destination, gateway_word, _, interface, ..] = words.as_slice() else {
                return None;
            };
            if !(*destination == "default" || is_route_destination(destination)) {
                return None;
            }
            let gateway = netstat_gateway(gateway_word);
            Some(Route {
                destination: (*destination).to_owned(),
                gateway,
                interface: Some((*interface).to_owned()),
                metric: None,
            })
        })
        .collect()
}

/// Whether the first column of a `netstat -rn` line is a destination address:
/// an IPv4 address starts with a digit, an IPv6 address holds a colon and
/// starts with a hexadecimal digit or a colon, which no heading does.
fn is_route_destination(word: &str) -> bool {
    match word.chars().next() {
        Some(first) if first.is_ascii_digit() => true,
        Some(first) => (first.is_ascii_hexdigit() || first == ':') && word.contains(':'),
        None => false,
    }
}

/// Whether `text` is a destination: an address or a network, where an IPv6
/// address may carry the zone of a link before the prefix (`fe80::%lo0/64`),
/// as `netstat` lists it.
fn valid_destination(text: &str) -> bool {
    let Some((address, rest)) = text.split_once('%') else {
        return valid_source(text);
    };
    let (zone, prefix) = match rest.split_once('/') {
        Some((zone, prefix)) => (zone, Some(prefix)),
        None => (rest, None),
    };
    let plain = match prefix {
        Some(prefix) => format!("{address}/{prefix}"),
        None => address.to_owned(),
    };
    address.contains(':') && valid_source(&plain) && valid_interface(zone)
}

/// Whether `text` is the address of a gateway: an IP address, or an IPv6
/// address followed by the zone of a link (`fe80::1%en0`), as `netstat` lists
/// it and as the undo of a removed route names it.
fn valid_gateway(text: &str) -> bool {
    match text.split_once('%') {
        Some((address, zone)) => {
            address.contains(':')
                && valid_source(address)
                && !address.contains('/')
                && valid_interface(zone)
        }
        None => valid_source(text) && !text.contains('/'),
    }
}

/// Address of a gateway without its zone (`fe80::1%en0` becomes `fe80::1`);
/// a request names the address only.
fn without_zone(gateway: &str) -> &str {
    gateway
        .split_once('%')
        .map_or(gateway, |(address, _)| address)
}

/// Gateway of a `netstat -rn` line: an address, written in canonical form and
/// followed by its zone (`fe80::1%en0`) when it has one; `None` for a link
/// (`link#4`) or a hardware address.
fn netstat_gateway(word: &str) -> Option<String> {
    let (address, zone) = match word.split_once('%') {
        Some((address, zone)) => (address, Some(zone)),
        None => (word, None),
    };
    let ip = address.parse::<std::net::IpAddr>().ok()?;
    Some(match zone {
        Some(zone) => format!("{ip}%{zone}"),
        None => ip.to_string(),
    })
}

/// The names of the interfaces by index in the output of
/// `netsh interface ipv4 show interfaces` (or `ipv6`).
///
/// A row is `Idx Met MTU State Name`; the words of the header and the state
/// are in the display language, so a row is recognised by its first three
/// numbers, and the name is what follows the state.
#[must_use]
pub fn parse_netsh_interfaces(text: &str) -> std::collections::BTreeMap<u32, String> {
    let mut names = std::collections::BTreeMap::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [index, metric, mtu, _, name @ ..] = words.as_slice() else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let numbers = [index, metric, mtu]
            .iter()
            .all(|word| word.parse::<u32>().is_ok());
        if !numbers {
            continue;
        }
        if let Ok(index) = index.parse::<u32>() {
            names.insert(index, name.join(" "));
        }
    }
    names
}

/// Routes in the output of `netsh interface ipv4 show route` (or `ipv6`).
///
/// A row is `Publish Type Metric Prefix Idx Gateway-or-name`; the words of the
/// header, of `Publish` and of `Type` are in the display language, so a row is
/// recognised by the prefix with its `/` and the numbers around it. The last
/// column is a gateway, or the name of the interface for a route on the link;
/// `interfaces` gives the name of the interface of a route with a gateway.
#[must_use]
pub fn parse_netsh_routes(
    text: &str,
    interfaces: &std::collections::BTreeMap<u32, String>,
) -> Vec<Route> {
    let mut routes = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(at) = words.iter().position(|word| {
            word.split_once('/').is_some_and(|(address, bits)| {
                address.parse::<std::net::IpAddr>().is_ok() && bits.parse::<u8>().is_ok()
            })
        }) else {
            continue;
        };
        let Some(&address_word) = words.get(at) else {
            continue;
        };
        let Some(metric) = at
            .checked_sub(1)
            .and_then(|previous| words.get(previous))
            .and_then(|word| word.parse::<u32>().ok())
        else {
            continue;
        };
        let Some(index) = words.get(at + 1).and_then(|word| word.parse::<u32>().ok()) else {
            continue;
        };
        let tail = words.get(at + 2..).unwrap_or_default().join(" ");
        let (gateway, interface) = match tail.parse::<std::net::IpAddr>() {
            Ok(address) => (Some(address.to_string()), interfaces.get(&index).cloned()),
            Err(_) if tail.is_empty() => (None, interfaces.get(&index).cloned()),
            Err(_) => (None, Some(tail)),
        };
        let destination = match address_word {
            "0.0.0.0/0" | "::/0" => "default",
            other => other,
        };
        routes.push(Route {
            destination: destination.to_owned(),
            gateway,
            interface,
            metric: Some(metric),
        });
    }
    routes
}

/// Returns the prefix of the route for Windows.
fn windows_prefix(route: &Route) -> String {
    match route.destination.as_str() {
        "default" => "0.0.0.0/0".to_owned(),
        other if other.contains('/') => other.to_owned(),
        other if other.contains(':') => format!("{other}/128"),
        other => format!("{other}/32"),
    }
}

/// Calls that add `route`.
#[must_use]
pub(crate) fn add_call(os: System, route: &Route) -> Call {
    match os {
        System::Linux => {
            let mut args: Vec<String> = Vec::new();
            if route.is_v6() {
                args.push("-6".to_owned());
            }
            args.extend([
                "route".to_owned(),
                "add".to_owned(),
                route.destination.clone(),
            ]);
            args.extend(detail_args(route));
            Call::owned("ip", args).with_native(NativeOp::RouteAdd(route.clone()))
        }
        System::Macos => {
            let mut args = vec!["-n".to_owned(), "add".to_owned()];
            if route.is_v6() {
                args.push("-inet6".to_owned());
            }
            if route.destination != "default" {
                args.push("-net".to_owned());
            }
            args.push(route.destination.clone());
            match (&route.gateway, &route.interface) {
                (Some(gateway), _) => args.push(gateway.clone()),
                (None, Some(interface)) => {
                    args.extend(["-interface".to_owned(), interface.clone()])
                }
                (None, None) => {}
            }
            Call::owned("route", args)
        }
        System::Windows => netsh_route("add", route),
    }
}

/// Call that removes `route`.
#[must_use]
pub(crate) fn remove_call(os: System, route: &Route) -> Call {
    match os {
        System::Linux => {
            let mut args: Vec<String> = Vec::new();
            if route.is_v6() {
                args.push("-6".to_owned());
            }
            args.extend([
                "route".to_owned(),
                "del".to_owned(),
                route.destination.clone(),
            ]);
            args.extend(detail_args(route));
            Call::owned("ip", args).with_native(NativeOp::RouteRemove(route.clone()))
        }
        System::Macos => {
            let mut args = vec!["-n".to_owned(), "delete".to_owned()];
            if route.is_v6() {
                args.push("-inet6".to_owned());
            }
            if route.destination != "default" {
                args.push("-net".to_owned());
            }
            args.push(route.destination.clone());
            if let Some(gateway) = &route.gateway {
                args.push(gateway.clone());
            }
            Call::owned("route", args)
        }
        System::Windows => netsh_route("delete", route),
    }
}

/// Returns the detail arguments of the route.
fn detail_args(route: &Route) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(gateway) = &route.gateway {
        args.extend(["via".to_owned(), gateway.clone()]);
    }
    if let Some(interface) = &route.interface {
        args.extend(["dev".to_owned(), interface.clone()]);
    }
    if let Some(metric) = route.metric {
        args.extend(["metric".to_owned(), metric.to_string()]);
    }
    args
}

/// Call of `netsh` that adds or deletes `route`; the arguments are the same
/// in every display language.
fn netsh_route(verb: &str, route: &Route) -> Call {
    let mut args = vec![
        "interface".to_owned(),
        if route.is_v6() { "ipv6" } else { "ipv4" }.to_owned(),
        verb.to_owned(),
        "route".to_owned(),
        format!("prefix={}", windows_prefix(route)),
    ];
    if let Some(interface) = &route.interface {
        args.push(format!("interface={interface}"));
    }
    if let Some(gateway) = &route.gateway {
        args.push(format!("nexthop={gateway}"));
    }
    if let Some(metric) = route.metric {
        args.push(format!("metric={metric}"));
    }
    Call::owned("netsh", args)
}

/// Returns the call that lists the routes.
fn list_call(os: System, v6: bool) -> Call {
    match os {
        System::Linux if v6 => Call::new("ip", &["-j", "-6", "route", "show"]),
        System::Linux => Call::new("ip", &["-j", "route", "show"]),
        System::Macos => Call::new("netstat", &["-rn", "-f", if v6 { "inet6" } else { "inet" }]),
        System::Windows => Call::new(
            "netsh",
            &[
                "interface",
                if v6 { "ipv6" } else { "ipv4" },
                "show",
                "route",
            ],
        ),
    }
}

/// Routes of the routing table of the family of `destination`.
///
/// # Errors
///
/// The error of the program that failed.
pub(crate) fn read_routes(tool: &Tool<'_>, v6: bool) -> Result<Vec<Route>> {
    if let Some(routes) = tool.attempt("route:table", |native| native.routes(v6))? {
        return Ok(routes);
    }
    let output = tool.ok(&list_call(tool.os(), v6))?;
    match tool.os() {
        System::Linux => parse_ip_json(&output.stdout),
        System::Macos => Ok(parse_netstat(&output.stdout)),
        System::Windows => {
            let names = tool.ok(&Call::new(
                "netsh",
                &[
                    "interface",
                    if v6 { "ipv6" } else { "ipv4" },
                    "show",
                    "interfaces",
                ],
            ))?;
            Ok(parse_netsh_routes(
                &output.stdout,
                &parse_netsh_interfaces(&names.stdout),
            ))
        }
    }
}

/// Which command a [`RouteChange`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verb {
    Add,
    Remove,
}

/// The commands `network.route_add` and `network.route_remove`.
#[derive(Debug, Clone, Copy)]
pub struct RouteChange {
    verb: Verb,
}

impl RouteChange {
    /// The command `network.route_add`.
    pub const ADD: Self = Self { verb: Verb::Add };
    /// The command `network.route_remove`.
    pub const REMOVE: Self = Self { verb: Verb::Remove };

    /// Returns the name of the command of the verb.
    fn command(self) -> &'static str {
        match self.verb {
            Verb::Add => "network.route_add",
            Verb::Remove => "network.route_remove",
        }
    }

    /// Builds the route of the verb from the arguments.
    fn request(self, args: &BoundArgs) -> Result<Route> {
        let destination = args.require("destination").and_then(|value| match value {
            Value::Text(text) => Ok(text.clone()),
            _ => args.text("destination").map(|_| String::new()),
        })?;
        if destination != "default" && !valid_destination(&destination) {
            return Err(invalid(
                "destination",
                &destination,
                "an address, a network in CIDR form or `default`",
            ));
        }
        let gateway = match args.text("gateway")? {
            None => None,
            Some(text) if valid_gateway(text) => Some(text.to_owned()),
            Some(text) => return Err(invalid("gateway", text, "an IP address")),
        };
        let interface = match args.text("interface")? {
            None => None,
            Some(text) if valid_interface(text) => Some(text.to_owned()),
            Some(text) => return Err(invalid("interface", text, "an interface name")),
        };
        let metric = match args.int("metric")? {
            None => None,
            Some(number) => Some(u32::try_from(number).map_err(|_| {
                invalid(
                    "metric",
                    &number.to_string(),
                    "a number from 0 to 4294967295",
                )
            })?),
        };
        if self.verb == Verb::Add && gateway.is_none() && interface.is_none() {
            return Err(Error::new(
                ErrorCode::MissingParam,
                "`network.route_add` needs a `gateway` or an `interface`",
            ));
        }
        Ok(Route {
            destination,
            gateway,
            interface,
            metric,
        })
    }
}

/// Builds the error of an invalid argument.
fn invalid(name: &str, text: &str, expected: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{text}` is not valid for `{name}`: {expected}"),
    )
    .with_found(text)
}

struct State {
    routes: Vec<Route>,
    add: bool,
}

impl StageImpl for RouteChange {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command().to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        self.request(args)?;
        let mut info = StaticInfo::default();
        let program = match System::of(ctx.host().info().os) {
            System::Linux => "ip",
            System::Macos => "route",
            System::Windows => "netsh",
        };
        info.programs.push(ExternalProgram {
            program: program.to_owned(),
            implementation: Implementation::SystemProgram,
        });
        Ok(info)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for RouteChange {
    /// Plans the change of the route.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let wanted = self.request(args)?;
        let tool = Tool::from_ctx(ctx)?;
        let table = read_routes(&tool, wanted.destination.contains(':'))?;
        let mut plan = EffectPlan::new();
        let add = self.verb == Verb::Add;
        let routes: Vec<Route> = if add {
            if table.iter().any(|route| wanted.selects(route)) {
                plan.notable
                    .push(unchanged(&wanted.target(), "the route already exists"));
                Vec::new()
            } else {
                vec![wanted]
            }
        } else {
            let mut found: Vec<Route> = table
                .into_iter()
                .filter(|route| wanted.selects(route))
                .collect();
            found.sort();
            found.dedup();
            if found.is_empty() {
                return Err(Error::new(
                    ErrorCode::NotFound,
                    format!("no route to `{}` matches the request", wanted.destination),
                )
                .with_found(wanted.destination.clone()));
            }
            found
        };
        plan.bulk = routes.len() > 1;
        for route in &routes {
            let (before, after) = states(route, add);
            plan.changes.push(state_change(
                &route.target(),
                before.as_deref(),
                after.as_deref(),
            ));
            plan.irreversible.push(marker("route", &route.target()));
            plan.preview.push(effect_record(
                self.command(),
                &route.target(),
                EffectStatus::Planned,
                before.as_deref(),
                after.as_deref(),
            ));
        }
        Ok(plan.with_state(State { routes, add }))
    }

    /// Applies the planned change of the route.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let state = plan
            .take_state::<State>()
            .ok_or_else(|| Error::new(ErrorCode::StageFailed, "the route change has no plan"))?;
        let tool = Tool::from_ctx(ctx)?;
        let os = tool.os();
        let mut outcome = EffectOutcome::new(StageOutput::none());
        let mut records = Vec::new();
        let mut done: Vec<&Route> = Vec::new();
        for route in &state.routes {
            let entry = marker("route", &route.target());
            tx.mark_irreversible(entry.clone());
            let call = if state.add {
                add_call(os, route)
            } else {
                remove_call(os, route)
            };
            if let Err(error) = ctx.checkpoint().and_then(|()| tool.ok(&call)) {
                for earlier in done.iter().rev() {
                    let undo = if state.add {
                        remove_call(os, earlier)
                    } else {
                        add_call(os, earlier)
                    };
                    tool.ok(&undo).ok();
                }
                return Err(error.with_effect_applied(false));
            }
            let (before, after) = states(route, state.add);
            outcome.changes.push(state_change(
                &route.target(),
                before.as_deref(),
                after.as_deref(),
            ));
            outcome.irreversible.push(entry);
            records.push(effect_record(
                self.command(),
                &route.target(),
                EffectStatus::Ok,
                before.as_deref(),
                after.as_deref(),
            ));
            done.push(route);
        }
        outcome.output = StageOutput::records(RecordStream::from_records(records));
        Ok(outcome)
    }
}

/// Returns the states of the route before and after the change.
fn states(route: &Route, add: bool) -> (Option<String>, Option<String>) {
    if add {
        (None, Some(route.state()))
    } else {
        (Some(route.state()), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::testing::{FakeProcess, RecordingTx, args, ctx, input, records, text};
    use nurt_contracts::value::Value;

    const TABLE: &str = r#"[{"dst":"default","gateway":"203.0.113.1","dev":"eth0","metric":100},{"dst":"10.9.0.0/16","gateway":"203.0.113.5","dev":"eth0"},{"dst":"192.168.1.0/24","dev":"eth0","scope":"link"}]"#;

    /// Covers the case: state round trips.
    #[test]
    fn state_round_trips() {
        let route = Route {
            destination: "10.9.0.0/16".to_owned(),
            gateway: Some("203.0.113.5".to_owned()),
            interface: Some("Ethernet 2".to_owned()),
            metric: Some(50),
        };
        assert_eq!(
            Route::from_state("10.9.0.0/16", &route.state()),
            Some(route)
        );
        assert_eq!(Route::from_state("x", "via=1.1.1.1"), None);
    }

    #[test]
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Covers the parsing of the three listing formats of routes.
    fn parses_the_three_listing_formats() {
        let routes = parse_ip_json(TABLE).unwrap();
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].metric, Some(100));
        assert_eq!(routes[2].gateway, None);
        let netstat = "Routing tables\n\nInternet:\nDestination        Gateway            Flags               Netif Expire\ndefault            203.0.113.1        UGScg                 en0\n10.9.0.0/16        link#6             UCS                   en1\n";
        let routes = parse_netstat(netstat);
        assert_eq!(routes.len(), 2);
        assert_eq!(routes[0].gateway.as_deref(), Some("203.0.113.1"));
        assert_eq!(routes[1].gateway, None);
        let interfaces = parse_netsh_interfaces(NETSH_INTERFACES);
        assert_eq!(interfaces.get(&12).map(String::as_str), Some("Ethernet 2"));
        let routes = parse_netsh_routes(NETSH_ROUTES, &interfaces);
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].destination, "default");
        assert_eq!(routes[0].gateway.as_deref(), Some("203.0.113.1"));
        assert_eq!(routes[0].interface.as_deref(), Some("Ethernet 2"));
        assert_eq!(routes[0].metric, Some(25));
        assert_eq!(routes[1].destination, "10.9.0.0/16");
        assert_eq!(routes[1].gateway, None);
        assert_eq!(routes[1].interface.as_deref(), Some("Ethernet 2"));
        assert_eq!(routes[2].gateway.as_deref(), Some("203.0.113.9"));
    }

    const NETSH_INTERFACES: &str = "Idx     Met         MTU          State                Name\n---  ----------  ----------  ------------  ---------------------------\n  1          75  4294967295  connected     Loopback Pseudo-Interface 1\n 12          25        1500  connected     Ethernet 2\n";

    const NETSH_ROUTES: &str = "Publish  Type      Met  Prefix                    Idx  Gateway/Interface Name\n-------  --------  ---  ------------------------  ---  ------------------------\nNo       Manual    25   0.0.0.0/0                  12  203.0.113.1\nNo       System    281  10.9.0.0/16                12  Ethernet 2\nYes      Manual    30   192.0.2.0/24               12  203.0.113.9\n";

    /// Covers the case: netstat lists ipv6 routes with their zones.
    #[test]
    fn netstat_lists_ipv6_routes_with_their_zones() {
        let netstat = "Internet6:\nDestination                             Gateway                         Flags               Netif Expire\ndefault                                 fe80::1%en0                     UGcg                  en0\n2001:db8::/32                           fe80::1%en0                     UGSc                  en0\nfe80::%lo0/64                           link#1                          UcI                   lo0\n";
        let routes = parse_netstat(netstat);
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].gateway.as_deref(), Some("fe80::1%en0"));
        assert_eq!(routes[1].destination, "2001:db8::/32");
        assert_eq!(routes[2].destination, "fe80::%lo0/64");
        assert_eq!(routes[2].gateway, None);
        let request = Route {
            destination: "default".to_owned(),
            gateway: Some("fe80::1".to_owned()),
            interface: None,
            metric: None,
        };
        assert!(request.selects(&routes[0]));
    }

    /// Covers the case: destination may carry the zone of an ipv6 link.
    #[test]
    fn destination_may_carry_the_zone_of_an_ipv6_link() {
        assert!(valid_destination("fe80::%lo0/64"));
        assert!(valid_destination("10.9.0.0/16"));
        assert!(!valid_destination("198.51.100.0%en0/16"));
        assert!(!valid_destination("fe80::%/64"));
        assert!(!valid_destination("fe80::%lo0/129"));
    }

    /// Covers the case: gateway may carry the zone of an ipv6 link.
    #[test]
    fn gateway_may_carry_the_zone_of_an_ipv6_link() {
        assert!(valid_gateway("203.0.113.1"));
        assert!(valid_gateway("fe80::1%en0"));
        assert!(!valid_gateway("203.0.113.1%en0"));
        assert!(!valid_gateway("fe80::1/64"));
        assert!(!valid_gateway("fe80::1%-x"));
        assert!(!valid_gateway("fe80::1%"));
    }

    /// Covers the case: calls per system.
    #[test]
    fn calls_per_system() {
        let route = Route {
            destination: "10.9.0.0/16".to_owned(),
            gateway: Some("203.0.113.5".to_owned()),
            interface: Some("eth0".to_owned()),
            metric: Some(20),
        };
        assert_eq!(
            add_call(System::Linux, &route).line(),
            "ip route add 10.9.0.0/16 via 203.0.113.5 dev eth0 metric 20"
        );
        assert_eq!(
            remove_call(System::Macos, &route).line(),
            "route -n delete -net 10.9.0.0/16 203.0.113.5"
        );
        assert_eq!(
            add_call(System::Windows, &route).line(),
            "netsh interface ipv4 add route prefix=10.9.0.0/16 interface=eth0 nexthop=203.0.113.5 metric=20"
        );
        assert_eq!(
            remove_call(System::Windows, &route).line(),
            "netsh interface ipv4 delete route prefix=10.9.0.0/16 interface=eth0 nexthop=203.0.113.5 metric=20"
        );
    }

    /// Covers the case: adding a present route changes nothing.
    #[test]
    fn adding_a_present_route_changes_nothing() {
        let process = FakeProcess::new();
        process.reply("ip -j route show", TABLE);
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.route_add",
            &[
                ("destination", text("10.9.0.0/16")),
                ("gateway", text("203.0.113.5")),
            ],
        );
        let plan = RouteChange::ADD.plan(&request, input(), &ctx).unwrap();
        assert!(plan.changes.is_empty());
        assert_eq!(plan.notable.len(), 1);
    }

    /// Covers the case: adding a route records the state and runs ip.
    #[test]
    fn adding_a_route_records_the_state_and_runs_ip() {
        let process = FakeProcess::new();
        process.reply("ip -j route show", TABLE);
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.route_add",
            &[
                ("destination", text("10.20.0.0/16")),
                ("gateway", text("203.0.113.9")),
                ("metric", Value::Int(7)),
            ],
        );
        let plan = RouteChange::ADD.plan(&request, input(), &ctx).unwrap();
        assert_eq!(plan.changes[0].before, None);
        let mut tx = RecordingTx::default();
        let outcome = RouteChange::ADD
            .apply(&request, plan, &mut tx, &ctx)
            .unwrap();
        assert_eq!(
            outcome.changes[0].after.as_deref(),
            Some("via=203.0.113.9 dev=- metric=7")
        );
        assert_eq!(tx.markers.len(), 1);
        assert_eq!(
            process.lines().last().unwrap(),
            "ip route add 10.20.0.0/16 via 203.0.113.9 metric 7"
        );
        assert_eq!(records(outcome.output).len(), 1);
    }

    /// Covers the case: removing a route records what was removed.
    #[test]
    fn removing_a_route_records_what_was_removed() {
        let process = FakeProcess::new();
        process.reply("ip -j route show", TABLE);
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.route_remove",
            &[("destination", text("10.9.0.0/16"))],
        );
        let plan = RouteChange::REMOVE.plan(&request, input(), &ctx).unwrap();
        assert_eq!(
            plan.changes[0].before.as_deref(),
            Some("via=203.0.113.5 dev=eth0 metric=-")
        );
        let mut tx = RecordingTx::default();
        RouteChange::REMOVE
            .apply(&request, plan, &mut tx, &ctx)
            .unwrap();
        assert_eq!(
            process.lines().last().unwrap(),
            "ip route del 10.9.0.0/16 via 203.0.113.5 dev eth0"
        );
    }

    /// Covers the case: removing a missing route is not found.
    #[test]
    fn removing_a_missing_route_is_not_found() {
        let process = FakeProcess::new();
        process.reply("ip -j route show", TABLE);
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.route_remove",
            &[("destination", text("172.16.0.0/12"))],
        );
        let error = RouteChange::REMOVE
            .plan(&request, input(), &ctx)
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Covers the case: invalid values are rejected before any program runs.
    #[test]
    fn invalid_values_are_rejected_before_any_program_runs() {
        let process = FakeProcess::new();
        let ctx = ctx(System::Linux, &process);
        for request in [
            args(
                "network.route_add",
                &[
                    ("destination", text("10.0.0.0/8; reboot")),
                    ("gateway", text("1.1.1.1")),
                ],
            ),
            args("network.route_add", &[("destination", text("10.0.0.0/8"))]),
            args(
                "network.route_add",
                &[
                    ("destination", text("10.0.0.0/8")),
                    ("interface", text("-x")),
                ],
            ),
        ] {
            assert!(RouteChange::ADD.plan(&request, input(), &ctx).is_err());
        }
        assert!(process.lines().is_empty());
    }

    /// Covers the case: a failing program reports missing rights.
    #[test]
    fn a_failing_program_reports_missing_rights() {
        let process = FakeProcess::new();
        process.reply("ip -j route show", TABLE);
        process.fail(
            "ip route add",
            2,
            "RTNETLINK answers: Operation not permitted",
        );
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.route_add",
            &[
                ("destination", text("10.20.0.0/16")),
                ("gateway", text("203.0.113.9")),
            ],
        );
        let plan = RouteChange::ADD.plan(&request, input(), &ctx).unwrap();
        let mut tx = RecordingTx::default();
        let error = RouteChange::ADD
            .apply(&request, plan, &mut tx, &ctx)
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::Privilege);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
