// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::undo
// Responsibility:   Inverse programs of the changing directory commands.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Inverse programs of the changing directory commands.
//!
//! The report of a change records the state before and after of every
//! target. From it this module derives the programs that restore the state;
//! the engine keeps them with the number of the log entry and runs them
//! on `undo`.
//!
//! | Command | Recorded target | Undo |
//! |---|---|---|
//! | `directory.create` | `directory:<dn>` absent → present | `directory.remove` of the object |
//! | `directory.modify` | `directory:<dn>` with the values before and after | `directory.modify` with the values before, and the old name and container |
//! | `directory.member` | `directory:<group>/member:<member>` | `directory.member` with the opposite action |
//! | `directory.account` | `directory:<dn>/account` | `directory.account` with the opposite action |
//! | `directory.remove`, `directory.password` | | irreversible |
//! | `directory.account` with `unlock` | | irreversible |

use nurt_contracts::record::Change;
use nurt_contracts::report::IrreversibleEntry;
use serde_json::Value;

use crate::access::{ACCOUNT_SUFFIX, MEMBER_SEPARATOR, PASSWORD_REASON, UNLOCK_REASON};
use crate::change::REMOVE_REASON;
use crate::dn::{parent, rdn, unescape};
use crate::link::{is_marker, quoted, read_marker};
use crate::plan::TARGET_PREFIX;

/// Result of the derivation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undo {
    /// Programs that restore the state, run one after another.
    Programs(Vec<String>),
    /// The change cannot be undone, with the reason.
    Irreversible(String),
}

/// Whether `kind` is a changing command of this crate.
///
/// ```
/// use nurt_directory::undo::handles;
///
/// assert!(handles("directory.member"));
/// assert!(!handles("directory.find"));
/// assert!(!handles("firewall.allow"));
/// ```
/// The example shows the use of `handles`.
#[must_use]
pub fn handles(kind: &str) -> bool {
    kind.starts_with("directory.") && kind != "directory.find"
}

const NOT_WRITABLE: &str = "a name of the change cannot be written in a program";

/// Creates the undo of an irreversible change with the reason.
fn irreversible(reason: &str) -> Undo {
    Undo::Irreversible(reason.to_owned())
}

/// Programs that undo `kind`, or `None` when `kind` is not handled here.
#[must_use]
pub fn derive(kind: &str, changes: &[Change], markers: &[IrreversibleEntry]) -> Option<Undo> {
    if !handles(kind) {
        return None;
    }
    match kind {
        "directory.remove" => return Some(irreversible(REMOVE_REASON)),
        "directory.password" => return Some(irreversible(PASSWORD_REASON)),
        _ => {}
    }
    let Some(link) = markers
        .iter()
        .filter(|entry| is_marker(entry))
        .find_map(read_marker)
        .map(|(_, link)| link)
    else {
        return Some(irreversible("the connection of the change is not recorded"));
    };
    let Some(parameters) = link.parameters() else {
        return Some(irreversible(NOT_WRITABLE));
    };
    let result = match kind {
        "directory.create" => created(changes, &parameters),
        "directory.modify" => modified(changes, &parameters),
        "directory.member" => membership(changes, &parameters),
        "directory.account" => account(changes, &parameters),
        _ => return None,
    };
    Some(match result {
        Ok(programs) => Undo::Programs(programs),
        Err(reason) => Undo::Irreversible(reason),
    })
}

/// Returns the object of the change.
fn object_of(change: &Change) -> Option<&str> {
    change.path.as_str().strip_prefix(TARGET_PREFIX)
}

/// Returns the programs that undo the created objects.
fn created(changes: &[Change], parameters: &str) -> Result<Vec<String>, String> {
    let mut programs = Vec::new();
    for change in changes {
        let Some(dn) = object_of(change) else {
            continue;
        };
        if change.before.is_none() && change.after.is_some() {
            let name = quoted(dn).ok_or_else(|| NOT_WRITABLE.to_owned())?;
            programs.push(format!("directory.remove {name}{parameters}"));
        }
    }
    Ok(programs)
}

/// The text of a JSON value as a literal of the language: a quoted text, a
/// list of them or `null`.
fn literal(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some("null".to_owned()),
        Value::String(text) => quoted(text),
        Value::Array(items) => {
            let parts: Option<Vec<String>> = items
                .iter()
                .map(|item| item.as_str().and_then(quoted))
                .collect();
            parts.map(|texts| format!("[{}]", texts.join(", ")))
        }
        _ => None,
    }
}

/// Returns the programs that undo the modified objects.
fn modified(changes: &[Change], parameters: &str) -> Result<Vec<String>, String> {
    let mut programs = Vec::new();
    for change in changes {
        let (Some(before), Some(after)) = (change.before.as_deref(), change.after.as_deref())
        else {
            continue;
        };
        let before: Value = serde_json::from_str(before).map_err(|_| NOT_WRITABLE.to_owned())?;
        let after: Value = serde_json::from_str(after).map_err(|_| NOT_WRITABLE.to_owned())?;
        let old_dn = before
            .get("dn")
            .and_then(Value::as_str)
            .ok_or_else(|| NOT_WRITABLE.to_owned())?;
        let new_dn = after
            .get("dn")
            .and_then(Value::as_str)
            .ok_or_else(|| NOT_WRITABLE.to_owned())?;
        let target = quoted(new_dn).ok_or_else(|| NOT_WRITABLE.to_owned())?;
        let mut program = format!("directory.modify {target}");
        if let Some(attributes) = before.get("attributes").and_then(Value::as_object)
            && !attributes.is_empty()
        {
            let mut entries = Vec::new();
            for (name, value) in attributes {
                let key = quoted(name).ok_or_else(|| NOT_WRITABLE.to_owned())?;
                let text = literal(value).ok_or_else(|| NOT_WRITABLE.to_owned())?;
                entries.push(format!("{key}: {text}"));
            }
            program.push_str(&format!(" set: {{{}}}", entries.join(", ")));
        }
        if old_dn != new_dn {
            let (_, old_value) = rdn(old_dn).map_err(|_| NOT_WRITABLE.to_owned())?;
            let (_, new_value) = rdn(new_dn).map_err(|_| NOT_WRITABLE.to_owned())?;
            if old_value != new_value {
                let name = quoted(&unescape(&old_value)).ok_or_else(|| NOT_WRITABLE.to_owned())?;
                program.push_str(&format!(" rename: {name}"));
            }
            let old_parent = parent(old_dn).map_err(|_| NOT_WRITABLE.to_owned())?;
            let new_parent = parent(new_dn).map_err(|_| NOT_WRITABLE.to_owned())?;
            if old_parent != new_parent {
                let container = quoted(&old_parent).ok_or_else(|| NOT_WRITABLE.to_owned())?;
                program.push_str(&format!(" move: {container}"));
            }
        }
        program.push_str(parameters);
        programs.push(program);
    }
    Ok(programs)
}

/// Returns the programs that undo the membership changes.
fn membership(changes: &[Change], parameters: &str) -> Result<Vec<String>, String> {
    let mut groups: Vec<(String, &'static str, Vec<String>)> = Vec::new();
    for change in changes {
        let Some(target) = object_of(change) else {
            continue;
        };
        let Some((group, member)) = target.rsplit_once(MEMBER_SEPARATOR) else {
            continue;
        };
        let action = match (change.before.as_deref(), change.after.as_deref()) {
            (Some("absent"), Some("present")) => "remove",
            (Some("present"), Some("absent")) => "add",
            _ => continue,
        };
        match groups
            .iter_mut()
            .find(|(held, held_action, _)| held == group && *held_action == action)
        {
            Some((_, _, members)) => members.push(member.to_owned()),
            None => groups.push((group.to_owned(), action, vec![member.to_owned()])),
        }
    }
    let mut programs = Vec::new();
    for (group, action, members) in groups {
        let name = quoted(&group).ok_or_else(|| NOT_WRITABLE.to_owned())?;
        let listed: Option<Vec<String>> = members.iter().map(|member| quoted(member)).collect();
        let listed = listed.ok_or_else(|| NOT_WRITABLE.to_owned())?;
        programs.push(format!(
            "directory.member {name} [{}] action: {action}{parameters}",
            listed.join(", ")
        ));
    }
    Ok(programs)
}

/// Returns the programs that undo the account changes.
fn account(changes: &[Change], parameters: &str) -> Result<Vec<String>, String> {
    let mut programs = Vec::new();
    for change in changes {
        let Some(target) = object_of(change) else {
            continue;
        };
        let Some(dn) = target.strip_suffix(ACCOUNT_SUFFIX) else {
            continue;
        };
        let action = match (change.before.as_deref(), change.after.as_deref()) {
            (Some("enabled"), Some("disabled")) => "enable",
            (Some("disabled"), Some("enabled")) => "disable",
            (Some("locked"), _) => return Err(UNLOCK_REASON.to_owned()),
            _ => continue,
        };
        let name = quoted(dn).ok_or_else(|| NOT_WRITABLE.to_owned())?;
        programs.push(format!(
            "directory.account {name} action: {action}{parameters}"
        ));
    }
    Ok(programs)
}

#[cfg(test)]
#[path = "tests/undo.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
