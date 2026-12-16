// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::plan
// Responsibility:   Inspection and planning of the targets of the transaction
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl Tx<'_> {
    /// Inspects one declaration and builds its target.
    pub(super) fn inspect(&self, index: TargetIndex, spec: &TargetSpec) -> Result<Target> {
        let fs = self.ctx.fs.as_ref();
        let mut path = None;
        let mut before = BeforeRecord {
            exists: false,
            kind: None,
            size: None,
            mode: None,
            uid: None,
            gid: None,
            modified_ns: None,
            hash: None,
            links: None,
            file_id: None,
            store: PreserveMode::None,
            blob: None,
            meta: None,
            inline: None,
        };
        let mut snapshot = None;
        match &spec.path {
            TargetPath::Fs(declared) => {
                let mut effective = declared.clone();
                let mut meta = match fs.metadata(declared, Follow::NoFollow) {
                    Ok(meta) => Some(meta),
                    Err(error) if error.kind == FsErrorKind::NotFound => None,
                    Err(error) => return Err(target_error(index, error)),
                };
                let follows = writes_content(&spec.action)
                    || matches!(spec.action, TargetAction::ExternalWrite);
                if follows && meta.as_ref().is_some_and(|m| m.kind == FileKind::Symlink) {
                    effective = fs
                        .real_path(declared)
                        .map_err(|error| target_error(index, error))?;
                    meta = Some(
                        fs.metadata(&effective, Follow::NoFollow)
                            .map_err(|error| target_error(index, error))?,
                    );
                }
                if must_exist(&spec.action) && meta.is_none() {
                    return Err(target_error(
                        index,
                        FsError::new(FsErrorKind::NotFound, "preserve", Some(declared.as_path())),
                    ));
                }
                if must_be_absent(&spec.action) && meta.is_some() {
                    return Err(target_error(
                        index,
                        FsError::new(FsErrorKind::Exists, "preserve", Some(declared.as_path())),
                    ));
                }
                if let Some(meta) = &meta {
                    let etag_hash = match &spec.expect {
                        Expect::Etag(etag) if etag.matches(&meta.etag()) => etag.hash,
                        Expect::Hash(hash) => Some(*hash),
                        _ => None,
                    };
                    before = BeforeRecord {
                        exists: true,
                        kind: Some(meta.kind),
                        size: Some(meta.size),
                        mode: Some(meta.mode),
                        uid: meta.uid,
                        gid: meta.gid,
                        modified_ns: Some(meta.modified_ns),
                        hash: etag_hash,
                        links: Some(meta.links),
                        file_id: Some(meta.file_id),
                        ..before
                    };
                }
                path = Some(effective);
            }
            TargetPath::Provider(key) => {
                let provider = self.ctx.provider(&key.scheme).ok_or_else(|| {
                    Error::new(
                        ErrorCode::Unsupported,
                        format!("no writable provider for `{}:`", key.scheme.0),
                    )
                })?;
                let taken = provider
                    .snapshot(key)
                    .map_err(|error| target_error(index, error))?;
                let named = record_path(&spec.path);
                let named = std::path::Path::new(&named);
                if must_be_absent(&spec.action) && taken.existed {
                    return Err(target_error(
                        index,
                        FsError::new(FsErrorKind::Exists, "preserve", Some(named)),
                    ));
                }
                if must_exist(&spec.action) && !taken.existed {
                    return Err(target_error(
                        index,
                        FsError::new(FsErrorKind::NotFound, "preserve", Some(named)),
                    ));
                }
                before.exists = taken.existed;
                snapshot = Some(taken);
            }
        }
        let reproducible = spec.action == TargetAction::Delete
            && before.kind == Some(FileKind::Directory)
            && path.as_ref().is_some_and(|path| {
                nurt_contracts::reproducible::is_reproducible_directory(fs, path)
            });
        let mut target = Target {
            spec: spec.clone(),
            record: TargetRecord {
                index,
                path: match &path {
                    Some(path) => TargetPath::Fs(path.clone()),
                    None => spec.path.clone(),
                },
                action: spec.action.clone(),
                role: TargetRole::Whole,
                before,
                replaced: None,
                after: None,
                in_place: false,
                bytes_held: 0,
                irreversible: None,
                notable: Vec::new(),
            },
            path,
            part: None,
            old_meta: None,
            plan: None,
            snapshot,
            staged: None,
            prefix: None,
            dest: None,
            changed: matches!(spec.action, TargetAction::ExternalWrite),
            created: false,
            copied_on_move: false,
            observed: false,
            restored: false,
            inline: false,
            rescued: None,
            adopted: false,
            attempts: Vec::new(),
            reproducible,
        };
        if let TargetAction::Rename { to, replace } = &spec.action {
            let existing = match fs.metadata(to, Follow::NoFollow) {
                Ok(meta) => Some(meta),
                Err(error) if error.kind == FsErrorKind::NotFound => None,
                Err(error) => return Err(target_error(index, error)),
            };
            if existing.is_some() && !replace {
                return Err(target_error(
                    index,
                    FsError::new(FsErrorKind::Exists, "rename", Some(to.as_path())),
                ));
            }
            let mut record = target.record.clone();
            record.path = TargetPath::Fs(to.clone());
            record.role = TargetRole::Destination;
            record.before = BeforeRecord {
                exists: existing.is_some(),
                kind: existing.as_ref().map(|m| m.kind),
                size: existing.as_ref().map(|m| m.size),
                mode: existing.as_ref().map(|m| m.mode),
                uid: existing.as_ref().and_then(|m| m.uid),
                gid: existing.as_ref().and_then(|m| m.gid),
                modified_ns: existing.as_ref().map(|m| m.modified_ns),
                hash: None,
                links: existing.as_ref().map(|m| m.links),
                file_id: existing.as_ref().map(|m| m.file_id),
                store: PreserveMode::None,
                blob: None,
                meta: None,
                inline: None,
            };
            target.dest = Some(Dest {
                path: to.clone(),
                part: None,
                record,
                cross: false,
                moved: false,
                created: false,
                rescued: None,
                attempts: Vec::new(),
            });
        }
        if target.path.is_some() {
            self.check_expect(&target)?;
        }
        Ok(target)
    }

    /// Chooses the preserve mode of a file system target and asks admission
    /// for the bytes the log would additionally hold.
    pub(super) fn plan_target(
        &mut self,
        position: usize,
        op_size: u64,
    ) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let Some(path) = table_at(&self.targets, position)?.path.clone() else {
            return Ok(());
        };
        // Asked for by the command, not a failure: nothing is kept and no path
        // of the cascade of preservation is tried; the entry records the target
        // as not kept and the target is removed directly.
        let target = table_at(&self.targets, position)?;
        let erased = (self.request.kind.is_erase() && target.spec.action == TargetAction::Delete)
            || target.reproducible;
        let volume = match self.volume_of(position, &path) {
            Ok(volume) => volume,
            Err(_) if erased => {
                table_at_mut(&mut self.targets, position)?
                    .degrade(Irreversible::PreviousContentNotKept);
                return Ok(());
            }
            Err(_) => {
                self.lose(position, Irreversible::TrashError);
                return Ok(());
            }
        };
        let action = table_at(&self.targets, position)?.spec.action.clone();
        if let TargetAction::Rename { to, .. } = &action {
            self.plan_rename(position, &volume, &path, to, op_size)?;
            return Ok(());
        }
        let part = match self.part_for(&volume, Some(&path)) {
            Ok(part) => part,
            Err(Located::Halt) => return Err(Fault::Halt),
            Err(Located::Skip(_)) if erased => {
                table_at_mut(&mut self.targets, position)?
                    .degrade(Irreversible::PreviousContentNotKept);
                return Ok(());
            }
            Err(Located::Skip(reason)) => {
                self.lose(position, reason);
                return Ok(());
            }
        };
        table_at_mut(&mut self.targets, position)?.part = Some(part);
        // The trash of a volume without one lies on another volume: no
        // file is exchanged, linked or cloned across them, the previous
        // content is copied.
        let cross = table_at(&self.parts, part)?.volume.id != volume.id;
        let trash_volume = table_at(&self.parts, part)?.volume.clone();
        if erased {
            table_at_mut(&mut self.targets, position)?
                .degrade(Irreversible::PreviousContentNotKept);
            return Ok(());
        }
        let target = table_at(&self.targets, position)?;
        let before = target.record.before.clone();
        // A pipe, a socket or a device node has no content to keep; a removal
        // moves the node itself into the trash by rename, which keeps it
        // identical, so only a change of its content or metadata is lost.
        if before.kind == Some(FileKind::Special)
            && !matches!(action, TargetAction::Delete | TargetAction::Replace)
        {
            table_at_mut(&mut self.targets, position)?.degrade(Irreversible::SpecialFile);
            return Ok(());
        }
        let (mode, extra) = match (&action, before.exists) {
            (TargetAction::Attributes, _) => (PreserveMode::Meta, 0),
            (TargetAction::Append, true) => (PreserveMode::Append, 0),
            (TargetAction::Delete | TargetAction::Replace, _) => {
                (PreserveMode::Moved, before.size.unwrap_or(0))
            }
            (TargetAction::ExternalWrite, true) if before.kind == Some(FileKind::File) => {
                if self.external_budget_spent() {
                    table_at_mut(&mut self.targets, position)?
                        .degrade(Irreversible::PreviousContentNotKept);
                    return Ok(());
                }
                let mode = if volume.features.reflink && !cross {
                    PreserveMode::Clone
                } else {
                    PreserveMode::Copy
                };
                (mode, before.size.unwrap_or(0))
            }
            (TargetAction::ExternalWrite, true) => {
                table_at_mut(&mut self.targets, position)?
                    .degrade(Irreversible::PreviousContentNotKept);
                return Ok(());
            }
            (TargetAction::Modify | TargetAction::Truncate, true) => {
                if self.keeps_inline(position, &path) {
                    table_at_mut(&mut self.targets, position)?.plan = Some(Plan {
                        exchange: Vec::new(),
                        clone: false,
                        in_place: false,
                    });
                    table_at_mut(&mut self.targets, position)?.inline = true;
                    (PreserveMode::Copy, before.size.unwrap_or(0))
                } else {
                    let plan = if cross {
                        Plan {
                            exchange: Vec::new(),
                            clone: false,
                            in_place: before.links.unwrap_or(1) > 1,
                        }
                    } else {
                        overwrite::plan(
                            ctx.settings.overwrite,
                            &volume.features,
                            before.links.unwrap_or(1),
                        )
                    };
                    let mode = plan.planned_mode();
                    table_at_mut(&mut self.targets, position)?.record.in_place = plan.in_place;
                    table_at_mut(&mut self.targets, position)?.plan = Some(plan);
                    (mode, before.size.unwrap_or(0))
                }
            }
            (_, _) => (PreserveMode::Created, 0),
        };
        let index = table_at(&self.targets, position)?.index();
        let id = BlobId::new(index, BlobRole::Previous);
        let inline = table_at(&self.targets, position)?.inline;
        let record = &mut table_at_mut(&mut self.targets, position)?.record;
        record.before.store = mode;
        if !inline
            && matches!(
                mode,
                PreserveMode::Moved
                    | PreserveMode::Exchange
                    | PreserveMode::ReplaceBackup
                    | PreserveMode::Hardlink
                    | PreserveMode::Clone
                    | PreserveMode::Copy
            )
        {
            record.before.blob = Some(id.content_name());
        }
        if !inline
            && matches!(
                mode,
                PreserveMode::Moved
                    | PreserveMode::Meta
                    | PreserveMode::Exchange
                    | PreserveMode::ReplaceBackup
                    | PreserveMode::Hardlink
                    | PreserveMode::Clone
                    | PreserveMode::Copy
            )
        {
            record.before.meta = Some(id.meta_name());
        }
        if inline {
            self.inline_admission.push((position, extra));
        } else if extra > 0 || mode.is_preserved() && record.before.blob.is_some() {
            self.admit(&[position], &trash_volume, extra, op_size);
        }
        Ok(())
    }

    /// Volume of a target. Entries of one directory share their volume, so the
    /// description of a volume, which reads the mount table, is made once per
    /// directory instead of once per target; directories are described
    /// individually because a directory can be a mount point.
    pub(super) fn volume_of(&mut self, position: usize, path: &AbsPath) -> FsResult<VolumeInfo> {
        let ctx = self.ctx;
        let is_directory =
            table_at(&self.targets, position)?.record.before.kind == Some(FileKind::Directory);
        let Some(parent) = path.parent().filter(|_| !is_directory) else {
            return ctx.fs.volume(path);
        };
        if let Some(volume) = self.volumes.get(&parent) {
            return Ok(volume.clone());
        }
        let volume = ctx.fs.volume(path)?;
        self.volumes.insert(parent, volume.clone());
        Ok(volume)
    }

    /// Whether the previous content of the target is kept in the manifest: a
    /// small regular file with one name and plain metadata, in a `preserve`
    /// call with many targets. The metadata read for the decision is kept for
    /// the metadata transfer to the new file.
    pub(super) fn keeps_inline(&mut self, position: usize, path: &AbsPath) -> bool {
        let Some(target) = self.targets.get(position) else {
            return false;
        };
        let before = &target.record.before;
        let candidate = self.inline_batch
            && target.spec.action == TargetAction::Modify
            && before.kind == Some(FileKind::File)
            && before.links.unwrap_or(1) <= 1
            && before.size.is_some_and(|size| size <= INLINE_MAX_BYTES);
        if !candidate {
            return false;
        }
        match self.ctx.fs.extended_metadata(path, Follow::NoFollow) {
            Ok(meta) if plain_meta(&meta) => match self.targets.get_mut(position) {
                Some(target) => {
                    target.old_meta = Some(meta);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    /// Asks admission once for the inline targets of the running `preserve`
    /// call of each volume, with the bytes they add together.
    pub(super) fn admit_inline(&mut self, op_size: u64) {
        let waiting = std::mem::take(&mut self.inline_admission);
        let mut groups: Vec<(usize, Vec<usize>, u64)> = Vec::new();
        for (position, extra) in waiting {
            let Some(part) = self.targets.get(position).and_then(|target| target.part) else {
                continue;
            };
            match groups.iter_mut().find(|group| group.0 == part) {
                Some(group) => {
                    group.1.push(position);
                    group.2 = group.2.saturating_add(extra);
                }
                None => groups.push((part, vec![position], extra)),
            }
        }
        for (part, positions, extra) in groups {
            let Some(volume) = self.parts.get(part).map(|entry| entry.volume.clone()) else {
                continue;
            };
            self.admit(&positions, &volume, extra, op_size);
        }
    }

    /// Returns whether the budget for the external preservation is spent.
    pub(super) fn external_budget_spent(&mut self) -> bool {
        let Some(budget) = self.request.preserve_budget else {
            return false;
        };
        let now = self.ctx.clock.monotonic();
        let since = *self.external_since.get_or_insert(now);
        now.saturating_sub(since) > budget
    }

    /// Admits the targets at the positions into the volume within the size limits.
    pub(super) fn admit(
        &mut self,
        positions: &[usize],
        volume: &VolumeInfo,
        extra: u64,
        op_size: u64,
    ) {
        let limits = self.ctx.limits.effective(volume);
        let op_size_limit = match limits.max_op_size.value {
            ByteLimit::Bytes(size) => Some(size.bytes()),
            ByteLimit::Unlimited => None,
        };
        let request = AdmissionRequest {
            volume: volume.id.clone(),
            extra,
            op_size,
            bytes_held: 0,
            size_budget: limits.max_size_bytes,
            oversize_keep: limits.oversize.value == Oversize::Keep,
            op_size_limit,
            protected: self.sources(),
        };
        let skipped = match self.ctx.admission.admit(&request) {
            AdmissionDecision::Skip { reason } => Some(reason),
            AdmissionDecision::KeepAfterReclaim { released } => {
                self.note_released(&released, ExpiryReason::Space);
                self.admit_size(volume, extra, op_size, &limits)
            }
            AdmissionDecision::Keep => self.admit_size(volume, extra, op_size, &limits),
        };
        if let Some(reason) = skipped {
            if reason == Irreversible::TooLargeForTrash {
                self.note_oversize(op_size, &limits);
            }
            for &position in positions {
                self.lose(position, reason);
            }
        }
    }

    /// Checks the operation against the size limits of the volume.
    ///
    /// The oldest removable entries are expired for the whole operation once
    /// per volume and transaction; later targets of the volume only check the
    /// limits. A failure to expire entries never fails the operation: the
    /// next expiry pass enforces the budget.
    pub(super) fn admit_size(
        &mut self,
        volume: &VolumeInfo,
        extra: u64,
        op_size: u64,
        limits: &EffectiveRetention,
    ) -> Option<Irreversible> {
        let admission = if self.budgeted.contains(&volume.id) {
            Ok(expiry::budget_admission(&[], extra, op_size, limits))
        } else {
            self.budgeted.push(volume.id.clone());
            expiry::admit_size(
                self.ctx,
                &volume.mount,
                op_size,
                op_size,
                limits,
                &self.sources(),
            )
        };
        if let Ok(BudgetAdmission::Fits { victims }) = &admission {
            self.note_released(victims, ExpiryReason::Size);
        }
        matches!(admission, Ok(BudgetAdmission::TooLarge { .. }))
            .then_some(Irreversible::TooLargeForTrash)
    }

    /// Entries that an undo or a redo restores from: admission must not
    /// release them to make room for the entry of the restore, because the
    /// restore reads their content after it.
    pub(super) fn sources(&self) -> Vec<OpId> {
        self.sources.clone()
    }

    /// Records that this operation released the trash entries of earlier
    /// operations, so that the report names the operations that lost their
    /// undo. The entries are already released when the operation is recorded.
    pub(super) fn note_released(&mut self, ops: &[OpId], reason: ExpiryReason) {
        if ops.is_empty() {
            return;
        }
        let entry = released_entry(ops, reason);
        if let Some(known) = self
            .irreversible
            .iter_mut()
            .find(|known| known.reason == Irreversible::TrashEntriesExpired)
        {
            let count = known
                .count
                .unwrap_or(0)
                .saturating_add(entry.count.unwrap_or(0));
            let detail = format!(
                "{} {}",
                known.detail.as_deref().unwrap_or_default(),
                entry.detail.as_deref().unwrap_or_default()
            );
            known.count = Some(count);
            known.detail = Some(detail.trim().to_owned());
        } else {
            self.irreversible.push(entry);
        }
    }

    /// Adds the oversize notice for an operation of `op_size` bytes under `limits` unless the transaction already holds it.
    pub(super) fn note_oversize(&mut self, op_size: u64, limits: &EffectiveRetention) {
        let notable = expiry::oversize_note(op_size, limits).unwrap_or(LogNotable::TrashOversize {
            size: op_size,
            limit: limits.max_size_bytes.unwrap_or(0),
        });
        if !self.notable.contains(&notable) {
            self.notable.push(notable);
        }
    }

    /// Plans the rename of the target at the position.
    pub(super) fn plan_rename(
        &mut self,
        position: usize,
        volume: &VolumeInfo,
        from: &AbsPath,
        to: &AbsPath,
        op_size: u64,
    ) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let dest_volume = to
            .parent()
            .map_or_else(|| ctx.fs.volume(to), |parent| ctx.fs.volume(&parent))
            .ok();
        // Two mount points of one file system (a bind mount) have the same
        // volume identity, and the system still refuses a rename between them
        // as a move across devices: the mount point decides as well.
        let cross = dest_volume
            .as_ref()
            .is_none_or(|v| v.id != volume.id || v.mount != volume.mount);
        let part = self.part_for(volume, Some(from));
        let index = table_at(&self.targets, position)?.index();
        match part {
            Ok(part) => {
                table_at_mut(&mut self.targets, position)?.part = Some(part);
                let record = &mut table_at_mut(&mut self.targets, position)?.record;
                if cross {
                    let id = BlobId::new(index, BlobRole::Previous);
                    record.role = TargetRole::Source;
                    record.before.store = PreserveMode::Moved;
                    record.before.blob = Some(id.content_name());
                    record.before.meta = Some(id.meta_name());
                } else {
                    record.before.store = PreserveMode::Rename;
                }
            }
            Err(Located::Halt) => return Err(Fault::Halt),
            Err(Located::Skip(reason)) => self.lose(position, reason),
        }
        let dest_part = match (&dest_volume, cross) {
            (Some(dest), true) => self.part_for(dest, Some(to)),
            (_, false) => part,
            (None, true) => Err(Located::Skip(Irreversible::TrashError)),
        };
        let Some(dest) = table_at_mut(&mut self.targets, position)?.dest.as_mut() else {
            return Ok(());
        };
        dest.cross = cross;
        match dest_part {
            Ok(part) => {
                dest.part = Some(part);
                let id = BlobId::new(index, BlobRole::Destination);
                if dest.record.before.exists {
                    dest.record.before.store = PreserveMode::Moved;
                    dest.record.before.blob = Some(id.content_name());
                    dest.record.before.meta = Some(id.meta_name());
                } else {
                    dest.record.before.store = PreserveMode::Created;
                }
            }
            Err(Located::Halt) => return Err(Fault::Halt),
            Err(Located::Skip(reason)) => {
                dest.record.before.store = PreserveMode::None;
                dest.record.irreversible = Some(reason);
            }
        }
        let dest_size = dest.record.before.size.unwrap_or(0);
        let dest_exists = dest.record.before.exists && dest.record.before.store.is_preserved();
        // Admission asks the volume that holds the trash part of the
        // destination, which for a volume without a trash is the volume of
        // the account state.
        let dest_volume = dest
            .part
            .and_then(|part| self.parts.get(part))
            .map(|entry| entry.volume.clone())
            .or(dest_volume);
        if let Some(dest_volume) = dest_volume.filter(|_| dest_exists) {
            let limits = ctx.limits.effective(&dest_volume);
            let request = AdmissionRequest {
                volume: dest_volume.id.clone(),
                extra: dest_size,
                op_size,
                bytes_held: 0,
                size_budget: limits.max_size_bytes,
                oversize_keep: limits.oversize.value == Oversize::Keep,
                op_size_limit: match limits.max_op_size.value {
                    ByteLimit::Bytes(size) => Some(size.bytes()),
                    ByteLimit::Unlimited => None,
                },
                protected: self.sources(),
            };
            if let AdmissionDecision::Skip { reason } = ctx.admission.admit(&request)
                && let Some(dest) = self
                    .targets
                    .get_mut(position)
                    .and_then(|target| target.dest.as_mut())
            {
                dest.record.before.store = PreserveMode::None;
                dest.record.before.blob = None;
                dest.record.irreversible = Some(reason);
            }
        }
        if cross && table_at(&self.targets, position)?.mode() == PreserveMode::Moved {
            let size = table_at(&self.targets, position)?
                .record
                .before
                .size
                .unwrap_or(0);
            let trash_volume = table_at(&self.targets, position)?
                .part
                .and_then(|part| self.parts.get(part))
                .map_or_else(|| volume.clone(), |entry| entry.volume.clone());
            self.admit(&[position], &trash_volume, size, op_size);
        }
        // The prepared manifest names the block of the replaced destination,
        // so that recovery can put it back after a crash at any later step.
        if !cross {
            let replaced = table_at(&self.targets, position)?
                .dest
                .as_ref()
                .filter(|dest| dest.record.before.exists)
                .map(|dest| dest.record.before.clone());
            table_at_mut(&mut self.targets, position)?.record.replaced = replaced;
        }
        Ok(())
    }

    /// Preserves the previous content and metadata of the targets in `range`
    /// (step 4); content moved or exchanged is preserved at apply.
    pub(super) fn preserve_content(
        &mut self,
        range: std::ops::Range<usize>,
    ) -> std::result::Result<bool, Fault> {
        let mut degraded = false;
        for position in range {
            let index = table_at(&self.targets, position)?.index();
            self.ctx.hit(FailPoint::PreserveBefore, Some(index.0))?;
            match self.preserve_one(position) {
                Ok(()) => {}
                Err(Fault::Halt) => return Err(Fault::Halt),
                Err(Fault::Fs(error)) => {
                    degraded = true;
                    let reason = if error.kind == FsErrorKind::NoSpace {
                        Irreversible::NoSpaceForCopy
                    } else {
                        Irreversible::TrashError
                    };
                    self.lose(position, reason);
                    table_at_mut(&mut self.targets, position)?
                        .record
                        .before
                        .meta = None;
                }
            }
            self.ctx.hit(FailPoint::PreserveDurable, Some(index.0))?;
        }
        Ok(degraded)
    }

    /// Preserves the previous content of the target at `position` by the strategy chosen for it: it writes the snapshot, reads the inline content into the manifest, or moves, clones or copies the file into the entry, and does nothing for an adopted target.
    ///
    /// # Errors
    ///
    /// Returns a fault when the content cannot be written, read or moved, when it exceeds the inline limit or when a fail point halts the run.
    pub(super) fn preserve_one(&mut self, position: usize) -> std::result::Result<(), Fault> {
        let target = table_at(&self.targets, position)?;
        if target.adopted {
            // The cascade of preservation paths already keeps the content.
            return Ok(());
        }
        if target.snapshot.is_some() {
            return self.preserve_snapshot(position);
        }
        let (Some(path), Some(part)) = (target.path.clone(), target.part) else {
            return Ok(());
        };
        if target.inline {
            return self.preserve_inline(position, &path);
        }
        self.preserve_file(position, &path, part)
    }

    /// Writes the snapshot of the target at `position` as the previous content of its entry.
    ///
    /// # Errors
    ///
    /// Returns a fault when the snapshot cannot be encoded or written or when a fail point halts the run.
    pub(super) fn preserve_snapshot(&mut self, position: usize) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.log_scope();
        let target = table_at(&self.targets, position)?;
        let index = target.index();
        let (Some(snapshot), Some(part)) = (target.snapshot.clone(), target.part) else {
            return Ok(());
        };
        let entry = table_at(&self.parts, part)?.entry.clone();
        let id = BlobId::new(index, BlobRole::Previous);
        let bytes = serde_json::to_vec(&snapshot)
            .map_err(|_| FsError::new(FsErrorKind::Io, "encode_snapshot", None))?;
        manifest::write_atomic(fs, &scope, &entry.tmp()?, &entry.blob(id)?, &bytes)?;
        ctx.hit(FailPoint::PreserveMoved, Some(index.0))?;
        table_at_mut(&mut self.targets, position)?
            .record
            .before
            .blob = Some(id.content_name());
        Ok(())
    }

    /// Reads the previous content of the target at `position` from `path` into its manifest.
    /// A previous content that changed since the target was inspected fails the expected state
    /// check of the change, so it is recorded as read.
    ///
    /// # Errors
    ///
    /// Returns a fault when the content cannot be read, when it exceeds the inline limit or when a fail point halts the run.
    pub(super) fn preserve_inline(
        &mut self,
        position: usize,
        path: &AbsPath,
    ) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let index = table_at(&self.targets, position)?.index();
        let mut bytes = Vec::new();
        fs.open_read(path)?
            .take(INLINE_MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| FsError::new(FsErrorKind::Io, "read", Some(path.as_path())))?;
        if bytes.len() as u64 > INLINE_MAX_BYTES {
            return Err(FsError::new(FsErrorKind::Io, "inline_size", Some(path.as_path())).into());
        }
        ctx.hit(FailPoint::PreserveMoved, Some(index.0))?;
        let record = &mut table_at_mut(&mut self.targets, position)?.record;
        record.bytes_held = bytes.len() as u64;
        record.before.inline = Some(bytes);
        Ok(())
    }

    /// Preserves the previous content of the target at `position`, held in the entry of the part
    /// `part`: it writes the metadata, copies the file first when the strategy asks for it and
    /// hashes the prefix of a file that is appended to.
    ///
    /// # Errors
    ///
    /// Returns a fault when the metadata or the content cannot be written or read.
    pub(super) fn preserve_file(
        &mut self,
        position: usize,
        path: &AbsPath,
        part: usize,
    ) -> std::result::Result<(), Fault> {
        let mode = table_at(&self.targets, position)?.mode();
        self.write_previous_meta(position, path, part)?;
        let copies_first = match (&table_at(&self.targets, position)?.plan, mode) {
            (Some(plan), _) => plan.copies_first(),
            (None, PreserveMode::Clone | PreserveMode::Copy) => true,
            _ => false,
        };
        if copies_first && mode.is_preserved() {
            self.copy_before_change(position, path, part, mode)?;
        }
        if mode == PreserveMode::Append {
            self.hash_appended_prefix(position, path)?;
        }
        Ok(())
    }

    /// Writes the extended metadata of the target at `position` and, when its destination is
    /// moved aside, the metadata of the destination, into the entries of their parts.
    ///
    /// # Errors
    ///
    /// Returns a fault when the metadata cannot be read or written.
    pub(super) fn write_previous_meta(
        &mut self,
        position: usize,
        path: &AbsPath,
        part: usize,
    ) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.log_scope();
        let target = table_at(&self.targets, position)?;
        let index = target.index();
        let entry = table_at(&self.parts, part)?.entry.clone();
        let id = BlobId::new(index, BlobRole::Previous);
        if target.record.before.meta.is_some() {
            let meta = fs.extended_metadata(path, Follow::NoFollow)?;
            blob::write_meta(fs, &scope, &entry.tmp()?, &entry.blob_meta(id)?, &meta)?;
            table_at_mut(&mut self.targets, position)?.old_meta = Some(meta);
        }
        if let Some(dest) = &table_at(&self.targets, position)?.dest
            && dest.record.before.store == PreserveMode::Moved
            && let Some(dest_part) = dest.part
        {
            let dest_entry = table_at(&self.parts, dest_part)?.entry.clone();
            let dest_id = BlobId::new(index, BlobRole::Destination);
            let meta = fs.extended_metadata(&dest.path, Follow::NoFollow)?;
            blob::write_meta(
                fs,
                &scope,
                &dest_entry.tmp()?,
                &dest_entry.blob_meta(dest_id)?,
                &meta,
            )?;
        }
        Ok(())
    }

    /// Copies or clones the file at `path` of the target at `position` into the entry of the
    /// part `part`, before the change, and records the way it was kept.
    ///
    /// # Errors
    ///
    /// Returns a fault when the copy fails or when a fail point halts the run.
    pub(super) fn copy_before_change(
        &mut self,
        position: usize,
        path: &AbsPath,
        part: usize,
        mode: PreserveMode,
    ) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.log_scope();
        let index = table_at(&self.targets, position)?.index();
        let entry = table_at(&self.parts, part)?.entry.clone();
        let id = BlobId::new(index, BlobRole::Previous);
        let allow_clone = mode == PreserveMode::Clone;
        let used = blob::preserve_copy(
            fs,
            &scope,
            path,
            &entry.tmp()?,
            &entry.blob(id)?,
            allow_clone,
        )?;
        ctx.hit(FailPoint::PreserveMoved, Some(index.0))?;
        let size = table_at(&self.targets, position)?
            .record
            .before
            .size
            .unwrap_or(0);
        let record = &mut table_at_mut(&mut self.targets, position)?.record;
        record.before.store = used;
        record.bytes_held = size;
        Ok(())
    }

    /// Hashes the content of the file at `path` that the target at `position` appends to, and
    /// keeps the running hash for the check of the prefix; nothing is done when the hash of the
    /// content is known already.
    ///
    /// # Errors
    ///
    /// Returns a fault when the file cannot be read.
    pub(super) fn hash_appended_prefix(
        &mut self,
        position: usize,
        path: &AbsPath,
    ) -> std::result::Result<(), Fault> {
        let fs = self.ctx.fs.as_ref();
        let before = &table_at(&self.targets, position)?.record.before;
        if before.hash.is_some() {
            return Ok(());
        }
        let mut hasher = Sha256::new();
        let mut reader = fs.open_read(path)?;
        let mut buffer = vec![0_u8; blob::COPY_BUFFER];
        loop {
            let read = std::io::Read::read(&mut reader, &mut buffer)
                .map_err(|_| FsError::new(FsErrorKind::Io, "read", Some(path.as_path())))?;
            if read == 0 {
                break;
            }
            hasher.update(buffer.get(..read).unwrap_or_default());
        }
        table_at_mut(&mut self.targets, position)?
            .record
            .before
            .hash = Some(ContentHash(hasher.clone().finalize().into()));
        table_at_mut(&mut self.targets, position)?.prefix = Some(hasher);
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
