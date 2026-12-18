// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-testkit::vfs::filesystem
// Responsibility:   Implementation of the file system interfaces of the test file system, with its reader, writer and lock handles.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl Fs for VirtualFs {
    /// Returns the metadata of the path.
    fn metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<FileMeta> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("metadata", native)?;
        let resolved = state.existing(native, follow == Follow::Follow, "metadata")?;
        let (id, inode) = state
            .inode(&resolved)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, "metadata", native))?;
        Ok(state
            .volume_at(resolved.vol, "metadata", native)?
            .meta(id, inode))
    }

    /// Returns the special node of the path, if it is one.
    fn special_node(&self, path: &AbsPath) -> FsResult<Option<SpecialNode>> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("special_node", native)?;
        let resolved = state.existing(native, false, "special_node")?;
        let (_, inode) = state
            .inode(&resolved)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, "special_node", native))?;
        Ok(inode.node)
    }

    /// Returns the extended metadata of the path.
    fn extended_metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<ExtendedMeta> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("extended_metadata", native)?;
        let resolved = state.existing(native, follow == Follow::Follow, "extended_metadata")?;
        let (id, inode) = state
            .inode(&resolved)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, "extended_metadata", native))?;
        Ok(state
            .volume_at(resolved.vol, "extended_metadata", native)?
            .extended(id, inode))
    }

    /// Opens the file for reading.
    fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
        self.open_reader(path, None, "open_read")
    }

    /// Opens the stream of the file for reading.
    fn open_stream_read(&self, path: &AbsPath, stream: &str) -> FsResult<Box<dyn ReadHandle>> {
        self.open_reader(path, Some(stream), "open_stream_read")
    }

    /// Returns the iterator over the entries of the directory.
    fn read_dir<'a>(
        &'a self,
        path: &AbsPath,
    ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("read_dir", native)?;
        let resolved = state.existing(native, true, "read_dir")?;
        let is_dir = state
            .inode(&resolved)
            .is_some_and(|(_, inode)| inode.is_dir());
        if !is_dir {
            return Err(fs_error(FsErrorKind::NotADirectory, "read_dir", native));
        }
        let entries: Vec<FsResult<DirEntry>> = state
            .volume_at(resolved.vol, "read_dir", native)?
            .children(&resolved.key)
            .into_iter()
            .map(|(name, kind)| {
                Ok(DirEntry {
                    name,
                    kind: Some(kind),
                })
            })
            .collect();
        Ok(Box::new(entries.into_iter()))
    }

    /// Returns the target of the link.
    fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("read_link", native)?;
        let resolved = state.existing(native, false, "read_link")?;
        match state.inode(&resolved) {
            Some((_, inode)) if inode.is_link() => {
                Ok(inode.link_target.clone().unwrap_or_default())
            }
            Some(_) => Err(fs_error(FsErrorKind::InvalidPath, "read_link", native)),
            None => Err(fs_error(FsErrorKind::NotFound, "read_link", native)),
        }
    }

    /// Returns the real path with links resolved.
    fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("real_path", native)?;
        let resolved = state.existing(native, true, "real_path")?;
        AbsPath::new(resolved.real)
    }

    /// Returns the content hash of the file.
    fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("content_hash", native)?;
        let resolved = state.existing(native, true, "content_hash")?;
        match state.inode(&resolved) {
            Some((_, inode)) if inode.is_dir() => {
                Err(fs_error(FsErrorKind::IsADirectory, "content_hash", native))
            }
            Some((_, inode)) if inode.kind != FileKind::File => {
                Err(fs_error(FsErrorKind::Unsupported, "content_hash", native))
            }
            Some((_, inode)) => Ok(sha256(&inode.content)),
            None => Err(fs_error(FsErrorKind::NotFound, "content_hash", native)),
        }
    }

    /// Returns the information about the volume of the path.
    fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("volume", native)?;
        let vol = state
            .volume_of(native)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, "volume", native))?;
        let volume = state.volume_at(vol, "volume", native)?;
        let settings = volume.info.clone();
        Ok(VolumeInfo {
            id: settings.id,
            mount: AbsPath::new(volume.mount.clone())?,
            fs_type: settings.fs_type,
            kind: settings.kind,
            features: settings.features,
            rotational: settings.rotational,
            read_only: settings.read_only,
        })
    }

    /// Returns the space of the volume.
    fn space(&self, volume: &VolumeId) -> FsResult<SpaceInfo> {
        let state = self.lock();
        let found = state
            .volumes
            .iter()
            .find(|candidate| &candidate.info.id == volume)
            .ok_or_else(|| FsError::new(FsErrorKind::NotFound, "space", None))?;
        let total = found.capacity.unwrap_or(DEFAULT_CAPACITY);
        Ok(SpaceInfo {
            total,
            available: total.saturating_sub(found.used()),
            quota_remaining: None,
            quota_limit: None,
            purgeable_system: None,
        })
    }

    /// Returns the key that identifies the path.
    fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("path_key", native)?;
        let (vol, key) = state
            .split(native)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, "path_key", native))?;
        let mut bytes = state
            .volume_at(vol, "path_key", native)?
            .info
            .id
            .dev
            .to_be_bytes()
            .to_vec();
        for component in key {
            bytes.push(b'/');
            bytes.extend_from_slice(component.as_encoded_bytes());
        }
        Ok(PathKey(bytes))
    }

    /// Returns the holders of the path.
    fn holders(&self, path: &AbsPath) -> FsResult<Vec<Holder>> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault("holders", native)?;
        state.existing(native, false, "holders")?;
        Ok(state
            .holders
            .iter()
            .find(|(known, _)| known == path)
            .map(|(_, holders)| holders.clone())
            .unwrap_or_default())
    }

    /// Reports whether the directory can be written.
    fn can_write_dir(&self, dir: &AbsPath) -> FsResult<bool> {
        let native = dir.as_path();
        let mut state = self.lock();
        state.check_fault("can_write_dir", native)?;
        let resolved = state.existing(native, true, "can_write_dir")?;
        match state.inode(&resolved) {
            Some((_, inode)) if inode.is_dir() => Ok(state.can_write(resolved.vol, inode)),
            Some(_) => Err(fs_error(
                FsErrorKind::NotADirectory,
                "can_write_dir",
                native,
            )),
            None => Err(fs_error(FsErrorKind::NotFound, "can_write_dir", native)),
        }
    }
}

impl State {
    /// Checks that a rename stays on one volume and that the volume supports the no-replace mode when `mode` asks for it.
    fn check_rename_support(
        &self,
        source: &Slot,
        dest: &Slot,
        mode: RenameMode,
        from: &AbsPath,
        to: &AbsPath,
    ) -> FsResult<()> {
        let op = "rename";
        if source.vol != dest.vol {
            return Err(fs_error(FsErrorKind::CrossDevice, op, to.as_path()));
        }
        if mode == RenameMode::NoReplace
            && !self
                .volume_at(source.vol, op, from.as_path())?
                .info
                .features
                .rename_noreplace
        {
            return Err(fs_error(FsErrorKind::Unsupported, op, from.as_path()));
        }
        Ok(())
    }

    /// Removes the entry at `dest` that a rename replaces; fails when the kinds of the source and of the entry do not match, the entry is a directory with content, or `mode` forbids replacing.
    fn unlink_replaced(
        &mut self,
        source_is_dir: bool,
        dest: &Slot,
        mode: RenameMode,
        to: &AbsPath,
        now: i64,
    ) -> FsResult<()> {
        let op = "rename";
        let Some((_, existing)) = self.slot_inode(dest) else {
            return Ok(());
        };
        if mode == RenameMode::NoReplace {
            return Err(fs_error(FsErrorKind::Exists, op, to.as_path()));
        }
        match (source_is_dir, existing.is_dir()) {
            (true, false) => {
                return Err(fs_error(FsErrorKind::NotADirectory, op, to.as_path()));
            }
            (false, true) => return Err(fs_error(FsErrorKind::IsADirectory, op, to.as_path())),
            (true, true)
                if !self
                    .volume_at(dest.vol, op, to.as_path())?
                    .children(&dest.key)
                    .is_empty() =>
            {
                return Err(fs_error(FsErrorKind::NotEmpty, op, to.as_path()));
            }
            _ => {}
        }
        self.volume_at_mut(dest.vol, op, to.as_path())?
            .unlink(&dest.key, now);
        Ok(())
    }
}

impl FsWrite for VirtualFs {
    /// Creates a temporary file in the directory.
    fn create_temp_in(
        &self,
        scope: &TxScope,
        dir: &AbsPath,
        name_hint: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        let path = {
            let mut state = self.lock();
            state.check_fault("create_temp_in", dir.as_path())?;
            loop {
                state.temp_counter = state.temp_counter.saturating_add(1);
                let candidate =
                    dir.join_name(&format!(".{name_hint}.{}.tmp", state.temp_counter))?;
                let taken = state
                    .resolve(candidate.as_path(), false, "create_temp_in")
                    .is_ok_and(|resolved| resolved.exists);
                if !taken {
                    break candidate;
                }
            }
        };
        self.create_file(scope, "create_temp_in", &path, TEMP_FILE_MODE)
    }

    /// Creates a new file.
    fn create_new(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        self.create_file(scope, "create_new", path, DEFAULT_FILE_MODE)
    }

    /// Opens the file for writing in place.
    fn open_in_place(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        self.open_writer(scope, "open_in_place", path, None)
    }

    /// Opens the stream of the file for writing.
    fn open_stream_write(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        stream: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        self.open_writer(scope, "open_stream_write", path, Some(stream.to_owned()))
    }

    /// Renames `from` to `to` on the virtual volume, replacing an existing destination unless `mode` forbids it, and records the change in the transaction of `scope`.
    ///
    /// # Errors
    ///
    /// Returns an error when the source does not exist, the paths lie on different volumes, the destination cannot be replaced or the rename moves a directory into itself.
    fn rename(
        &self,
        scope: &TxScope,
        from: &AbsPath,
        to: &AbsPath,
        mode: RenameMode,
    ) -> FsResult<()> {
        let op = "rename";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, from.as_path())?;
        state.check_fault(op, to.as_path())?;
        let source = state.slot(from, op)?;
        let dest = state.slot(to, op)?;
        let Some((source_id, source_inode)) = state.slot_inode(&source) else {
            return Err(fs_error(FsErrorKind::NotFound, op, from.as_path()));
        };
        let source_is_dir = source_inode.is_dir();
        state.check_rename_support(&source, &dest, mode, from, to)?;
        if mode != RenameMode::NoReplace
            && source.key != dest.key
            && state
                .slot_inode(&dest)
                .is_some_and(|(dest_id, _)| dest_id == source_id)
        {
            state.record(scope, op, &[from, to]);
            return Ok(());
        }
        if source.key == dest.key {
            if source.name != dest.name {
                state
                    .volume_at_mut(source.vol, op, from.as_path())?
                    .move_subtree(&source.key, &dest.key, dest.name.clone(), now);
            }
            state.record(scope, op, &[from, to]);
            return Ok(());
        }
        if dest.key.starts_with(&source.key) {
            return Err(fs_error(FsErrorKind::InvalidPath, op, to.as_path()));
        }
        state.unlink_replaced(source_is_dir, &dest, mode, to, now)?;
        state
            .volume_at_mut(source.vol, op, from.as_path())?
            .move_subtree(&source.key, &dest.key, dest.name.clone(), now);
        state.record(scope, op, &[from, to]);
        Ok(())
    }

    /// Exchanges the two paths.
    fn exchange(&self, scope: &TxScope, a: &AbsPath, b: &AbsPath) -> FsResult<()> {
        let op = "exchange";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, a.as_path())?;
        state.check_fault(op, b.as_path())?;
        let first = state.slot(a, op)?;
        let second = state.slot(b, op)?;
        if !state
            .volume_at(first.vol, op, a.as_path())?
            .info
            .features
            .exchange
        {
            return Err(fs_error(FsErrorKind::Unsupported, op, a.as_path()));
        }
        if state.slot_inode(&first).is_none() {
            return Err(fs_error(FsErrorKind::NotFound, op, a.as_path()));
        }
        if state.slot_inode(&second).is_none() {
            return Err(fs_error(FsErrorKind::NotFound, op, b.as_path()));
        }
        if first.vol != second.vol {
            return Err(fs_error(FsErrorKind::CrossDevice, op, b.as_path()));
        }
        if first.key.starts_with(&second.key) || second.key.starts_with(&first.key) {
            return Err(fs_error(FsErrorKind::InvalidPath, op, b.as_path()));
        }
        let volume = state.volume_at_mut(first.vol, op, a.as_path())?;
        // NUL never occurs in a file name, so the parking key cannot collide
        // with an entry.
        let parked: Key = vec![OsString::from("\u{0}exchange")];
        volume.move_subtree(&first.key, &parked, first.name.clone(), now);
        volume.move_subtree(&second.key, &first.key, first.name.clone(), now);
        volume.move_subtree(&parked, &second.key, second.name.clone(), now);
        state.record(scope, op, &[a, b]);
        Ok(())
    }

    /// Replaces the target with the new file and keeps a backup.
    fn replace_with_backup(
        &self,
        scope: &TxScope,
        target: &AbsPath,
        replacement: &AbsPath,
        backup: &AbsPath,
    ) -> FsResult<()> {
        let op = "replace_with_backup";
        let now = self.shared.now();
        let mut state = self.lock();
        for path in [target, replacement, backup] {
            state.check_fault(op, path.as_path())?;
        }
        let target_slot = state.slot(target, op)?;
        let replacement_slot = state.slot(replacement, op)?;
        let backup_slot = state.slot(backup, op)?;
        if !state
            .volume_at(target_slot.vol, op, target.as_path())?
            .info
            .features
            .replace_with_backup
        {
            return Err(fs_error(FsErrorKind::Unsupported, op, target.as_path()));
        }
        for (slot, path) in [(&target_slot, target), (&replacement_slot, replacement)] {
            match state.slot_inode(slot) {
                None => return Err(fs_error(FsErrorKind::NotFound, op, path.as_path())),
                Some((_, inode)) if inode.is_dir() => {
                    return Err(fs_error(FsErrorKind::IsADirectory, op, path.as_path()));
                }
                Some(_) => {}
            }
        }
        if replacement_slot.vol != target_slot.vol || backup_slot.vol != target_slot.vol {
            return Err(fs_error(FsErrorKind::CrossDevice, op, target.as_path()));
        }
        let volume = state.volume_at_mut(target_slot.vol, op, target.as_path())?;
        volume.unlink(&backup_slot.key, now);
        volume.move_subtree(
            &target_slot.key,
            &backup_slot.key,
            backup_slot.name.clone(),
            now,
        );
        volume.move_subtree(
            &replacement_slot.key,
            &target_slot.key,
            target_slot.name.clone(),
            now,
        );
        state.record(scope, op, &[target, replacement, backup]);
        Ok(())
    }

    /// Creates a hard link.
    fn hard_link(&self, scope: &TxScope, existing: &AbsPath, new: &AbsPath) -> FsResult<()> {
        let op = "hard_link";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, existing.as_path())?;
        state.check_fault(op, new.as_path())?;
        let source = state.existing(existing.as_path(), false, op)?;
        let dest = state.slot(new, op)?;
        if !state
            .volume_at(source.vol, op, existing.as_path())?
            .info
            .features
            .hardlink
        {
            return Err(fs_error(FsErrorKind::Unsupported, op, existing.as_path()));
        }
        let Some((id, inode)) = state.inode(&source) else {
            return Err(fs_error(FsErrorKind::NotFound, op, existing.as_path()));
        };
        if inode.is_dir() {
            return Err(fs_error(
                FsErrorKind::PermissionDenied,
                op,
                existing.as_path(),
            ));
        }
        if state.slot_inode(&dest).is_some() {
            return Err(fs_error(FsErrorKind::Exists, op, new.as_path()));
        }
        if source.vol != dest.vol {
            return Err(fs_error(FsErrorKind::CrossDevice, op, new.as_path()));
        }
        let volume = state.volume_at_mut(dest.vol, op, new.as_path())?;
        if let Some(inode) = volume.inodes.get_mut(&id) {
            inode.links = inode.links.saturating_add(1);
            inode.changed_ns = now;
        }
        volume.names.insert(
            dest.key.clone(),
            Name {
                stored: dest.name.clone(),
                inode: id,
            },
        );
        volume.touch_parent(&dest.key, now);
        state.record(scope, op, &[existing, new]);
        Ok(())
    }

    /// Clones the file.
    fn clone_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<()> {
        let op = "clone_file";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, src.as_path())?;
        state.check_fault(op, dst.as_path())?;
        let source = state.existing(src.as_path(), true, op)?;
        let dest = state.slot(dst, op)?;
        if !state
            .volume_at(source.vol, op, src.as_path())?
            .info
            .features
            .reflink
        {
            return Err(fs_error(FsErrorKind::Unsupported, op, src.as_path()));
        }
        let copy = copy_source(&state, &source, op, src)?;
        if state.slot_inode(&dest).is_some() {
            return Err(fs_error(FsErrorKind::Exists, op, dst.as_path()));
        }
        if source.vol != dest.vol {
            return Err(fs_error(FsErrorKind::CrossDevice, op, dst.as_path()));
        }
        let mut inode = Inode::new(FileKind::File, copy.mode, state.account, now);
        inode.content = copy.content;
        state.insert(&dest, inode, op, dst.as_path())?;
        state.record(scope, op, &[src, dst]);
        Ok(())
    }

    /// Copies the file.
    fn copy_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64> {
        let op = "copy_file";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, src.as_path())?;
        state.check_fault(op, dst.as_path())?;
        let source = state.existing(src.as_path(), true, op)?;
        let dest = state.slot(dst, op)?;
        let copy = copy_source(&state, &source, op, src)?;
        if state.slot_inode(&dest).is_some() {
            return Err(fs_error(FsErrorKind::Exists, op, dst.as_path()));
        }
        let streams = if state
            .volume_at(dest.vol, op, dst.as_path())?
            .info
            .features
            .alternate_streams
        {
            copy.streams
        } else {
            BTreeMap::new()
        };
        let mut inode = Inode::new(FileKind::File, copy.mode, state.account, now);
        inode.content = copy.content;
        inode.streams = streams;
        let size = inode.stored_bytes();
        state
            .volume_at(dest.vol, op, dst.as_path())?
            .ensure_room(size, op, dst.as_path())?;
        let copied = to_u64(inode.content.len());
        state.insert(&dest, inode, op, dst.as_path())?;
        state.record(scope, op, &[src, dst]);
        Ok(copied)
    }

    /// Removes the file.
    fn remove_file(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        let op = "remove_file";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, path.as_path())?;
        let slot = state.slot(path, op)?;
        match state.slot_inode(&slot) {
            None => return Err(fs_error(FsErrorKind::NotFound, op, path.as_path())),
            Some((_, inode)) if inode.is_dir() => {
                return Err(fs_error(FsErrorKind::IsADirectory, op, path.as_path()));
            }
            Some(_) => {}
        }
        state
            .volume_at_mut(slot.vol, op, path.as_path())?
            .unlink(&slot.key, now);
        state.record(scope, op, &[path]);
        Ok(())
    }

    /// Removes the empty directory.
    fn remove_dir(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        let op = "remove_dir";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, path.as_path())?;
        let slot = state.slot(path, op)?;
        match state.slot_inode(&slot) {
            None => return Err(fs_error(FsErrorKind::NotFound, op, path.as_path())),
            Some((_, inode)) if !inode.is_dir() => {
                return Err(fs_error(FsErrorKind::NotADirectory, op, path.as_path()));
            }
            Some(_) => {}
        }
        let volume = state.volume_at_mut(slot.vol, op, path.as_path())?;
        if !volume.children(&slot.key).is_empty() {
            return Err(fs_error(FsErrorKind::NotEmpty, op, path.as_path()));
        }
        volume.unlink(&slot.key, now);
        state.record(scope, op, &[path]);
        Ok(())
    }

    /// Removes the directory with its content.
    fn remove_tree(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        _parallelism: usize,
    ) -> FsResult<RemoveStats> {
        let op = "remove_tree";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, path.as_path())?;
        let slot = state.slot(path, op)?;
        if state.slot_inode(&slot).is_none() {
            return Err(fs_error(FsErrorKind::NotFound, op, path.as_path()));
        }
        let volume = state.volume_at_mut(slot.vol, op, path.as_path())?;
        let mut stats = RemoveStats::default();
        let keys = volume.subtree(&slot.key);
        for key in keys.iter().rev() {
            if let Some(inode) = volume.inode_at(key) {
                if inode.is_dir() {
                    stats.directories += 1;
                } else {
                    stats.files += 1;
                    stats.bytes = stats.bytes.saturating_add(inode.size());
                }
            }
            volume.unlink(key, now);
        }
        state.record(scope, op, &[path]);
        Ok(stats)
    }

    /// Creates the directory with the mode.
    fn create_dir(&self, scope: &TxScope, path: &AbsPath, mode: u32) -> FsResult<()> {
        let op = "create_dir";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, path.as_path())?;
        let slot = state.slot(path, op)?;
        if state.slot_inode(&slot).is_some() {
            return Err(fs_error(FsErrorKind::Exists, op, path.as_path()));
        }
        let inode = Inode::new(FileKind::Directory, mode, state.account, now);
        state.insert(&slot, inode, op, path.as_path())?;
        state.record(scope, op, &[path]);
        Ok(())
    }

    /// Creates a special node.
    fn create_node(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        node: SpecialNode,
        mode: Option<u32>,
    ) -> FsResult<()> {
        let op = "create_node";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, path.as_path())?;
        let slot = state.slot(path, op)?;
        if state.slot_inode(&slot).is_some() {
            return Err(fs_error(FsErrorKind::Exists, op, path.as_path()));
        }
        let mut inode = Inode::new(FileKind::Special, mode.unwrap_or(0o644), state.account, now);
        inode.node = Some(node);
        state.insert(&slot, inode, op, path.as_path())?;
        state.record(scope, op, &[path]);
        Ok(())
    }

    /// Creates a link to the target.
    fn create_link(
        &self,
        scope: &TxScope,
        target: &Path,
        link: &AbsPath,
        kind: LinkKind,
    ) -> FsResult<()> {
        let op = "create_link";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, link.as_path())?;
        let slot = state.slot(link, op)?;
        if state.slot_inode(&slot).is_some() {
            return Err(fs_error(FsErrorKind::Exists, op, link.as_path()));
        }
        let file_kind = match kind {
            LinkKind::Junction => FileKind::Junction,
            LinkKind::SymlinkFile | LinkKind::SymlinkDirectory => FileKind::Symlink,
        };
        let mut inode = Inode::new(file_kind, LINK_MODE, state.account, now);
        inode.link_target = Some(target.to_path_buf());
        state.insert(&slot, inode, op, link.as_path())?;
        state.record(scope, op, &[link]);
        Ok(())
    }

    /// Changes the metadata of the path.
    fn set_meta(&self, scope: &TxScope, path: &AbsPath, change: &MetaChange) -> FsResult<()> {
        let op = "set_meta";
        let native = path.as_path().to_path_buf();
        self.change_inode(scope, op, path, true, |volume, id, _now| {
            let features = volume.info.features;
            if !features.xattr
                && (!change.set_xattrs.is_empty() || !change.remove_xattrs.is_empty())
            {
                return Err(fs_error(FsErrorKind::Unsupported, op, &native));
            }
            if !features.acl && change.acl.is_some() {
                return Err(fs_error(FsErrorKind::Unsupported, op, &native));
            }
            let inode = volume
                .inodes
                .get_mut(&id)
                .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, &native))?;
            apply_change(inode, change);
            Ok(())
        })
    }

    /// Restores the metadata of the path.
    fn restore_meta(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        meta: &ExtendedMeta,
    ) -> FsResult<MetaTransferReport> {
        let op = "restore_meta";
        let native = path.as_path().to_path_buf();
        let mut report = MetaTransferReport::default();
        let account = self.lock().account;
        self.change_inode(scope, op, path, false, |volume, id, _now| {
            let features = volume.info.features;
            let inode = volume
                .inodes
                .get_mut(&id)
                .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, &native))?;
            report = restore_into(inode, meta, features, account);
            Ok(())
        })?;
        Ok(report)
    }

    /// Truncates the file to the length.
    fn truncate(&self, scope: &TxScope, path: &AbsPath, length: u64) -> FsResult<()> {
        let op = "truncate";
        let native = path.as_path().to_path_buf();
        self.change_inode(scope, op, path, true, |volume, id, now| {
            let current = volume
                .inodes
                .get(&id)
                .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, &native))?;
            if current.is_dir() {
                return Err(fs_error(FsErrorKind::IsADirectory, op, &native));
            }
            let grow = length.saturating_sub(to_u64(current.content.len()));
            volume.ensure_room(grow, op, &native)?;
            let new_size =
                usize::try_from(length).map_err(|_| fs_error(FsErrorKind::NoSpace, op, &native))?;
            if let Some(inode) = volume.inodes.get_mut(&id) {
                inode.content.resize(new_size, 0);
                inode.modified_ns = now;
            }
            Ok(())
        })
    }

    /// Does nothing, because the directory is in memory.
    fn sync_dir(&self, _scope: &TxScope, dir: &AbsPath) -> FsResult<()> {
        let native = dir.as_path();
        let mut state = self.lock();
        state.check_fault("sync_dir", native)?;
        let resolved = state.existing(native, true, "sync_dir")?;
        match state.inode(&resolved) {
            Some((_, inode)) if inode.is_dir() => Ok(()),
            _ => Err(fs_error(FsErrorKind::NotADirectory, "sync_dir", native)),
        }
    }

    /// Locks the file exclusively.
    fn lock_exclusive(&self, path: &AbsPath, _timeout: Duration) -> FsResult<Box<dyn FileLock>> {
        let op = "lock_exclusive";
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, path.as_path())?;
        if state.locks.contains(path) {
            return Err(fs_error(FsErrorKind::InUse, op, path.as_path()));
        }
        let slot = state.slot(path, op)?;
        match state.slot_inode(&slot) {
            Some((_, inode)) if inode.is_dir() => {
                return Err(fs_error(FsErrorKind::IsADirectory, op, path.as_path()));
            }
            Some(_) => {}
            None => {
                let inode = Inode::new(FileKind::File, DEFAULT_FILE_MODE, state.account, now);
                state.insert(&slot, inode, op, path.as_path())?;
            }
        }
        state.locks.push(path.clone());
        Ok(Box::new(VfsLock {
            shared: Arc::clone(&self.shared),
            path: path.clone(),
        }))
    }

    /// Marks the path as hidden.
    fn mark_hidden(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        let op = "mark_hidden";
        let native = path.as_path().to_path_buf();
        self.change_inode(scope, op, path, false, |volume, id, _now| {
            let inode = volume
                .inodes
                .get_mut(&id)
                .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, &native))?;
            inode.windows_attributes |=
                FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED;
            Ok(())
        })
    }
}

pub(super) struct CopySource {
    pub(super) content: Vec<u8>,
    pub(super) mode: u32,
    pub(super) streams: BTreeMap<String, Vec<u8>>,
}

/// Returns the content of the source for a copy.
pub(super) fn copy_source(
    state: &State,
    source: &Resolved,
    op: &str,
    path: &AbsPath,
) -> FsResult<CopySource> {
    match state.inode(source) {
        None => Err(fs_error(FsErrorKind::NotFound, op, path.as_path())),
        Some((_, inode)) if inode.kind != FileKind::File => {
            Err(fs_error(FsErrorKind::IsADirectory, op, path.as_path()))
        }
        Some((_, inode)) => Ok(CopySource {
            content: inode.content.clone(),
            mode: inode.mode,
            streams: inode.streams.clone(),
        }),
    }
}

/// Applies the change of the metadata to the inode.
pub(super) fn apply_change(inode: &mut Inode, change: &MetaChange) {
    if let Some(mode) = change.mode {
        inode.mode = mode;
    }
    if let Some(uid) = change.uid {
        inode.uid = uid;
    }
    if let Some(gid) = change.gid {
        inode.gid = gid;
    }
    if let Some(modified) = change.modified_ns {
        inode.modified_ns = modified;
    }
    if let Some(accessed) = change.accessed_ns {
        inode.accessed_ns = accessed;
    }
    if let Some(created) = change.created_ns {
        inode.created_ns = created;
    }
    for xattr in &change.set_xattrs {
        inode.xattrs.retain(|known| known.name != xattr.name);
        inode.xattrs.push(xattr.clone());
    }
    inode
        .xattrs
        .retain(|known| !change.remove_xattrs.contains(&known.name));
    inode
        .xattrs
        .sort_by(|left, right| left.name.cmp(&right.name));
    if let Some(acl) = &change.acl {
        inode.acl = Some(acl.clone());
    }
    inode.windows_attributes |= change.set_windows_attributes;
    inode.windows_attributes &= !change.clear_windows_attributes;
}

/// Applies `meta` to `inode`. An account other than the superuser cannot hand
/// an entry to another user or group, so the ownership of such a record is
/// reported as not transferred, as the real back-ends do.
pub(super) fn restore_into(
    inode: &mut Inode,
    meta: &ExtendedMeta,
    features: FsFeatures,
    account: Account,
) -> MetaTransferReport {
    let mut report = MetaTransferReport::default();
    let basic = &meta.basic;
    inode.mode = basic.mode;
    let privileged = account.uid == SUPERUSER_UID;
    let mut ownership_kept_back = false;
    for (current, wanted, own) in [
        (&mut inode.uid, basic.uid, account.uid),
        (&mut inode.gid, basic.gid, account.gid),
    ] {
        match wanted {
            Some(id) if privileged || id == own || id == *current => *current = id,
            Some(_) => ownership_kept_back = true,
            None => {}
        }
    }
    if ownership_kept_back {
        report.not_transferred.push("owner".to_owned());
    }
    inode.modified_ns = basic.modified_ns;
    if let Some(accessed) = basic.accessed_ns {
        inode.accessed_ns = accessed;
    }
    if let Some(created) = basic.created_ns {
        inode.created_ns = created;
    }
    inode.windows_attributes = basic.windows_attributes;
    inode.flags = meta.flags;
    if features.xattr {
        inode.xattrs.clone_from(&meta.xattrs);
    } else {
        report.not_transferred.extend(
            meta.xattrs
                .iter()
                .map(|xattr| format!("xattr:{}", xattr.name.to_string_lossy())),
        );
    }
    match (&meta.acl, features.acl) {
        (Some(acl), true) => inode.acl = Some(acl.clone()),
        (Some(_), false) => report.not_transferred.push("acl".to_owned()),
        (None, _) => inode.acl = None,
    }
    if meta.account_sid.is_some() {
        report.not_transferred.push("account".to_owned());
    }
    report
}

pub(super) struct VfsReader {
    pub(super) data: Vec<u8>,
    pub(super) position: u64,
    pub(super) meta: FileMeta,
    pub(super) max_chunk: Option<usize>,
}

impl Read for VfsReader {
    /// Reads bytes from the file.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let start = usize::try_from(self.position)
            .unwrap_or(usize::MAX)
            .min(self.data.len());
        let remaining = self.data.get(start..).unwrap_or_default();
        let limit = self.max_chunk.unwrap_or(usize::MAX);
        let count = buf.len().min(remaining.len()).min(limit);
        for (slot, byte) in buf.iter_mut().zip(remaining).take(count) {
            *slot = *byte;
        }
        self.position = self.position.saturating_add(to_u64(count));
        Ok(count)
    }
}

impl Seek for VfsReader {
    /// Moves the position of the reader.
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.position = seek_target(self.position, to_u64(self.data.len()), position)?;
        Ok(self.position)
    }
}

impl ReadHandle for VfsReader {
    /// Returns the metadata of the file.
    fn meta(&self) -> FsResult<FileMeta> {
        Ok(self.meta.clone())
    }

    /// Returns the bytes of the file when they are available at once.
    fn as_bytes(&self) -> Option<&[u8]> {
        match self.max_chunk {
            Some(_) => None,
            None => Some(&self.data),
        }
    }
}

/// Computes the new position for the seek.
pub(super) fn seek_target(current: u64, end: u64, position: SeekFrom) -> io::Result<u64> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "seek before the start of the file",
        )
    };
    match position {
        SeekFrom::Start(offset) => Ok(offset),
        SeekFrom::End(delta) => end.checked_add_signed(delta).ok_or_else(invalid),
        SeekFrom::Current(delta) => current.checked_add_signed(delta).ok_or_else(invalid),
    }
}

pub(super) struct VfsWriter {
    pub(super) shared: Arc<Shared>,
    pub(super) vol: usize,
    pub(super) inode: u64,
    pub(super) stream: Option<String>,
    pub(super) path: AbsPath,
    pub(super) position: u64,
}

impl VfsWriter {
    /// Applies the change to the data of the file.
    pub(super) fn with_data<T>(
        &self,
        change: impl FnOnce(&mut Vec<u8>, &Volume) -> io::Result<T>,
    ) -> io::Result<T> {
        let now = self.shared.now();
        let mut state = self.shared.lock();
        let volume = state
            .volumes
            .get_mut(self.vol)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let mut inode = volume
            .inodes
            .remove(&self.inode)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let result = {
            let data = match &self.stream {
                Some(name) => inode.streams.entry(name.clone()).or_default(),
                None => &mut inode.content,
            };
            change(data, volume)
        };
        if result.is_ok() {
            inode.modified_ns = now;
            inode.changed_ns = now;
        }
        volume.inodes.insert(self.inode, inode);
        result
    }
}

/// Builds the error of a full volume.
pub(super) fn no_space() -> io::Error {
    io::Error::new(
        io::ErrorKind::StorageFull,
        "no space left on the virtual volume",
    )
}

impl Write for VfsWriter {
    /// Writes bytes to the file.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let start = usize::try_from(self.position).map_err(|_| no_space())?;
        let written = self.with_data(|data, volume| {
            let end = start.saturating_add(buf.len());
            let grow = to_u64(end.saturating_sub(data.len()));
            if let Some(capacity) = volume.capacity
                && volume
                    .used()
                    .saturating_add(to_u64(data.len()))
                    .saturating_add(grow)
                    > capacity
            {
                return Err(no_space());
            }
            if data.len() < end {
                data.resize(end, 0);
            }
            if let Some(window) = data.get_mut(start..end) {
                window.copy_from_slice(buf);
            }
            Ok(buf.len())
        })?;
        self.position = self.position.saturating_add(to_u64(written));
        Ok(written)
    }

    /// Does nothing, because the data are in memory.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for VfsWriter {
    /// Moves the position of the writer.
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let end = self.with_data(|data, _| Ok(to_u64(data.len())))?;
        self.position = seek_target(self.position, end, position)?;
        Ok(self.position)
    }
}

impl WriteHandle for VfsWriter {
    /// Returns the path of the writer.
    fn path(&self) -> &AbsPath {
        &self.path
    }

    /// Does nothing, because the data are in memory.
    fn sync(&mut self, _durability: nurt_contracts::fs::Durability) -> FsResult<()> {
        self.with_data(|_, _| Ok(()))
            .map_err(|_| fs_error(FsErrorKind::Io, "sync", self.path.as_path()))
    }

    /// Sets the length of the file.
    fn set_length(&mut self, length: u64) -> FsResult<()> {
        let path = self.path.as_path().to_path_buf();
        let new_size = usize::try_from(length)
            .map_err(|_| fs_error(FsErrorKind::NoSpace, "set_length", &path))?;
        self.with_data(|data, volume| {
            let grow = to_u64(new_size.saturating_sub(data.len()));
            if let Some(capacity) = volume.capacity
                && volume
                    .used()
                    .saturating_add(to_u64(data.len()))
                    .saturating_add(grow)
                    > capacity
            {
                return Err(no_space());
            }
            data.resize(new_size, 0);
            Ok(())
        })
        .map_err(|error| {
            let kind = if error.kind() == io::ErrorKind::StorageFull {
                FsErrorKind::NoSpace
            } else {
                FsErrorKind::Io
            };
            fs_error(kind, "set_length", &path)
        })
    }

    /// Applies the metadata to the file.
    fn apply_meta(&mut self, meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
        let mut state = self.shared.lock();
        let account = state.account;
        let volume = state
            .volumes
            .get_mut(self.vol)
            .ok_or_else(|| fs_error(FsErrorKind::Io, "apply_meta", self.path.as_path()))?;
        let features = volume.info.features;
        let inode = volume
            .inodes
            .get_mut(&self.inode)
            .ok_or_else(|| fs_error(FsErrorKind::Io, "apply_meta", self.path.as_path()))?;
        let modified = inode.modified_ns;
        let report = restore_into(inode, meta, features, account);
        inode.modified_ns = modified;
        Ok(report)
    }
}

pub(super) struct VfsLock {
    pub(super) shared: Arc<Shared>,
    pub(super) path: AbsPath,
}

impl FileLock for VfsLock {
    /// Returns the path of the lock.
    fn path(&self) -> &AbsPath {
        &self.path
    }
}

impl Drop for VfsLock {
    /// Releases the lock when it is dropped.
    fn drop(&mut self) {
        self.shared.lock().locks.retain(|held| held != &self.path);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
