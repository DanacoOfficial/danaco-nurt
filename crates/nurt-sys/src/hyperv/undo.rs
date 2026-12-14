// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv::undo
// Responsibility:   Inverse programs of the changing Hyper-V commands.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Inverse programs of the changing Hyper-V commands.
//!
//! | Command | Recorded target | Undo |
//! |---|---|---|
//! | `vm.power` | `vm:<guid>` with the states before and after | the opposite change: start and stop, pause and resume, save and start |
//! | `vm.checkpoint` `create` | `vm:<guid>/checkpoint:<id>` absent → present | `vm.checkpoint` `remove` of that checkpoint |
//! | `vm.create` | `vm:<guid>` absent → off, `vhd:<path>` | `vm.remove` of the machine, `remove` of the file |
//! | `vm.modify` | `vm:<guid>` with the settings before and after | `vm.modify` with the previous values |
//! | `vm.remove`, `vm.checkpoint` `apply` and `remove`, a reset | | irreversible |

use nurt_contracts::record::Change;
use serde_json::Value;

use super::plan::{APPLY_REASON, REMOVE_CHECKPOINT_REASON, REMOVE_MACHINE_REASON, RESET_REASON};
use crate::admin::undo::Undo;

/// Prefix of the target of a machine.
const MACHINE_PREFIX: &str = "vm:";
/// Prefix of the target of a virtual hard disk.
const DISK_PREFIX: &str = "vhd:";
/// Separator between a machine and a checkpoint in a target.
const CHECKPOINT_SEPARATOR: &str = "/checkpoint:";

const NOT_WRITABLE: &str = "a name of the change cannot be written in a program";

/// Whether `kind` is a changing command of this module.
///
/// ```
/// use nurt_sys::hyperv::undo::handles;
///
/// assert!(handles("vm.power"));
/// assert!(!handles("vm.list"));
/// ```
/// The example shows the use of `handles`.
#[must_use]
pub fn handles(kind: &str) -> bool {
    kind.starts_with("vm.") && kind != "vm.list"
}

/// Returns the text quoted for a command, if it can be quoted.
fn quoted(text: &str) -> Option<String> {
    if text.chars().any(char::is_control) {
        return None;
    }
    Some(format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// Builds the undo of an effect that cannot be undone.
fn irreversible(reason: &str) -> Undo {
    Undo::Irreversible(reason.to_owned())
}

/// Programs that undo `kind`, or `None` when `kind` is not handled here.
#[must_use]
pub fn derive(kind: &str, changes: &[Change]) -> Option<Undo> {
    if !handles(kind) {
        return None;
    }
    if kind == "vm.remove" {
        return Some(irreversible(REMOVE_MACHINE_REASON));
    }
    let mut programs = Vec::new();
    for change in changes {
        match one(kind, change) {
            Ok(mut found) => programs.append(&mut found),
            Err(reason) => return Some(Undo::Irreversible(reason)),
        }
    }
    Some(Undo::Programs(programs))
}

/// Derives the programs that undo one change.
fn one(kind: &str, change: &Change) -> Result<Vec<String>, String> {
    let path = change.path.as_str();
    let before = change.before.as_deref();
    let after = change.after.as_deref();
    match kind {
        "vm.power" => {
            let guid = path
                .strip_prefix(MACHINE_PREFIX)
                .ok_or_else(|| NOT_WRITABLE.to_owned())?;
            power(guid, before, after)
        }
        "vm.checkpoint" => checkpoint(path, before, after),
        "vm.create" => created(path, before),
        "vm.modify" => {
            let guid = path
                .strip_prefix(MACHINE_PREFIX)
                .ok_or_else(|| NOT_WRITABLE.to_owned())?;
            modified(guid, before, after)
        }
        _ => Ok(Vec::new()),
    }
}

/// Builds the program text of the action on the machine.
fn program(guid: &str, action: &str) -> Result<String, String> {
    let name = quoted(guid).ok_or_else(|| NOT_WRITABLE.to_owned())?;
    Ok(format!("vm.power {name} action: {action}"))
}

/// Derives the programs that undo a power action.
fn power(guid: &str, before: Option<&str>, after: Option<&str>) -> Result<Vec<String>, String> {
    let steps: &[&str] = match (before, after) {
        (Some("off"), Some("running")) => &["stop"],
        (Some("saved"), Some("running")) => &["save"],
        (Some("paused"), Some("running")) => &["pause"],
        (Some("running"), Some("off" | "saved")) => &["start"],
        (Some("running"), Some("paused")) => &["resume"],
        (Some("paused"), Some("off" | "saved")) => &["start", "pause"],
        (Some("saved"), Some("off")) => {
            return Err("a saved state is lost when the machine is turned off".to_owned());
        }
        (Some("running"), Some("running")) => return Err(RESET_REASON.to_owned()),
        _ => return Err("the change of the state has no opposite".to_owned()),
    };
    steps.iter().map(|action| program(guid, action)).collect()
}

/// Derives the programs that undo a checkpoint.
fn checkpoint(
    path: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<Vec<String>, String> {
    if let Some((machine, id)) = path
        .strip_prefix(MACHINE_PREFIX)
        .and_then(|rest| rest.split_once(CHECKPOINT_SEPARATOR))
    {
        return match (before, after) {
            (Some("absent"), Some(_)) => {
                let guid = quoted(machine).ok_or_else(|| NOT_WRITABLE.to_owned())?;
                let id = quoted(id).ok_or_else(|| NOT_WRITABLE.to_owned())?;
                Ok(vec![format!(
                    "vm.checkpoint {guid} action: remove checkpoint: {id}"
                )])
            }
            _ => Err(REMOVE_CHECKPOINT_REASON.to_owned()),
        };
    }
    Err(APPLY_REASON.to_owned())
}

/// Derives the programs that undo a creation.
fn created(path: &str, before: Option<&str>) -> Result<Vec<String>, String> {
    if before.is_some() {
        return Ok(Vec::new());
    }
    if let Some(guid) = path.strip_prefix(MACHINE_PREFIX) {
        let name = quoted(guid).ok_or_else(|| NOT_WRITABLE.to_owned())?;
        return Ok(vec![format!("vm.remove {name}")]);
    }
    if let Some(file) = path.strip_prefix(DISK_PREFIX) {
        let name = quoted(file).ok_or_else(|| NOT_WRITABLE.to_owned())?;
        return Ok(vec![format!("remove {name}")]);
    }
    Ok(Vec::new())
}

/// Derives the programs that undo a modification.
fn modified(guid: &str, before: Option<&str>, after: Option<&str>) -> Result<Vec<String>, String> {
    let (Some(before), Some(after)) = (before, after) else {
        return Ok(Vec::new());
    };
    let before: Value = serde_json::from_str(before).map_err(|_| NOT_WRITABLE.to_owned())?;
    let after: Value = serde_json::from_str(after).map_err(|_| NOT_WRITABLE.to_owned())?;
    let mut line = format!(
        "vm.modify {}",
        quoted(guid).ok_or_else(|| NOT_WRITABLE.to_owned())?
    );
    if before.get("name") != after.get("name")
        && let Some(name) = before.get("name").and_then(Value::as_str)
    {
        line.push_str(&format!(
            " new_name: {}",
            quoted(name).ok_or_else(|| NOT_WRITABLE.to_owned())?
        ));
    }
    if before.get("memory_mb") != after.get("memory_mb")
        && let Some(mb) = before.get("memory_mb").and_then(Value::as_u64)
    {
        line.push_str(&format!(" memory: {mb}mib"));
    }
    if before.get("processors") != after.get("processors")
        && let Some(count) = before.get("processors").and_then(Value::as_u64)
    {
        line.push_str(&format!(" processors: {count}"));
    }
    Ok(vec![line])
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_contracts::record::ChangeAction;

    /// Builds a change for the tests.
    fn change(path: &str, before: Option<&str>, after: Option<&str>) -> Change {
        let mut change = Change::new(path.to_owned(), ChangeAction::State);
        change.before = before.map(str::to_owned);
        change.after = after.map(str::to_owned);
        change
    }

    /// Returns the programs of the undo.
    #[allow(clippy::panic, reason = "a test fails by panicking")]
    fn programs(undo: Option<Undo>) -> Vec<String> {
        match undo {
            Some(Undo::Programs(programs)) => programs,
            other => panic!("expected programs, got {other:?}"),
        }
    }

    /// Covers the case: power changes are undone by the opposite change.
    #[test]
    fn power_changes_are_undone_by_the_opposite_change() {
        let cases = [
            ("off", "running", "stop"),
            ("saved", "running", "save"),
            ("paused", "running", "pause"),
            ("running", "off", "start"),
            ("running", "saved", "start"),
            ("running", "paused", "resume"),
        ];
        for (before, after, action) in cases {
            let changes = [change("vm:G1", Some(before), Some(after))];
            assert_eq!(
                programs(derive("vm.power", &changes)),
                [format!("vm.power \"G1\" action: {action}")],
                "{before} -> {after}"
            );
        }
        let both = [change("vm:G1", Some("paused"), Some("off"))];
        assert_eq!(programs(derive("vm.power", &both)).len(), 2);
    }

    /// Covers the case: a reset and a lost saved state are irreversible.
    #[test]
    fn a_reset_and_a_lost_saved_state_are_irreversible() {
        for (before, after) in [("running", "running"), ("saved", "off")] {
            let changes = [change("vm:G1", Some(before), Some(after))];
            assert!(matches!(
                derive("vm.power", &changes),
                Some(Undo::Irreversible(_))
            ));
        }
    }

    /// Covers the case: a created checkpoint is removed and the others are irreversible.
    #[test]
    fn a_created_checkpoint_is_removed_and_the_others_are_irreversible() {
        let created = [change(
            "vm:G1/checkpoint:Microsoft:S1",
            Some("absent"),
            Some("name"),
        )];
        assert_eq!(
            programs(derive("vm.checkpoint", &created)),
            ["vm.checkpoint \"G1\" action: remove checkpoint: \"Microsoft:S1\""]
        );
        let removed = [change(
            "vm:G1/checkpoint:Microsoft:S1",
            Some("name"),
            Some("absent"),
        )];
        assert!(matches!(
            derive("vm.checkpoint", &removed),
            Some(Undo::Irreversible(_))
        ));
        let applied = [change("vm:G1", Some("running"), Some("checkpoint:name"))];
        assert!(matches!(
            derive("vm.checkpoint", &applied),
            Some(Undo::Irreversible(_))
        ));
    }

    /// Covers the case: creations are removed.
    #[test]
    fn creations_are_removed() {
        let machine = [change("vm:G1", None, Some("off"))];
        assert_eq!(
            programs(derive("vm.create", &machine)),
            ["vm.remove \"G1\""]
        );
        let disk = [change("vhd:D:\\vm\\a.vhdx", None, Some("1 bytes"))];
        assert_eq!(
            programs(derive("vm.create", &disk)),
            ["remove \"D:\\\\vm\\\\a.vhdx\""]
        );
    }

    /// Covers the case: a modification restores only what changed.
    #[test]
    fn a_modification_restores_only_what_changed() {
        let before = r#"{"name":"web01","memory_mb":1024,"processors":2}"#;
        let after = r#"{"name":"web02","memory_mb":2048,"processors":2}"#;
        let changes = [change("vm:G1", Some(before), Some(after))];
        assert_eq!(
            programs(derive("vm.modify", &changes)),
            ["vm.modify \"G1\" new_name: \"web01\" memory: 1024mib"]
        );
    }

    /// Covers the case: a removed machine and foreign commands.
    #[test]
    fn a_removed_machine_and_foreign_commands() {
        assert!(matches!(
            derive("vm.remove", &[]),
            Some(Undo::Irreversible(_))
        ));
        assert!(derive("vm.list", &[]).is_none());
        assert!(derive("clock.set", &[]).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
