// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo::restore_context::vacate
// Responsibility:   Room for the steps of a forced restore at addresses that another program occupied
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-16
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Makes room for the steps of one restore item at addresses that another
/// program occupied after the operation.
///
/// `on_conflict: force` undoes anyway and keeps the current content in the
/// undo entry. A step that recreates a directory, a link or a node needs a
/// free address, and a rename back needs a free name: when nothing before
/// the step in the same restore (`earlier`, then the preceding steps of the
/// item) touches that address and an entry occupies it now, the entry is
/// removed first by a step of its own, or the rename replaces it. Both keep
/// the entry in the undo entry, so a redo of the undo brings it back.
pub(super) fn vacate_occupied(ctx: &LogCtx, earlier: &[Step], steps: &mut Vec<Step>) -> Result<()> {
    let mut placed: Vec<Step> = Vec::with_capacity(steps.len() + 1);
    for mut step in steps.drain(..) {
        let free = |path: &AbsPath, placed: &[Step]| -> Result<bool> {
            let touched = earlier
                .iter()
                .chain(placed.iter())
                .any(|other| touches(other, path));
            Ok(touched || !occupied(ctx, path)?)
        };
        match &mut step.spec.action {
            TargetAction::Rename { to, replace } if !*replace => {
                if !free(&*to, &placed)? {
                    *replace = true;
                }
            }
            TargetAction::Create | TargetAction::CreateTree | TargetAction::Link
                if step.spec.expect != Expect::Absent =>
            {
                if let TargetPath::Fs(path) = &step.spec.path
                    && !free(path, &placed)?
                {
                    placed.push(removal_step(&step));
                    step.spec.expect = Expect::Absent;
                }
            }
            _ => {}
        }
        placed.push(step);
    }
    *steps = placed;
    Ok(())
}

/// Step that removes the entry found at the address of `step`, checked by the
/// expectation of `step`; the transaction keeps the entry in the undo entry.
fn removal_step(step: &Step) -> Step {
    Step {
        spec: TargetSpec {
            path: step.spec.path.clone(),
            action: TargetAction::Delete,
            expect: step.spec.expect.clone(),
            size_hint: None,
        },
        mutation: Mutation::Remove,
        tree: None,
        meta: RecordedMeta::default(),
    }
}

/// Whether `step` changes the address `path`, as its target or as the
/// destination of a rename.
fn touches(step: &Step, path: &AbsPath) -> bool {
    match (&step.spec.path, &step.spec.action) {
        (TargetPath::Fs(own), _) if own == path => true,
        (_, TargetAction::Rename { to, .. }) => to == path,
        _ => false,
    }
}

/// Whether an entry of any kind exists at `path`; a link is not followed.
fn occupied(ctx: &LogCtx, path: &AbsPath) -> Result<bool> {
    match ctx.fs.metadata(path, Follow::NoFollow) {
        Ok(_) => Ok(true),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
