// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::forecast
// Responsibility:   Irreversible effects that the trash predicts before an effect runs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Irreversible effects that the trash predicts before an effect runs.
//!
//! The trash decides before it copies anything whether it keeps the previous
//! content of a target: a volume without a trash, a stopped space service and
//! the size limits are decisions that the plan already shows. The plan of an
//! effect lists them as irreversible effects, so that a preview shows them and
//! the rule of the zones asks for an approval before the effect changes
//! anything, as it does for every other irreversible effect.

use nurt_contracts::fs::{AbsPath, Fs};
use nurt_contracts::log::ForecastTarget;
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::reproducible::is_reproducible_directory;
use nurt_contracts::stage::{EffectPlan, ExecCtx};

/// Adds to the plan the targets that the trash would not keep.
pub(crate) fn add_not_kept(ctx: &ExecCtx, plan: &mut EffectPlan) {
    let Some(log) = ctx.log() else {
        return;
    };
    let targets = targets(&plan.changes, ctx.require_fs().ok());
    if targets.is_empty() {
        return;
    }
    for entry in log.forecast(&targets).not_kept {
        if !plan.irreversible.contains(&entry) {
            plan.irreversible.push(entry);
        }
    }
}

/// The targets whose previous content the effect replaces or removes. A
/// reproducible directory (see [`nurt_contracts::reproducible`]) is not one:
/// the trash does not keep it, so it is no part of the size that the trash
/// would have to take. Without a file system no directory is recognised.
fn targets(changes: &[Change], fs: Option<&dyn Fs>) -> Vec<ForecastTarget> {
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
            if change.action == ChangeAction::Delete
                && fs.is_some_and(|fs| is_reproducible_directory(fs, &path))
            {
                return None;
            }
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

    /// Creates a change with the action and the size before it for the tests.
    fn change(action: ChangeAction, before: Option<u64>) -> Change {
        let mut change = Change::new(nurt_testkit::paths::abs("/home/user/a.txt"), action);
        change.size_before = before.map(Size::from_bytes);
        change
    }

    /// Checks that only the changes of existing content are forecast.
    #[test]
    fn only_changes_of_existing_content_are_forecast() {
        let changes = [
            change(ChangeAction::Modify, Some(10)),
            change(ChangeAction::Delete, Some(20)),
            change(ChangeAction::Create, None),
            change(ChangeAction::Modify, None),
            change(ChangeAction::Attributes, Some(5)),
        ];
        let found = targets(&changes, None);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].bytes, 10);
        assert_eq!(found[1].bytes, 20);
        assert!(found.iter().all(|target| target.keeps_previous));
    }

    /// Checks that a directory that a build recreates is not forecast, and
    /// that another directory is.
    #[test]
    fn a_reproducible_directory_is_not_a_target() {
        let test = nurt_testkit::ctx::TestContext::new();
        let mut changes = Vec::new();
        for name in ["/proj/node_modules", "/proj/data"] {
            let path = nurt_testkit::vfs::test_path(name).unwrap();
            test.fs().create_dir_all(&path).unwrap();
            let mut change = Change::new(path.to_language_string(), ChangeAction::Delete);
            change.size_before = Some(Size::from_bytes(1_000));
            changes.push(change);
        }
        let found = targets(&changes, Some(test.fs().as_ref()));
        assert_eq!(found.len(), 1);
        assert!(found[0].path.to_language_string().ends_with("data"));
        assert_eq!(targets(&changes, None).len(), 2);
    }

    /// Checks that a relative path is not a target.
    #[test]
    fn a_relative_path_is_not_a_target() {
        let mut relative = change(ChangeAction::Modify, Some(1));
        relative.path = nurt_contracts::value::Path::new("a.txt");
        assert!(targets(&[relative], None).is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
