// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::write
// Responsibility:   Writing of the content of a target and its metadata
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl Tx<'_> {
    /// Gives a symbolic link that an undo or redo created the modification
    /// time recorded with the state it brings back; a new link would carry the
    /// time of its creation.
    pub(super) fn restore_link_time(&self, index: TargetIndex, path: &AbsPath) -> FsResult<()> {
        let fs = self.ctx.fs.as_ref();
        let recorded = usize::try_from(index.0)
            .ok()
            .and_then(|position| self.link.recorded.get(position))
            .and_then(|recorded| recorded.modified_ns);
        let Some(modified_ns) = recorded else {
            return Ok(());
        };
        if fs.metadata(path, Follow::NoFollow)?.kind != FileKind::Symlink {
            return Ok(());
        }
        let timed = MetaChange {
            modified_ns: Some(modified_ns),
            ..MetaChange::default()
        };
        // A system that cannot set the time of a link keeps the time of the
        // creation.
        fs.set_meta(&self.scope(), path, &timed).ok();
        Ok(())
    }

    /// Writes new content (step 5): into a staged file next to the target,
    /// which is then switched in. When the volume has no room for the staged
    /// file of an existing target and the new content makes the file no
    /// larger, the content is written into the file itself instead (see
    /// [`Tx::write_without_room`]).
    pub(super) fn write(&mut self, position: usize, content: Content) -> Result<Applied> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let index = table_at(&self.targets, position)?.index();
        let path = table_at(&self.targets, position)?.fs_path()?.clone();
        let replacing = table_at(&self.targets, position)?.spec.action == TargetAction::Replace;
        let existed = table_at(&self.targets, position)?.record.before.exists && !replacing;
        let staged = self.staged_path(position)?;
        let as_target = |error: FsError| target_error(index, error);
        let copied = match &content {
            Content::Copy { source, .. } => fs.extended_metadata(source, Follow::NoFollow).ok(),
            _ => None,
        };
        let Staging {
            handle,
            hasher,
            hashed,
            restore_mode,
        } = match self.stage_content(position, &content, &staged) {
            Ok(staging) => staging,
            Err(error) => return self.write_without_room(position, &content, error),
        };
        self.step(FailPoint::StageWritten, index)?;
        let (complete, deferred, recorded_state) =
            self.seal_staged(position, handle, (&staged, restore_mode), copied.as_ref())?;
        self.step(FailPoint::StageSynced, index)?;
        let hash = if hashed {
            ContentHash(hasher.finalize().into())
        } else {
            fs.content_hash(&staged).map_err(as_target)?
        };
        if !(replacing && table_at(&self.targets, position)?.changed) {
            self.check_expect(table_at(&self.targets, position)?)?;
        }
        if existed {
            self.switch_existing(
                position,
                (&path, &staged),
                (complete, deferred),
                recorded_state.as_ref(),
            )?;
        } else {
            self.switch_in_new(position, (&path, &staged), replacing)?;
        }
        table_at_mut(&mut self.targets, position)?.changed = true;
        self.step(FailPoint::ApplySwitched, index)?;
        if deferred {
            self.unsynced.file(path.clone());
            if let Some(parent) = path.parent() {
                self.unsynced.dir(parent);
            }
        } else if let Some(parent) = path.parent() {
            fs.sync_dir(&scope, &parent).map_err(as_target)?;
        }
        self.finish(position, Some(hash))
    }

    /// Applies the metadata of the staged file of `position` on its handle,
    /// flushes it unless the flush is left to the end of the transaction, and
    /// closes the handle. Returns whether the metadata was transferred
    /// completely, whether the flush is deferred, and the metadata that an undo
    /// or a redo brings back, when the target has some. Fails with the error of
    /// the target.
    fn seal_staged(
        &self,
        position: usize,
        mut handle: Box<dyn WriteHandle>,
        (staged, restore_mode): (&AbsPath, Option<u32>),
        copied: Option<&ExtendedMeta>,
    ) -> Result<(bool, bool, Option<ExtendedMeta>)> {
        let target = table_at(&self.targets, position)?;
        let index = target.index();
        let replacing = target.spec.action == TargetAction::Replace;
        let existed = target.record.before.exists && !replacing;
        let previous = target.old_meta.as_ref().filter(|_| existed);
        let as_target = |error: FsError| target_error(index, error);
        let mut writable = true;
        let mut recorded_state: Option<ExtendedMeta> = None;
        let complete = match self
            .staged_metadata(index, previous, (staged, restore_mode), copied)
            .map_err(as_target)?
        {
            Some(meta) => {
                writable = meta.basic.mode & ACCOUNT_WRITE != 0;
                let done = handle.apply_meta(&meta).map_err(as_target)?.is_complete();
                if self.has_recorded_meta(index) {
                    recorded_state = Some(meta);
                }
                done
            }
            None => true,
        };
        // In a transaction with many targets the flush of the new content and
        // of the directories is left to one flush before the commit; a file
        // that cannot be reopened for writing is flushed through its handle.
        let deferred = writable && self.batched();
        if !deferred {
            handle.sync(Durability::Full).map_err(as_target)?;
        }
        Ok((complete, deferred, recorded_state))
    }

    /// Switches the staged file of a target that did not exist into place: the
    /// rename does not replace a file that appeared meanwhile (`E_STALE`), and
    /// the record of the target notes that the log created it. Fails with the
    /// error of the target.
    fn switch_in_new(
        &mut self,
        position: usize,
        (path, staged): (&AbsPath, &AbsPath),
        replacing: bool,
    ) -> Result<()> {
        let index = table_at(&self.targets, position)?.index();
        let scope = self.scope();
        match self
            .ctx
            .fs
            .rename(&scope, staged, path, RenameMode::NoReplace)
        {
            Ok(()) => {}
            Err(error) if error.kind == FsErrorKind::Exists => return Err(stale(path)),
            Err(error) => return Err(target_error(index, error)),
        }
        table_at_mut(&mut self.targets, position)?.staged = None;
        table_at_mut(&mut self.targets, position)?.created = true;
        if !replacing {
            table_at_mut(&mut self.targets, position)?
                .record
                .before
                .store = match table_at(&self.targets, position)?.mode() {
                PreserveMode::None => PreserveMode::None,
                _ => PreserveMode::Created,
            };
        }
        Ok(())
    }

    /// Creates the staged file of `position` and fills it with `content`.
    pub(super) fn stage_content(
        &mut self,
        position: usize,
        content: &Content,
        staged: &AbsPath,
    ) -> Result<Staging> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let index = table_at(&self.targets, position)?.index();
        let path = table_at(&self.targets, position)?.fs_path()?.clone();
        let replacing = table_at(&self.targets, position)?.spec.action == TargetAction::Replace;
        let existed = table_at(&self.targets, position)?.record.before.exists && !replacing;
        let as_target = |error: FsError| target_error(index, error);
        if !matches!(content, Content::Staged) {
            // Registered before the file exists, so that a failure at any later
            // step lets the rollback remove it.
            table_at_mut(&mut self.targets, position)?.staged = Some(staged.clone());
        }
        let (mut handle, restore_mode, cloned) =
            self.open_for_content(position, content, staged, existed)?;
        table_at_mut(&mut self.targets, position)?.staged = Some(staged.clone());
        let mut hasher = Sha256::new();
        let hashed =
            write_staged_content(fs, handle.as_mut(), content, (&path, cloned), &mut hasher)
                .map_err(as_target)?;
        Ok(Staging {
            handle,
            hasher,
            hashed,
            restore_mode,
        })
    }

    /// Opens the staged file of `position` for `content`: the staged file that
    /// the caller filled, a copy of the source, a copy of the existing file for
    /// a change of a part of it, or a new file. Returns the handle, the
    /// permission bits that refused writing and are set again before the file
    /// is switched in, and whether the file already holds the previous content.
    /// Fails with the error of the target, and with a misuse error when no
    /// staged file was opened for `Content::Staged`.
    fn open_for_content(
        &self,
        position: usize,
        content: &Content,
        staged: &AbsPath,
        existed: bool,
    ) -> Result<(Box<dyn WriteHandle>, Option<u32>, bool)> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let target = table_at(&self.targets, position)?;
        let path = target.fs_path()?.clone();
        let as_target = |error: FsError| target_error(target.index(), error);
        match content {
            Content::Staged => {
                if target.staged.as_ref() != Some(staged) {
                    return Err(misuse("no staged file was opened for the target"));
                }
                let (handle, restore) =
                    staging::open_staged(fs, &scope, staged).map_err(as_target)?;
                Ok((handle, restore, false))
            }
            Content::Copy { source, clone } => {
                blob::discard(fs, &scope, staged).ok();
                staging::copy_into_staged(fs, &scope, source, staged, *clone).map_err(as_target)?;
                let (handle, restore) =
                    staging::open_staged(fs, &scope, staged).map_err(as_target)?;
                Ok((handle, restore, true))
            }
            Content::At { .. } | Content::Length(_) if existed => {
                blob::discard(fs, &scope, staged).ok();
                fs.copy_file(&scope, &path, staged).map_err(as_target)?;
                let (handle, restore) =
                    staging::open_staged(fs, &scope, staged).map_err(as_target)?;
                Ok((handle, restore, true))
            }
            _ => {
                blob::discard(fs, &scope, staged).ok();
                let handle = fs.create_new(&scope, staged).map_err(as_target)?;
                Ok((handle, None, false))
            }
        }
    }

    /// Handles the failure to stage `content`. A lack of room for the staged
    /// file on the volume of an existing target does not refuse a change that
    /// needs no more room than the file already has: the content is written
    /// into the file itself, after the previous content was kept (see
    /// [`Tx::write_in_place`]). This is the last step of the cascade, for the
    /// space of the target itself; the space of the log never refuses an
    /// operation. A change that makes the file larger than the room allows,
    /// and every other failure, is returned as the error of the operation.
    pub(super) fn write_without_room(
        &mut self,
        position: usize,
        content: &Content,
        error: Error,
    ) -> Result<Applied> {
        if error.code() != ErrorCode::NoSpace || !self.fits_in_place(position, content) {
            return Err(error);
        }
        self.discard_staged(position);
        self.write_in_place(position, content)
    }

    /// Removes the staged file of `position`, which is incomplete.
    pub(super) fn discard_staged(&mut self, position: usize) {
        if let Some(staged) = self
            .targets
            .get_mut(position)
            .and_then(|target| target.staged.take())
        {
            blob::discard(self.ctx.fs.as_ref(), &self.scope(), &staged).ok();
        }
    }

    /// Whether `content` can be written into the existing regular file of
    /// `position` without the file growing, so that no room is needed.
    pub(super) fn fits_in_place(&self, position: usize, content: &Content) -> bool {
        let Some(target) = self.targets.get(position) else {
            return false;
        };
        if !target.record.before.exists
            || target.spec.action == TargetAction::Replace
            || target.record.before.kind != Some(FileKind::File)
        {
            return false;
        }
        let Ok(path) = target.fs_path() else {
            return false;
        };
        let fs = self.ctx.fs.as_ref();
        let room = match fs.metadata(path, Follow::NoFollow) {
            Ok(meta) if meta.kind == FileKind::File => meta.size,
            _ => return false,
        };
        let length = |bytes: &[u8]| u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        match content {
            Content::Bytes(bytes) => length(bytes) <= room,
            Content::At { offset, bytes } => offset.saturating_add(length(bytes)) <= room,
            Content::Length(size) => *size <= room,
            Content::Copy { source, .. } => fs
                .metadata(source, Follow::Follow)
                .is_ok_and(|meta| meta.kind == FileKind::File && meta.size <= room),
            Content::Staged => false,
        }
    }

    /// Writes `content` into the existing file of `position` itself. The
    /// previous content is kept first, at the first place that accepts it:
    /// the copy in the log when the plan kept the previous file by
    /// exchange of names, otherwise the cascade of preservation paths. A
    /// content that the cascade cannot keep leaves the target irreversible
    /// with the complete alert, and the operation runs.
    pub(super) fn write_in_place(&mut self, position: usize, content: &Content) -> Result<Applied> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.scope();
        let index = table_at(&self.targets, position)?.index();
        let path = table_at(&self.targets, position)?.fs_path()?.clone();
        let as_target = |error: FsError| target_error(index, error);
        self.check_expect(table_at(&self.targets, position)?)?;
        if let Some(blob_path) = self.previous_blob(position)
            && fs.metadata(&blob_path, Follow::NoFollow).is_err()
        {
            self.copy_previous(position, &path, &blob_path);
        }
        // A rollback of a write that stopped half way restores the content
        // into the file itself, as no room for a copy next to it is known.
        table_at_mut(&mut self.targets, position)?.record.in_place = true;
        let mut handle = fs.open_in_place(&scope, &path).map_err(as_target)?;
        table_at_mut(&mut self.targets, position)?.changed = true;
        overwrite_in_place(fs, handle.as_mut(), content).map_err(as_target)?;
        handle.sync(Durability::Full).map_err(as_target)?;
        drop(handle);
        let target = table_at_mut(&mut self.targets, position)?;
        if target.record.before.links.unwrap_or(1) > 1 {
            let notable = LogNotable::HardlinkSetPreserved {
                path: target.record.path.clone(),
            };
            target.record.notable.push(notable);
        }
        let hash = fs.content_hash(&path).map_err(as_target)?;
        self.step(FailPoint::ApplySwitched, index)?;
        self.finish(position, Some(hash))
    }

    /// Path of the blob that keeps the previous content of the target in the
    /// trash, when the trash keeps it.
    pub(super) fn previous_blob(&self, position: usize) -> Option<AbsPath> {
        let target = self.targets.get(position)?;
        match (target.part, &target.record.before.blob) {
            (Some(part), Some(_)) if !target.adopted => self
                .parts
                .get(part)?
                .entry
                .blob(BlobId::new(target.index(), BlobRole::Previous))
                .ok(),
            _ => None,
        }
    }

    /// Copies the previous content of the target at `path` into the trash
    /// as the blob `blob_path`, when the plan did not keep the previous file
    /// itself. A copy that fails loses the previous content: the target is
    /// marked irreversible and the cascade of preservation paths keeps the
    /// content at the first place that accepts it.
    pub(super) fn copy_previous(&mut self, position: usize, path: &AbsPath, blob_path: &AbsPath) {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let part = self
            .targets
            .get(position)
            .and_then(|target| target.part)
            .unwrap_or(0);
        let tmp = self
            .parts
            .get(part)
            .map_or_else(|| Err(inconsistent()), |entry| entry.entry.tmp());
        let plan_clone = self
            .targets
            .get(position)
            .and_then(|target| target.plan.as_ref())
            .is_some_and(|plan| plan.clone);
        let copied =
            tmp.and_then(|tmp| blob::preserve_copy(fs, &scope, path, &tmp, blob_path, plan_clone));
        match copied {
            Ok(mode) => {
                if let Some(target) = self.targets.get_mut(position) {
                    let size = target.record.before.size.unwrap_or(0);
                    target.record.before.store = mode;
                    target.record.bytes_held = size;
                }
            }
            Err(error) => {
                let reason = if error.kind == FsErrorKind::NoSpace {
                    Irreversible::NoSpaceForCopy
                } else {
                    Irreversible::TrashError
                };
                self.lose(position, reason);
            }
        }
    }

    /// Whether the transaction has so many targets that the flushes of its
    /// changes are made together.
    pub(super) fn batched(&self) -> bool {
        self.targets.len() >= BATCH_MIN_TARGETS
    }

    /// Flushes the new content and the directories changed since the last
    /// flush, in one call, so that they are durable before the entry is
    /// committed.
    pub(super) fn flush_unsynced(&mut self) -> Result<()> {
        if self.unsynced.is_empty() {
            return Ok(());
        }
        let unsynced = std::mem::take(&mut self.unsynced);
        self.ctx
            .fs
            .sync_paths(&self.scope(), &unsynced.files, &unsynced.dirs)
            .map_err(Error::from)
    }

    /// Metadata the new content of a target receives before it is switched
    /// in.
    ///
    /// An undo or redo applies the metadata recorded with the state it brings
    /// back, also to a file that does not exist any more, so that the file is
    /// never visible with other permissions. Any other change transfers the
    /// metadata of the previous file `previous`, except the modification
    /// time, which is the time of the write. The content of a copy takes the
    /// times of the file it was copied from, `copied`; a new file takes all
    /// its metadata, so that a copy keeps times, permissions and attributes.
    pub(super) fn metadata_for(
        &self,
        index: TargetIndex,
        previous: Option<&ExtendedMeta>,
        written: &AbsPath,
        copied: Option<&ExtendedMeta>,
    ) -> FsResult<Option<ExtendedMeta>> {
        let fs = self.ctx.fs.as_ref();
        let recorded = usize::try_from(index.0)
            .ok()
            .and_then(|position| self.link.recorded.get(position));
        let kept = recorded
            .and_then(|recorded| recorded.inline.as_deref().cloned())
            .or_else(|| {
                recorded
                    .and_then(|recorded| recorded.blob.as_ref())
                    .and_then(|blob| manifest::read_meta(fs, blob).ok())
            });
        if kept.is_some() {
            return Ok(kept);
        }
        let Some(previous) = previous else {
            return Ok(copied.cloned());
        };
        let current = match copied {
            Some(source) => source.basic.clone(),
            None => fs.metadata(written, Follow::NoFollow)?,
        };
        let mut meta = nurt_fs::transfer::for_content_change(previous, &current);
        if let Some(modified_ns) = recorded.and_then(|recorded| recorded.modified_ns) {
            meta.basic.modified_ns = modified_ns;
        }
        Ok(Some(meta))
    }

    /// Metadata to apply to the staged file `written` before it is switched in,
    /// as [`Tx::metadata_for`] decides. A staged file whose permission bits were
    /// made writable to be reopened (`restore_mode`) gets its own bits back,
    /// when no other metadata sets them, so that the file is never switched in
    /// writable.
    pub(super) fn staged_metadata(
        &self,
        index: TargetIndex,
        previous: Option<&ExtendedMeta>,
        (written, restore_mode): (&AbsPath, Option<u32>),
        copied: Option<&ExtendedMeta>,
    ) -> FsResult<Option<ExtendedMeta>> {
        let meta = self.metadata_for(index, previous, written, copied)?;
        match (meta, restore_mode) {
            (None, Some(mode)) => {
                let mut own = self.ctx.fs.extended_metadata(written, Follow::NoFollow)?;
                own.basic.mode = mode;
                Ok(Some(own))
            }
            (meta, _) => Ok(meta),
        }
    }

    /// Passes the fail point for the target.
    pub(super) fn step(&mut self, point: FailPoint, index: TargetIndex) -> Result<()> {
        match self.ctx.hit(point, Some(index.0)) {
            Ok(()) => Ok(()),
            Err(Fault::Halt) => Err(self.halt()),
            Err(Fault::Fs(error)) => Err(target_error(index, error)),
        }
    }

    /// Switches new content over an existing file, keeping the previous
    /// file in the log when the plan allows it.
    ///
    /// `recorded` is the metadata that an undo or a redo brings back with the
    /// content. A write into the existing file, which the file system could
    /// not avoid, keeps the metadata of that file, so the recorded permission
    /// bits and times are applied to it after the copy.
    pub(super) fn switch_existing(
        &mut self,
        position: usize,
        (path, staged): (&AbsPath, &AbsPath),
        (complete, deferred): (bool, bool),
        recorded: Option<&ExtendedMeta>,
    ) -> Result<()> {
        let fs = self.ctx.fs.as_ref();
        let index = table_at(&self.targets, position)?.index();
        let blob_path = self.previous_blob(position);
        if let Some(blob_path) = &blob_path {
            let variants = match (&table_at(&self.targets, position)?.plan, complete) {
                (Some(plan), true) => plan.exchange.clone(),
                _ => Vec::new(),
            };
            let kept =
                self.exchange_variants(position, variants, (path, staged, blob_path), deferred)?;
            if kept == Exchanged::Done {
                return Ok(());
            }
            if fs.metadata(blob_path, Follow::NoFollow).is_err() {
                self.copy_previous(position, path, blob_path);
            }
        }
        let in_place = table_at(&self.targets, position)?.record.in_place || !complete;
        if in_place {
            self.copy_over_existing(position, index, (path, staged), recorded)?;
        } else {
            let scope = self.scope();
            fs.rename(&scope, staged, path, RenameMode::Replace)
                .map_err(|error| target_error(index, error))?;
        }
        table_at_mut(&mut self.targets, position)?.staged = None;
        Ok(())
    }

    /// Tries the variants of the exchange of `staged` with `path` in order, keeping the previous
    /// file at `blob_path`: the first one that works ends the switch (`Done`); when none does, or
    /// when the staged file cannot carry the security of the target, the content goes into the
    /// existing file (`Fallback`).
    pub(super) fn exchange_variants(
        &mut self,
        position: usize,
        variants: Vec<Exchange>,
        (path, staged, blob_path): (&AbsPath, &AbsPath, &AbsPath),
        deferred: bool,
    ) -> Result<Exchanged> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        for variant in variants {
            match overwrite::switch(fs, &scope, variant, path, staged, blob_path) {
                Ok(()) => {
                    return self.keep_switched(
                        position,
                        variant,
                        (path, staged, blob_path),
                        deferred,
                    );
                }
                Err(Switch::Before(_)) => {}
                Err(Switch::Exchanged(_)) => {
                    if fs.exchange(&scope, staged, path).is_err() {
                        self.degrade_unstaged(position)?;
                        return Ok(Exchanged::Done);
                    }
                }
            }
        }
        Ok(Exchanged::Fallback)
    }

    /// Finishes a switch by the `variant` that worked: it reverts the switch of the variant
    /// `Backup` when the staged file did not keep the security of the target, and otherwise
    /// records how the previous content is held and flushes the directory of the blobs.
    pub(super) fn keep_switched(
        &mut self,
        position: usize,
        variant: Exchange,
        (path, staged, blob_path): (&AbsPath, &AbsPath, &AbsPath),
        deferred: bool,
    ) -> Result<Exchanged> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        if variant == Exchange::Backup && !self.security_kept(position, path) {
            if overwrite::revert(fs, &scope, path, staged, blob_path).is_ok() {
                // The staged file cannot carry the account, ACL
                // or streams of the target, so the new content
                // goes into the existing file after the copy.
                table_at_mut(&mut self.targets, position)?.record.in_place = true;
                return Ok(Exchanged::Fallback);
            }
            self.degrade_unstaged(position)?;
            return Ok(Exchanged::Done);
        }
        let size = table_at(&self.targets, position)?
            .record
            .before
            .size
            .unwrap_or(0);
        let record = &mut table_at_mut(&mut self.targets, position)?.record;
        record.before.store = variant.mode();
        record.bytes_held = size;
        record.in_place = false;
        table_at_mut(&mut self.targets, position)?.staged = None;
        // `switch` flushes the link of the hard-link variant
        // itself, before the target changes.
        if variant != Exchange::Link
            && let Ok(blobs) = table_at(
                &self.parts,
                table_at(&self.targets, position)?.part.unwrap_or(0),
            )?
            .entry
            .blobs()
        {
            if deferred {
                self.unsynced.dir(blobs);
            } else if fs.sync_dir(&scope, &blobs).is_err() {
                table_at_mut(&mut self.targets, position)?
                    .record
                    .irreversible = Some(Irreversible::TrashError);
            }
        }
        Ok(Exchanged::Done)
    }

    /// Marks the previous content of the target at `position` as lost to the trash and drops
    /// its staged file.
    pub(super) fn degrade_unstaged(&mut self, position: usize) -> Result<()> {
        table_at_mut(&mut self.targets, position)?.degrade(Irreversible::TrashError);
        table_at_mut(&mut self.targets, position)?.staged = None;
        Ok(())
    }

    /// Writes the staged file into the existing file at `path` of the target at `position`: the
    /// modification time of the staged file is kept, the recorded metadata is applied, and a
    /// file with more than one hard link is noted.
    pub(super) fn copy_over_existing(
        &mut self,
        position: usize,
        index: TargetIndex,
        (path, staged): (&AbsPath, &AbsPath),
        recorded: Option<&ExtendedMeta>,
    ) -> Result<()> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        // The staged file carries the modification time the new content
        // must have; writing into the existing file would replace it with
        // the time of the write.
        let modified_ns = fs
            .metadata(staged, Follow::NoFollow)
            .map_err(|error| target_error(index, error))?
            .modified_ns;
        let mut handle = fs
            .open_in_place(&scope, path)
            .map_err(|error| target_error(index, error))?;
        handle
            .set_length(0)
            .and_then(|()| blob::stream_copy(fs, staged, handle.as_mut(), None).map(|_| ()))
            .map_err(|error| target_error(index, error))?;
        if let Some(meta) = recorded {
            handle
                .apply_meta(meta)
                .map_err(|error| target_error(index, error))?;
        }
        handle
            .sync(Durability::Full)
            .map_err(|error| target_error(index, error))?;
        drop(handle);
        let timed = MetaChange {
            modified_ns: Some(modified_ns),
            ..MetaChange::default()
        };
        fs.set_meta(&scope, path, &timed)
            .map_err(|error| target_error(index, error))?;
        fs.remove_file(&scope, staged)
            .map_err(|error| target_error(index, error))?;
        table_at_mut(&mut self.targets, position)?.record.in_place = true;
        if table_at(&self.targets, position)?
            .record
            .before
            .links
            .unwrap_or(1)
            > 1
        {
            let notable = LogNotable::HardlinkSetPreserved {
                path: table_at(&self.targets, position)?.record.path.clone(),
            };
            table_at_mut(&mut self.targets, position)?
                .record
                .notable
                .push(notable);
        }
        Ok(())
    }

    /// Whether an undo or a redo recorded the metadata of the state that the
    /// target is brought back to.
    pub(super) fn has_recorded_meta(&self, index: TargetIndex) -> bool {
        usize::try_from(index.0)
            .ok()
            .and_then(|position| self.link.recorded.get(position))
            .is_some_and(|recorded| recorded.inline.is_some() || recorded.blob.is_some())
    }

    /// Whether the file at `path` still has the security attributes (account, ACL, streams) that
    /// the target at `position` recorded before the switch; false when nothing was recorded or
    /// the metadata of the file cannot be read.
    pub(super) fn security_kept(&self, position: usize, path: &AbsPath) -> bool {
        let Some(target) = self.targets.get(position) else {
            return false;
        };
        match (
            &target.old_meta,
            self.ctx.fs.extended_metadata(path, Follow::NoFollow),
        ) {
            (Some(before), Ok(after)) => overwrite::security_kept(before, &after),
            _ => false,
        }
    }

    /// Appends the bytes to the target at the position.
    pub(super) fn append(&mut self, position: usize, bytes: &[u8]) -> Result<Applied> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let index = table_at(&self.targets, position)?.index();
        let path = table_at(&self.targets, position)?.fs_path()?.clone();
        self.check_expect(table_at(&self.targets, position)?)?;
        let as_target = |error: FsError| target_error(index, error);
        let mut handle = if table_at(&self.targets, position)?.record.before.exists {
            fs.open_in_place(&scope, &path).map_err(as_target)?
        } else {
            fs.create_new(&scope, &path).map_err(as_target)?
        };
        table_at_mut(&mut self.targets, position)?.changed = true;
        table_at_mut(&mut self.targets, position)?.created =
            !table_at(&self.targets, position)?.record.before.exists;
        let length_before = handle
            .seek(SeekFrom::End(0))
            .map_err(|_| as_target(FsError::new(FsErrorKind::Io, "seek", None)))?;
        manifest::write_all(handle.as_mut(), bytes).map_err(as_target)?;
        handle.sync(Durability::Full).map_err(as_target)?;
        drop(handle);
        if table_at(&self.targets, position)?.created {
            blob::sync_parents(fs, &scope, &[&path]).map_err(as_target)?;
        }
        self.step(FailPoint::ApplySwitched, index)?;
        // A device, a pipe or a socket keeps no content that could be read
        // back and hashed (`/dev/null` answers a read with `ENXIO` here); its
        // append is irreversible, so the state after it has no hash.
        if table_at(&self.targets, position)?.record.before.kind == Some(FileKind::Special) {
            return self.finish(position, None);
        }
        // The hash of the content seen at preserve time extends to the new
        // content only while no earlier append of the transaction grew the
        // file in between.
        let prefix_current =
            table_at(&self.targets, position)?.record.before.size == Some(length_before);
        let hash = match table_at(&self.targets, position)?
            .prefix
            .clone()
            .filter(|_| prefix_current)
        {
            Some(mut prefix) => {
                prefix.update(bytes);
                ContentHash(prefix.finalize().into())
            }
            None if !table_at(&self.targets, position)?.record.before.exists => {
                manifest::hash_bytes(bytes)
            }
            None => fs.content_hash(&path).map_err(as_target)?,
        };
        self.finish(position, Some(hash))
    }

    /// Removes the target at `position` by moving it into the trash, syncs the parent directory and returns the state after the change.
    ///
    /// # Errors
    ///
    /// Returns an error when the expected state does not hold or when moving or syncing fails.
    pub(super) fn remove(&mut self, position: usize) -> Result<Applied> {
        let index = table_at(&self.targets, position)?.index();
        let path = table_at(&self.targets, position)?.fs_path()?.clone();
        self.check_expect(table_at(&self.targets, position)?)?;
        self.move_into_log(position, &path)?;
        self.step(FailPoint::ApplySwitched, index)?;
        if let Some(parent) = path.parent() {
            self.ctx
                .fs
                .sync_dir(&self.scope(), &parent)
                .map_err(|error| target_error(index, error))?;
        }
        self.finish(position, None)
    }

    /// Moves the entry at `path` into the trash as the previous content of
    /// the target, by rename or, across layers, by copy. A target the log
    /// was not asked to keep, or cannot hold for lack of space, is removed
    /// without preservation; any other failure of the log fails the
    /// operation with the entry still in place.
    pub(super) fn move_into_log(&mut self, position: usize, path: &AbsPath) -> Result<()> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.scope();
        let index = table_at(&self.targets, position)?.index();
        let entry = table_at(&self.targets, position)?
            .part
            .and_then(|part| self.parts.get(part))
            .map(|part_entry| part_entry.entry.clone());
        let id = BlobId::new(index, BlobRole::Previous);
        if table_at(&self.targets, position)?.mode() == PreserveMode::Moved
            && let Some(entry) = entry
        {
            let blob_path = entry.blob(id).map_err(|error| target_error(index, error))?;
            match fs.rename(&scope, path, &blob_path, RenameMode::NoReplace) {
                Ok(()) => {
                    table_at_mut(&mut self.targets, position)?.changed = true;
                    self.account_moved(position);
                    // The directory of the target is flushed by the caller.
                    if blob::sync_parents(fs, &self.log_scope(), &[&blob_path]).is_err() {
                        table_at_mut(&mut self.targets, position)?
                            .record
                            .irreversible = Some(Irreversible::TrashError);
                    }
                    return Ok(());
                }
                Err(error) if error.kind == FsErrorKind::CrossDevice => {
                    self.copy_across_devices(position, path, &entry, &blob_path)?;
                }
                // The log has no room even for the name of the entry: the
                // content is kept by the cascade and the operation runs.
                Err(error) if error.kind == FsErrorKind::NoSpace => {
                    self.lose(position, Irreversible::NoSpaceForCopy);
                }
                Err(error) => return Err(log_kept_nothing(index, error)),
            }
        } else if table_at(&self.targets, position)?.mode() == PreserveMode::Moved {
            return Err(log_kept_nothing(
                index,
                FsError::new(FsErrorKind::Io, "log", None),
            ));
        }
        blob::remove_entry(fs, &scope, path).map_err(|error| target_error(index, error))?;
        table_at_mut(&mut self.targets, position)?.changed = true;
        Ok(())
    }

    /// Copies the entry at `path` of the target at `position` into the trash at `blob_path`
    /// through the temporary directory of `entry`, because the log lies on another volume, and
    /// records the copy. A copy that fails is removed; the content is then lost for a special
    /// file or for lack of space, and any other failure fails the operation.
    pub(super) fn copy_across_devices(
        &mut self,
        position: usize,
        path: &AbsPath,
        entry: &EntryLayout,
        blob_path: &AbsPath,
    ) -> Result<()> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let index = table_at(&self.targets, position)?.index();
        let id = BlobId::new(index, BlobRole::Previous);
        let copied = entry.tmp().and_then(|tmp| {
            let temp = tmp.join_name(&format!("{id}.blob"))?;
            blob::copy_entry(fs, &scope, path, &temp)?;
            blob::sync_tree(fs, &scope, &temp)?;
            fs.rename(&scope, &temp, blob_path, RenameMode::NoReplace)?;
            blob::sync_parents(fs, &scope, &[&temp, blob_path])
        });
        match copied {
            Ok(()) => {
                let size = table_at(&self.targets, position)?
                    .record
                    .before
                    .size
                    .unwrap_or(0);
                let target = table_at_mut(&mut self.targets, position)?;
                target.record.before.store = PreserveMode::Copy;
                target.record.bytes_held = size;
                target.copied_on_move = true;
                target.record.notable.push(LogNotable::CrossDeviceCopy {
                    path: target.record.path.clone(),
                });
                Ok(())
            }
            Err(error) => {
                entry
                    .tmp()
                    .and_then(|tmp| {
                        blob::remove_entry(fs, &scope, &tmp.join_name(&format!("{id}.blob"))?)
                    })
                    .ok();
                self.copy_failed(position, index, error)
            }
        }
    }

    /// Handles the failure of the copy of the target at `position` into the trash: the content is
    /// lost for a special file that cannot be copied to another volume and for lack of space; any
    /// other failure fails the operation with the entry still in place.
    pub(super) fn copy_failed(
        &mut self,
        position: usize,
        index: TargetIndex,
        error: FsError,
    ) -> Result<()> {
        let special =
            table_at(&self.targets, position)?.record.before.kind == Some(FileKind::Special);
        if error.kind == FsErrorKind::Unsupported && special {
            // A node cannot be copied to another volume.
            self.lose(position, Irreversible::SpecialFile);
        } else if error.kind == FsErrorKind::NoSpace {
            self.lose(position, Irreversible::NoSpaceForCopy);
        } else {
            return Err(log_kept_nothing(index, error));
        }
        Ok(())
    }

    /// Counts the bytes that moving the target at `position` holds and notes shared data when the file has other links.
    pub(super) fn account_moved(&mut self, position: usize) {
        let Some(target) = self.targets.get_mut(position) else {
            return;
        };
        let before = &target.record.before;
        let shared = before.kind == Some(FileKind::File) && before.links.unwrap_or(1) > 1;
        let mut held = HeldBytes::default();
        target.record.bytes_held = held.count(
            PreserveMode::Moved,
            before.size.unwrap_or(0),
            before.file_id,
            shared,
        );
        if shared {
            target.record.notable.push(LogNotable::SharedData {
                path: target.record.path.clone(),
            });
        }
    }

    /// Renames the target at `position` to its destination, by a copy and a move into the trash across volumes, and returns the state after the change.
    ///
    /// # Errors
    ///
    /// Returns an error when the expected state does not hold, when the rename has no destination or when a file operation fails.
    pub(super) fn rename(&mut self, position: usize) -> Result<Applied> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.scope();
        let index = table_at(&self.targets, position)?.index();
        let from = table_at(&self.targets, position)?.fs_path()?.clone();
        self.check_expect(table_at(&self.targets, position)?)?;
        let Some(dest) = table_at(&self.targets, position)?.dest.as_ref() else {
            return Err(misuse("the rename has no destination"));
        };
        let to = dest.path.clone();
        let cross = dest.cross;
        let as_target = |error: FsError| target_error(index, error);
        self.displace_destination(position)?;
        if cross {
            blob::copy_entry(fs, &scope, &from, &to).map_err(as_target)?;
            if let Some(dest) = table_at_mut(&mut self.targets, position)?.dest.as_mut() {
                dest.created = true;
            }
            blob::sync_tree(fs, &scope, &to).map_err(as_target)?;
            if let Some(dest) = table_at_mut(&mut self.targets, position)?.dest.as_mut() {
                dest.created = true;
                dest.record.after = Some(AfterRecord {
                    exists: true,
                    ..AfterRecord::default()
                });
            }
            self.move_into_log(position, &from)?;
        } else {
            fs.rename(&scope, &from, &to, RenameMode::NoReplace)
                .map_err(as_target)?;
            table_at_mut(&mut self.targets, position)?.changed = true;
        }
        self.step(FailPoint::ApplySwitched, index)?;
        for dir in [from.parent(), to.parent()].into_iter().flatten() {
            fs.sync_dir(&scope, &dir).map_err(as_target)?;
        }
        let after = after_record(ctx, &to, None).map_err(as_target)?;
        let state = after.to_state();
        if cross {
            // A move across volumes has one record per volume, each with its
            // own address: the source is free after the move and the entry is
            // found at the destination. `undo` checks each address against
            // the state of its own record.
            if let Some(dest) = table_at_mut(&mut self.targets, position)?.dest.as_mut() {
                dest.record.after = Some(after);
            }
            table_at_mut(&mut self.targets, position)?.record.after = Some(AfterRecord::default());
        } else {
            table_at_mut(&mut self.targets, position)?.record.after = Some(after);
        }
        Ok(Applied {
            index,
            after: state,
        })
    }

    /// Whether an earlier target of the transaction moved the entry at `path`
    /// away after the destination was declared, so that nothing is left to
    /// displace.
    pub(super) fn vacated(&self, position: usize, path: &AbsPath) -> bool {
        let moved_away = self
            .targets
            .iter()
            .take(position)
            .any(|earlier| earlier.changed && earlier.path.as_ref() == Some(path));
        moved_away
            && matches!(
                self.ctx.fs.metadata(path, Follow::NoFollow),
                Err(error) if error.kind == FsErrorKind::NotFound
            )
    }

    /// Drops the preservation planned for a destination that was vacated.
    pub(super) fn forget_destination(&mut self, position: usize) {
        let Some(target) = self.targets.get_mut(position) else {
            return;
        };
        if let Some(dest) = target.dest.as_mut() {
            dest.record.before.exists = false;
            dest.record.before.store = PreserveMode::Created;
            dest.record.before.blob = None;
            dest.record.before.meta = None;
            dest.record.irreversible = None;
        }
        target.record.replaced = None;
    }

    /// Moves the destination of the rename at `position` out of the way: into the entry when it is kept, by a copy across volumes, or removed when it was vacated or is not kept.
    ///
    /// # Errors
    ///
    /// Returns an error when the destination cannot be moved or removed, or when it should be kept but cannot be and has no rescue.
    pub(super) fn displace_destination(&mut self, position: usize) -> Result<()> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let index = table_at(&self.targets, position)?.index();
        let Some(dest) = table_at(&self.targets, position)?.dest.as_ref() else {
            return Ok(());
        };
        if !dest.record.before.exists {
            return Ok(());
        }
        let path = dest.path.clone();
        if self.vacated(position, &path) {
            self.forget_destination(position);
            return Ok(());
        }
        let (blob_path, tmp_dir) = self.destination_places(position, index)?;
        if blob_path.is_none() {
            self.rescue_dest(position);
        }
        // A destination that the log should keep is never removed: when
        // it cannot be moved into the entry, the operation fails and is
        // rolled back with the destination in place. Only a destination on a
        // volume without an active log is replaced without preservation.
        let (moved, copied) = match &blob_path {
            Some(blob_path) => {
                self.move_destination(position, index, (&path, blob_path), tmp_dir)?
            }
            None => (false, false),
        };
        // Both directories of the move are flushed before the destination
        // name is reused; otherwise a crash can persist the rename over the
        // destination without the move and lose the previous destination.
        let durable = match &blob_path {
            Some(blob_path) if moved => {
                blob::sync_parents(fs, &self.log_scope(), &[&path, blob_path]).is_ok()
            }
            _ => {
                blob::remove_entry(fs, &scope, &path)
                    .map_err(|error| target_error(index, error))?;
                true
            }
        };
        self.record_displaced(position, (moved, copied), durable)
    }

    /// The path of the blob that holds the destination of the rename at `position` in the log
    /// and the temporary directory of its entry; the blob is absent when the destination is
    /// not kept by moving it.
    pub(super) fn destination_places(
        &self,
        position: usize,
        index: TargetIndex,
    ) -> Result<(Option<AbsPath>, Option<AbsPath>)> {
        let Some(dest) = table_at(&self.targets, position)?.dest.as_ref() else {
            return Ok((None, None));
        };
        let blob_path = dest
            .part
            .filter(|_| dest.record.before.store == PreserveMode::Moved)
            .and_then(|part| self.parts.get(part))
            .and_then(|part_entry| {
                part_entry
                    .entry
                    .blob(BlobId::new(index, BlobRole::Destination))
                    .ok()
            });
        let tmp_dir = dest
            .part
            .and_then(|part| self.parts.get(part))
            .and_then(|part_entry| part_entry.entry.tmp().ok());
        Ok((blob_path, tmp_dir))
    }

    /// Moves the destination `path` into the trash at `blob_path`: by a rename, or by a copy when
    /// the log lies on another volume. Returns whether it was moved and whether it was copied. A
    /// log without room keeps the destination by the cascade of preservation paths.
    ///
    /// # Errors
    ///
    /// Returns an error when the destination cannot be moved for any other reason.
    pub(super) fn move_destination(
        &mut self,
        position: usize,
        index: TargetIndex,
        (path, blob_path): (&AbsPath, &AbsPath),
        tmp_dir: Option<AbsPath>,
    ) -> Result<(bool, bool)> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        match fs.rename(&scope, path, blob_path, RenameMode::NoReplace) {
            Ok(()) => Ok((true, false)),
            // The trash of a volume without one lies on another volume:
            // the destination is copied into the entry and then removed.
            Err(error) if error.kind == FsErrorKind::CrossDevice => {
                self.copy_destination(position, index, (path, blob_path), tmp_dir)
            }
            // The log has no room even for the name of the entry: the
            // destination is kept by the cascade and replaced.
            Err(error) if error.kind == FsErrorKind::NoSpace => {
                self.destination_lacks_room(position)?;
                Ok((false, false))
            }
            Err(error) => Err(target_error(index, error)),
        }
    }

    /// Copies the destination `path` into the trash at `blob_path` through the directory
    /// `tmp_dir` and removes it. Returns that it was moved and copied, or that it was not when the
    /// log has no room.
    ///
    /// # Errors
    ///
    /// Returns an error when the copy or the removal fails for any other reason.
    pub(super) fn copy_destination(
        &mut self,
        position: usize,
        index: TargetIndex,
        (path, blob_path): (&AbsPath, &AbsPath),
        tmp_dir: Option<AbsPath>,
    ) -> Result<(bool, bool)> {
        let fs = self.ctx.fs.as_ref();
        let scope = self.scope();
        let kept = tmp_dir
            .ok_or_else(|| FsError::new(FsErrorKind::Io, "trash", Some(blob_path.as_path())));
        let kept = kept.and_then(|dir| {
            let name = blob_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("destination");
            let temp = dir.join_name(name)?;
            blob::copy_entry(fs, &scope, path, &temp)?;
            blob::sync_tree(fs, &scope, &temp)?;
            fs.rename(&scope, &temp, blob_path, RenameMode::NoReplace)?;
            blob::sync_parents(fs, &scope, &[&temp, blob_path])
        });
        match kept {
            Ok(()) => {
                blob::remove_entry(fs, &scope, path).map_err(|error| target_error(index, error))?;
                Ok((true, true))
            }
            Err(error) if error.kind == FsErrorKind::NoSpace => {
                self.destination_lacks_room(position)?;
                Ok((false, false))
            }
            Err(error) => Err(target_error(index, error)),
        }
    }

    /// Notes that the log has no room for the destination of the rename at `position` and gives
    /// it to the cascade of preservation paths.
    pub(super) fn destination_lacks_room(&mut self, position: usize) -> Result<()> {
        if let Some(dest) = table_at_mut(&mut self.targets, position)?.dest.as_mut() {
            dest.record.irreversible = Some(Irreversible::NoSpaceForCopy);
        }
        self.rescue_dest(position);
        Ok(())
    }

    /// Records how the destination of the rename at `position` was displaced: moved, and copied
    /// or not, or not kept; `durable` tells whether the directories of the move were flushed.
    pub(super) fn record_displaced(
        &mut self,
        position: usize,
        (moved, copied): (bool, bool),
        durable: bool,
    ) -> Result<()> {
        if let Some(dest) = table_at_mut(&mut self.targets, position)?.dest.as_mut() {
            if moved {
                dest.moved = true;
                if copied {
                    dest.record.before.store = PreserveMode::Copy;
                }
                dest.record.bytes_held = dest.record.before.size.unwrap_or(0);
                if !durable {
                    dest.record.irreversible = Some(Irreversible::TrashError);
                }
            } else {
                dest.record.before.store = PreserveMode::None;
                dest.record.before.blob = None;
                dest.record
                    .irreversible
                    .get_or_insert(Irreversible::TrashError);
            }
            if !dest.cross {
                let mut replaced = dest.record.before.clone();
                if !moved {
                    replaced.store = PreserveMode::None;
                }
                table_at_mut(&mut self.targets, position)?.record.replaced = Some(replaced);
            }
        }
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
