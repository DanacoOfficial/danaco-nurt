// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::forecast
// Responsibility:   Irreversible effects that the trash predicts before an effect runs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Irreversible effects that the trash predicts before an effect runs.
//!
//! The trash decides before it copies anything whether it keeps the previous
//! content of a target: a volume without a trash, a stopped space service and
//! the size limits are decisions that the plan already shows. The plan of an
//! effect lists them as irreversible effects, so that a preview shows them and
//! the rule of the zones asks for an approval before the effect changes
//! anything, as it does for every other irreversible effect.

use nurt_contracts::fs::AbsPath;
use nurt_contracts::journal::ForecastTarget;
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::stage::{EffectPlan, ExecCtx};

/// Adds to the plan the targets that the trash would not keep.
pub(crate) fn add_not_kept(ctx: &ExecCtx, plan: &mut EffectPlan) {
    let Some(journal) = ctx.journal() else {
        return;
    };
    let targets = targets(&plan.changes);
    if targets.is_empty() {
        return;
    }
    for entry in journal.forecast(&targets).not_kept {
        if !plan.irreversible.contains(&entry) {
            plan.irreversible.push(entry);
        }
    }
}

/// The targets whose previous content the effect replaces or removes.
fn targets(changes: &[Change]) -> Vec<ForecastTarget> {
    changes
        .iter()
        .filter(|change| {
            matches!(
                change.action,
                ChangeAction::Modify | ChangeAction::Delete | ChangeAction::Truncate
            )
        })
        .filter_map(|change| {
            let before = change.size_before?;
            let path = AbsPath::new(change.path.as_str()).ok()?;
            Some(ForecastTarget {
                path,
                bytes: before.bytes(),
                keeps_previous: true,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use nurt_contracts::value::Size;

    use super::*;

    fn change(action: ChangeAction, before: Option<u64>) -> Change {
        let mut change = Change::new("/home/user/a.txt", action);
        change.size_before = before.map(Size::from_bytes);
        change
    }

    #[test]
    fn only_changes_of_existing_content_are_forecast() {
        let changes = [
            change(ChangeAction::Modify, Some(10)),
            change(ChangeAction::Delete, Some(20)),
            change(ChangeAction::Create, None),
            change(ChangeAction::Modify, None),
            change(ChangeAction::Attributes, Some(5)),
        ];
        let found = targets(&changes);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].bytes, 10);
        assert_eq!(found[1].bytes, 20);
        assert!(found.iter().all(|target| target.keeps_previous));
    }

    #[test]
    fn a_relative_path_is_not_a_target() {
        let mut relative = change(ChangeAction::Modify, Some(1));
        relative.path = nurt_contracts::value::Path::new("a.txt");
        assert!(targets(&[relative]).is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
