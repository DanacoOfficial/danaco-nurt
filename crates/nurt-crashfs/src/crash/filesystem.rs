// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-crashfs::crash::filesystem
// Responsibility:   Implementation of the file system interface of the crash simulator, with its writer, reader and lock handles.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl CrashFs {
    /// Creates a file system from volume descriptions. Every volume starts
    /// with an empty root directory, already durable.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::InvalidPath`] when no volume is given or two
    /// volumes share a mount point.
    pub fn new(profile: CrashProfile, seed: u64, volumes: Vec<VolumeSpec>) -> FsResult<Self> {
        let mut mounts = HashSet::new();
        for volume in &volumes {
            if !mounts.insert(volume.mount.clone()) {
                return Err(error(FsErrorKind::InvalidPath, "crashfs", &volume.mount));
            }
        }
        if volumes.is_empty() {
            return Err(FsError::new(FsErrorKind::InvalidPath, "crashfs", None));
        }
        let volumes = volumes
            .into_iter()
            .zip(FIRST_DEVICE..)
            .map(|(spec, dev)| {
                let image = Image::new(CLOCK_START_NS);
                Volume {
                    spec,
                    dev,
                    live: image.clone(),
                    durable: image,
                    pending: Vec::new(),
                    inits: NodeMap::default(),
                    next_seq: 0,
                }
            })
            .collect();
        let state = State {
            profile,
            seed,
            volumes,
            next_ino: ROOT_NODE + 1,
            clock_ns: CLOCK_START_NS,
            stats: CrashStats::default(),
            crash_at: None,
            halted: false,
            generation: 0,
            temp_counter: 0,
            locks: HashSet::new(),
            failpoints: None,
        };
        Ok(Self {
            shared: Arc::new(Shared {
                state: Mutex::new(state),
            }),
        })
    }

    /// Locks and returns the state of the file system.
    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.shared.lock()
    }

    /// Persistence profile.
    #[must_use]
    pub fn profile(&self) -> CrashProfile {
        self.state().profile
    }

    /// Links the system to a failpoint registry: a crash decided by the
    /// registry stops the system, and a crash triggered by
    /// [`CrashFs::arm_crash_at_call`] is reported to the registry.
    pub fn attach_failpoints(&self, failpoints: Arc<SeededFailpoints>) {
        self.state().failpoints = Some(failpoints);
    }

    /// Removes the link to the failpoint registry.
    pub fn detach_failpoints(&self) {
        self.state().failpoints = None;
    }

    /// Stops the system when call number `call` (counted from one, see
    /// [`CrashStats::calls`]) begins; that call has no effect.
    pub fn arm_crash_at_call(&self, call: u64) {
        self.state().crash_at = Some(call);
    }

    /// Cancels the crash armed by [`CrashFs::arm_crash_at_call`] when it was
    /// not reached.
    pub fn disarm_crash(&self) {
        self.state().crash_at = None;
    }

    /// Stops the system now, as a crash decided by the caller.
    pub fn halt(&self) {
        self.state().halt();
    }

    /// Whether the system is stopped and waits for [`CrashFs::crash`].
    #[must_use]
    pub fn is_halted(&self) -> bool {
        self.state().is_stopped()
    }

    /// Simulates power loss: builds the image from durable state and a
    /// seeded selection of pending operations, discards open handles and
    /// locks, detaches the failpoint registry of the interrupted run and
    /// restarts the system on that image.
    pub fn crash(&self) -> CrashSummary {
        self.state().crash()
    }

    /// Makes every pending operation durable, as `sync(2)` does.
    pub fn sync_all(&self) {
        let mut state = self.state();
        for vol in 0..state.volumes.len() {
            state.make_durable(vol, |_| true);
        }
    }

    /// Number of operations not yet durable.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.state()
            .volumes
            .iter()
            .map(|volume| volume.pending.len())
            .sum()
    }

    /// Counters since creation or the last [`CrashFs::reset_stats`].
    #[must_use]
    pub fn stats(&self) -> CrashStats {
        self.state().stats
    }

    /// Resets the counters; the call counter used by
    /// [`CrashFs::arm_crash_at_call`] restarts at zero.
    pub fn reset_stats(&self) {
        self.state().stats = CrashStats::default();
    }

    /// Creates the handle of the node.
    pub(super) fn handle(
        &self,
        vol: usize,
        id: NodeId,
        path: AbsPath,
        generation: u64,
    ) -> Box<dyn WriteHandle> {
        Box::new(CrashWriter {
            shared: Arc::clone(&self.shared),
            vol,
            id,
            path,
            position: 0,
            generation,
        })
    }

    /// Removes the entry at the path.
    pub(super) fn remove_entry(
        state: &mut State,
        path: &AbsPath,
        op: &str,
        directory: bool,
    ) -> FsResult<()> {
        let (slot, id) = state.existing_slot(path, op)?;
        let node = state
            .volume_at(slot.vol, op, path)?
            .live
            .nodes
            .get(&id)
            .ok_or_else(|| error(FsErrorKind::NotFound, op, path))?;
        match (&node.body, directory) {
            (Body::Dir(_), false) => return Err(error(FsErrorKind::IsADirectory, op, path)),
            (Body::Dir(entries), true) if !entries.is_empty() => {
                return Err(error(FsErrorKind::NotEmpty, op, path));
            }
            (Body::File(_) | Body::Link(..), true) => {
                return Err(error(FsErrorKind::NotADirectory, op, path));
            }
            _ => {}
        }
        if path == &state.volume_at(slot.vol, op, path)?.spec.mount {
            return Err(error(FsErrorKind::InvalidPath, op, path));
        }
        state.stats.removals += 1;
        state.push(slot.vol, Op::Unlink { at: slot.at, id });
        Ok(())
    }

    /// Checks that the target of a rename is allowed.
    pub(super) fn check_rename_target(
        state: &State,
        from: &Located,
        to: &Slot,
        mode: RenameMode,
        path: &AbsPath,
    ) -> FsResult<()> {
        let Some(existing) = to.existing else {
            return Ok(());
        };
        if mode == RenameMode::NoReplace {
            return Err(error(FsErrorKind::Exists, "rename", path));
        }
        let nodes = &state.volume_at(to.vol, "rename", path)?.live.nodes;
        let source_dir = matches!(
            nodes.get(&from.id).map(|node| &node.body),
            Some(Body::Dir(_))
        );
        match nodes.get(&existing).map(|node| &node.body) {
            Some(Body::Dir(_)) if !source_dir => {
                Err(error(FsErrorKind::IsADirectory, "rename", path))
            }
            Some(Body::Dir(entries)) if !entries.is_empty() => {
                Err(error(FsErrorKind::NotEmpty, "rename", path))
            }
            Some(Body::File(_) | Body::Link(..)) if source_dir => {
                Err(error(FsErrorKind::NotADirectory, "rename", path))
            }
            _ => Ok(()),
        }
    }

    /// Fails when `inner` lies inside the directory `outer`.
    pub(super) fn check_not_inside(outer: &AbsPath, inner: &AbsPath, op: &str) -> FsResult<()> {
        if inner != outer && inner.starts_with(outer) {
            return Err(error(FsErrorKind::InvalidPath, op, inner));
        }
        Ok(())
    }

    /// Returns the located source of the path.
    pub(super) fn source(state: &State, path: &AbsPath, op: &str) -> FsResult<(Located, Entry)> {
        let located = state.resolve(path, Follow::NoFollow, op)?;
        let parent = located
            .parent
            .clone()
            .ok_or_else(|| error(FsErrorKind::InvalidPath, op, path))?;
        Ok((located, parent))
    }

    /// Returns the content of the file at the path.
    pub(super) fn file_content(
        state: &State,
        path: &AbsPath,
        op: &str,
    ) -> FsResult<(Located, Arc<Vec<u8>>, Meta)> {
        let located = state.resolve(path, Follow::Follow, op)?;
        let node = state.node(&located)?;
        match &node.body {
            Body::File(data) => Ok((located.clone(), Arc::clone(data), node.meta.clone())),
            Body::Dir(_) => Err(error(FsErrorKind::IsADirectory, op, path)),
            Body::Link(..) => Err(error(FsErrorKind::InvalidPath, op, path)),
        }
    }

    /// Copies or clones the file to the destination.
    pub(super) fn duplicate(&self, src: &AbsPath, dst: &AbsPath, clone: bool) -> FsResult<u64> {
        let op = if clone { "clone_file" } else { "copy_file" };
        let mut state = self.state();
        state.enter(op, dst)?;
        let (source, data, meta) = Self::file_content(&state, src, op)?;
        let slot = state.slot(dst, op)?;
        if clone {
            if !state.volume_at(slot.vol, op, dst)?.spec.features.reflink {
                return Err(error(FsErrorKind::Unsupported, op, dst));
            }
            if source.vol != slot.vol {
                return Err(error(FsErrorKind::CrossDevice, op, dst));
            }
        }
        let size = data.len() as u64;
        state.check_space(slot.vol, size, 0, op, dst)?;
        let id = state.create_file(&slot, dst, op)?;
        let now = state.now();
        let mode = meta.mode;
        let mut copied = Meta::new(mode, now);
        copied.xattrs = meta.xattrs;
        state.push(slot.vol, Op::Content { id, data });
        state.push(
            slot.vol,
            Op::Meta {
                id,
                meta: Box::new(copied),
            },
        );
        if clone {
            state.stats.clones += 1;
        } else {
            state.stats.bytes_copied += size;
        }
        Ok(size)
    }

    /// Returns the metadata restored from the extended metadata.
    pub(super) fn restored_meta(
        spec: &VolumeSpec,
        current: &Meta,
        meta: &ExtendedMeta,
    ) -> (Meta, MetaTransferReport) {
        let mut report = MetaTransferReport::default();
        let mut next = current.clone();
        next.mode = meta.basic.mode;
        next.uid = meta.basic.uid.unwrap_or(current.uid);
        next.gid = meta.basic.gid.unwrap_or(current.gid);
        next.modified_ns = meta.basic.modified_ns;
        next.accessed_ns = meta.basic.accessed_ns.unwrap_or(current.accessed_ns);
        next.created_ns = meta.basic.created_ns.unwrap_or(current.created_ns);
        next.windows_attributes = meta.basic.windows_attributes;
        next.flags = meta.flags;
        if spec.features.xattr {
            next.xattrs.clone_from(&meta.xattrs);
        } else {
            report.not_transferred.extend(
                meta.xattrs
                    .iter()
                    .map(|xattr| format!("xattr:{}", xattr.name.to_string_lossy())),
            );
        }
        if spec.features.acl {
            next.acl.clone_from(&meta.acl);
        } else if meta.acl.is_some() {
            report.not_transferred.push("acl".to_owned());
        }
        if meta.account_sid.is_some() {
            report.not_transferred.push("account".to_owned());
        }
        report.not_transferred.extend(
            meta.streams
                .iter()
                .map(|stream| format!("stream:{}", stream.name)),
        );
        (next, report)
    }

    /// Returns the metadata after the change.
    pub(super) fn changed_meta(
        spec: &VolumeSpec,
        current: &Meta,
        change: &MetaChange,
        now: i64,
        path: &AbsPath,
    ) -> FsResult<Meta> {
        let wants_xattrs = !change.set_xattrs.is_empty() || !change.remove_xattrs.is_empty();
        if (wants_xattrs && !spec.features.xattr) || (change.acl.is_some() && !spec.features.acl) {
            return Err(error(FsErrorKind::Unsupported, "set_meta", path));
        }
        let mut next = current.clone();
        next.mode = change.mode.unwrap_or(next.mode);
        next.uid = change.uid.unwrap_or(next.uid);
        next.gid = change.gid.unwrap_or(next.gid);
        next.modified_ns = change.modified_ns.unwrap_or(next.modified_ns);
        next.accessed_ns = change.accessed_ns.unwrap_or(next.accessed_ns);
        next.created_ns = change.created_ns.unwrap_or(next.created_ns);
        next.xattrs
            .retain(|xattr| !change.remove_xattrs.contains(&xattr.name));
        for xattr in &change.set_xattrs {
            next.xattrs.retain(|existing| existing.name != xattr.name);
            next.xattrs.push(xattr.clone());
        }
        next.xattrs.sort_by(|a, b| a.name.cmp(&b.name));
        if change.acl.is_some() {
            next.acl.clone_from(&change.acl);
        }
        next.windows_attributes = (next.windows_attributes | change.set_windows_attributes)
            & !change.clear_windows_attributes;
        next.changed_ns = now;
        Ok(next)
    }

    /// Updates the metadata of the path.
    pub(super) fn update_meta(
        &self,
        path: &AbsPath,
        op: &str,
        follow: Follow,
        change: impl FnOnce(&VolumeSpec, &Meta, i64) -> FsResult<(Meta, MetaTransferReport)>,
    ) -> FsResult<MetaTransferReport> {
        let mut state = self.state();
        state.enter(op, path)?;
        let located = state.resolve(path, follow, op)?;
        let current = state.node(&located)?.meta.clone();
        let now = state.now();
        let (meta, report) = change(&state.volume_at(located.vol, op, path)?.spec, &current, now)?;
        state.push(
            located.vol,
            Op::Meta {
                id: located.id,
                meta: Box::new(meta),
            },
        );
        Ok(report)
    }

    /// Returns the entries of the tree to remove.
    pub(super) fn remove_tree_entries(
        state: &State,
        root: &Located,
    ) -> Vec<(Entry, NodeId, bool, u64)> {
        let Some(volume) = state.volumes.get(root.vol) else {
            return Vec::new();
        };
        let nodes = &volume.live.nodes;
        let mut order = Vec::new();
        let mut stack = vec![(root.parent.clone(), root.id, false)];
        while let Some((entry, id, expanded)) = stack.pop() {
            let Some(node) = nodes.get(&id) else {
                continue;
            };
            match (&node.body, expanded) {
                (Body::Dir(entries), false) => {
                    stack.push((entry, id, true));
                    for (name, child) in entries.iter().rev() {
                        stack.push((
                            Some(Entry {
                                dir: id,
                                name: name.clone(),
                            }),
                            *child,
                            false,
                        ));
                    }
                }
                (body, _) => {
                    if let Some(entry) = entry {
                        let is_dir = matches!(body, Body::Dir(_));
                        order.push((entry, id, is_dir, Image::node_size(node)));
                    }
                }
            }
        }
        order
    }
}

impl Fs for CrashFs {
    /// Returns the metadata of the path.
    fn metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<FileMeta> {
        let mut state = self.state();
        state.check_read("metadata", path)?;
        let located = state.resolve(path, follow, "metadata")?;
        let node = state.node(&located)?;
        Ok(state.file_meta(located.vol, located.id, node))
    }

    /// Returns the extended metadata of the path.
    fn extended_metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<ExtendedMeta> {
        let mut state = self.state();
        state.check_read("extended_metadata", path)?;
        let located = state.resolve(path, follow, "extended_metadata")?;
        let node = state.node(&located)?;
        let link_target = match &node.body {
            Body::Link(target, _) => Some(target.clone()),
            _ => None,
        };
        Ok(ExtendedMeta {
            basic: state.file_meta(located.vol, located.id, node),
            xattrs: node.meta.xattrs.clone(),
            acl: node.meta.acl.clone(),
            account_sid: None,
            flags: node.meta.flags,
            streams: Vec::new(),
            link_target,
        })
    }

    /// Opens the file at the path for reading.
    fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
        let mut state = self.state();
        state.check_read("open_read", path)?;
        let (located, data, _) = Self::file_content(&state, path, "open_read")?;
        let node = state.node(&located)?;
        let meta = state.file_meta(located.vol, located.id, node);
        Ok(Box::new(CrashReader {
            data,
            position: 0,
            meta,
        }))
    }

    /// Opens the stream of the file for reading.
    fn open_stream_read(&self, path: &AbsPath, _stream: &str) -> FsResult<Box<dyn ReadHandle>> {
        Err(error(FsErrorKind::Unsupported, "open_stream_read", path))
    }

    /// Lists the entries of the directory.
    fn read_dir<'a>(
        &'a self,
        path: &AbsPath,
    ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
        let mut state = self.state();
        state.check_read("read_dir", path)?;
        let located = state.resolve(path, Follow::Follow, "read_dir")?;
        let nodes = &state.volume_at(located.vol, "read_dir", path)?.live.nodes;
        let Some(Body::Dir(entries)) = nodes.get(&located.id).map(|node| &node.body) else {
            return Err(error(FsErrorKind::NotADirectory, "read_dir", path));
        };
        let listed: Vec<FsResult<DirEntry>> = entries
            .iter()
            .map(|(name, child)| {
                let kind = nodes.get(child).map(|node| match &node.body {
                    Body::File(_) => FileKind::File,
                    Body::Dir(_) => FileKind::Directory,
                    Body::Link(_, LinkKind::Junction) => FileKind::Junction,
                    Body::Link(..) => FileKind::Symlink,
                });
                Ok(DirEntry {
                    name: name.clone(),
                    kind,
                })
            })
            .collect();
        Ok(Box::new(listed.into_iter()))
    }

    /// Returns the target of the symbolic link.
    fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
        let mut state = self.state();
        state.check_read("read_link", path)?;
        let located = state.resolve(path, Follow::NoFollow, "read_link")?;
        match &state.node(&located)?.body {
            Body::Link(target, _) => Ok(target.clone()),
            _ => Err(error(FsErrorKind::InvalidPath, "read_link", path)),
        }
    }

    /// Returns the resolved path.
    fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
        let mut state = self.state();
        state.check_read("real_path", path)?;
        let mut current = path.clone();
        for _ in 0..=MAX_LINK_DEPTH {
            let located = state.resolve(&current, Follow::NoFollow, "real_path")?;
            let Body::Link(target, _) = &state.node(&located)?.body else {
                return Ok(located.path);
            };
            let dir = located
                .path
                .parent()
                .ok_or_else(|| error(FsErrorKind::InvalidPath, "real_path", path))?;
            current = State::link_path(&dir, target, &[], "real_path", path)?;
        }
        Err(error(FsErrorKind::Loop, "real_path", path))
    }

    /// Returns the hash of the content of the file.
    fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
        let mut state = self.state();
        state.check_read("content_hash", path)?;
        let (_, data, _) = Self::file_content(&state, path, "content_hash")?;
        Ok(ContentHash(Sha256::digest(data.as_slice()).into()))
    }

    /// Returns the information about the volume of the path.
    fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
        let state = self.state();
        let vol = state
            .volume_of(path)
            .ok_or_else(|| error(FsErrorKind::NotFound, "volume", path))?;
        let volume = state.volume_at(vol, "volume", path)?;
        Ok(VolumeInfo {
            id: VolumeId {
                dev: volume.dev,
                uuid: None,
                subvolume: 0,
            },
            mount: volume.spec.mount.clone(),
            fs_type: volume.spec.fs_type.clone(),
            kind: volume.spec.kind,
            features: volume.spec.features,
            rotational: false,
            read_only: false,
        })
    }

    /// Returns the space information of the volume.
    fn space(&self, volume: &VolumeId) -> FsResult<SpaceInfo> {
        let state = self.state();
        let found = state
            .volumes
            .iter()
            .find(|candidate| candidate.dev == volume.dev)
            .ok_or_else(|| FsError::new(FsErrorKind::NotFound, "space", None))?;
        let used = found.live.used_bytes;
        let total = found
            .spec
            .quota_bytes
            .map_or(found.spec.capacity_bytes, |quota| {
                quota.min(found.spec.capacity_bytes)
            });
        Ok(SpaceInfo {
            total,
            available: total.saturating_sub(used),
            quota_remaining: found
                .spec
                .quota_bytes
                .map(|quota| quota.saturating_sub(used)),
            quota_limit: found.spec.quota_bytes,
            purgeable_system: None,
        })
    }

    /// Returns the key that identifies the path.
    fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
        self.volume(path)?;
        Ok(PathKey(
            path.as_path().as_os_str().as_encoded_bytes().to_vec(),
        ))
    }

    /// Returns the holders of the file.
    fn holders(&self, path: &AbsPath) -> FsResult<Vec<Holder>> {
        self.metadata(path, Follow::NoFollow)?;
        Ok(Vec::new())
    }

    /// Reports whether the directory can be written.
    fn can_write_dir(&self, dir: &AbsPath) -> FsResult<bool> {
        let meta = self.metadata(dir, Follow::Follow)?;
        if meta.kind != FileKind::Directory {
            return Err(error(FsErrorKind::NotADirectory, "can_write_dir", dir));
        }
        Ok(true)
    }
}

impl FsWrite for CrashFs {
    /// Creates a temporary file in the directory.
    fn create_temp_in(
        &self,
        _scope: &TxScope,
        dir: &AbsPath,
        name_hint: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        let mut state = self.state();
        state.enter("create_temp_in", dir)?;
        let located = state.resolve(dir, Follow::Follow, "create_temp_in")?;
        let name = {
            let State {
                volumes,
                temp_counter,
                ..
            } = &mut *state;
            let node = volumes
                .get(located.vol)
                .and_then(|volume| volume.live.nodes.get(&located.id))
                .ok_or_else(|| error(FsErrorKind::NotFound, "lookup", &located.path))?;
            let Body::Dir(entries) = &node.body else {
                return Err(error(FsErrorKind::NotADirectory, "create_temp_in", dir));
            };
            loop {
                *temp_counter += 1;
                let candidate = OsString::from(format!("{name_hint}{temp_counter:08x}"));
                if !entries.contains_key(&candidate) {
                    break candidate;
                }
            }
        };
        let path = State::join(dir, &name, "create_temp_in", dir)?;
        let slot = Slot {
            vol: located.vol,
            at: Entry {
                dir: located.id,
                name,
            },
            existing: None,
        };
        let id = state.create_file(&slot, &path, "create_temp_in")?;
        let generation = state.generation;
        Ok(self.handle(located.vol, id, path, generation))
    }

    /// Creates a new file at the path.
    fn create_new(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        let mut state = self.state();
        state.enter("create_new", path)?;
        let slot = state.slot(path, "create_new")?;
        let id = state.create_file(&slot, path, "create_new")?;
        let generation = state.generation;
        Ok(self.handle(slot.vol, id, path.clone(), generation))
    }

    /// Opens the existing file for writing in place.
    fn open_in_place(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        let mut state = self.state();
        state.enter("open_in_place", path)?;
        let (located, _, _) = Self::file_content(&state, path, "open_in_place")?;
        let generation = state.generation;
        Ok(self.handle(located.vol, located.id, path.clone(), generation))
    }

    /// Opens the stream of the file for writing.
    fn open_stream_write(
        &self,
        _scope: &TxScope,
        path: &AbsPath,
        _stream: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        Err(error(FsErrorKind::Unsupported, "open_stream_write", path))
    }

    /// Renames the path.
    fn rename(
        &self,
        _scope: &TxScope,
        from: &AbsPath,
        to: &AbsPath,
        mode: RenameMode,
    ) -> FsResult<()> {
        let mut state = self.state();
        state.enter("rename", from)?;
        let (source, from_entry) = Self::source(&state, from, "rename")?;
        let target = state.slot(to, "rename")?;
        if source.vol != target.vol {
            return Err(error(FsErrorKind::CrossDevice, "rename", to));
        }
        if mode == RenameMode::NoReplace
            && !state
                .volume_at(target.vol, "rename", to)?
                .spec
                .features
                .rename_noreplace
        {
            return Err(error(FsErrorKind::Unsupported, "rename", to));
        }
        if target.existing == Some(source.id) {
            return Ok(());
        }
        Self::check_not_inside(from, to, "rename")?;
        Self::check_rename_target(&state, &source, &target, mode, to)?;
        state.stats.renames += 1;
        state.push(
            source.vol,
            Op::Rename {
                from: from_entry,
                to: target.at,
                id: source.id,
            },
        );
        Ok(())
    }

    /// Exchanges the two paths.
    fn exchange(&self, _scope: &TxScope, a: &AbsPath, b: &AbsPath) -> FsResult<()> {
        let mut state = self.state();
        state.enter("exchange", a)?;
        let (first, a_entry) = Self::source(&state, a, "exchange")?;
        let (second, b_entry) = Self::source(&state, b, "exchange")?;
        if !state
            .volume_at(first.vol, "exchange", a)?
            .spec
            .features
            .exchange
        {
            return Err(error(FsErrorKind::Unsupported, "exchange", a));
        }
        if first.vol != second.vol {
            return Err(error(FsErrorKind::CrossDevice, "exchange", b));
        }
        Self::check_not_inside(a, b, "exchange")?;
        Self::check_not_inside(b, a, "exchange")?;
        state.stats.exchanges += 1;
        state.push(
            first.vol,
            Op::Exchange {
                a: a_entry,
                a_id: first.id,
                b: b_entry,
                b_id: second.id,
            },
        );
        Ok(())
    }

    /// Replaces the target and keeps a backup of it.
    fn replace_with_backup(
        &self,
        _scope: &TxScope,
        target: &AbsPath,
        replacement: &AbsPath,
        backup: &AbsPath,
    ) -> FsResult<()> {
        let mut state = self.state();
        state.enter("replace_with_backup", target)?;
        let (old, target_entry) = Self::source(&state, target, "replace_with_backup")?;
        if !state
            .volume_at(old.vol, "replace_with_backup", target)?
            .spec
            .features
            .replace_with_backup
        {
            return Err(error(
                FsErrorKind::Unsupported,
                "replace_with_backup",
                target,
            ));
        }
        let (new, replacement_entry) = Self::source(&state, replacement, "replace_with_backup")?;
        let backup_slot = state.slot(backup, "replace_with_backup")?;
        if old.vol != new.vol || old.vol != backup_slot.vol {
            return Err(error(
                FsErrorKind::CrossDevice,
                "replace_with_backup",
                replacement,
            ));
        }
        let nodes = &state
            .volume_at(old.vol, "replace_with_backup", target)?
            .live
            .nodes;
        let is_dir =
            |id: NodeId| matches!(nodes.get(&id).map(|node| &node.body), Some(Body::Dir(_)));
        if is_dir(old.id) || is_dir(new.id) || backup_slot.existing.is_some_and(is_dir) {
            return Err(error(
                FsErrorKind::IsADirectory,
                "replace_with_backup",
                target,
            ));
        }
        state.stats.renames += 2;
        state.push(
            old.vol,
            Op::ReplaceWithBackup {
                target: target_entry,
                target_id: old.id,
                replacement: replacement_entry,
                replacement_id: new.id,
                backup: backup_slot.at,
            },
        );
        Ok(())
    }

    /// Creates a hard link to the existing file.
    fn hard_link(&self, _scope: &TxScope, existing: &AbsPath, new: &AbsPath) -> FsResult<()> {
        let mut state = self.state();
        state.enter("hard_link", new)?;
        let source = state.resolve(existing, Follow::NoFollow, "hard_link")?;
        if !state
            .volume_at(source.vol, "hard_link", new)?
            .spec
            .features
            .hardlink
        {
            return Err(error(FsErrorKind::Unsupported, "hard_link", new));
        }
        if matches!(state.node(&source)?.body, Body::Dir(_)) {
            return Err(error(FsErrorKind::PermissionDenied, "hard_link", existing));
        }
        let slot = state.slot(new, "hard_link")?;
        if slot.vol != source.vol {
            return Err(error(FsErrorKind::CrossDevice, "hard_link", new));
        }
        if slot.existing.is_some() {
            return Err(error(FsErrorKind::Exists, "hard_link", new));
        }
        state.push(
            slot.vol,
            Op::Link {
                at: slot.at,
                id: source.id,
            },
        );
        Ok(())
    }

    /// Clones the file to the destination.
    fn clone_file(&self, _scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<()> {
        self.duplicate(src, dst, true).map(|_| ())
    }

    /// Copies the file to the destination.
    fn copy_file(&self, _scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64> {
        self.duplicate(src, dst, false)
    }

    /// Removes the file.
    fn remove_file(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        let mut state = self.state();
        state.enter("remove_file", path)?;
        Self::remove_entry(&mut state, path, "remove_file", false)
    }

    /// Removes the empty directory.
    fn remove_dir(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        let mut state = self.state();
        state.enter("remove_dir", path)?;
        Self::remove_entry(&mut state, path, "remove_dir", true)
    }

    /// Removes the directory with its content.
    fn remove_tree(
        &self,
        _scope: &TxScope,
        path: &AbsPath,
        _parallelism: usize,
    ) -> FsResult<RemoveStats> {
        let mut state = self.state();
        let root = state.resolve(path, Follow::NoFollow, "remove_tree")?;
        if root.parent.is_none() {
            return Err(error(FsErrorKind::InvalidPath, "remove_tree", path));
        }
        let mut removed = RemoveStats::default();
        for (entry, id, is_dir, bytes) in Self::remove_tree_entries(&state, &root) {
            state.enter("remove_tree", path)?;
            state.stats.removals += 1;
            state.push(root.vol, Op::Unlink { at: entry, id });
            if is_dir {
                removed.directories += 1;
            } else {
                removed.files += 1;
                removed.bytes += bytes;
            }
        }
        Ok(removed)
    }

    /// Creates the directory.
    fn create_dir(&self, _scope: &TxScope, path: &AbsPath, mode: u32) -> FsResult<()> {
        let mut state = self.state();
        state.enter("create_dir", path)?;
        let slot = state.slot(path, "create_dir")?;
        if slot.existing.is_some() {
            return Err(error(FsErrorKind::Exists, "create_dir", path));
        }
        state.check_space(slot.vol, 0, 1, "create_dir", path)?;
        let id = state.new_node(slot.vol, Body::Dir(BTreeMap::new()), mode);
        state.push(slot.vol, Op::Link { at: slot.at, id });
        Ok(())
    }

    /// Creates a symbolic link to the target.
    fn create_link(
        &self,
        _scope: &TxScope,
        target: &Path,
        link: &AbsPath,
        kind: LinkKind,
    ) -> FsResult<()> {
        let mut state = self.state();
        state.enter("create_link", link)?;
        let slot = state.slot(link, "create_link")?;
        if slot.existing.is_some() {
            return Err(error(FsErrorKind::Exists, "create_link", link));
        }
        state.check_space(slot.vol, 0, 1, "create_link", link)?;
        let id = state.new_node(slot.vol, Body::Link(target.to_path_buf(), kind), LINK_MODE);
        state.push(slot.vol, Op::Link { at: slot.at, id });
        Ok(())
    }

    /// Changes the metadata of the path.
    fn set_meta(&self, _scope: &TxScope, path: &AbsPath, change: &MetaChange) -> FsResult<()> {
        self.update_meta(path, "set_meta", Follow::NoFollow, |spec, current, now| {
            Self::changed_meta(spec, current, change, now, path)
                .map(|meta| (meta, MetaTransferReport::default()))
        })
        .map(|_| ())
    }

    /// Restores the metadata of the path.
    fn restore_meta(
        &self,
        _scope: &TxScope,
        path: &AbsPath,
        meta: &ExtendedMeta,
    ) -> FsResult<MetaTransferReport> {
        self.update_meta(
            path,
            "restore_meta",
            Follow::NoFollow,
            |spec, current, _| Ok(Self::restored_meta(spec, current, meta)),
        )
    }

    /// Truncates the file to the length.
    fn truncate(&self, _scope: &TxScope, path: &AbsPath, length: u64) -> FsResult<()> {
        let mut state = self.state();
        state.enter("truncate", path)?;
        let (located, data, _) = Self::file_content(&state, path, "truncate")?;
        let grow = length.saturating_sub(data.len() as u64);
        state.check_space(located.vol, grow, 0, "truncate", path)?;
        let time = state.now();
        state.push(
            located.vol,
            Op::SetLen {
                id: located.id,
                length,
                time,
            },
        );
        Ok(())
    }

    /// Synchronises the directory to storage.
    fn sync_dir(&self, _scope: &TxScope, dir: &AbsPath) -> FsResult<()> {
        let mut state = self.state();
        state.enter("sync_dir", dir)?;
        let located = state.resolve(dir, Follow::Follow, "sync_dir")?;
        if !matches!(state.node(&located)?.body, Body::Dir(_)) {
            return Err(error(FsErrorKind::NotADirectory, "sync_dir", dir));
        }
        state.sync_dir(located.vol, located.id);
        Ok(())
    }

    /// Takes an exclusive lock on the file.
    fn lock_exclusive(&self, path: &AbsPath, _timeout: Duration) -> FsResult<Box<dyn FileLock>> {
        let mut state = self.state();
        state.enter("lock_exclusive", path)?;
        let slot = state.slot(path, "lock_exclusive")?;
        if slot.existing.is_none() {
            state.create_file(&slot, path, "lock_exclusive")?;
        }
        if !state.locks.insert(path.as_path().to_path_buf()) {
            return Err(error(FsErrorKind::InUse, "lock_exclusive", path));
        }
        Ok(Box::new(CrashLock {
            shared: Arc::clone(&self.shared),
            path: path.clone(),
            generation: state.generation,
        }))
    }

    /// Marks the path as hidden.
    fn mark_hidden(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        let hidden = MetaChange {
            set_windows_attributes: FILE_ATTRIBUTE_HIDDEN
                | FILE_ATTRIBUTE_SYSTEM
                | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED,
            ..MetaChange::default()
        };
        self.update_meta(path, "mark_hidden", Follow::Follow, |spec, current, now| {
            Self::changed_meta(spec, current, &hidden, now, path)
                .map(|meta| (meta, MetaTransferReport::default()))
        })
        .map(|_| ())
    }
}

/// Write handle of [`CrashFs`]; fails after the system crashed.
#[derive(Debug)]
pub(super) struct CrashWriter {
    pub(super) shared: Arc<Shared>,
    pub(super) vol: usize,
    pub(super) id: NodeId,
    pub(super) path: AbsPath,
    pub(super) position: u64,
    pub(super) generation: u64,
}

impl CrashWriter {
    /// Enters the file system for the operation and returns its state.
    pub(super) fn enter<'a>(&'a self, op: &str) -> FsResult<MutexGuard<'a, State>> {
        let mut state = self.shared.lock();
        if state.generation != self.generation {
            return Err(error(FsErrorKind::Io, op, &self.path));
        }
        state.enter(op, &self.path)?;
        Ok(state)
    }

    /// Returns the size of the node.
    pub(super) fn size(state: &State, vol: usize, id: NodeId) -> u64 {
        state
            .volumes
            .get(vol)
            .and_then(|volume| volume.live.nodes.get(&id))
            .map_or(0, Image::node_size)
    }

    /// Writes the bytes and returns their number.
    pub(super) fn write_bytes(&mut self, buf: &[u8]) -> FsResult<usize> {
        let mut state = self.enter("write")?;
        let size = Self::size(&state, self.vol, self.id);
        let end = self.position.saturating_add(buf.len() as u64);
        state.check_space(self.vol, end.saturating_sub(size), 0, "write", &self.path)?;
        let time = state.now();
        state.stats.bytes_written += buf.len() as u64;
        state.push(
            self.vol,
            Op::Write {
                id: self.id,
                offset: self.position,
                data: buf.to_vec(),
                time,
            },
        );
        drop(state);
        self.position = end;
        Ok(buf.len())
    }
}

impl Write for CrashWriter {
    /// Writes the bytes to the file.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        self.write_bytes(buf).map_err(io_error)
    }

    /// Flushes the written data.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for CrashWriter {
    /// Moves the position within the file.
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let size = {
            let state = self.shared.lock();
            Self::size(&state, self.vol, self.id)
        };
        self.position = seek_position(self.position, size, pos)?;
        Ok(self.position)
    }
}

/// Returns the new position after a seek.
pub(super) fn seek_position(current: u64, size: u64, pos: SeekFrom) -> io::Result<u64> {
    let target = match pos {
        SeekFrom::Start(offset) => Some(offset),
        SeekFrom::End(delta) => size.checked_add_signed(delta),
        SeekFrom::Current(delta) => current.checked_add_signed(delta),
    };
    target.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "seek before the start of the file",
        )
    })
}

impl WriteHandle for CrashWriter {
    /// Returns the path of the handle.
    fn path(&self) -> &AbsPath {
        &self.path
    }

    /// Synchronises the file to storage with the durability.
    fn sync(&mut self, durability: Durability) -> FsResult<()> {
        let mut state = self.enter("sync")?;
        state.sync_file(self.vol, self.id, durability);
        Ok(())
    }

    /// Sets the length of the file.
    fn set_length(&mut self, length: u64) -> FsResult<()> {
        let mut state = self.enter("set_length")?;
        let size = Self::size(&state, self.vol, self.id);
        state.check_space(
            self.vol,
            length.saturating_sub(size),
            0,
            "set_length",
            &self.path,
        )?;
        let time = state.now();
        state.push(
            self.vol,
            Op::SetLen {
                id: self.id,
                length,
                time,
            },
        );
        Ok(())
    }

    /// Applies the metadata to the file.
    fn apply_meta(&mut self, meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
        let mut state = self.enter("apply_meta")?;
        let current = state
            .volumes
            .get(self.vol)
            .and_then(|volume| volume.live.nodes.get(&self.id))
            .map(|node| node.meta.clone())
            .ok_or_else(|| error(FsErrorKind::NotFound, "apply_meta", &self.path))?;
        let (next, report) = CrashFs::restored_meta(
            &state.volume_at(self.vol, "apply_meta", &self.path)?.spec,
            &current,
            meta,
        );
        state.push(
            self.vol,
            Op::Meta {
                id: self.id,
                meta: Box::new(next),
            },
        );
        Ok(report)
    }
}

/// Read handle over the content at the time of opening.
#[derive(Debug)]
pub(super) struct CrashReader {
    pub(super) data: Arc<Vec<u8>>,
    pub(super) position: u64,
    pub(super) meta: FileMeta,
}

impl Read for CrashReader {
    /// Reads bytes from the file.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let start = usize::try_from(self.position).unwrap_or(usize::MAX);
        let available = self.data.get(start..).unwrap_or_default();
        let count = available.len().min(buf.len());
        if let (Some(target), Some(source)) = (buf.get_mut(..count), available.get(..count)) {
            target.copy_from_slice(source);
        }
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for CrashReader {
    /// Moves the position within the file.
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.position = seek_position(self.position, self.data.len() as u64, pos)?;
        Ok(self.position)
    }
}

impl ReadHandle for CrashReader {
    /// Returns the metadata of the file.
    fn meta(&self) -> FsResult<FileMeta> {
        Ok(self.meta.clone())
    }

    /// Returns the content of the file as bytes.
    fn as_bytes(&self) -> Option<&[u8]> {
        Some(self.data.as_slice())
    }
}

/// Advisory lock of [`CrashFs`]; released on drop or by a crash.
#[derive(Debug)]
pub(super) struct CrashLock {
    pub(super) shared: Arc<Shared>,
    pub(super) path: AbsPath,
    pub(super) generation: u64,
}

impl FileLock for CrashLock {
    /// Returns the path of the handle.
    fn path(&self) -> &AbsPath {
        &self.path
    }
}

impl Drop for CrashLock {
    /// Releases the handle.
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        if state.generation == self.generation {
            state.locks.remove(self.path.as_path());
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
