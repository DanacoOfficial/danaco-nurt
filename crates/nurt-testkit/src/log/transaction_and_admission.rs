// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-testkit::log::transaction_and_admission
// Responsibility:   Test implementations of the mutation transaction and of the admission of operations of the log.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl NoopTx<'_> {
    /// Returns the file system of the log that the transaction changes.
    pub(super) fn fs(&self) -> &dyn FsWrite {
        self.log.fs.as_ref()
    }

    /// Returns the transaction scope of the operation of this transaction.
    pub(super) fn scope(&self) -> TxScope {
        NoopLog::scope_for(self.op)
    }

    /// Checks that the transaction is still open.
    pub(super) fn ensure_open(&self) -> Result<()> {
        if self.rolled_back {
            Err(Error::new(
                ErrorCode::RolledBack,
                "the transaction was rolled back after an earlier failure",
            ))
        } else {
            Ok(())
        }
    }

    /// Removes the staged files of the transaction.
    pub(super) fn remove_staged(&mut self) {
        let scope = self.scope();
        let staged: Vec<AbsPath> = self
            .targets
            .iter_mut()
            .filter_map(|target| target.staged.take())
            .collect();
        for path in staged {
            let _ignored = self.fs().remove_file(&scope, &path);
        }
    }

    /// Restores the changed targets in reverse order; returns the restored
    /// and the not restored targets in declaration order.
    pub(super) fn restore_changed(&self) -> (Vec<TargetPath>, Vec<TargetPath>) {
        let mut restored = Vec::new();
        let mut failed = Vec::new();
        for target in self.targets.iter().rev().filter(|target| target.changed) {
            let path = target.spec.path.clone();
            if self
                .log
                .restore_target(self.op, &path, target.mode, &target.images)
            {
                restored.push(path);
            } else {
                failed.push(path);
            }
        }
        restored.reverse();
        failed.reverse();
        (restored, failed)
    }

    /// Rolls the transaction back once; returns the restored and the not
    /// restored targets.
    pub(super) fn roll_back(
        &mut self,
        reason: Option<RollbackReason>,
    ) -> (Vec<TargetPath>, Vec<TargetPath>) {
        self.remove_staged();
        if self.rolled_back {
            let register = self.log.register();
            return register
                .transactions
                .get(self.tx)
                .map(|record| (record.restored.clone(), record.not_restored.clone()))
                .unwrap_or_default();
        }
        self.rolled_back = true;
        let (restored, failed) = self.restore_changed();
        self.log.record(LogCall::Rollback {
            op: self.op,
            reason,
        });
        let op = self.op;
        let (kept_restored, kept_failed) = (restored.clone(), failed.clone());
        self.log.update(self.tx, |record| {
            record.op = op;
            record.state = TxState::RolledBack;
            record.reason = reason;
            record.restored = kept_restored;
            record.not_restored = kept_failed;
        });
        (restored, failed)
    }

    /// Restores the targets declared since `mark`, newest first, and forgets
    /// them, so that the transaction stays usable; returns the targets that
    /// could not be restored.
    pub(super) fn restore_since(&mut self, mark: usize) -> Vec<TargetPath> {
        let mut failed = Vec::new();
        for target in self
            .targets
            .iter()
            .skip(mark)
            .rev()
            .filter(|target| target.changed)
        {
            let path = target.spec.path.clone();
            if !self
                .log
                .restore_target(self.op, &path, target.mode, &target.images)
            {
                failed.push(path);
            }
        }
        self.targets.truncate(mark);
        failed.reverse();
        failed
    }

    /// Handles a failed call: removes the staged files when the transaction is already rolled back and otherwise restores the changes made since the last savepoint or all of them, and returns `error`, or a rollback error when restoring failed on a log that keeps content.
    pub(super) fn fail(&mut self, error: Error) -> Error {
        if self.rolled_back {
            self.remove_staged();
            return error;
        }
        if let Some(mark) = self.savepoints.last().copied() {
            let failed = self.restore_since(mark);
            return if self.log.keep && !failed.is_empty() {
                rollback_failed(Some(error.code()), &failed)
            } else {
                error
            };
        }
        let (_, failed) = self.roll_back(None);
        if self.log.keep && !failed.is_empty() {
            rollback_failed(Some(error.code()), &failed)
        } else {
            error
        }
    }

    /// Fails the transaction because of misuse.
    pub(super) fn misuse(&mut self, what: &str) -> Error {
        self.fail(Error::new(
            ErrorCode::StageFailed,
            format!("log protocol misuse: {what}"),
        ))
    }

    /// Returns the metadata of the path, if it exists.
    pub(super) fn meta(&self, path: &AbsPath) -> Result<Option<FileMeta>> {
        match self.fs().metadata(path, Follow::NoFollow) {
            Ok(meta) => Ok(Some(meta)),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(None),
            Err(error) => Err(convert(error)),
        }
    }

    /// Observes the state of the path after the change.
    pub(super) fn observe(&self, path: &AbsPath) -> Result<AfterState> {
        let Some(meta) = self.meta(path)? else {
            return Ok(AfterState::default());
        };
        let hash = if meta.kind == FileKind::File {
            Some(self.fs().content_hash(path).map_err(convert)?)
        } else {
            None
        };
        Ok(AfterState {
            exists: true,
            kind: Some(meta.kind),
            size: Some(meta.size),
            hash,
            mode: Some(meta.mode),
            meta: Some(meta),
        })
    }

    /// Checks the expectation of the target against the path.
    pub(super) fn check_expect(&self, path: &AbsPath, expect: &Expect) -> Result<()> {
        let matches = match expect {
            Expect::Unchecked => true,
            Expect::Absent => self.meta(path)?.is_none(),
            Expect::Etag(tag) => match self.fs().etag(path, Follow::NoFollow) {
                Ok(current) => {
                    current.matches(tag)
                        && match tag.hash {
                            Some(expected) => {
                                self.fs().content_hash(path).map_err(convert)? == expected
                            }
                            None => true,
                        }
                }
                Err(error) if error.kind == FsErrorKind::NotFound => false,
                Err(error) => return Err(convert(error)),
            },
            Expect::Hash(hash) => match self.fs().content_hash(path) {
                Ok(current) => &current == hash,
                Err(error) if error.kind == FsErrorKind::NotFound => false,
                Err(error) => return Err(convert(error)),
            },
        };
        if matches { Ok(()) } else { Err(stale(path)) }
    }

    /// Returns the reason why the previous content of a target is not kept: it is not kept by this log, or the log is inactive.
    pub(super) fn not_kept(&self) -> Irreversible {
        if self.log.keep || self.request.kind.is_erase() {
            Irreversible::PreviousContentNotKept
        } else {
            Irreversible::TrashInactive
        }
    }

    /// Index of the declared target `declared` of an external change.
    ///
    /// # Errors
    ///
    /// Returns an error when the target was not declared as an external write.
    fn declared_external_index(&mut self, declared: TargetIndex) -> Result<usize> {
        let index = usize::try_from(declared.0).unwrap_or(usize::MAX);
        let external = self
            .targets
            .get(index)
            .is_some_and(|target| target.spec.action == TargetAction::ExternalWrite);
        if !external {
            return Err(self.misuse("external change of a target not declared as external_write"));
        }
        Ok(index)
    }

    /// Declares the target of an external `change` that no earlier call declared, allocating the operation when it has none yet, and returns the index of the target.
    fn declare_undeclared_external(&mut self, change: &ExternalChange) -> usize {
        if self.op.is_none() {
            self.op = Some(self.log.allocate());
        }
        let path = TargetPath::Fs(change.path.clone());
        let op = self.op;
        let declared = path.clone();
        self.log.update(self.tx, |record| {
            record.op = op;
            record.preserved.push(declared);
        });
        self.targets.push(Target {
            spec: TargetSpec {
                path,
                action: TargetAction::ExternalWrite,
                expect: Expect::Unchecked,
                size_hint: None,
            },
            before: BeforeState::default(),
            after: None,
            changed: false,
            staged: None,
            undeclared: true,
            mode: PreserveMode::None,
            reason: Some(Irreversible::PreviousContentNotKept),
            images: Vec::new(),
        });
        self.targets.len() - 1
    }

    /// Declares the target `spec` that is not a path of the file system: nothing of it is observed or kept.
    fn declare_outside_file_system(&self, spec: &TargetSpec) -> Target {
        Target {
            spec: spec.clone(),
            before: BeforeState::default(),
            after: None,
            changed: false,
            staged: None,
            undeclared: false,
            mode: PreserveMode::None,
            reason: Some(self.not_kept()),
            images: Vec::new(),
        }
    }

    /// Captures the images of the path of the target `spec` (and of the destination of a rename) that a rollback restores; none when the log keeps nothing or the content is erased.
    ///
    /// # Errors
    ///
    /// Returns an error when the state of a path cannot be captured.
    fn capture_images(
        &self,
        spec: &TargetSpec,
        path: &AbsPath,
    ) -> Result<Vec<(AbsPath, PreImage)>> {
        let mut images = Vec::new();
        let erased = self.request.kind.is_erase() && matches!(spec.action, TargetAction::Delete);
        if self.log.keep && !erased {
            images.push((
                path.clone(),
                PreImage::capture(self.fs(), path).map_err(convert)?,
            ));
            if let TargetAction::Rename { to, .. } = &spec.action {
                images.push((
                    to.clone(),
                    PreImage::capture(self.fs(), to).map_err(convert)?,
                ));
            }
        }
        Ok(images)
    }

    /// Declares the target `spec`: checks that its existence suits the action and that its expectation holds, observes its state, captures the images that a rollback needs and returns the target with the volume it lies on.
    ///
    /// # Errors
    ///
    /// Returns an error when a target to create already exists, a target to change does not exist, the expectation does not hold or the state of the target cannot be read.
    pub(super) fn declare(&self, spec: &TargetSpec) -> Result<(Target, Option<VolumeId>)> {
        let TargetPath::Fs(path) = &spec.path else {
            return Ok((self.declare_outside_file_system(spec), None));
        };
        let meta = self.meta(path)?;
        check_existence(&spec.action, path, meta.is_some())?;
        self.check_expect(path, &spec.expect)?;
        let observed = self.observe(path)?;
        let before = BeforeState {
            exists: observed.exists,
            kind: observed.kind,
            size: observed.size,
            hash: observed.hash,
            mode: observed.mode,
        };
        let images = self.capture_images(spec, path)?;
        let mode = kept_mode(&spec.action, &images);
        let reason = if mode.is_preserved() {
            None
        } else {
            Some(self.not_kept())
        };
        let volume = self.fs().volume(path).ok().map(|info| info.id);
        let target = Target {
            spec: spec.clone(),
            before,
            after: None,
            changed: false,
            staged: None,
            undeclared: false,
            mode,
            reason,
            images,
        };
        Ok((target, volume))
    }

    /// Writes the content to the path.
    pub(super) fn write_content(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        bytes: &[u8],
    ) -> Result<()> {
        let fs = self.fs();
        let parent = path.parent().ok_or_else(|| {
            fs_error_to_error(&FsError::new(
                FsErrorKind::InvalidPath,
                "write",
                Some(path.as_path()),
            ))
        })?;
        let hint = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let previous = match fs.extended_metadata(path, Follow::NoFollow) {
            Ok(meta) if meta.basic.kind == FileKind::File => Some(meta),
            Ok(_) => None,
            Err(error) if error.kind == FsErrorKind::NotFound => None,
            Err(error) => return Err(convert(error)),
        };
        let mut handle = fs.create_temp_in(scope, &parent, &hint).map_err(convert)?;
        let staged = handle.path().clone();
        handle
            .write_all(bytes)
            .map_err(|error| io_error_to_error(&error, path))?;
        if let Some(meta) = &previous {
            // The new content is dated by its write; the rest of the
            // metadata of the previous file is transferred.
            let written = fs.metadata(&staged, Follow::NoFollow).map_err(convert)?;
            let mut wanted = meta.clone();
            wanted.basic.modified_ns = written.modified_ns;
            wanted.basic.accessed_ns = written.accessed_ns;
            handle.apply_meta(&wanted).map_err(convert)?;
        }
        handle.sync(Durability::Full).map_err(convert)?;
        drop(handle);
        fs.rename(scope, &staged, path, RenameMode::Replace)
            .map_err(convert)
    }

    /// Gives content copied or moved from a file the times of that file, as
    /// the log does for a copy and for a move across volumes; the
    /// permission bits follow when the content went to a new file.
    pub(super) fn take_over(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        origin: &FileMeta,
        with_mode: bool,
    ) -> Result<()> {
        let change = MetaChange {
            mode: with_mode.then_some(origin.mode & PERMISSION_BITS),
            modified_ns: Some(origin.modified_ns),
            accessed_ns: origin.accessed_ns,
            ..MetaChange::default()
        };
        self.fs().set_meta(scope, path, &change).map_err(convert)
    }

    /// Reads the whole content of the path.
    pub(super) fn read_all(&self, path: &AbsPath) -> Result<Vec<u8>> {
        let mut handle = self.fs().open_read(path).map_err(convert)?;
        let mut bytes = Vec::new();
        handle
            .read_to_end(&mut bytes)
            .map_err(|error| io_error_to_error(&error, path))?;
        Ok(bytes)
    }

    /// Writes the content to the path in place.
    pub(super) fn write_in_place(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        at: SeekFrom,
        bytes: &[u8],
    ) -> Result<()> {
        let fs = self.fs();
        let mut handle: Box<dyn WriteHandle> = match fs.open_in_place(scope, path) {
            Ok(handle) => handle,
            Err(error) if error.kind == FsErrorKind::NotFound => {
                fs.create_new(scope, path).map_err(convert)?
            }
            Err(error) => return Err(convert(error)),
        };
        handle
            .seek(at)
            .and_then(|_| handle.write_all(bytes))
            .map_err(|error| io_error_to_error(&error, path))?;
        handle.sync(Durability::Full).map_err(convert)
    }

    /// Renames the path.
    pub(super) fn rename(
        &self,
        scope: &TxScope,
        from: &AbsPath,
        to: &AbsPath,
        replace: bool,
    ) -> Result<()> {
        let fs = self.fs();
        let mode = if replace {
            RenameMode::Replace
        } else {
            RenameMode::NoReplace
        };
        match fs.rename(scope, from, to, mode) {
            Err(error) if error.kind == FsErrorKind::CrossDevice => {
                let is_file = self
                    .meta(from)?
                    .is_some_and(|meta| meta.kind == FileKind::File);
                if !is_file {
                    return Err(convert(error));
                }
                if !replace && self.meta(to)?.is_some() {
                    return Err(fs_error_to_error(&FsError::new(
                        FsErrorKind::Exists,
                        "rename",
                        Some(to.as_path()),
                    )));
                }
                let bytes = self.read_all(from)?;
                let origin = fs.metadata(from, Follow::NoFollow).map_err(convert)?;
                self.write_content(scope, to, &bytes)?;
                self.take_over(scope, to, &origin, true)?;
                fs.remove_file(scope, from).map_err(convert)
            }
            other => other.map_err(convert),
        }
    }

    /// Commits the staged file of the target `index` over `path`, with the
    /// metadata of the file it replaces.
    ///
    /// # Errors
    ///
    /// Returns an error when the target has no staged file or the file system operation fails.
    pub(super) fn commit_staged(&mut self, index: usize, path: &AbsPath) -> Result<()> {
        let scope = self.scope();
        let log = self.log;
        let fs = log.fs.as_ref();
        let Some(staged) = self
            .targets
            .get_mut(index)
            .and_then(|target| target.staged.take())
        else {
            return Err(self.misuse("commit_staged without a staged file"));
        };
        if let Ok(previous) = fs.extended_metadata(path, Follow::NoFollow)
            && previous.basic.kind == FileKind::File
        {
            let mut handle = fs.open_in_place(&scope, &staged).map_err(convert)?;
            handle.apply_meta(&previous).map_err(convert)?;
        }
        fs.rename(&scope, &staged, path, RenameMode::Replace)
            .map_err(convert)
    }

    /// Copies the content of `source` over `path` and takes over its metadata; with
    /// `CloneMode::Always` the volume of the source must support reflinks.
    ///
    /// # Errors
    ///
    /// Returns an error when a clone is required and unsupported or the file system operation fails.
    pub(super) fn copy_from(
        &mut self,
        path: &AbsPath,
        source: &AbsPath,
        clone: &CloneMode,
    ) -> Result<()> {
        let scope = self.scope();
        let log = self.log;
        let fs = log.fs.as_ref();
        if *clone == CloneMode::Always {
            let reflink = fs.volume(source).map_err(convert)?.features.reflink;
            if !reflink {
                return Err(fs_error_to_error(&FsError::new(
                    FsErrorKind::Unsupported,
                    "clone_file",
                    Some(source.as_path()),
                )));
            }
        }
        let bytes = self.read_all(source)?;
        let origin = fs.metadata(source, Follow::NoFollow).map_err(convert)?;
        let replaced = self
            .meta(path)?
            .is_some_and(|meta| meta.kind == FileKind::File);
        self.write_content(&scope, path, &bytes)?;
        self.take_over(&scope, path, &origin, !replaced)
    }

    /// Removes the file or the directory tree at `path`.
    ///
    /// # Errors
    ///
    /// Returns an error when the file system operation fails.
    pub(super) fn remove_target(&mut self, path: &AbsPath) -> Result<()> {
        let scope = self.scope();
        let log = self.log;
        let fs = log.fs.as_ref();
        let is_dir = self
            .meta(path)?
            .is_some_and(|meta| meta.kind == FileKind::Directory);
        if is_dir {
            fs.remove_tree(&scope, path, REMOVE_PARALLELISM)
                .map(|_| ())
                .map_err(convert)
        } else {
            fs.remove_file(&scope, path).map_err(convert)
        }
    }

    /// Performs `mutation` on the file system target at `path` in the scope of the transaction.
    ///
    /// # Errors
    ///
    /// Returns an error when the mutation does not suit a file system target or the file system operation fails.
    pub(super) fn perform(
        &mut self,
        index: usize,
        path: &AbsPath,
        action: &TargetAction,
        mutation: &Mutation,
    ) -> Result<()> {
        let scope = self.scope();
        let fs = self.log.fs.as_ref();
        match mutation {
            Mutation::CommitStaged => self.commit_staged(index, path),
            Mutation::WriteBytes(bytes) => self.write_content(&scope, path, bytes),
            Mutation::AppendBytes(bytes) => {
                self.write_in_place(&scope, path, SeekFrom::End(0), bytes)
            }
            Mutation::WriteAt { offset, bytes } => {
                self.write_in_place(&scope, path, SeekFrom::Start(*offset), bytes)
            }
            Mutation::SetLength(length) => fs.truncate(&scope, path, *length).map_err(convert),
            Mutation::CopyFrom { source, clone } => self.copy_from(path, source, clone),
            Mutation::Remove => self.remove_target(path),
            Mutation::Rename => match action {
                TargetAction::Rename { to, replace } => self.rename(&scope, path, to, *replace),
                _ => Err(self.misuse("rename for a target not declared as rename")),
            },
            _ => self.perform_entry(path, mutation),
        }
    }

    /// Performs `mutation` when it creates a directory, a node or a link, or changes the
    /// metadata of the file system target at `path`.
    ///
    /// # Errors
    ///
    /// Returns an error when the mutation is of another kind or the file system operation fails.
    pub(super) fn perform_entry(&mut self, path: &AbsPath, mutation: &Mutation) -> Result<()> {
        let scope = self.scope();
        let fs = self.log.fs.as_ref();
        match mutation {
            Mutation::CreateDir { mode } => fs.create_dir(&scope, path, *mode).map_err(convert),
            Mutation::CreateNode { node, mode } => {
                fs.create_node(&scope, path, *node, *mode).map_err(convert)
            }
            Mutation::CreateLink { target, kind } => {
                fs.create_link(&scope, target, path, *kind).map_err(convert)
            }
            Mutation::CreateHardLink { existing } => {
                fs.hard_link(&scope, existing, path).map_err(convert)
            }
            Mutation::SetMeta(change) => fs.set_meta(&scope, path, change).map_err(convert),
            _ => Err(self.misuse("mutation not supported for file system targets")),
        }
    }

    /// Marks the target `index` as changed with the state `after` and, on its first change, records the path as applied in the register of the log.
    pub(super) fn mark_changed(&mut self, index: usize, after: AfterState) {
        let Some(entry) = self.targets.get_mut(index) else {
            return;
        };
        let first = !entry.changed;
        entry.changed = true;
        entry.after = Some(after);
        if first {
            let path = entry.spec.path.clone();
            let op = self.op;
            self.log.update(self.tx, |record| {
                record.op = op;
                record.applied.push(path);
            });
        }
    }

    /// Applies the mutation to the target.
    pub(super) fn apply_inner(
        &mut self,
        target: TargetIndex,
        mutation: &Mutation,
    ) -> Result<Applied> {
        let index = usize::try_from(target.0).unwrap_or(usize::MAX);
        let Some(declared) = self.targets.get(index) else {
            return Err(self.misuse("apply to an undeclared target"));
        };
        if declared.undeclared || !allowed(&declared.spec.action, mutation) {
            return Err(self.misuse("mutation does not match the declared action"));
        }
        let spec = declared.spec.clone();
        let first_change = !declared.changed;
        let TargetPath::Fs(path) = &spec.path else {
            return Err(self.fail(no_provider(&spec.path)));
        };
        if first_change {
            self.check_expect(path, &spec.expect)
                .map_err(|error| self.fail(error))?;
        }
        if let Err(error) = self.perform(index, path, &spec.action, mutation) {
            // The failed call may have changed the target partly; it is
            // restored together with the targets changed before it.
            if let Some(entry) = self.targets.get_mut(index) {
                entry.changed = true;
            }
            return Err(self.fail(error));
        }
        let after = self.observe(path).map_err(|error| self.fail(error))?;
        self.applied = true;
        self.mark_changed(index, after.clone());
        Ok(Applied {
            index: target,
            after,
        })
    }

    /// Builds the outcome of the target.
    pub(super) fn outcome(&self, index: usize, target: &Target) -> TargetOutcome {
        TargetOutcome {
            index: TargetIndex(u32::try_from(index).unwrap_or(u32::MAX)),
            path: target.spec.path.clone(),
            action: target.spec.action.clone(),
            mode: target.mode,
            bytes_held: target.bytes_held(),
            before: target.before.clone(),
            after: target.after.clone(),
            irreversible: target.reason,
            notable: Vec::new(),
        }
    }
}

/// Returns the text of the path of the target.
pub(super) fn path_text(path: &TargetPath) -> String {
    match path {
        TargetPath::Fs(path) => path.to_language_string(),
        TargetPath::Provider(key) => {
            let mut text = format!("{}:{}", key.scheme.0, key.segments.join("/"));
            if let Some(value) = &key.value {
                text.push('@');
                text.push_str(value);
            }
            text
        }
    }
}

/// Checks that the existence of `path` suits the `action`: a target to create must not exist, a target to change must.
///
/// # Errors
///
/// Returns an error when a target to create exists or a target to change does not.
fn check_existence(action: &TargetAction, path: &AbsPath, exists: bool) -> Result<()> {
    match action {
        TargetAction::Create | TargetAction::CreateTree | TargetAction::Link if exists => {
            Err(fs_error_to_error(&FsError::new(
                FsErrorKind::Exists,
                "preserve",
                Some(path.as_path()),
            )))
        }
        TargetAction::Delete
        | TargetAction::Replace
        | TargetAction::Rename { .. }
        | TargetAction::Attributes
        | TargetAction::Truncate
            if !exists =>
        {
            Err(fs_error_to_error(&FsError::new(
                FsErrorKind::NotFound,
                "preserve",
                Some(path.as_path()),
            )))
        }
        _ => Ok(()),
    }
}

impl MutationTx for NoopTx<'_> {
    /// Returns the identifier of the operation.
    fn op(&self) -> Option<OpId> {
        self.op
    }

    /// Allows the incremental mode.
    fn allow_incremental(&mut self) {
        self.incremental = true;
    }

    /// Sets a savepoint.
    fn savepoint(&mut self) {
        self.savepoints.push(self.targets.len());
    }

    /// Releases the last savepoint.
    fn release_savepoint(&mut self) {
        self.savepoints.pop();
    }

    /// Rolls the transaction back to the last savepoint.
    fn rollback_to_savepoint(&mut self) -> Result<()> {
        let Some(mark) = self.savepoints.pop() else {
            return Ok(());
        };
        let failed = self.restore_since(mark);
        if failed.is_empty() {
            Ok(())
        } else {
            Err(rollback_failed(None, &failed))
        }
    }

    /// Declares the `targets`, allocating the operation on the first call, and returns the preservation result of each.
    ///
    /// # Errors
    ///
    /// Returns an error when the transaction is no longer open, when a change was already applied without incremental preservation, or when a target cannot be declared; a failed declaration restores the earlier changes.
    fn preserve(&mut self, targets: &[TargetSpec]) -> Result<Vec<Preserved>> {
        self.ensure_open()?;
        if self.applied && !self.incremental {
            return Err(self.misuse("preserve after the first change"));
        }
        if self.op.is_none() {
            self.op = Some(self.log.allocate());
        }
        self.log.record(LogCall::Preserve {
            op: self.op,
            targets: targets.iter().map(|spec| spec.path.clone()).collect(),
        });
        let mut out = Vec::with_capacity(targets.len());
        for spec in targets {
            let (target, volume) = self.declare(spec).map_err(|error| self.fail(error))?;
            let index = TargetIndex(u32::try_from(self.targets.len()).unwrap_or(u32::MAX));
            out.push(Preserved {
                index,
                volume,
                mode: target.mode,
                bytes_held: target.bytes_held(),
                before: target.before.clone(),
                irreversible: target.reason,
                notable: Vec::new(),
            });
            let op = self.op;
            let path = spec.path.clone();
            self.log.update(self.tx, |record| {
                record.op = op;
                record.preserved.push(path);
            });
            self.targets.push(target);
        }
        Ok(out)
    }

    /// Creates a temporary file beside the declared target and returns its handle, to write the new content of the target.
    ///
    /// # Errors
    ///
    /// Returns an error when the transaction is no longer open, the target is undeclared, a provider target or the root directory, its action writes no content, or the temporary file cannot be created.
    fn stage(&mut self, target: TargetIndex) -> Result<Box<dyn WriteHandle>> {
        self.ensure_open()?;
        self.log.record(LogCall::Stage {
            op: self.op,
            index: target,
        });
        let index = usize::try_from(target.0).unwrap_or(usize::MAX);
        let Some(declared) = self.targets.get(index) else {
            return Err(self.misuse("stage for an undeclared target"));
        };
        if !stages_content(&declared.spec.action) {
            return Err(self.misuse("stage for a target that does not write content"));
        }
        let TargetPath::Fs(path) = declared.spec.path.clone() else {
            return Err(self.misuse("stage for a provider target"));
        };
        let Some(parent) = path.parent() else {
            return Err(self.misuse("stage for a root directory"));
        };
        let hint = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let scope = self.scope();
        let handle = self
            .fs()
            .create_temp_in(&scope, &parent, &hint)
            .map_err(|error| self.fail(convert(error)))?;
        let staged = handle.path().clone();
        if let Some(previous) = self
            .targets
            .get_mut(index)
            .and_then(|entry| entry.staged.replace(staged))
        {
            let _ignored = self.fs().remove_file(&scope, &previous);
        }
        Ok(handle)
    }

    /// Applies `mutation` to the declared target, records the call and returns the resulting state.
    ///
    /// # Errors
    ///
    /// Returns an error when the transaction is no longer open, the target is undeclared, the mutation does not match its action, the expectation does not hold or the change fails.
    fn apply(&mut self, target: TargetIndex, mutation: Mutation) -> Result<Applied> {
        self.ensure_open()?;
        let result = self.apply_inner(target, &mutation);
        self.log.record(LogCall::Apply {
            op: self.op,
            index: target,
            mutation: mutation_name(&mutation),
            ok: result.is_ok(),
        });
        result
    }

    /// Records the external `changes`, declaring a target for each that was not declared before, and returns their resulting states.
    ///
    /// # Errors
    ///
    /// Returns an error when the transaction is no longer open, when a declared target is not an external write, or when the state of a changed path cannot be read.
    fn observe_external(&mut self, changes: &[ExternalChange]) -> Result<Vec<Applied>> {
        self.ensure_open()?;
        self.log.record(LogCall::ObserveExternal {
            op: self.op,
            paths: changes.iter().map(|change| change.path.clone()).collect(),
        });
        let mut out = Vec::with_capacity(changes.len());
        for change in changes {
            let index = match change.declared {
                Some(declared) => self.declared_external_index(declared)?,
                None => self.declare_undeclared_external(change),
            };
            let after = self
                .observe(&change.path)
                .map_err(|error| self.fail(error))?;
            self.applied = true;
            self.mark_changed(index, after.clone());
            out.push(Applied {
                index: TargetIndex(u32::try_from(index).unwrap_or(u32::MAX)),
                after,
            });
        }
        Ok(out)
    }

    /// Records the irreversibility `marker` unless the transaction is already rolled back.
    fn mark_irreversible(&mut self, marker: IrreversibleEntry) {
        if self.rolled_back {
            return;
        }
        self.log.record(LogCall::MarkIrreversible {
            op: self.op,
            reason: marker.reason,
        });
        self.markers.push(marker);
    }

    /// Records the exempt write `write` unless the transaction is already rolled back.
    fn record_exempt(&mut self, write: ExemptWrite) {
        if self.rolled_back {
            return;
        }
        self.log.record(LogCall::RecordExempt { op: self.op });
        self.exempt.push(write);
    }

    /// Commits the transaction: removes the staged files, keeps the changed targets when the log keeps content, records the commit and returns the handle of the operation.
    ///
    /// # Errors
    ///
    /// Returns an error when the transaction is no longer open.
    fn commit(mut self: Box<Self>) -> Result<OpHandle> {
        self.ensure_open()?;
        self.remove_staged();
        if self.op.is_none() && !self.markers.is_empty() {
            self.op = Some(self.log.allocate());
        }
        let shown: Vec<(usize, &Target)> = self
            .targets
            .iter()
            .enumerate()
            .filter(|(_, target)| {
                target.changed || target.spec.action != TargetAction::ExternalWrite
            })
            .collect();
        let targets: Vec<TargetOutcome> = shown
            .iter()
            .map(|(index, target)| self.outcome(*index, target))
            .collect();
        let mut irreversible: Vec<IrreversibleEntry> = targets
            .iter()
            .filter_map(|outcome| {
                outcome.irreversible.map(|reason| IrreversibleEntry {
                    reason,
                    path: Some(path_text(&outcome.path)),
                    raw_path: None,
                    count: None,
                    detail: None,
                })
            })
            .collect();
        irreversible.extend(self.markers.iter().cloned());
        if self.log.keep
            && let Some(op) = self.op
        {
            let kept: Vec<KeptTarget> = shown
                .iter()
                .filter(|(_, target)| target.changed)
                .map(|(index, target)| KeptTarget {
                    outcome: self.outcome(*index, target),
                    images: target.images.clone(),
                })
                .collect();
            self.log.register().kept.insert(op, kept);
        }
        self.log.record(LogCall::Commit { op: self.op });
        let op = self.op;
        self.log.update(self.tx, |record| {
            record.op = op;
            record.state = TxState::Committed;
        });
        Ok(OpHandle {
            op: self.op,
            kind: self.request.kind.clone(),
            bulk: self.request.bulk,
            targets,
            irreversible,
            notable: Vec::new(),
            exempt: std::mem::take(&mut self.exempt),
        })
    }

    /// Rolls the transaction back.
    fn rollback(mut self: Box<Self>, reason: RollbackReason) -> Result<RollbackReport> {
        let (restored, failed) = self.roll_back(Some(reason));
        Ok(RollbackReport {
            op: self.op,
            restored,
            failed,
        })
    }
}

impl Drop for NoopTx<'_> {
    /// Removes the staged files when the transaction is dropped.
    fn drop(&mut self) {
        self.remove_staged();
    }
}

/// Admission with fixed answers.
///
/// By default every volume is eligible, every request is kept, every volume
/// is in state [`VolumeState::Normal`] with zero thresholds, and the space
/// service is alive. A configured answer applies to every call. Requests and
/// notifications are recorded.
///
/// ```
/// use nurt_contracts::fs::VolumeId;
/// use nurt_contracts::log::{Admission, AdmissionDecision, AdmissionRequest};
/// use nurt_contracts::report::Irreversible;
/// use nurt_testkit::log::TestAdmission;
///
/// let admission = TestAdmission::default().with_decision(AdmissionDecision::Skip {
///     reason: Irreversible::NoSpaceForCopy,
/// });
/// let request = AdmissionRequest {
///     volume: VolumeId { dev: 1, uuid: None, subvolume: 0 },
///     extra: 10,
///     op_size: 10,
///     bytes_held: 0,
///     size_budget: None,
///     oversize_keep: false,
///     op_size_limit: None,
///     protected: Vec::new(),
/// };
/// assert!(matches!(admission.admit(&request), AdmissionDecision::Skip { .. }));
/// assert_eq!(admission.requests().len(), 1);
/// ```
#[derive(Debug)]
pub struct TestAdmission {
    eligibility: Eligibility,
    decision: AdmissionDecision,
    status: VolumeStatus,
    liveness: ServiceLiveness,
    requests: Mutex<Vec<AdmissionRequest>>,
    notified: Mutex<Vec<VolumeId>>,
}

impl TestAdmission {
    /// Answers every eligibility query with `eligibility`.
    #[must_use]
    pub fn with_eligibility(mut self, eligibility: Eligibility) -> Self {
        self.eligibility = eligibility;
        self
    }

    /// Answers every request with `decision`.
    #[must_use]
    pub fn with_decision(mut self, decision: AdmissionDecision) -> Self {
        self.decision = decision;
        self
    }

    /// Reports `status` for every volume.
    #[must_use]
    pub fn with_status(mut self, status: VolumeStatus) -> Self {
        self.status = status;
        self
    }

    /// Reports `liveness` for the space service.
    #[must_use]
    pub fn with_liveness(mut self, liveness: ServiceLiveness) -> Self {
        self.liveness = liveness;
        self
    }

    /// Requests received by [`Admission::admit`], in order.
    #[must_use]
    pub fn requests(&self) -> Vec<AdmissionRequest> {
        lock(&self.requests).clone()
    }

    /// Volumes passed to [`Admission::after_operation`], in order.
    #[must_use]
    pub fn notified(&self) -> Vec<VolumeId> {
        lock(&self.notified).clone()
    }
}

impl Default for TestAdmission {
    /// Creates the default admission service.
    fn default() -> Self {
        Self {
            eligibility: Eligibility::Eligible,
            decision: AdmissionDecision::Keep,
            status: VolumeStatus {
                state: VolumeState::Normal,
                thresholds: Thresholds {
                    reserve: 0,
                    soft: 0,
                    margin: 0,
                    hysteresis: 0,
                },
            },
            liveness: ServiceLiveness::Alive,
            requests: Mutex::new(Vec::new()),
            notified: Mutex::new(Vec::new()),
        }
    }
}

impl Admission for TestAdmission {
    /// Returns the eligibility of the volume.
    fn eligibility(&self, _volume: &nurt_contracts::fs::VolumeInfo) -> Eligibility {
        self.eligibility
    }

    /// Decides whether the request is admitted.
    fn admit(&self, request: &AdmissionRequest) -> AdmissionDecision {
        lock(&self.requests).push(request.clone());
        self.decision.clone()
    }

    /// Records the notice that the operation on the volume has ended.
    fn after_operation(&self, volume: &VolumeId) {
        lock(&self.notified).push(volume.clone());
    }

    /// Returns the status of the volume.
    fn volume_status(&self, _volume: &VolumeId) -> VolumeStatus {
        self.status
    }

    /// Returns the liveness of the service.
    fn liveness(&self) -> ServiceLiveness {
        self.liveness
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
