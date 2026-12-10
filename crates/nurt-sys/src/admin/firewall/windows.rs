// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::firewall::windows
// Responsibility:   Windows Defender Firewall backend through the policy in the registry and `netsh`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Windows Defender Firewall backend through the policy in the registry and
//! `netsh`.
//!
//! The rules are read from the registry key that the firewall service keeps
//! its policy in: one value for each rule, a text of fields separated by `|`
//! (`v2.31|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=80|...`). The
//! names of the fields and their values are the same in every display language
//! of Windows, which the output of `netsh ... show rule` is not. Rules are
//! created and removed with `netsh advfirewall firewall`, whose arguments are
//! the same in every language too. No PowerShell is run.

use nurt_contracts::error::{Error, ErrorCode, Result};

use super::backend::{Backend, Listed};
use super::model::{
    Direction, LABEL_PREFIX, Protocol, Rule, Verdict, label_of, parse_ports, valid_source,
};
use crate::admin::{Call, Tool};

/// The Windows Defender Firewall.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowsFirewall;

const PROFILES: [&str; 3] = ["Domain", "Private", "Public"];

/// The registry key that holds the rules of the policy of the host.
pub(crate) const POLICY_KEY: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy\\FirewallRules";

/// Returns the profile of the zone of the rule.
fn profile_of(rule: &Rule) -> Result<Option<&'static str>> {
    let Some(zone) = &rule.zone else {
        return Ok(None);
    };
    PROFILES
        .iter()
        .find(|name| name.eq_ignore_ascii_case(zone))
        .map(|name| Some(*name))
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`{zone}` is not a profile; use domain, private or public"),
            )
        })
}

/// Checks that the label can be used in a command.
fn check_label(label: &str) -> Result<()> {
    if label.contains('"') || label.chars().any(char::is_control) {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "the label of a rule must not hold a quote or a control character",
        ));
    }
    Ok(())
}

/// Arguments of `netsh` that create the rule.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a zone that is not a profile.
pub(crate) fn add_arguments(rule: &Rule) -> Result<Vec<String>> {
    let label = label_of(rule);
    check_label(&label)?;
    let mut args: Vec<String> = vec![
        "advfirewall".to_owned(),
        "firewall".to_owned(),
        "add".to_owned(),
        "rule".to_owned(),
        format!("name={label}"),
        format!(
            "dir={}",
            match rule.direction {
                Direction::In => "in",
                Direction::Out => "out",
            }
        ),
        format!(
            "action={}",
            match rule.verdict {
                Verdict::Allow => "allow",
                Verdict::Deny => "block",
            }
        ),
        format!("protocol={}", rule.protocol.as_str().to_uppercase()),
        format!("localport={}", rule.port_text()),
    ];
    if let Some(source) = &rule.source {
        args.push(format!("remoteip={source}"));
    }
    if let Some(profile) = profile_of(rule)? {
        args.push(format!("profile={}", profile.to_lowercase()));
    }
    Ok(args)
}

/// Arguments of `netsh` that remove the rule.
///
/// # Errors
///
/// `E_INVALID_VALUE` for a label with a quote or a control character.
pub(crate) fn remove_arguments(rule: &Rule) -> Result<Vec<String>> {
    let label = label_of(rule);
    check_label(&label)?;
    Ok(vec![
        "advfirewall".to_owned(),
        "firewall".to_owned(),
        "delete".to_owned(),
        "rule".to_owned(),
        format!("name={label}"),
    ])
}

/// One rule of the policy as the registry holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PolicyRule {
    action: String,
    active: bool,
    direction: String,
    protocol: Option<u16>,
    ports: Vec<String>,
    remote: Vec<String>,
    profiles: Vec<String>,
    name: String,
}

/// Parses the value of a rule of the policy.
fn policy_rule(value: &str) -> Option<PolicyRule> {
    let mut parts = value.split('|');
    let version = parts.next()?;
    if !version.starts_with('v') {
        return None;
    }
    let mut rule = PolicyRule::default();
    for part in parts {
        let Some((field, text)) = part.split_once('=') else {
            continue;
        };
        match field {
            "Action" => rule.action = text.to_owned(),
            "Active" => rule.active = text.eq_ignore_ascii_case("TRUE"),
            "Dir" => rule.direction = text.to_owned(),
            "Protocol" => rule.protocol = text.parse().ok(),
            "LPort" => rule.ports.push(text.to_owned()),
            "RA4" | "RA6" => rule.remote.push(text.to_owned()),
            "Profile" => rule.profiles.push(text.to_owned()),
            "Name" => text.clone_into(&mut rule.name),
            _ => {}
        }
    }
    Some(rule)
}

/// Rules in the output of `reg query` of [`POLICY_KEY`]; the rules that are
/// not active are left out.
#[must_use]
pub(crate) fn parse_list(text: &str) -> Vec<Listed> {
    let mut listed = Vec::new();
    for line in text.lines() {
        let Some((_, value)) = line.split_once("REG_SZ") else {
            continue;
        };
        let value = value.trim();
        let Some(rule) = policy_rule(value) else {
            continue;
        };
        if !rule.active {
            continue;
        }
        let managed = rule.name.starts_with(LABEL_PREFIX);
        let parsed = if managed {
            Rule::parse_key(&rule.name)
        } else {
            foreign_rule(&rule)
        };
        let place = if rule.profiles.is_empty() {
            "Any".to_owned()
        } else {
            rule.profiles.join(",")
        };
        listed.push(Listed {
            rule: parsed,
            raw: value.to_owned(),
            place,
            managed,
        });
    }
    listed
}

/// Converts a rule of another origin to a rule.
fn foreign_rule(item: &PolicyRule) -> Option<Rule> {
    let protocol = match item.protocol? {
        6 => Protocol::Tcp,
        17 => Protocol::Udp,
        _ => return None,
    };
    let [port] = item.ports.as_slice() else {
        return None;
    };
    let (from, to) = parse_ports(port).ok()?;
    let direction = match item.direction.as_str() {
        "In" => Direction::In,
        "Out" => Direction::Out,
        _ => return None,
    };
    let verdict = match item.action.as_str() {
        "Allow" => Verdict::Allow,
        "Block" => Verdict::Deny,
        _ => return None,
    };
    let source = match item.remote.as_slice() {
        [] => None,
        [one] if one == "*" => None,
        [one] if valid_source(one) => Some(one.clone()),
        _ => return None,
    };
    Some(Rule {
        verdict,
        protocol,
        from,
        to,
        source,
        direction,
        zone: None,
    })
}

impl Backend for WindowsFirewall {
    /// Returns the name of the backend.
    fn name(&self) -> &'static str {
        "windows"
    }

    /// Normalizes the rule for the backend.
    fn normalize(&self, _tool: &Tool<'_>, rule: &mut Rule) -> Result<()> {
        profile_of(rule).map(|_| ())
    }

    /// Lists the rules of the backend.
    fn list(&self, tool: &Tool<'_>) -> Result<Vec<Listed>> {
        let output = tool.ok(&Call::new("reg", &["query", POLICY_KEY]))?;
        Ok(parse_list(&output.stdout))
    }

    /// Adds the rule to the backend.
    fn add(&self, tool: &Tool<'_>, rule: &Rule) -> Result<()> {
        tool.ok(&Call::owned("netsh", add_arguments(rule)?))?;
        Ok(())
    }

    /// Removes the rule from the backend.
    fn remove(&self, tool: &Tool<'_>, rule: &Rule) -> Result<()> {
        tool.ok(&Call::owned("netsh", remove_arguments(rule)?))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_LINE: &str = "    {1A2B}    REG_SZ    ";

    /// Builds an entry of the policy for the tests.
    fn entry(fields: &str) -> String {
        format!("{KEY_LINE}v2.31|{fields}|\n")
    }

    /// Covers the case: add arguments describe the rule.
    #[test]
    fn add_arguments_describe_the_rule() {
        let rule = Rule::parse_key("deny tcp 8000-8100 out 10.0.0.0/8 public").unwrap();
        assert_eq!(
            add_arguments(&rule).unwrap(),
            [
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=nurt:deny tcp 8000-8100 out 10.0.0.0/8 public",
                "dir=out",
                "action=block",
                "protocol=TCP",
                "localport=8000-8100",
                "remoteip=10.0.0.0/8",
                "profile=public",
            ]
        );
    }

    /// Covers the case: remove arguments name the rule by its label.
    #[test]
    fn remove_arguments_name_the_rule_by_its_label() {
        let rule = Rule::parse_key("allow tcp 22 in any -").unwrap();
        assert_eq!(
            remove_arguments(&rule).unwrap(),
            [
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                "name=nurt:allow tcp 22 in any -"
            ]
        );
    }

    /// Covers the case: unknown profile is rejected.
    #[test]
    fn unknown_profile_is_rejected() {
        let rule = Rule::parse_key("allow tcp 22 in any dmz").unwrap();
        assert_eq!(
            add_arguments(&rule).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: the list reads the registry of the policy.
    #[test]
    fn the_list_reads_the_registry_of_the_policy() {
        let text = format!(
            "\nHKEY_LOCAL_MACHINE\\SYSTEM\\...\\FirewallRules\n{}{}{}{}{}",
            entry(
                "Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=22|Name=nurt:allow tcp 22 in any -"
            ),
            entry(
                "Action=Allow|Active=TRUE|Dir=In|Protocol=17|LPort=5000-5010|RA4=198.51.100.1|Profile=Private|Name=Web"
            ),
            entry("Action=Allow|Active=TRUE|Dir=In|Protocol=1|Name=Ping"),
            entry("Action=Block|Active=FALSE|Dir=In|Protocol=6|LPort=25|Name=Mail"),
            entry("Action=Allow|Active=TRUE|Dir=Out|Protocol=6|LPort=80|LPort=443|Name=Browser"),
        );
        let rules = parse_list(&text);
        assert_eq!(rules.len(), 4);
        assert!(rules[0].managed);
        assert_eq!(
            rules[0].rule.as_ref().unwrap().key(),
            "allow tcp 22 in any -"
        );
        assert_eq!(rules[1].place, "Private");
        assert_eq!(
            rules[1].rule.as_ref().unwrap().key(),
            "allow udp 5000-5010 in 198.51.100.1 -"
        );
        assert_eq!(rules[2].rule, None);
        assert_eq!(rules[3].rule, None);
        assert!(parse_list("").is_empty());
    }

    /// Covers the case: a line that is not a rule is skipped.
    #[test]
    fn a_line_that_is_not_a_rule_is_skipped() {
        let text = "    {1}    REG_DWORD    0x1\n    {2}    REG_SZ    not a rule\n";
        assert!(parse_list(text).is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
