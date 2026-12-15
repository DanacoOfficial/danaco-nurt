// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::restore
// Responsibility:   Restoration of the targets after a failure
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Restoration of targets (step 7).
impl Tx<'_> {
    /// Restores the targets from position `mark` on, in reverse order, and
    /// returns those that could not be restored.
    pub(super) fn restore_from(
        &mut self,
        mark: usize,
    ) -> std::result::Result<Vec<TargetPath>, Fault> {
        let mut failed = Vec::new();
        for position in (mark.min(self.targets.len())..self.targets.len()).rev() {
            self.discard_staged(position);
            let target = table_at(&self.targets, position)?;
            let dest_changed = target.dest.as_ref().is_some_and(|d| d.moved || d.created);
            if !target.changed && !dest_changed {
                continue;
            }
            if self.external_write_left_untouched(position) {
                continue;
            }
            match self
                .restore(position)
                .and_then(|()| self.flush_restored(position))
            {
                Ok(()) => {}
                Err(_) => failed.push(table_at(&self.targets, position)?.spec.path.clone()),
            }
            // A target restored once is not restored again by a later rollback,
            // and the committed entry does not list it.
            table_at_mut(&mut self.targets, position)?.changed = false;
            table_at_mut(&mut self.targets, position)?.restored = true;
            if let Some(dest) = table_at_mut(&mut self.targets, position)?.dest.as_mut() {
                dest.created = false;
                dest.moved = false;
            }
        }
        Ok(failed)
    }

    /// Restores the changed targets in reverse order after marking the prepared parts as rolling back for `cause`, and returns the report of the restored and the failed targets.
    ///
    /// # Errors
    ///
    /// Returns a halt fault when a fail point halts the run, or the fault of a table lookup.
    pub(super) fn restore_all(
        &mut self,
        cause: UndoneCause,
    ) -> std::result::Result<RollbackReport, Fault> {
        self.unsynced = Unsynced::default();
        self.mark_rolling_back(cause)?;
        if let Err(Fault::Halt) = self.ctx.hit(FailPoint::RollbackStarted, None) {
            return Err(Fault::Halt);
        }
        let (restored, failed) = self.restore_targets()?;
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        for target in &mut self.targets {
            if let Some(staged) = target.staged.take() {
                blob::discard(fs, &scope, &staged).ok();
            }
        }
        if failed.is_empty() {
            self.release_rescued(0..self.targets.len());
            for part in 0..self.parts.len() {
                self.close_part(part, Some(StateRecord::undone(cause)));
            }
        } else {
            for part in &mut self.parts {
                part.lock = None;
            }
        }
        Ok(RollbackReport {
            op: self.op,
            restored,
            failed,
        })
    }

    /// Writes the state `rolling back` for `cause` into every prepared part that is not broken;
    /// a part whose state cannot be written is marked broken.
    ///
    /// # Errors
    ///
    /// Returns the fault of a table lookup.
    pub(super) fn mark_rolling_back(
        &mut self,
        cause: UndoneCause,
    ) -> std::result::Result<(), Fault> {
        let fs = self.ctx.fs.as_ref();
        let log_scope = self.log_scope();
        for part in 0..self.parts.len() {
            if table_at(&self.parts, part)?.prepared && !table_at(&self.parts, part)?.broken {
                let entry = table_at(&self.parts, part)?.entry.clone();
                let written = entry.state().and_then(|state| {
                    manifest::write_state(
                        fs,
                        &log_scope,
                        entry.dir(),
                        &state,
                        StateRecord::rolling_back(cause),
                    )
                });
                if written.is_err() {
                    table_at_mut(&mut self.parts, part)?.broken = true;
                }
            }
        }
        Ok(())
    }

    /// Restores every changed target in reverse order and returns the paths of the restored and
    /// of the failed targets.
    ///
    /// # Errors
    ///
    /// Returns a halt fault when a fail point halts the run, or the fault of a table lookup.
    pub(super) fn restore_targets(
        &mut self,
    ) -> std::result::Result<(Vec<TargetPath>, Vec<TargetPath>), Fault> {
        let mut restored = Vec::new();
        let mut failed = Vec::new();
        for position in (0..self.targets.len()).rev() {
            let target = table_at(&self.targets, position)?;
            let dest_changed = target.dest.as_ref().is_some_and(|d| d.moved || d.created);
            if !target.changed && !dest_changed {
                continue;
            }
            // A file that a program was allowed to write and did not write has
            // nothing to put back: it is neither rewritten nor reported.
            if self.external_write_left_untouched(position) {
                table_at_mut(&mut self.targets, position)?.changed = false;
                continue;
            }
            // A restored target is durable before the entry becomes undone and
            // loses its marker; otherwise the rollback stays incomplete and
            // recovery repeats it.
            match self
                .restore(position)
                .and_then(|()| self.flush_restored(position))
            {
                Ok(()) => restored.push(table_at(&self.targets, position)?.spec.path.clone()),
                Err(_) => failed.push(table_at(&self.targets, position)?.spec.path.clone()),
            }
            table_at_mut(&mut self.targets, position)?.changed = false;
            if let Err(Fault::Halt) = self.ctx.hit(
                FailPoint::RollbackRestored,
                Some(table_at(&self.targets, position)?.index().0),
            ) {
                return Err(Fault::Halt);
            }
        }
        Ok((restored, failed))
    }

    /// Whether the target at the position is a file that a program was
    /// allowed to write (`ExternalWrite`), that no observation reported as
    /// changed, that still has the kind, the size and the modification time it
    /// had when the transaction declared it, and whose content is the content
    /// that the log kept of it. The modification time alone does not decide:
    /// a program can keep it (`cp -p`, `touch -r`, `rsync -t`) and a file
    /// system can record it coarsely, so the content is compared whenever its
    /// previous state is known. A file whose previous content was not kept has
    /// nothing to restore, and the metadata decides. Kept content that cannot
    /// be read does not let the metadata decide: the program may have written
    /// the file and kept its size and time, so the target is restored (or
    /// reported as not restored).
    ///
    /// Such a target counts as changed from its declaration, because the
    /// program may write it at any moment. A rollback that restored every one
    /// of them would rewrite each file under the watched directory of a `run`
    /// that changed nothing, and would fail for the files whose content the
    /// budget did not let it keep.
    pub(super) fn external_write_left_untouched(&self, position: usize) -> bool {
        let Some(target) = self.targets.get(position) else {
            return false;
        };
        if target.spec.action != TargetAction::ExternalWrite
            || target.observed
            || target.dest.is_some()
        {
            return false;
        }
        let before = &target.record.before;
        let Some(path) = &target.path else {
            return false;
        };
        let same_metadata = before.exists
            && before.kind == Some(FileKind::File)
            && self
                .ctx
                .fs
                .metadata(path, Follow::NoFollow)
                .is_ok_and(|meta| {
                    meta.kind == FileKind::File
                        && Some(meta.size) == before.size
                        && Some(meta.modified_ns) == before.modified_ns
                });
        same_metadata
            && match self.kept_hash(position) {
                KeptHash::Hash(kept) => self.ctx.fs.content_hash(path).is_ok_and(|now| now == kept),
                KeptHash::NotKept => true,
                KeptHash::Unreadable => false,
            }
    }

    /// Hash of the content that the log kept of the target at the position:
    /// the recorded hash, the hash of the content kept in the manifest or the
    /// hash of the kept block.
    fn kept_hash(&self, position: usize) -> KeptHash {
        let Some(target) = self.targets.get(position) else {
            return KeptHash::Unreadable;
        };
        let before = &target.record.before;
        if let Some(hash) = before.hash {
            return KeptHash::Hash(hash);
        }
        if let Some(bytes) = before.inline.as_deref() {
            return KeptHash::Hash(crate::manifest::hash_bytes(bytes));
        }
        if target.mode() == PreserveMode::None {
            return KeptHash::NotKept;
        }
        let Some(index) = target.part else {
            return KeptHash::NotKept;
        };
        self.parts
            .get(index)
            .and_then(|part| {
                part.entry
                    .blob(BlobId::new(target.index(), BlobRole::Previous))
                    .ok()
            })
            .and_then(|blob| self.ctx.fs.content_hash(&blob).ok())
            .map_or(KeptHash::Unreadable, KeptHash::Hash)
    }

    /// Writes the terminal state of a part (when given), removes its marker
    /// and releases its lock.
    pub(super) fn close_part(&mut self, part: usize, state: Option<StateRecord>) {
        let fs = self.ctx.fs.as_ref();
        let scope = self.log_scope();
        let Some(target) = self.parts.get(part) else {
            return;
        };
        let op = self.op.unwrap_or(OpId(0));
        let mut terminal = true;
        if let Some(state) = state
            && target.prepared
        {
            let entry = target.entry.clone();
            terminal = entry
                .state()
                .and_then(|path| manifest::write_state(fs, &scope, entry.dir(), &path, state))
                .is_ok();
        }
        let layout = target.layout.clone();
        if terminal {
            let removed = layout
                .pending(op)
                .and_then(|marker| blob::discard(fs, &scope, &marker))
                .and_then(|()| fs.sync_dir(&scope, &layout.pending_dir()?));
            if removed.is_ok() {
                if let Some(entry) = self.parts.get_mut(part) {
                    entry.lock = None;
                }
                if let Ok(lock) = layout.entry_lock(op) {
                    blob::discard(fs, &scope, &lock).ok();
                }
            }
        }
        if let Some(entry) = self.parts.get_mut(part) {
            entry.lock = None;
        }
    }

    /// Puts back content that the cascade of preservation paths kept in a
    /// file outside the entry: a file is written into the existing file or a
    /// new one, a tree is copied.
    pub(super) fn restore_adopted(&self, position: usize, path: &AbsPath) -> FsResult<()> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let target = table_at(&self.targets, position)?;
        let kept = target
            .rescued
            .as_ref()
            .and_then(|kept| kept.file.clone())
            .ok_or_else(|| FsError::new(FsErrorKind::Unsupported, "restore", None))?;
        let kept_is_file = fs.metadata(&kept, Follow::NoFollow)?.kind == FileKind::File;
        match fs.metadata(path, Follow::NoFollow) {
            Ok(current) if current.kind == FileKind::File && kept_is_file => {
                let mut handle = fs.open_in_place(&scope, path)?;
                handle.set_length(0)?;
                blob::stream_copy(fs, &kept, handle.as_mut(), None)?;
                handle.sync(Durability::Full)?;
            }
            Ok(_) => {
                blob::remove_entry(fs, &scope, path)?;
                blob::copy_entry(fs, &scope, &kept, path)?;
                blob::sync_tree(fs, &scope, path)?;
            }
            Err(error) if error.kind == FsErrorKind::NotFound => {
                blob::copy_entry(fs, &scope, &kept, path)?;
                blob::sync_tree(fs, &scope, path)?;
            }
            Err(error) => return Err(error),
        }
        match &target.old_meta {
            Some(meta) => fs.restore_meta(&scope, path, meta).map(|_| ()),
            None => Ok(()),
        }
    }

    /// Restores the target at the position to its state before the operation.
    pub(super) fn restore(&mut self, position: usize) -> FsResult<()> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let unsupported = || FsError::new(FsErrorKind::Unsupported, "restore", None);
        let target = table_at(&self.targets, position)?;
        let index = target.index();
        let blob_path = |role: BlobRole, part: Option<usize>| -> FsResult<AbsPath> {
            let part = part.ok_or_else(unsupported)?;
            table_at(&self.parts, part)?
                .entry
                .blob(BlobId::new(index, role))
        };
        if let Some(dest) = &target.dest {
            if dest.created {
                blob::remove_entry(fs, &scope, &dest.path)?;
            }
            if target.changed && !dest.cross {
                let from = target.fs_path().map_err(|_| unsupported())?;
                fs.rename(&scope, &dest.path, from, RenameMode::NoReplace)?;
                // Durable before the destination name receives its block.
                blob::sync_parents(fs, &scope, &[&dest.path, from])?;
            }
            if dest.moved {
                let blob = blob_path(BlobRole::Destination, dest.part)?;
                fs.rename(&scope, &blob, &dest.path, RenameMode::NoReplace)?;
            }
            if !(target.changed && dest.cross) {
                return Ok(());
            }
        }
        if let Some(snapshot) = &target.snapshot {
            let TargetPath::Provider(key) = &target.spec.path else {
                return Err(unsupported());
            };
            let provider = self.ctx.provider(&key.scheme).ok_or_else(unsupported)?;
            if target.mode() == PreserveMode::None {
                return Err(unsupported());
            }
            return provider.restore(&scope, snapshot);
        }
        let path = target.path.clone().ok_or_else(unsupported)?;
        if target.adopted {
            return self.restore_adopted(position, &path);
        }
        match target.mode() {
            PreserveMode::Exchange | PreserveMode::ReplaceBackup | PreserveMode::Hardlink => {
                let blob = blob_path(BlobRole::Previous, target.part)?;
                fs.rename(&scope, &blob, &path, RenameMode::Replace)
            }
            PreserveMode::Copy if target.record.before.inline.is_some() => {
                self.restore_inline(position, &path)
            }
            PreserveMode::Clone | PreserveMode::Copy if target.copied_on_move => {
                let blob = blob_path(BlobRole::Previous, target.part)?;
                blob::copy_entry(fs, &scope, &blob, &path)?;
                blob::sync_tree(fs, &scope, &path)
            }
            PreserveMode::Clone | PreserveMode::Copy => {
                let blob = blob_path(BlobRole::Previous, target.part)?;
                if target.record.in_place {
                    let mut handle = fs.open_in_place(&scope, &path)?;
                    handle.set_length(0)?;
                    blob::stream_copy(fs, &blob, handle.as_mut(), None)?;
                    handle.sync(Durability::Full)
                } else {
                    fs.rename(&scope, &blob, &path, RenameMode::Replace)?;
                    match &target.old_meta {
                        Some(meta) => fs.restore_meta(&scope, &path, meta).map(|_| ()),
                        None => Ok(()),
                    }
                }
            }
            PreserveMode::Moved => {
                if target.created {
                    blob::remove_entry(fs, &scope, &path)?;
                }
                let blob = blob_path(BlobRole::Previous, target.part)?;
                match fs.rename(&scope, &blob, &path, RenameMode::NoReplace) {
                    Err(error) if error.kind == FsErrorKind::CrossDevice => {
                        blob::copy_entry(fs, &scope, &blob, &path)?;
                        blob::sync_tree(fs, &scope, &path)
                    }
                    other => other,
                }
            }
            PreserveMode::Created => blob::remove_entry(fs, &scope, &path),
            PreserveMode::Meta => {
                let meta = target.old_meta.as_ref().ok_or_else(unsupported)?;
                fs.restore_meta(&scope, &path, meta).map(|_| ())
            }
            PreserveMode::Append if target.created => blob::remove_entry(fs, &scope, &path),
            PreserveMode::Append => {
                fs.truncate(&scope, &path, target.record.before.size.unwrap_or(0))
            }
            // A target that did not exist and is changed without the log of
            // its volume (memory, network or removable volume) needs no copy to
            // be restored: removing the entry the change created undoes it.
            PreserveMode::None if !target.record.before.exists => {
                blob::remove_entry(fs, &scope, &path)
            }
            _ => Err(unsupported()),
        }
    }

    /// Writes the previous content kept in the manifest back over the target:
    /// a new file with the previous metadata is flushed and renamed over it.
    pub(super) fn restore_inline(&self, position: usize, path: &AbsPath) -> FsResult<()> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let target = table_at(&self.targets, position)?;
        let bytes = target.record.before.inline.as_deref().ok_or_else(|| {
            FsError::new(FsErrorKind::Unsupported, "restore", Some(path.as_path()))
        })?;
        let staged = self
            .staged_path(position)
            .map_err(|_| FsError::new(FsErrorKind::InvalidPath, "restore", Some(path.as_path())))?;
        blob::discard(fs, &scope, &staged).ok();
        let mut handle = fs.create_new(&scope, &staged)?;
        manifest::write_all(handle.as_mut(), bytes)?;
        if let Some(meta) = &target.old_meta {
            handle.apply_meta(meta)?;
        }
        handle.sync(Durability::Full)?;
        drop(handle);
        fs.rename(&scope, &staged, path, RenameMode::Replace)
    }

    /// Flushes what [`Self::restore`] changed for one target: the directories
    /// of the target, of its destination and of the blocks moved back, and
    /// the target itself when its metadata or length was restored.
    pub(super) fn flush_restored(&self, position: usize) -> FsResult<()> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let target = table_at(&self.targets, position)?;
        let Some(path) = &target.path else {
            return Ok(());
        };
        let index = target.index();
        let mut changed = vec![path.clone()];
        if let Some(dest) = &target.dest {
            changed.push(dest.path.clone());
            if dest.moved
                && let Some(part) = dest.part
            {
                changed.push(
                    table_at(&self.parts, part)?
                        .entry
                        .blob(BlobId::new(index, BlobRole::Destination))?,
                );
            }
        }
        let mode = target.mode();
        if blob_holding(mode)
            && let Some(part) = target.part
        {
            changed.push(
                table_at(&self.parts, part)?
                    .entry
                    .blob(BlobId::new(index, BlobRole::Previous))?,
            );
        }
        let refs: Vec<&AbsPath> = changed.iter().collect();
        blob::sync_parents(fs, &scope, &refs)?;
        let rewritten = matches!(mode, PreserveMode::Meta | PreserveMode::Append)
            || (matches!(mode, PreserveMode::Clone | PreserveMode::Copy)
                && !target.record.in_place
                && !target.copied_on_move);
        if rewritten && !target.created {
            blob::sync_entry(fs, &scope, path)?;
        }
        Ok(())
    }
}

/// What the log knows of the previous content of a target.
enum KeptHash {
    /// The hash of the kept content.
    Hash(ContentHash),
    /// No content was kept: there is nothing to restore.
    NotKept,
    /// Content was kept but cannot be read.
    Unreadable,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
