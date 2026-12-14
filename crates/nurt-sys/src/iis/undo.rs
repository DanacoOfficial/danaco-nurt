// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::iis::undo
// Responsibility:   Inverse programs of the changing IIS commands.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Inverse programs of the changing IIS commands.
//!
//! | Command | Recorded target | Undo |
//! |---|---|---|
//! | `iis.site`, `iis.pool`, `iis.binding`, `iis.app` | `iis:<kind>:<name>` with the state before and after | none: the log restores `applicationHost.config` |
//! | `iis.state` `start`, `stop` | `iis:site:<name>` or `iis:pool:<name>` from `started` to `stopped` or back | `iis.state` with the opposite action |
//! | `iis.state` `recycle` | `iis:pool:<name>` from `started` to `recycled` | irreversible |

use nurt_contracts::record::Change;

use super::request::RECYCLE_REASON;
use crate::admin::args::literal;
use crate::admin::undo::Undo;

/// Whether `kind` is a changing command of this module.
///
/// ```
/// use nurt_sys::iis::undo::handles;
///
/// assert!(handles("iis.state"));
/// assert!(!handles("iis.list"));
/// ```
/// The example shows the use of `handles`.
#[must_use]
pub fn handles(kind: &str) -> bool {
    kind.starts_with("iis.") && kind != "iis.list"
}

/// Programs that undo `kind`, or `None` when `kind` is not handled here. An
/// empty list of programs means that the log restores the file.
#[must_use]
pub fn derive(kind: &str, changes: &[Change]) -> Option<Undo> {
    if !handles(kind) {
        return None;
    }
    if kind != "iis.state" {
        return Some(Undo::Programs(Vec::new()));
    }
    let mut programs = Vec::new();
    for change in changes {
        let path = change.path.as_str();
        let Some((object, name)) = path
            .strip_prefix("iis:")
            .and_then(|rest| rest.split_once(':'))
        else {
            continue;
        };
        let (before, after) = (change.before.as_deref(), change.after.as_deref());
        let action = match (before, after) {
            (Some("stopped"), Some("started")) => "stop",
            (Some("started"), Some("stopped")) => "start",
            (_, Some("recycled")) => return Some(Undo::Irreversible(RECYCLE_REASON.to_owned())),
            _ => {
                return Some(Undo::Irreversible(
                    "the change of the state has no opposite".to_owned(),
                ));
            }
        };
        let Some(quoted) = literal(name) else {
            return Some(Undo::Irreversible(
                "a name of the change cannot be written in a program".to_owned(),
            ));
        };
        programs.push(format!("iis.state {action} {quoted} kind: {object}"));
    }
    Some(Undo::Programs(programs))
}

#[cfg(test)]
#[allow(clippy::panic, reason = "a test fails by panicking")]
mod tests {
    use nurt_contracts::record::ChangeAction;

    use super::*;

    /// Builds a change for the tests.
    fn change(path: &str, before: Option<&str>, after: Option<&str>) -> Change {
        let mut change = Change::new(path.to_owned(), ChangeAction::State);
        change.before = before.map(str::to_owned);
        change.after = after.map(str::to_owned);
        change
    }

    /// Covers the case: a start and a stop are undone by the opposite.
    #[test]
    fn a_start_and_a_stop_are_undone_by_the_opposite() {
        let stopped = [change(
            "iis:site:Default Web Site",
            Some("started"),
            Some("stopped"),
        )];
        match derive("iis.state", &stopped) {
            Some(Undo::Programs(found)) => {
                assert_eq!(found, ["iis.state start \"Default Web Site\" kind: site"]);
            }
            other => panic!("expected programs, got {other:?}"),
        }
        let started = [change("iis:pool:App", Some("stopped"), Some("started"))];
        match derive("iis.state", &started) {
            Some(Undo::Programs(found)) => {
                assert_eq!(found, ["iis.state stop \"App\" kind: pool"]);
            }
            other => panic!("expected programs, got {other:?}"),
        }
    }

    /// Covers the case: a recycle is irreversible.
    #[test]
    fn a_recycle_is_irreversible() {
        let recycled = [change("iis:pool:App", Some("started"), Some("recycled"))];
        assert!(matches!(
            derive("iis.state", &recycled),
            Some(Undo::Irreversible(_))
        ));
    }

    /// Checks that a change of the configuration is left to the log.
    #[test]
    fn a_change_of_the_configuration_is_left_to_the_log() {
        let site = [change("iis:site:Shop", None, Some("id 2"))];
        assert_eq!(derive("iis.site", &site), Some(Undo::Programs(Vec::new())));
        assert_eq!(derive("iis.list", &site), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
