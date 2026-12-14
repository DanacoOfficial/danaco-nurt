// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::defender::undo
// Responsibility:   Inverse programs of the changing Microsoft Defender commands.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Inverse programs of the changing Defender commands.
//!
//! | Command | Recorded target | Undo |
//! |---|---|---|
//! | `defender.exclusion` | `defender:exclusion:<kind>:<value>` absent → present or back | `defender.exclusion` with the opposite action |
//! | `defender.scan`, `defender.update` | `defender:scan`, `defender:signatures` | irreversible |

use nurt_contracts::record::Change;

use super::plan::{EXCLUSION_PREFIX, SCAN_REASON, UPDATE_REASON};
use crate::admin::undo::Undo;

/// Whether `kind` is a changing command of this module.
///
/// ```
/// use nurt_sys::defender::undo::handles;
///
/// assert!(handles("defender.exclusion"));
/// assert!(!handles("defender.status"));
/// ```
/// The example shows the use of `handles`.
#[must_use]
pub fn handles(kind: &str) -> bool {
    matches!(
        kind,
        "defender.scan" | "defender.update" | "defender.exclusion"
    )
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

/// Programs that undo `kind`, or `None` when `kind` is not handled here.
#[must_use]
pub fn derive(kind: &str, changes: &[Change]) -> Option<Undo> {
    match kind {
        "defender.scan" => Some(Undo::Irreversible(SCAN_REASON.to_owned())),
        "defender.update" => Some(Undo::Irreversible(UPDATE_REASON.to_owned())),
        "defender.exclusion" => {
            let mut programs = Vec::new();
            for change in changes {
                match exclusion(change) {
                    Some(program) => programs.push(program),
                    None => {
                        return Some(Undo::Irreversible(
                            "the exclusion cannot be written in a program".to_owned(),
                        ));
                    }
                }
            }
            Some(Undo::Programs(programs))
        }
        _ => None,
    }
}

/// Returns the exclusion that the change describes.
fn exclusion(change: &Change) -> Option<String> {
    let rest = change.path.as_str().strip_prefix(EXCLUSION_PREFIX)?;
    let (kind, value) = rest.split_once(':')?;
    let action = match (change.before.as_deref(), change.after.as_deref()) {
        (Some("absent"), Some("present")) => "remove",
        (Some("present"), Some("absent")) => "add",
        _ => return None,
    };
    Some(format!(
        "defender.exclusion {} kind: {kind} action: {action}",
        quoted(value)?
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;
    use nurt_contracts::record::ChangeAction;

    /// Covers the case: an added exclusion is removed.
    #[test]
    fn an_added_exclusion_is_removed() {
        let mut change = Change::new(
            "defender:exclusion:path:C:\\build".to_owned(),
            ChangeAction::State,
        );
        change.before = Some("absent".to_owned());
        change.after = Some("present".to_owned());
        let Some(Undo::Programs(programs)) = derive("defender.exclusion", &[change]) else {
            panic!("no programs");
        };
        assert_eq!(
            programs,
            vec!["defender.exclusion \"C:\\\\build\" kind: path action: remove"]
        );
    }

    /// Covers the case: a scan is irreversible.
    #[test]
    fn a_scan_is_irreversible() {
        assert!(matches!(
            derive("defender.scan", &[]),
            Some(Undo::Irreversible(_))
        ));
        assert!(derive("defender.status", &[]).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
