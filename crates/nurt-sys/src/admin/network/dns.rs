// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::network::dns
// Responsibility:   DNS servers and search domains: `network.dns_set`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! DNS servers and search domains: `network.dns_set`.
//!
//! systemd-resolved (`resolvectl`) is used when it runs; otherwise the file
//! `/etc/resolv.conf` is rewritten through the log, so the log
//! restores it. macOS uses `networksetup`; Windows uses `netsh` for the servers
//! and the registry value `SearchList` for the search domains.
//! An empty list of `servers` returns the interface to automatic servers.

use crate::admin::System;
use std::net::IpAddr;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{FileOp, MutationTx, apply_ops};
use nurt_contracts::kinds::Implementation;
use nurt_contracts::record::{Change, ChangeAction, EffectStatus};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, ExternalProgram,
    InputKinds, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::Value;

use super::valid_interface;
use crate::admin::effects::{effect_record, marker, state_change, unchanged};
use crate::admin::native::NativeOp;
use crate::admin::{Call, Tool};

/// Prefix of the target of a DNS change.
pub const DNS_PREFIX: &str = "dns:";

const RESOLV_CONF: &str = "/etc/resolv.conf";

/// Servers and search domains of an interface.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DnsState {
    /// Name servers in order; empty for automatic.
    pub servers: Vec<String>,
    /// Search domains in order.
    pub search: Vec<String>,
}

impl DnsState {
    /// State text: `servers=a,b;search=x,y`.
    #[must_use]
    pub fn text(&self) -> String {
        format!(
            "servers={};search={}",
            self.servers.join(","),
            self.search.join(",")
        )
    }

    /// Program that restores the state on `interface`.
    #[must_use]
    pub fn program(&self, interface: &str) -> String {
        let list = |items: &[String]| {
            items
                .iter()
                .map(|item| format!("\"{item}\""))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "network.dns_set [{}] search: [{}] interface: \"{interface}\"",
            list(&self.servers),
            list(&self.search)
        )
    }
}

/// State of the text written by [`DnsState::text`].
#[must_use]
pub fn parse_dns_text(text: &str) -> Option<DnsState> {
    let (servers, search) = text.split_once(";search=")?;
    let servers = servers.strip_prefix("servers=")?;
    let split = |list: &str| -> Vec<String> {
        list.split(',')
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect()
    };
    Some(DnsState {
        servers: split(servers),
        search: split(search),
    })
}

/// State in the content of a `resolv.conf`.
#[must_use]
pub fn parse_resolvconf(text: &str) -> DnsState {
    let mut state = DnsState::default();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("nameserver") => state.servers.extend(words.next().map(str::to_owned)),
            Some("search" | "domain") => state.search = words.map(str::to_owned).collect(),
            _ => {}
        }
    }
    state
}

/// Returns the text of the resolver configuration with the wanted settings.
fn resolvconf_text(old: &str, wanted: &DnsState) -> String {
    let mut text: String = old
        .lines()
        .filter(|line| {
            let first = line.split_whitespace().next();
            !matches!(first, Some("nameserver" | "search" | "domain"))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    if !wanted.search.is_empty() {
        text.push_str(&format!("search {}\n", wanted.search.join(" ")));
    }
    for server in &wanted.servers {
        text.push_str(&format!("nameserver {server}\n"));
    }
    text
}

/// Mechanism that sets the DNS of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsBackendKind {
    /// `resolvectl` of systemd-resolved.
    Resolved,
    /// The file `/etc/resolv.conf`.
    ResolvConf,
    /// `networksetup` of macOS.
    Networksetup,
    /// `netsh` and the registry of Windows.
    Windows,
}

impl DnsBackendKind {
    /// Name used in the marker of the operation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resolved => "resolved",
            Self::ResolvConf => "resolv.conf",
            Self::Networksetup => "networksetup",
            Self::Windows => "windows",
        }
    }
}

/// Detects the backend of the name resolution.
fn detect(tool: &Tool<'_>) -> DnsBackendKind {
    match tool.os() {
        System::Macos => DnsBackendKind::Networksetup,
        System::Windows => DnsBackendKind::Windows,
        System::Linux => {
            if tool.resolver_available()
                || (tool.available("resolvectl")
                    && tool
                        .run(&Call::new("resolvectl", &["status", "--no-pager"]))
                        .is_ok_and(|output| output.success()))
            {
                DnsBackendKind::Resolved
            } else {
                DnsBackendKind::ResolvConf
            }
        }
    }
}

/// Returns the default interface.
fn default_interface(tool: &Tool<'_>) -> Result<String> {
    super::route::read_routes(tool, false)?
        .into_iter()
        .filter(|route| route.destination == "default")
        .find_map(|route| route.interface)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                "`network.dns_set` needs `interface`: the system has no default route",
            )
        })
}

/// Returns the items after the colon of each line.
fn after_colon(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split_once(':').map(|(_, rest)| rest))
        .flat_map(str::split_whitespace)
        .map(str::to_owned)
        .collect()
}

/// The addresses in the output of `netsh interface ip show dnsservers`: every
/// word that is an IP address. The labels of the output are in the display
/// language of the system, the addresses are not.
fn addresses_in(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|word| word.parse::<IpAddr>().is_ok())
        .map(str::to_owned)
        .collect()
}

/// The search list in the output of `reg query ... /v SearchList`.
fn search_list_in(text: &str) -> Vec<String> {
    let Some(line) = text.lines().find(|line| line.contains("REG_SZ")) else {
        return Vec::new();
    };
    let value = line
        .split_once("REG_SZ")
        .map_or("", |(_, value)| value.trim());
    value
        .split([',', ' '])
        .map(str::trim)
        .filter(|domain| !domain.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Registry key that holds the search list of the DNS client.
const TCPIP_KEY: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters";

/// The family of an address for `netsh interface ipv4` and `ipv6`.
fn family(address: &str) -> &'static str {
    if address.contains(':') {
        "ipv6"
    } else {
        "ipv4"
    }
}

/// Reads the state of the name resolution of the interface.
fn read_state(tool: &Tool<'_>, kind: DnsBackendKind, interface: &str) -> Result<DnsState> {
    match kind {
        DnsBackendKind::Resolved => {
            if let Some(state) = tool.attempt(&format!("{DNS_PREFIX}{interface}"), |native| {
                native.dns_state(interface)
            })? {
                return Ok(state);
            }
            let servers = tool.ok(&Call::new("resolvectl", &["dns", interface]))?;
            let search = tool.ok(&Call::new("resolvectl", &["domain", interface]))?;
            Ok(DnsState {
                servers: after_colon(&servers.stdout),
                search: after_colon(&search.stdout),
            })
        }
        DnsBackendKind::ResolvConf => {
            let text = std::fs::read_to_string(RESOLV_CONF).unwrap_or_default();
            Ok(parse_resolvconf(&text))
        }
        DnsBackendKind::Networksetup => {
            let servers = tool.ok(&Call::new("networksetup", &["-getdnsservers", interface]))?;
            let search = tool.ok(&Call::new(
                "networksetup",
                &["-getsearchdomains", interface],
            ))?;
            let real = |text: &str| -> Vec<String> {
                if text.contains("aren't any") {
                    Vec::new()
                } else {
                    text.lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect()
                }
            };
            Ok(DnsState {
                servers: real(&servers.stdout),
                search: real(&search.stdout),
            })
        }
        DnsBackendKind::Windows => {
            let mut servers = Vec::new();
            for family in ["ipv4", "ipv6"] {
                let name = format!("name={interface}");
                let output = tool.ok(&Call::owned(
                    "netsh",
                    vec![
                        "interface".to_owned(),
                        family.to_owned(),
                        "show".to_owned(),
                        "dnsservers".to_owned(),
                        name,
                    ],
                ))?;
                servers.extend(addresses_in(&output.stdout));
            }
            let search = tool.run(&Call::new("reg", &["query", TCPIP_KEY, "/v", "SearchList"]))?;
            Ok(DnsState {
                servers,
                search: if search.success() {
                    search_list_in(&search.stdout)
                } else {
                    Vec::new()
                },
            })
        }
    }
}

/// Calls that bring the interface to `wanted`; `search` of `None` leaves the
/// search domains alone.
#[must_use]
pub(crate) fn set_calls(
    kind: DnsBackendKind,
    interface: &str,
    servers: &[String],
    search: Option<&[String]>,
) -> Vec<Call> {
    let mut calls = Vec::new();
    match kind {
        DnsBackendKind::Resolved => {
            let servers_op = NativeOp::DnsServers {
                interface: interface.to_owned(),
                servers: servers.to_vec(),
            };
            if servers.is_empty() {
                calls.push(Call::new("resolvectl", &["revert", interface]).with_native(servers_op));
            } else {
                let mut args = vec!["dns".to_owned(), interface.to_owned()];
                args.extend(servers.iter().cloned());
                calls.push(Call::owned("resolvectl", args).with_native(servers_op));
            }
            if let Some(search) = search {
                let mut args = vec!["domain".to_owned(), interface.to_owned()];
                args.extend(search.iter().cloned());
                calls.push(
                    Call::owned("resolvectl", args).with_native(NativeOp::DnsDomains {
                        interface: interface.to_owned(),
                        search: search.to_vec(),
                    }),
                );
            }
        }
        DnsBackendKind::Networksetup => {
            let mut args = vec!["-setdnsservers".to_owned(), interface.to_owned()];
            if servers.is_empty() {
                args.push("Empty".to_owned());
            } else {
                args.extend(servers.iter().cloned());
            }
            calls.push(Call::owned("networksetup", args));
            if let Some(search) = search {
                let mut args = vec!["-setsearchdomains".to_owned(), interface.to_owned()];
                if search.is_empty() {
                    args.push("Empty".to_owned());
                } else {
                    args.extend(search.iter().cloned());
                }
                calls.push(Call::owned("networksetup", args));
            }
        }
        DnsBackendKind::Windows => {
            let netsh = |family: &str, verb: &str, rest: Vec<String>| {
                let mut args = vec![
                    "interface".to_owned(),
                    family.to_owned(),
                    verb.to_owned(),
                    "dnsservers".to_owned(),
                    format!("name={interface}"),
                ];
                args.extend(rest);
                Call::owned("netsh", args)
            };
            if servers.is_empty() {
                for family in ["ipv4", "ipv6"] {
                    calls.push(netsh(family, "set", vec!["source=dhcp".to_owned()]));
                }
            } else {
                for family in ["ipv4", "ipv6"] {
                    let chosen: Vec<&String> = servers
                        .iter()
                        .filter(|server| self::family(server) == family)
                        .collect();
                    for (position, server) in chosen.iter().enumerate() {
                        let call = if position == 0 {
                            netsh(
                                family,
                                "set",
                                vec![
                                    "source=static".to_owned(),
                                    format!("address={server}"),
                                    "validate=no".to_owned(),
                                ],
                            )
                        } else {
                            netsh(
                                family,
                                "add",
                                vec![
                                    format!("address={server}"),
                                    format!("index={}", position + 1),
                                    "validate=no".to_owned(),
                                ],
                            )
                        };
                        calls.push(call);
                    }
                    if chosen.is_empty() {
                        calls.push(netsh(family, "set", vec!["source=dhcp".to_owned()]));
                    }
                }
            }
            if let Some(search) = search {
                calls.push(Call::owned(
                    "reg",
                    vec![
                        "add".to_owned(),
                        TCPIP_KEY.to_owned(),
                        "/v".to_owned(),
                        "SearchList".to_owned(),
                        "/t".to_owned(),
                        "REG_SZ".to_owned(),
                        "/d".to_owned(),
                        search.join(","),
                        "/f".to_owned(),
                    ],
                ));
                calls.push(Call::new("ipconfig", &["/flushdns"]));
            }
        }
        DnsBackendKind::ResolvConf => {}
    }
    calls
}

/// Returns the list of texts of the argument, if it is given.
fn texts_of(args: &BoundArgs, name: &str) -> Result<Option<Vec<String>>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::List(items)) => items
            .iter()
            .map(|item| match item {
                Value::Text(text) => Ok(text.clone()),
                other => Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`network.dns_set` expects text items in `{name}`, not {}",
                        other.type_name()
                    ),
                )),
            })
            .collect::<Result<Vec<_>>>()
            .map(Some),
        Some(Value::Text(text)) => Ok(Some(vec![text.clone()])),
        Some(_) => args.text(name).map(|_| None),
    }
}

/// Reports whether the text is a valid domain name.
fn valid_domain(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 253
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

struct Request {
    servers: Vec<String>,
    search: Option<Vec<String>>,
    interface: Option<String>,
}

/// Builds the request from the arguments.
fn request(args: &BoundArgs) -> Result<Request> {
    let servers = texts_of(args, "servers")?.ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            "`network.dns_set` needs `servers`; an empty list returns to automatic servers",
        )
    })?;
    for server in &servers {
        if server.parse::<IpAddr>().is_err() {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`{server}` is not an IP address of a name server"),
            )
            .with_found(server.clone()));
        }
    }
    let search = texts_of(args, "search")?;
    for domain in search.iter().flatten() {
        if !valid_domain(domain) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`{domain}` is not a search domain"),
            )
            .with_found(domain.clone()));
        }
    }
    let interface = match args.text("interface")? {
        None => None,
        Some(text) if valid_interface(text) => Some(text.to_owned()),
        Some(text) => {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!("`{text}` is not an interface name"),
            )
            .with_found(text));
        }
    };
    Ok(Request {
        servers,
        search,
        interface,
    })
}

/// The command `network.dns_set`.
#[derive(Debug, Clone, Copy)]
pub struct DnsSet;

struct State {
    kind: DnsBackendKind,
    interface: String,
    servers: Vec<String>,
    search: Option<Vec<String>>,
    content: Option<String>,
}

impl StageImpl for DnsSet {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "network.dns_set".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        request(args)?;
        let mut info = StaticInfo::default();
        let program = match System::of(ctx.host().info().os) {
            System::Linux => "resolvectl",
            System::Macos => "networksetup",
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

impl EffectStage for DnsSet {
    /// Plans the change of the name resolution.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let wanted = request(args)?;
        let tool = Tool::from_ctx(ctx)?;
        let kind = detect(&tool);
        let interface = match (&wanted.interface, kind) {
            (Some(name), _) => name.clone(),
            (None, DnsBackendKind::ResolvConf) => String::new(),
            (None, DnsBackendKind::Resolved) => default_interface(&tool)?,
            (None, _) => {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    "`network.dns_set` needs `interface` on this system",
                ));
            }
        };
        let before = read_state(&tool, kind, &interface)?;
        let after = DnsState {
            servers: wanted.servers.clone(),
            search: wanted
                .search
                .clone()
                .unwrap_or_else(|| before.search.clone()),
        };
        let mut plan = EffectPlan::new();
        let target = if kind == DnsBackendKind::ResolvConf {
            RESOLV_CONF.to_owned()
        } else {
            format!("{DNS_PREFIX}{interface}")
        };
        if before == after {
            plan.notable.push(unchanged(
                &target,
                "the servers and search domains are already set",
            ));
            return Ok(plan.with_state(State {
                kind,
                interface,
                servers: wanted.servers,
                search: wanted.search,
                content: None,
            }));
        }
        let mut content = None;
        if kind == DnsBackendKind::ResolvConf {
            if let Ok(link) = std::fs::read_link(RESOLV_CONF) {
                return Err(Error::new(
                    ErrorCode::Unsupported,
                    format!(
                        "`{RESOLV_CONF}` is a link to `{}` that another service manages; enable systemd-resolved or set the DNS in that service",
                        link.display()
                    ),
                ));
            }
            let old = std::fs::read_to_string(RESOLV_CONF).unwrap_or_default();
            content = Some(resolvconf_text(&old, &after));
            plan.changes
                .push(Change::new(RESOLV_CONF.to_owned(), ChangeAction::Modify));
        } else {
            plan.changes.push(state_change(
                &target,
                Some(&before.text()),
                Some(&after.text()),
            ));
            plan.irreversible
                .push(marker(&format!("dns:{}", kind.as_str()), &target));
        }
        plan.preview.push(effect_record(
            "network.dns_set",
            &target,
            EffectStatus::Planned,
            Some(&before.text()),
            Some(&after.text()),
        ));
        Ok(plan.with_state(State {
            kind,
            interface,
            servers: wanted.servers,
            search: wanted.search,
            content,
        }))
    }

    /// Applies the planned change of the name resolution.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let state = plan
            .take_state::<State>()
            .ok_or_else(|| Error::new(ErrorCode::StageFailed, "the DNS change has no plan"))?;
        let mut outcome = EffectOutcome::new(StageOutput::none());
        if plan.changes.is_empty() {
            return Ok(outcome);
        }
        let tool = Tool::from_ctx(ctx)?;
        let before = read_state(&tool, state.kind, &state.interface)?;
        let after = DnsState {
            servers: state.servers.clone(),
            search: state
                .search
                .clone()
                .unwrap_or_else(|| before.search.clone()),
        };
        let target;
        if let Some(content) = &state.content {
            target = RESOLV_CONF.to_owned();
            let path = AbsPath::new(RESOLV_CONF)
                .map_err(|error| Error::new(ErrorCode::StageFailed, error.to_string()))?;
            apply_ops(tx, vec![FileOp::write(path, content.clone().into_bytes())])?;
            outcome
                .changes
                .push(Change::new(RESOLV_CONF.to_owned(), ChangeAction::Modify));
        } else {
            target = format!("{DNS_PREFIX}{}", state.interface);
            let entry = marker(&format!("dns:{}", state.kind.as_str()), &target);
            tx.mark_irreversible(entry.clone());
            let calls = set_calls(
                state.kind,
                &state.interface,
                &state.servers,
                state.search.as_deref(),
            );
            for call in &calls {
                if let Err(error) = ctx.checkpoint().and_then(|()| tool.ok(call)) {
                    for restore in set_calls(
                        state.kind,
                        &state.interface,
                        &before.servers,
                        Some(&before.search),
                    ) {
                        tool.ok(&restore).ok();
                    }
                    return Err(error.with_effect_applied(false));
                }
            }
            outcome.changes.push(state_change(
                &target,
                Some(&before.text()),
                Some(&after.text()),
            ));
            outcome.irreversible.push(entry);
        }
        outcome.output = StageOutput::records(RecordStream::from_records(vec![effect_record(
            "network.dns_set",
            &target,
            EffectStatus::Ok,
            Some(&before.text()),
            Some(&after.text()),
        )]));
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::testing::{FakeProcess, RecordingTx, args, ctx, input, records, text, texts};

    /// Covers the case: state text round trips.
    #[test]
    fn state_text_round_trips() {
        let state = DnsState {
            servers: vec!["1.1.1.1".to_owned(), "8.8.8.8".to_owned()],
            search: vec!["example.org".to_owned()],
        };
        assert_eq!(state.text(), "servers=1.1.1.1,8.8.8.8;search=example.org");
        assert_eq!(parse_dns_text(&state.text()), Some(state.clone()));
        assert_eq!(
            state.program("eth0"),
            "network.dns_set [\"1.1.1.1\", \"8.8.8.8\"] search: [\"example.org\"] interface: \"eth0\""
        );
        assert_eq!(
            parse_dns_text("servers=;search="),
            Some(DnsState::default())
        );
    }

    /// Covers the case: resolvconf is read and rewritten keeping other lines.
    #[test]
    fn resolvconf_is_read_and_rewritten_keeping_other_lines() {
        let old = "# managed\noptions edns0\nsearch a.org\nnameserver 198.51.100.1\nnameserver 198.51.100.2\n";
        let state = parse_resolvconf(old);
        assert_eq!(state.servers, ["198.51.100.1", "198.51.100.2"]);
        assert_eq!(state.search, ["a.org"]);
        let wanted = DnsState {
            servers: vec!["9.9.9.9".to_owned()],
            search: vec!["b.org".to_owned(), "c.org".to_owned()],
        };
        assert_eq!(
            resolvconf_text(old, &wanted),
            "# managed\noptions edns0\nsearch b.org c.org\nnameserver 9.9.9.9\n"
        );
    }

    /// Covers the case: calls per backend.
    #[test]
    fn calls_per_backend() {
        let servers = vec!["1.1.1.1".to_owned(), "8.8.8.8".to_owned()];
        let search = vec!["example.org".to_owned()];
        let lines = |kind| -> Vec<String> {
            set_calls(kind, "eth0", &servers, Some(&search))
                .iter()
                .map(Call::line)
                .collect()
        };
        assert_eq!(
            lines(DnsBackendKind::Resolved),
            [
                "resolvectl dns eth0 1.1.1.1 8.8.8.8",
                "resolvectl domain eth0 example.org"
            ]
        );
        assert_eq!(
            lines(DnsBackendKind::Networksetup),
            [
                "networksetup -setdnsservers eth0 1.1.1.1 8.8.8.8",
                "networksetup -setsearchdomains eth0 example.org"
            ]
        );
        assert_eq!(
            set_calls(DnsBackendKind::Resolved, "eth0", &[], None)[0].line(),
            "resolvectl revert eth0"
        );
        let reset = set_calls(DnsBackendKind::Windows, "Ethernet", &[], None);
        assert_eq!(
            reset[0].line(),
            "netsh interface ipv4 set dnsservers name=Ethernet source=dhcp"
        );
        assert_eq!(
            reset[1].line(),
            "netsh interface ipv6 set dnsservers name=Ethernet source=dhcp"
        );
        let servers = vec![
            "1.1.1.1".to_owned(),
            "8.8.8.8".to_owned(),
            "2606:4700::1111".to_owned(),
        ];
        let search = vec!["example.org".to_owned(), "corp.example".to_owned()];
        let set: Vec<String> =
            set_calls(DnsBackendKind::Windows, "Ethernet", &servers, Some(&search))
                .iter()
                .map(Call::line)
                .collect();
        assert_eq!(
            set,
            [
                "netsh interface ipv4 set dnsservers name=Ethernet source=static address=1.1.1.1 validate=no",
                "netsh interface ipv4 add dnsservers name=Ethernet address=8.8.8.8 index=2 validate=no",
                "netsh interface ipv6 set dnsservers name=Ethernet source=static address=2606:4700::1111 validate=no",
                "reg add HKLM\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters /v SearchList /t REG_SZ /d example.org,corp.example /f",
                "ipconfig /flushdns",
            ]
        );
    }

    /// Covers the case: reads the addresses and the search list of windows.
    #[test]
    fn reads_the_addresses_and_the_search_list_of_windows() {
        let netsh = "Configuration for interface \"Ethernet\"\n    Statically Configured DNS Servers:    1.1.1.1\n                                          8.8.8.8\n    Register with which suffix:           Primary only\n";
        assert_eq!(addresses_in(netsh), ["1.1.1.1", "8.8.8.8"]);
        assert!(addresses_in("There are no DNS servers").is_empty());
        let registry = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters\r\n    SearchList    REG_SZ    example.org,corp.example\r\n";
        assert_eq!(search_list_in(registry), ["example.org", "corp.example"]);
        assert!(search_list_in("").is_empty());
    }

    /// Builds a fake process of the resolver for the tests.
    fn resolved() -> std::sync::Arc<FakeProcess> {
        let process = FakeProcess::new();
        process.reply(
            "resolvectl dns eth0",
            "Link 2 (eth0): 198.51.100.1 198.51.100.2\n",
        );
        process.reply("resolvectl domain eth0", "Link 2 (eth0): corp.example\n");
        process
    }

    /// Covers the case: resolved change records the previous state.
    #[test]
    fn resolved_change_records_the_previous_state() {
        let process = resolved();
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.dns_set",
            &[
                ("servers", texts(&["1.1.1.1"])),
                ("interface", text("eth0")),
            ],
        );
        let plan = DnsSet.plan(&request, input(), &ctx).unwrap();
        assert_eq!(
            plan.changes[0].before.as_deref(),
            Some("servers=198.51.100.1,198.51.100.2;search=corp.example")
        );
        assert_eq!(
            plan.changes[0].after.as_deref(),
            Some("servers=1.1.1.1;search=corp.example")
        );
        let mut tx = RecordingTx::default();
        let outcome = DnsSet.apply(&request, plan, &mut tx, &ctx).unwrap();
        assert_eq!(tx.markers.len(), 1);
        assert!(
            process
                .lines()
                .contains(&"resolvectl dns eth0 1.1.1.1".to_owned())
        );
        assert_eq!(records(outcome.output).len(), 1);
    }

    /// Covers the case: same servers change nothing.
    #[test]
    fn same_servers_change_nothing() {
        let process = resolved();
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.dns_set",
            &[
                ("servers", texts(&["198.51.100.1", "198.51.100.2"])),
                ("interface", text("eth0")),
            ],
        );
        let plan = DnsSet.plan(&request, input(), &ctx).unwrap();
        assert!(plan.changes.is_empty());
        assert_eq!(plan.notable.len(), 1);
    }

    /// Covers the case: a failing second call restores the first.
    #[test]
    fn a_failing_second_call_restores_the_first() {
        let process = resolved();
        process.fail("resolvectl domain eth0 x.org", 1, "Failed to set domain");
        let ctx = ctx(System::Linux, &process);
        let request = args(
            "network.dns_set",
            &[
                ("servers", texts(&["1.1.1.1"])),
                ("search", texts(&["x.org"])),
                ("interface", text("eth0")),
            ],
        );
        let plan = DnsSet.plan(&request, input(), &ctx).unwrap();
        let mut tx = RecordingTx::default();
        assert!(DnsSet.apply(&request, plan, &mut tx, &ctx).is_err());
        let lines = process.lines();
        assert_eq!(lines.last().unwrap(), "resolvectl domain eth0 corp.example");
    }

    /// Covers the case: rejects values that are not addresses or domains.
    #[test]
    fn rejects_values_that_are_not_addresses_or_domains() {
        let process = FakeProcess::new();
        let ctx = ctx(System::Linux, &process);
        for request in [
            args("network.dns_set", &[("servers", texts(&["dns.example"]))]),
            args(
                "network.dns_set",
                &[
                    ("servers", texts(&["1.1.1.1"])),
                    ("search", texts(&["a b"])),
                ],
            ),
            args("network.dns_set", &[("search", texts(&["a.org"]))]),
        ] {
            assert!(DnsSet.plan(&request, input(), &ctx).is_err());
        }
        assert!(process.lines().is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
