// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::net_security
// Responsibility:   The cmdlets of the NetSecurity module on the firewall.* commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of the `NetSecurity` module on the `firewall.*` commands.
//!
//! The commands of Nurt model a rule by port, protocol, remote address,
//! direction, zone and action; they have no name, no enabled flag and no
//! command that changes a rule. The cmdlets map as follows:
//!
//! - `New-NetFirewallRule` runs `firewall.allow` or `firewall.deny` once per
//!   port and protocol; the display name is not stored;
//! - `Remove-NetFirewallRule` and `Disable-NetFirewallRule` run
//!   `firewall.remove`; a disabled rule is a removed rule;
//! - `Set-NetFirewallRule` removes the rule and creates the changed one in
//!   one program of two statements, so the engine logs both changes as
//!   one operation;
//! - `Enable-NetFirewallRule` creates the rules of its `-InputObject` that
//!   the firewall does not list.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use super::support::{
    Def, Prog, add_all, change, elements, emit, emit_matching, execute, invalid_parameters, list,
    matches_any, object_cim, p, property, raw, record_text, records, text, title_case, value_text,
    wildcard,
};

const NAMESPACE: &str = "root/standardcimv2";
const CLASS: &str = "MSFT_NetFirewallRule";

/// A firewall rule as the commands of Nurt model it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rule {
    name: String,
    display: String,
    port: String,
    protocol: String,
    direction: String,
    action: String,
    source: Option<String>,
    zone: Option<String>,
}

/// Returns the trimmed value or none when it is empty.
fn optional(value: String) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("any") {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Builds the firewall rule from the record.
fn rule_from_record(record: &serde_json::Value) -> Rule {
    let name = record_text(record, &["key", "name", "rule"]);
    let direction = record_text(record, &["direction"]).to_ascii_lowercase();
    let action = record_text(record, &["action"]).to_ascii_lowercase();
    Rule {
        display: record_text(record, &["display_name", "rule", "key", "name"]),
        name,
        port: record_text(record, &["port"]),
        protocol: record_text(record, &["protocol"]).to_ascii_lowercase(),
        direction: if direction.is_empty() {
            "inbound".to_owned()
        } else {
            direction
        },
        action: if action.is_empty() {
            "allow".to_owned()
        } else {
            action
        },
        source: optional(record_text(record, &["source"])),
        zone: optional(record_text(record, &["zone"])),
    }
}

/// Returns the normalized word of the rule action.
fn action_word(text: &str) -> String {
    match text.to_ascii_lowercase().as_str() {
        "block" | "deny" => "deny".to_owned(),
        _ => "allow".to_owned(),
    }
}

/// Returns the firewall zone of the profile text.
fn profile_zone(text: &str) -> Option<String> {
    let lower = text.trim().to_ascii_lowercase();
    match lower.as_str() {
        "domain" | "private" | "public" => Some(lower),
        _ => None,
    }
}

/// The rules that an object of the cmdlets stands for: one per port.
fn rules_from_object(cx: &mut dyn CmdletContext, object: &Value) -> Vec<Rule> {
    let read = |name: &str| property(object, name).filter(|value| !value.is_null());
    let name_value = read("Name");
    let display_value = read("DisplayName");
    let ports_value = read("LocalPort");
    let protocol_value = read("Protocol");
    let direction_value = read("Direction");
    let action_value = read("Action");
    let source_value = read("RemoteAddress");
    let profile_value = read("Profile");
    let name = name_value.map(|v| value_text(cx, &v)).unwrap_or_default();
    let display = display_value
        .map(|v| value_text(cx, &v))
        .unwrap_or_else(|| name.clone());
    let ports: Vec<String> = ports_value
        .map(|v| elements(&v))
        .unwrap_or_default()
        .iter()
        .map(|item| value_text(cx, item))
        .collect();
    let protocol = protocol_value
        .map(|v| value_text(cx, &v).to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_owned());
    let direction = direction_value
        .map(|v| value_text(cx, &v).to_ascii_lowercase())
        .unwrap_or_else(|| "inbound".to_owned());
    let action = action_value
        .map(|v| action_word(&value_text(cx, &v)))
        .unwrap_or_else(|| "allow".to_owned());
    let source = source_value.and_then(|v| optional(value_text(cx, &v)));
    let zone = profile_value.and_then(|v| profile_zone(&value_text(cx, &v)));
    ports
        .into_iter()
        .map(|port| Rule {
            name: name.clone(),
            display: display.clone(),
            port,
            protocol: protocol.clone(),
            direction: direction.clone(),
            action: action.clone(),
            source: source.clone(),
            zone: zone.clone(),
        })
        .collect()
}

/// Returns the literal of the port for the firewall program.
fn port_literal(port: &str) -> String {
    if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
        port.to_owned()
    } else {
        nurt_string(port)
    }
}

/// Builds the statement that creates the rule.
fn create_statement(rule: &Rule) -> Prog {
    let command = if rule.action == "deny" {
        "firewall.deny"
    } else {
        "firewall.allow"
    };
    Prog::new(command)
        .arg(&port_literal(&rule.port))
        .word("protocol", &rule.protocol)
        .word("direction", &rule.direction)
        .opt("source", rule.source.as_deref())
        .opt("zone", rule.zone.as_deref())
}

/// Builds the statement that removes the rule.
fn remove_statement(rule: &Rule) -> Prog {
    Prog::new("firewall.remove")
        .arg(&port_literal(&rule.port))
        .word("protocol", &rule.protocol)
        .word("direction", &rule.direction)
        .opt("source", rule.source.as_deref())
        .opt("zone", rule.zone.as_deref())
        .word("action", &rule.action)
}

/// Joins the statements into one text.
fn join_statements(statements: Vec<Prog>) -> String {
    let mut iterator = statements.into_iter();
    let Some(first) = iterator.next() else {
        return String::new();
    };
    let mut program = first;
    for next in iterator {
        program = program.then(&next);
    }
    program.build()
}

/// Builds the object of the firewall rule.
fn rule_object(rule: &Rule) -> Value {
    let profile = rule
        .zone
        .as_deref()
        .map_or_else(|| "Any".to_owned(), title_case);
    object_cim(
        vec![
            ("Name", Value::from(rule.name.as_str())),
            ("DisplayName", Value::from(rule.display.as_str())),
            ("Enabled", Value::from("True")),
            ("Profile", Value::from(profile)),
            ("Direction", Value::from(title_case(&rule.direction))),
            (
                "Action",
                Value::from(if rule.action == "deny" {
                    "Block"
                } else {
                    "Allow"
                }),
            ),
            ("Protocol", Value::from(rule.protocol.to_ascii_uppercase())),
            ("LocalPort", Value::from(rule.port.as_str())),
            (
                "RemoteAddress",
                Value::from(rule.source.clone().unwrap_or_else(|| "Any".to_owned())),
            ),
            ("PrimaryStatus", Value::from("OK")),
        ],
        NAMESPACE,
        CLASS,
    )
}

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "NetSecurity";
    let selectors = || {
        vec![
            p("Name", "string[]").position(0).from_property(),
            p("DisplayName", "string[]").from_property(),
            p("InputObject", "object[]").from_pipeline(),
        ]
    };
    let rule_values = || {
        vec![
            p("Direction", "string").one_of(&["Inbound", "Outbound"]),
            p("Action", "string").one_of(&["Allow", "Block", "NotConfigured"]),
            p("Protocol", "string"),
            p("LocalPort", "string[]"),
            p("RemoteAddress", "string[]"),
            p("Profile", "string[]"),
        ]
    };
    let mut get_params = selectors();
    get_params.push(p("Enabled", "string").one_of(&["True", "False"]));
    get_params.push(p("Direction", "string").one_of(&["Inbound", "Outbound"]));
    get_params.push(p("Action", "string").one_of(&["Allow", "Block", "NotConfigured"]));
    let mut new_params = vec![
        p("DisplayName", "string").position(0).mandatory(),
        p("Name", "string"),
        p("Description", "string"),
        p("Enabled", "string").one_of(&["True", "False"]),
    ];
    new_params.extend(rule_values());
    let mut set_params = selectors();
    set_params.extend(rule_values());
    set_params.push(p("Enabled", "string").one_of(&["True", "False"]));
    set_params.push(p("NewDisplayName", "string"));
    let defs = vec![
        Def::new(
            "Get-NetFirewallRule",
            MODULE,
            "Gets firewall rules from the target computer.",
            get_net_firewall_rule,
        )
        .params(get_params)
        .output(&["Microsoft.Management.Infrastructure.CimInstance#root/standardcimv2/MSFT_NetFirewallRule"]),
        Def::new(
            "New-NetFirewallRule",
            MODULE,
            "Creates a new inbound or outbound firewall rule and adds the rule to the target computer.",
            new_net_firewall_rule,
        )
        .params(new_params)
        .changes(ConfirmImpact::Low),
        Def::new(
            "Remove-NetFirewallRule",
            MODULE,
            "Deletes one or more firewall rules that match the specified criteria.",
            remove_net_firewall_rule,
        )
        .params(selectors())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Set-NetFirewallRule",
            MODULE,
            "Modifies existing firewall rules.",
            set_net_firewall_rule,
        )
        .params(set_params)
        .changes(ConfirmImpact::Low),
        Def::new(
            "Enable-NetFirewallRule",
            MODULE,
            "Enables a previously disabled firewall rule.",
            enable_net_firewall_rule,
        )
        .params(selectors())
        .changes(ConfirmImpact::Low),
        Def::new(
            "Disable-NetFirewallRule",
            MODULE,
            "Disables a firewall rule.",
            disable_net_firewall_rule,
        )
        .params(selectors())
        .changes(ConfirmImpact::Low),
    ];
    add_all(registry, platform, defs);
}

/// Reads the firewall rules with their records.
fn read_rules(cx: &mut dyn CmdletContext) -> Result<Vec<(Rule, serde_json::Value)>, RuntimeError> {
    let result = execute(
        cx,
        "firewall.rules",
        &Prog::new("firewall.rules").build(),
        false,
    )?;
    Ok(records(&result)
        .iter()
        .map(|record| (rule_from_record(record), record.clone()))
        .collect())
}

/// Implements the Get-NetFirewallRule cmdlet.
fn get_net_firewall_rule(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let names = list(cx, "Name");
    let displays = list(cx, "DisplayName");
    let direction = text(cx, "Direction").map(|v| v.to_ascii_lowercase());
    let action = text(cx, "Action").map(|v| action_word(&v));
    let enabled = text(cx, "Enabled");
    if matches!(enabled.as_deref(), Some(value) if value.eq_ignore_ascii_case("false")) {
        return Ok(());
    }
    let existing = read_rules(cx)?;
    let mut items = Vec::new();
    for (rule, record) in &existing {
        if !matches_any(&displays, &rule.display) {
            continue;
        }
        if direction
            .as_ref()
            .is_some_and(|wanted| *wanted != rule.direction)
        {
            continue;
        }
        if action.as_ref().is_some_and(|wanted| *wanted != rule.action) {
            continue;
        }
        let mut shaped = rule.clone();
        if shaped.name.is_empty() {
            shaped.name = record_text(record, &["rule"]);
        }
        items.push((rule.name.clone(), rule_object(&shaped)));
    }
    emit_matching(cx, &names, "Name", CLASS, items)
}

/// The rules named by the parameters, from the listing of the firewall or
/// from the objects of `-InputObject`.
fn select_rules(
    cx: &mut dyn CmdletContext,
    existing: &[(Rule, serde_json::Value)],
) -> Result<Vec<Rule>, RuntimeError> {
    let names = list(cx, "Name");
    let displays = list(cx, "DisplayName");
    let mut selected = Vec::new();
    if let Some(input) = raw(cx, "InputObject") {
        for object in elements(&input) {
            selected.extend(rules_from_object(cx, &object));
        }
    }
    if names.is_empty() && displays.is_empty() {
        if selected.is_empty() {
            return Err(invalid_parameters(
                "A rule name, a display name or a rule object is required.",
            ));
        }
        return Ok(selected);
    }
    for pattern in &names {
        let mut found = false;
        for (rule, _) in existing {
            if wildcard(pattern, &rule.name) {
                found = true;
                selected.push(rule.clone());
            }
        }
        if !found && !super::support::has_wildcard(pattern) {
            cx.write_error(super::support::not_found(CLASS, "Name", pattern))?;
        }
    }
    for pattern in &displays {
        let mut found = false;
        for (rule, _) in existing {
            if wildcard(pattern, &rule.display) {
                found = true;
                selected.push(rule.clone());
            }
        }
        if !found && !super::support::has_wildcard(pattern) {
            cx.write_error(super::support::not_found(CLASS, "DisplayName", pattern))?;
        }
    }
    Ok(selected)
}

/// Implements the New-NetFirewallRule cmdlet.
fn new_net_firewall_rule(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let display = text(cx, "DisplayName").unwrap_or_default();
    let name = text(cx, "Name").unwrap_or_else(|| display.clone());
    let direction =
        text(cx, "Direction").map_or_else(|| "inbound".to_owned(), |v| v.to_ascii_lowercase());
    let action = text(cx, "Action").map_or_else(|| "allow".to_owned(), |v| action_word(&v));
    let protocol = text(cx, "Protocol").unwrap_or_else(|| "Any".to_owned());
    let ports = list(cx, "LocalPort");
    let source = list(cx, "RemoteAddress")
        .into_iter()
        .next()
        .and_then(optional);
    let profiles = list(cx, "Profile");
    let zone = match profiles.as_slice() {
        [profile] => profile_zone(profile),
        _ => None,
    };
    if matches!(text(cx, "Enabled").as_deref(), Some(value) if value.eq_ignore_ascii_case("false"))
    {
        return Err(invalid_parameters(
            "A disabled rule cannot be created: the firewall commands of Nurt know only enabled rules.",
        ));
    }
    if ports.is_empty() {
        return Err(invalid_parameters(
            "-LocalPort is required: the firewall commands of Nurt model a rule by port.",
        ));
    }
    let protocols: Vec<String> = match protocol.to_ascii_lowercase().as_str() {
        "tcp" => vec!["tcp".to_owned()],
        "udp" => vec!["udp".to_owned()],
        "any" => vec!["tcp".to_owned(), "udp".to_owned()],
        other => {
            return Err(invalid_parameters(format!(
                "The protocol '{other}' has no counterpart in the firewall commands of Nurt; use TCP, UDP or Any."
            )));
        }
    };
    let mut rules = Vec::new();
    for port in &ports {
        for protocol in &protocols {
            rules.push(Rule {
                name: name.clone(),
                display: display.clone(),
                port: port.clone(),
                protocol: protocol.clone(),
                direction: direction.clone(),
                action: action.clone(),
                source: source.clone(),
                zone: zone.clone(),
            });
        }
    }
    let program = join_statements(rules.iter().map(create_statement).collect());
    let command = if action == "deny" {
        "firewall.deny"
    } else {
        "firewall.allow"
    };
    if change(cx, &display, "New-NetFirewallRule", command, &program)?.is_some() {
        emit(cx, rules.iter().map(rule_object).collect())?;
    }
    Ok(())
}

/// Implements the Remove-NetFirewallRule cmdlet.
fn remove_net_firewall_rule(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let existing = if raw(cx, "InputObject").is_some()
        && list(cx, "Name").is_empty()
        && list(cx, "DisplayName").is_empty()
    {
        Vec::new()
    } else {
        read_rules(cx)?
    };
    let selected = select_rules(cx, &existing)?;
    if selected.is_empty() {
        return Ok(());
    }
    let target: Vec<&str> = selected.iter().map(|rule| rule.display.as_str()).collect();
    let program = join_statements(selected.iter().map(remove_statement).collect());
    change(
        cx,
        &target.join(", "),
        "Remove-NetFirewallRule",
        "firewall.remove",
        &program,
    )?;
    Ok(())
}

/// Implements the Disable-NetFirewallRule cmdlet.
fn disable_net_firewall_rule(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let existing = if raw(cx, "InputObject").is_some()
        && list(cx, "Name").is_empty()
        && list(cx, "DisplayName").is_empty()
    {
        Vec::new()
    } else {
        read_rules(cx)?
    };
    let selected = select_rules(cx, &existing)?;
    if selected.is_empty() {
        return Ok(());
    }
    let target: Vec<&str> = selected.iter().map(|rule| rule.display.as_str()).collect();
    let program = join_statements(selected.iter().map(remove_statement).collect());
    change(
        cx,
        &target.join(", "),
        "Disable-NetFirewallRule",
        "firewall.remove",
        &program,
    )?;
    Ok(())
}

/// Implements the Enable-NetFirewallRule cmdlet.
fn enable_net_firewall_rule(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let existing = read_rules(cx)?;
    let selected = select_rules(cx, &existing)?;
    let missing: Vec<&Rule> = selected
        .iter()
        .filter(|rule| {
            !existing.iter().any(|(listed, _)| {
                listed.port == rule.port
                    && listed.protocol == rule.protocol
                    && listed.direction == rule.direction
                    && listed.action == rule.action
                    && listed.source == rule.source
                    && listed.zone == rule.zone
            })
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let target: Vec<&str> = missing.iter().map(|rule| rule.display.as_str()).collect();
    let program = join_statements(missing.iter().map(|rule| create_statement(rule)).collect());
    change(
        cx,
        &target.join(", "),
        "Enable-NetFirewallRule",
        "firewall.allow",
        &program,
    )?;
    Ok(())
}

/// Implements the Set-NetFirewallRule cmdlet.
fn set_net_firewall_rule(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let existing = read_rules(cx)?;
    let selected = select_rules(cx, &existing)?;
    if selected.is_empty() {
        return Ok(());
    }
    let direction = text(cx, "Direction").map(|v| v.to_ascii_lowercase());
    let action = text(cx, "Action").map(|v| action_word(&v));
    let protocol = text(cx, "Protocol").map(|v| v.to_ascii_lowercase());
    let ports = list(cx, "LocalPort");
    let source = list(cx, "RemoteAddress").into_iter().next();
    let profiles = list(cx, "Profile");
    let disable = matches!(text(cx, "Enabled").as_deref(), Some(value) if value.eq_ignore_ascii_case("false"));
    let mut statements = Vec::new();
    for rule in &selected {
        statements.push(remove_statement(rule));
        if disable {
            continue;
        }
        let mut changed = rule.clone();
        if let Some(value) = &direction {
            changed.direction = value.clone();
        }
        if let Some(value) = &action {
            changed.action = value.clone();
        }
        if let Some(value) = &protocol {
            changed.protocol = value.clone();
        }
        if let Some(port) = ports.first() {
            changed.port = port.clone();
        }
        if let Some(value) = &source {
            changed.source = optional(value.clone());
        }
        if let [profile] = profiles.as_slice() {
            changed.zone = profile_zone(profile);
        }
        statements.push(create_statement(&changed));
    }
    let target: Vec<&str> = selected.iter().map(|rule| rule.display.as_str()).collect();
    let program = join_statements(statements);
    change(
        cx,
        &target.join(", "),
        "Set-NetFirewallRule",
        "firewall.remove",
        &program,
    )?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
