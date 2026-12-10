// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::commit
// Responsibility:   Commit of the transaction and the sealing of its parts
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Commit (step 6).
impl Tx<'_> {
    /// Commits the transaction: flushes pending syncs, drops the targets that were restored or never observed, commits the parts and returns the handle of the operation.
    ///
    /// # Errors
    ///
    /// Returns an error when syncing fails or the parts cannot be committed; the transaction then fails and rolls back.
    pub(super) fn do_commit(&mut self) -> Result<OpHandle> {
        if let Err(error) = self.flush_unsynced() {
            return Err(self.fail(error));
        }
        self.drop_unneeded_targets()?;
        let has_markers = !self.irreversible.is_empty() || !self.exempt.is_empty();
        if self.targets.is_empty() && !has_markers {
            self.release_parts();
            return Ok(self.handle(None));
        }
        self.open_part_for_markers()?;
        if let Err(Fault::Halt) = self.ctx.hit(FailPoint::ApplyDone, None) {
            return Err(self.halt());
        }
        let Some(op) = self.op else {
            return Ok(self.handle(None));
        };
        match self.commit_parts(op) {
            Ok(()) => {}
            Err(Fault::Halt) => return Err(self.halt()),
            Err(Fault::Fs(_)) => {}
        }
        Ok(self.handle(Some(op)))
    }

    /// Removes from the transaction the targets that were restored or that an external write
    /// never touched, releases the content that the cascade kept for them and deletes their
    /// blobs from the log.
    ///
    /// # Errors
    ///
    /// Returns the error of a table lookup.
    pub(super) fn drop_unneeded_targets(&mut self) -> Result<()> {
        let fs = self.ctx.fs.as_ref();
        let dropped: Vec<usize> = self
            .targets
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.restored || (t.spec.action == TargetAction::ExternalWrite && !t.observed)
            })
            .map(|(position, _)| position)
            .collect();
        self.release_rescued(dropped.iter().copied());
        for position in &dropped {
            let Some(target) = self.targets.get(*position) else {
                continue;
            };
            if let (Some(part), Some(_)) = (target.part, &target.record.before.blob) {
                let index = target.index();
                if let Ok(blob) = table_at(&self.parts, part)?
                    .entry
                    .blob(BlobId::new(index, BlobRole::Previous))
                {
                    blob::remove_entry(fs, &self.log_scope(), &blob).ok();
                }
            }
        }
        self.targets = std::mem::take(&mut self.targets)
            .into_iter()
            .enumerate()
            .filter(|(position, _)| !dropped.contains(position))
            .map(|(_, target)| target)
            .collect();
        Ok(())
    }

    /// Gives the operation its number and opens a part on the volume of the account state when
    /// the transaction has no part yet but must write markers.
    ///
    /// # Errors
    ///
    /// Returns the error that halts the transaction when a fail point halts the run.
    pub(super) fn open_part_for_markers(&mut self) -> Result<()> {
        if self.op.is_some() || self.unavailable.is_some() {
            return Ok(());
        }
        if self.number().is_err() {
            return Err(self.halt());
        }
        if self.op.is_some() && self.parts.is_empty() {
            let volume = self.ctx.fs.volume(self.ctx.state.root()).ok();
            if let Some(volume) = volume {
                match self.part_for(&volume, None) {
                    Ok(part) => {
                        if let Err(Fault::Halt) = self.write_prepared(part) {
                            return Err(self.halt());
                        }
                    }
                    Err(Located::Halt) => return Err(self.halt()),
                    Err(Located::Skip(_)) => {}
                }
            }
        }
        Ok(())
    }

    /// Commits the prepared parts of the operation `op` in the order of their volumes, under the lock of the account index, chaining the index rows, and abandons a part that cannot be committed.
    ///
    /// # Errors
    ///
    /// Returns a fault when the index cannot be read or a part cannot be written, or when a fail point halts the run.
    pub(super) fn commit_parts(&mut self, op: OpId) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.log_scope();
        let lock = ctx.lock_account().ok();
        let index_path = ctx.state.index()?;
        let mut order: Vec<usize> = (0..self.parts.len()).collect();
        order.sort_by_key(|part| self.parts.get(*part).map(|entry| entry.volume.id.clone()));
        self.seal_parts(&order, lock.is_some(), &index_path)?;
        for &part in &order {
            if table_at(&self.parts, part)?.digest.is_none() {
                continue;
            }
            if let Err(fault) = self.write_committed(part) {
                if fault == Fault::Halt {
                    return Err(Fault::Halt);
                }
                self.abandon(part);
            }
        }
        let row = self.index_row(op, &order);
        let indexed =
            lock.is_some() && manifest::append_index_row(fs, &scope, &index_path, &row).is_ok();
        drop(lock);
        let linked = match self.link.after_commit.take() {
            Some(update) if indexed => update(ctx, op).is_ok(),
            Some(_) => false,
            None => true,
        };
        for &part in &order {
            if table_at(&self.parts, part)?.digest.is_some() {
                if indexed && linked {
                    self.close_part(part, None);
                } else {
                    table_at_mut(&mut self.parts, part)?.lock = None;
                }
                ctx.admission
                    .after_operation(&table_at(&self.parts, part)?.volume.id);
            }
        }
        Ok(())
    }

    /// Writes the sealed manifest of every part in `order` and keeps its digest; a part that is
    /// broken, not prepared, or written without the lock of the account index is abandoned, and so
    /// is a part whose manifest cannot be written. The manifests chain to the last row of the
    /// index when the lock is held.
    ///
    /// # Errors
    ///
    /// Returns the fault of a table lookup.
    pub(super) fn seal_parts(
        &mut self,
        order: &[usize],
        locked: bool,
        index_path: &AbsPath,
    ) -> std::result::Result<(), Fault> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.log_scope();
        let chain = if locked {
            manifest::last_index_row(fs, index_path)
                .ok()
                .flatten()
                .and_then(|row| row.digest())
        } else {
            None
        };
        for &part in order {
            if table_at(&self.parts, part)?.broken
                || !table_at(&self.parts, part)?.prepared
                || !locked
            {
                self.abandon(part);
                continue;
            }
            let mut manifest = self.manifest(part, true, chain);
            let entry = table_at(&self.parts, part)?.entry.clone();
            let written = manifest
                .seal()
                .map_err(|_| FsError::new(FsErrorKind::Io, "seal", None))
                .and_then(|digest| {
                    let bytes = manifest
                        .encode()
                        .map_err(|_| FsError::new(FsErrorKind::Io, "encode", None))?;
                    manifest::write_atomic(fs, &scope, entry.dir(), &entry.manifest()?, &bytes)?;
                    Ok(digest)
                });
            match written {
                Ok(digest) => table_at_mut(&mut self.parts, part)?.digest = Some(digest),
                Err(_) => self.abandon(part),
            }
        }
        Ok(())
    }

    /// The row of the account index for the operation `op`, with the parts of `order` that were
    /// sealed.
    pub(super) fn index_row(&self, op: OpId, order: &[usize]) -> IndexRow {
        let parts: Vec<IndexPart> = order
            .iter()
            .filter_map(|&part| {
                let p = self.parts.get(part)?;
                p.digest.map(|digest| IndexPart {
                    vol: p.volume.id.clone(),
                    dir: p.layout.root().clone(),
                    manifest_sha256: digest,
                })
            })
            .collect();
        IndexRow {
            op,
            time: self.ctx.clock.now(),
            kind: self.request.kind.clone(),
            session: self.request.session.clone(),
            bulk: self.request.bulk,
            counts_as_step: self.request.counts_as_step,
            parts,
        }
    }

    /// Writes the committed state of the part `part` through a temporary file next to the state file, renaming it over the state and syncing the directory, with a fail point after each step.
    ///
    /// # Errors
    ///
    /// Returns a fault when a file operation fails or a fail point halts the run.
    pub(super) fn write_committed(&mut self, part: usize) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.log_scope();
        let entry = table_at(&self.parts, part)?.entry.clone();
        let state = entry.state()?;
        // The temporary file lives next to `STATE`: the rename then changes
        // one directory, and one flush of it makes the state durable.
        let mut handle = fs.create_temp_in(&scope, entry.dir(), ".state")?;
        let temp = handle.path().clone();
        manifest::write_all(
            handle.as_mut(),
            &StateRecord::new(nurt_contracts::log::EntryState::Committed).encode(),
        )?;
        handle.sync(Durability::Full)?;
        drop(handle);
        ctx.hit(FailPoint::CommitWritten, None)?;
        fs.rename(&scope, &temp, &state, RenameMode::Replace)?;
        ctx.hit(FailPoint::CommitRenamed, None)?;
        fs.sync_dir(&scope, entry.dir())?;
        ctx.hit(FailPoint::CommitDurable, None)?;
        Ok(())
    }

    /// Gives up the log of a part whose commit failed after its changes
    /// were applied: the marker is removed so that recovery does not revert
    /// the operation, and its targets report `trash_error`.
    pub(super) fn abandon(&mut self, part: usize) {
        if let Some(entry) = self.parts.get_mut(part) {
            entry.digest = None;
        }
        self.close_part(part, None);
        for target in &mut self.targets {
            if target.part == Some(part) && target.record.irreversible.is_none() {
                target.degrade(Irreversible::TrashError);
            }
        }
    }

    /// Releases the parts of the entry.
    pub(super) fn release_parts(&mut self) {
        for part in 0..self.parts.len() {
            if self.parts.get(part).is_some_and(|entry| entry.prepared) {
                self.close_part(part, Some(StateRecord::undone(UndoneCause::RolledBack)));
            } else {
                self.close_part(part, None);
            }
        }
    }

    /// The irreversible entries of a target: the one for its own content, with the alert that says why it was not kept, and the one for the content that its destination replaced.
    fn target_irreversible(&self, target: &Target) -> Vec<IrreversibleEntry> {
        let mut entries = Vec::new();
        let record = &target.record;
        if let Some(reason) = record.irreversible {
            let erased =
                self.request.kind.is_erase() && reason == Irreversible::PreviousContentNotKept;
            let detail = if target.reproducible && reason == Irreversible::PreviousContentNotKept {
                rescue::alert_reproducible(&record_path(&target.spec.path))
            } else if erased {
                rescue::alert_erased(&record_path(&target.spec.path))
            } else {
                target.alert(reason)
            };
            entries.push(IrreversibleEntry {
                path: Some(record_path(&target.spec.path)),
                raw_path: conflict::raw_path(&target.spec.path),
                detail: Some(detail),
                ..IrreversibleEntry::new(reason)
            });
        }
        if let Some(dest) = &target.dest
            && let Some(reason) = dest.record.irreversible
        {
            entries.push(IrreversibleEntry {
                path: Some(dest.path.to_string()),
                raw_path: dest.path.raw_bytes(),
                detail: Some(alert_text(
                    &dest.path.to_string(),
                    reason,
                    dest.rescued.as_ref(),
                    &dest.attempts,
                )),
                ..IrreversibleEntry::new(reason)
            });
        }
        entries
    }

    /// Builds the handle of the operation `op`: the outcome of every target
    /// and the irreversible and notable entries of the report, with the alert
    /// text that names why a target was not kept.
    pub(super) fn handle(&self, op: Option<OpId>) -> OpHandle {
        let mut irreversible = Vec::new();
        let mut notable = Vec::new();
        let mut outcomes = Vec::new();
        for target in &self.targets {
            let record = &target.record;
            irreversible.extend(self.target_irreversible(target));
            notable.extend(record.notable.iter().cloned());
            outcomes.push(TargetOutcome {
                index: record.index,
                path: target.spec.path.clone(),
                action: record.action.clone(),
                mode: record.before.store,
                bytes_held: record.bytes_held
                    + target.dest.as_ref().map_or(0, |d| d.record.bytes_held),
                before: record.before.to_state(),
                after: record.after.as_ref().map(AfterRecord::to_state),
                irreversible: target.irreversible(),
                notable: record.notable.clone(),
            });
        }
        irreversible.extend(self.irreversible.iter().cloned());
        notable.extend(self.notable.iter().cloned());
        OpHandle {
            op,
            kind: self.request.kind.clone(),
            bulk: self.request.bulk,
            targets: outcomes,
            irreversible,
            notable,
            exempt: self.exempt.clone(),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
