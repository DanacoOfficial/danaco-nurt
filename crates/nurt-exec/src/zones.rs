// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::zones
// Responsibility:   The rule that decides which effects need an approval.
// Dependencies:     nurt_contracts, nurt_plan
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The rule that decides which effects need an approval whatever their size.
//!
//! The rule is deterministic and reads its facts from the list of the
//! critical commands ([`crate::critical`]) with the bound arguments and from
//! the call options. An effect needs an approval when it
//!
//! - runs a critical command: a change outside the host that cannot be undone
//!   or a destruction of data that `undo` does not restore;
//! - runs with elevated rights (`privilege: elevated`, `as_user`, or the
//!   elevated run of `privilege: auto`).
//!
//! Where a change writes does not matter: a change outside the project, also
//! in a system directory, is recorded in the log and reversed by `undo`. The
//! command `erase` is on the list of the critical commands: it removes its
//! targets permanently, so a call without `preview` needs an approval; its
//! optional token binds it to a known set of targets.

use nurt_contracts::envelope::Privilege;
use nurt_contracts::stage::{ElevatedRun, ExecCtx};
use nurt_plan::PlannedStage;

use crate::critical;

/// Why an effect needs an approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The command is on the list of the critical commands.
    Critical(String),
    /// The operation runs with elevated rights.
    ElevatedRights,
}

impl Reason {
    /// The reason as a short phrase.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Critical(command) => format!("critical command `{command}`"),
            Self::ElevatedRights => "elevated rights".to_owned(),
        }
    }
}

/// The reasons why an effect needs an approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub(crate) reasons: Vec<Reason>,
}

/// Whether the operation runs with elevated rights.
fn elevated(ctx: &ExecCtx, stage: &PlannedStage) -> bool {
    ctx.options().privilege == Some(Privilege::Elevated)
        || ctx.extensions().get::<ElevatedRun>().is_some()
        || stage.stage.call_parameter("privilege") == Some("elevated")
        || stage.stage.call_parameter("as_user").is_some()
}

/// The judgement of the rule on the effect stage of a pipeline: the reasons
/// why it needs an approval, or `None` when it may run.
///
/// `None` also when the rule is switched off (`scope.zones = false`).
pub(crate) fn review(ctx: &ExecCtx, stage: &PlannedStage) -> Option<Verdict> {
    if !ctx.config().scope.zones {
        return None;
    }
    let mut reasons = Vec::new();
    if let Some(command) = critical::command_of(&stage.stage) {
        reasons.push(Reason::Critical(command.to_owned()));
    }
    if elevated(ctx, stage) {
        reasons.push(Reason::ElevatedRights);
    }
    (!reasons.is_empty()).then_some(Verdict { reasons })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each reason reads as a short phrase that names its command.
    #[test]
    fn a_reason_is_a_short_phrase() {
        assert_eq!(
            Reason::Critical("disks.format".to_owned()).text(),
            "critical command `disks.format`"
        );
        assert_eq!(Reason::ElevatedRights.text(), "elevated rights");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
