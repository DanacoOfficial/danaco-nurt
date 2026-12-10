// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::observe
// Responsibility:   Recording of changes that a program made outside the transaction
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl Tx<'_> {
    /// Records the external `changes` and returns their resulting states: a change of a declared external write completes its target, a created entry becomes a target that was absent before, and any other undeclared change is marked as lost.
    ///
    /// # Errors
    ///
    /// Returns an error when the state of a changed path cannot be read or when its record cannot be completed.
    pub(super) fn do_observe(&mut self, changes: &[ExternalChange]) -> Result<Vec<Applied>> {
        let mut applied = Vec::new();
        let mut created = Vec::new();
        for change in changes {
            let declared = change.declared.or_else(|| {
                self.targets
                    .iter()
                    .find(|t| {
                        t.spec.action == TargetAction::ExternalWrite
                            && t.path.as_ref() == Some(&change.path)
                    })
                    .map(Target::index)
            });
            let Some(index) = declared else {
                // A created entry had no previous content to lose; it becomes a
                // target that was absent before, so undo removes it.
                if change.kind == nurt_contracts::log::ExternalChangeKind::Created {
                    created.push((applied.len(), change.path.clone()));
                } else {
                    self.irreversible.push(IrreversibleEntry {
                        path: Some(change.path.to_string()),
                        raw_path: change.path.raw_bytes(),
                        detail: Some(rescue::alert_lost(
                            &change.path.to_string(),
                            Irreversible::PreviousContentNotKept,
                            &[],
                        )),
                        ..IrreversibleEntry::new(Irreversible::PreviousContentNotKept)
                    });
                }
                continue;
            };
            let position = self.position(index)?;
            if table_at(&self.targets, position)?.spec.action != TargetAction::ExternalWrite {
                return Err(misuse(
                    "the change names a target not declared as external write",
                ));
            }
            let hash = match change.kind {
                nurt_contracts::log::ExternalChangeKind::Deleted => None,
                _ => Some(
                    self.ctx
                        .fs
                        .content_hash(&change.path)
                        .map_err(|error| target_error(index, error))?,
                ),
            };
            table_at_mut(&mut self.targets, position)?.observed = true;
            applied.push(self.finish(position, hash)?);
        }
        let paths: Vec<AbsPath> = created.iter().map(|(_, path)| path.clone()).collect();
        let recorded = self.observe_created(&paths)?;
        for (inserted, ((slot, _), state)) in created.iter().zip(recorded).enumerate() {
            applied.insert(slot + inserted, state);
        }
        Ok(applied)
    }

    /// Records the entries that a program created without a declared target
    /// as targets that were absent before, so that undo removes them. The
    /// targets are planned together and the prepared manifest is written once
    /// for all of them.
    pub(super) fn observe_created(&mut self, paths: &[AbsPath]) -> Result<Vec<Applied>> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let start = self.targets.len();
        for (offset, path) in paths.iter().enumerate() {
            let index = TargetIndex(u32::try_from(start + offset).unwrap_or(u32::MAX));
            self.targets.push(absent_target(index, path));
        }
        if self.number().is_err() {
            return Err(self.halt());
        }
        let range = start..self.targets.len();
        for position in range.clone() {
            let planned = if let Some(reason) = self.unavailable.filter(|_| self.op.is_none()) {
                self.lose(position, reason);
                Ok(())
            } else {
                self.plan_target(position, 0)
            };
            if planned.is_err() || self.halt_pending {
                return Err(self.halt());
            }
        }
        if self.prepare_parts(range.clone()).is_err() || self.halt_pending {
            return Err(self.halt());
        }
        let mut applied = Vec::with_capacity(paths.len());
        for (position, path) in range.zip(paths) {
            let index = table_at(&self.targets, position)?.index();
            let file = self
                .ctx
                .fs
                .metadata(path, Follow::NoFollow)
                .is_ok_and(|meta| meta.kind == FileKind::File);
            let hash = if file {
                Some(
                    self.ctx
                        .fs
                        .content_hash(path)
                        .map_err(|error| target_error(index, error))?,
                )
            } else {
                None
            };
            table_at_mut(&mut self.targets, position)?.observed = true;
            applied.push(self.finish(position, hash)?);
        }
        Ok(applied)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
