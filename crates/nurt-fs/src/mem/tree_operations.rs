// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-fs::mem::tree_operations
// Responsibility:   Operations on the in-memory file tree: lookup, entries, copies, renames, metadata, and the reader, writer and lock handles.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl State {
    /// Returns the current time in nanoseconds.
    pub(super) fn now(&self) -> i64 {
        clamp_nanos(self.clock.now().unix_nanos())
    }

    /// Adds the volume described by the specification.
    pub(super) fn add_volume(&mut self, spec: VolumeSpec) {
        let dev = to_u64(self.volumes.len()) + 1;
        let now = self.now();
        let mut inodes = HashMap::new();
        inodes.insert(
            1,
            Inode {
                body: Body::Dir(BTreeMap::new()),
                links: 1,
                open: 0,
                lower: false,
                meta: self.new_meta(DEFAULT_DIR_MODE, now),
            },
        );
        self.volumes.push(Volume {
            info: VolumeInfo {
                id: VolumeId {
                    dev,
                    uuid: spec.uuid,
                    subvolume: 0,
                },
                mount: spec.mount,
                fs_type: spec.fs_type,
                kind: spec.kind,
                features: spec.features,
                rotational: spec.rotational,
                read_only: spec.read_only,
            },
            capacity: spec.capacity,
            quota: spec.quota,
            used: 0,
            external: 0,
            next_ino: 2,
            root: 1,
            inodes,
        });
    }

    /// Creates the directories of the mount points.
    pub(super) fn create_mount_points(&mut self) -> FsResult<()> {
        let mounts: Vec<_> = self
            .volumes
            .iter()
            .map(|volume| volume.info.mount.clone())
            .collect();
        for mount in mounts {
            let enclosing = mount
                .parent()
                .and_then(|parent| self.volume_of(parent.as_path()));
            if let Some(outer) = enclosing {
                let at = At::new("mem_volume", mount.as_path());
                let names = relative_names(
                    self.volume_ref(outer, at)?.info.mount.as_path(),
                    mount.as_path(),
                );
                self.create_chain(outer, &names, at)?;
            }
        }
        Ok(())
    }

    /// Builds the metadata with the mode and the time.
    pub(super) fn new_meta(&self, mode: u32, now: i64) -> Meta {
        Meta {
            mode,
            uid: self.uid,
            gid: self.gid,
            modified: now,
            accessed: now,
            changed: now,
            created: now,
            xattrs: BTreeMap::new(),
            acl: None,
            account_sid: None,
            flags: None,
            windows_attributes: 0,
            streams: BTreeMap::new(),
        }
    }

    /// Returns the index of the volume that contains the path.
    pub(super) fn volume_of(&self, path: &Path) -> Option<usize> {
        let mut best: Option<(usize, usize)> = None;
        for (index, volume) in self.volumes.iter().enumerate() {
            let mount = volume.info.mount.as_path();
            if path.starts_with(mount) {
                let depth = mount.components().count();
                if best.is_none_or(|(_, deepest)| depth > deepest) {
                    best = Some((index, depth));
                }
            }
        }
        best.map(|(index, _)| index)
    }

    /// Returns the index of the volume of the path or an error.
    pub(super) fn volume_index(&self, path: &Path, at: At<'_>) -> FsResult<usize> {
        self.volume_of(path)
            .ok_or_else(|| at.err(FsErrorKind::NotFound))
    }

    /// Returns the features of the volume.
    pub(super) fn features(&self, vol: usize) -> FsFeatures {
        self.volumes
            .get(vol)
            .map(|volume| volume.info.features)
            .unwrap_or_default()
    }

    /// Returns the reference to the volume or an error.
    pub(super) fn volume_ref(&self, vol: usize, at: At<'_>) -> FsResult<&Volume> {
        self.volumes
            .get(vol)
            .ok_or_else(|| at.err(FsErrorKind::NotFound))
    }

    /// Returns the mutable reference to the volume or an error.
    pub(super) fn volume_mut(&mut self, vol: usize, at: At<'_>) -> FsResult<&mut Volume> {
        self.volumes
            .get_mut(vol)
            .ok_or_else(|| at.err(FsErrorKind::NotFound))
    }

    /// Returns the comparison key of the name on the volume.
    pub(super) fn key_for(&self, vol: usize, name: &OsStr) -> Vec<u8> {
        key::name_key(self.os, self.features(vol).case_sensitive, name)
    }

    /// Returns the key of the path for the fault rules.
    pub(super) fn fault_key(&self, path: &Path, at: At<'_>) -> FsResult<PathKey> {
        let vol = self.volume_index(path, at)?;
        Ok(key::path_key(
            self.os,
            self.features(vol).case_sensitive,
            path,
        ))
    }

    /// Returns an error when a fault is configured for the operation on the path.
    pub(super) fn check_fault(&mut self, op: &'static str, path: &Path) -> FsResult<()> {
        if self.faults.is_empty() {
            return Ok(());
        }
        let Ok(key) = self.fault_key(path, At::new(op, path)) else {
            return Ok(());
        };
        let matching = self
            .faults
            .iter()
            .position(|rule| rule.key == key && rule.op.as_deref().is_none_or(|name| name == op));
        let Some(index) = matching else {
            return Ok(());
        };
        let Some(rule) = self.take_fault(index) else {
            return Ok(());
        };
        let mut error = FsError::new(rule.kind, op, Some(path));
        if rule.kind == FsErrorKind::InUse {
            error.holders = self.holders.get(&key).cloned().unwrap_or_default();
        }
        Err(error)
    }

    /// Rule `index`: a copy when it is persistent, otherwise the rule itself,
    /// which is then spent.
    pub(super) fn take_fault(&mut self, index: usize) -> Option<FaultRule> {
        if self.faults.get(index)?.persistent {
            self.faults.get(index).cloned()
        } else {
            Some(self.faults.remove(index))
        }
    }

    /// Returns whether access to the path is denied.
    pub(super) fn denied(&self, path: &Path) -> bool {
        let Ok(key) = self.fault_key(path, At::new("can_write_dir", path)) else {
            return false;
        };
        self.faults.iter().any(|rule| {
            rule.key == key && rule.kind == FsErrorKind::PermissionDenied && rule.op.is_none()
        })
    }

    /// Returns the holders configured for the path.
    pub(super) fn holders_of(&self, path: &Path) -> Vec<Holder> {
        self.fault_key(path, At::new("holders", path))
            .ok()
            .and_then(|key| self.holders.get(&key).cloned())
            .unwrap_or_default()
    }

    /// Returns the read limit configured for the path.
    pub(super) fn read_limit(&self, path: &Path) -> Option<usize> {
        self.fault_key(path, At::new("open_read", path))
            .ok()
            .and_then(|key| self.read_limits.get(&key).copied())
    }

    /// Returns whether the account may write to the node.
    pub(super) fn may_write(&self, node: &Inode) -> bool {
        if self.uid == ROOT_ACCOUNT {
            return true;
        }
        let shift = if node.meta.uid == self.uid {
            OWNER_SHIFT
        } else if node.meta.gid == self.gid {
            GROUP_SHIFT
        } else {
            0
        };
        (node.meta.mode >> shift) & WRITE_AND_SEARCH == WRITE_AND_SEARCH
    }

    /// Returns the node of the volume with the identifier when it exists.
    pub(super) fn inode(&self, vol: usize, ino: u64) -> Option<&Inode> {
        self.volumes.get(vol)?.inodes.get(&ino)
    }

    /// Returns the node of the volume or an error.
    pub(super) fn node(&self, vol: usize, ino: u64, at: At<'_>) -> FsResult<&Inode> {
        self.inode(vol, ino).ok_or_else(|| at.err(FsErrorKind::Io))
    }

    /// Returns the mutable node of the volume or an error.
    pub(super) fn node_mut(&mut self, vol: usize, ino: u64, at: At<'_>) -> FsResult<&mut Inode> {
        self.volumes
            .get_mut(vol)
            .and_then(|volume| volume.inodes.get_mut(&ino))
            .ok_or_else(|| at.err(FsErrorKind::Io))
    }

    /// Returns the entries of the directory or an error.
    pub(super) fn entries(
        &self,
        vol: usize,
        ino: u64,
        at: At<'_>,
    ) -> FsResult<&BTreeMap<Vec<u8>, Slot>> {
        match &self.node(vol, ino, at)?.body {
            Body::Dir(entries) => Ok(entries),
            Body::File(_) | Body::Link { .. } => Err(at.err(FsErrorKind::NotADirectory)),
        }
    }

    /// Returns the mutable entries of the directory or an error.
    pub(super) fn entries_mut(
        &mut self,
        vol: usize,
        ino: u64,
        at: At<'_>,
    ) -> FsResult<&mut BTreeMap<Vec<u8>, Slot>> {
        match &mut self.node_mut(vol, ino, at)?.body {
            Body::Dir(entries) => Ok(entries),
            Body::File(_) | Body::Link { .. } => Err(at.err(FsErrorKind::NotADirectory)),
        }
    }

    /// Returns the blob of the node or of its stream.
    pub(super) fn blob(&self, vol: usize, ino: u64, stream: Option<&str>) -> Option<&Content> {
        let node = self.inode(vol, ino)?;
        match stream {
            Some(name) => node.meta.streams.get(name),
            None => match &node.body {
                Body::File(content) => Some(content),
                Body::Dir(_) | Body::Link { .. } => None,
            },
        }
    }

    /// Checks that the node is a file.
    pub(super) fn require_file(&self, vol: usize, ino: u64, at: At<'_>) -> FsResult<()> {
        match self.node(vol, ino, at)?.body {
            Body::File(_) => Ok(()),
            Body::Dir(_) => Err(at.err(FsErrorKind::IsADirectory)),
            Body::Link { .. } => Err(at.err(FsErrorKind::InvalidPath)),
        }
    }

    /// Like `require_file`, but a symbolic link ends with `Loop`, as the
    /// system back ends refuse it with `O_NOFOLLOW` or `FILE_FLAG_OPEN_REPARSE_POINT`.
    pub(super) fn require_file_not_link(&self, vol: usize, ino: u64, at: At<'_>) -> FsResult<()> {
        if matches!(self.node(vol, ino, at)?.body, Body::Link { .. }) {
            return Err(at.err(FsErrorKind::Loop));
        }
        self.require_file(vol, ino, at)
    }

    /// Checks that the volume supports streams.
    pub(super) fn require_streams(&self, vol: usize, at: At<'_>) -> FsResult<()> {
        if self.features(vol).alternate_streams {
            Ok(())
        } else {
            Err(at.err(FsErrorKind::Unsupported))
        }
    }

    /// Checks that the volume is writable.
    pub(super) fn writable(&self, vol: usize, at: At<'_>) -> FsResult<()> {
        if self.volume_ref(vol, at)?.info.read_only {
            Err(at.err(FsErrorKind::ReadOnly))
        } else {
            Ok(())
        }
    }

    /// Locates the node of the path, optionally following the final link.
    pub(super) fn locate(&self, path: &Path, follow: bool, at: At<'_>) -> FsResult<Loc> {
        let mut current = path.to_path_buf();
        for _ in 0..=MAX_LINK_HOPS {
            match self.walk(&current, follow, at)? {
                Walk::Found(loc) => return Ok(loc),
                Walk::Redirect(next) => current = next,
            }
        }
        Err(at.err(FsErrorKind::Loop))
    }

    /// Walks the path and returns the nodes that it passes.
    pub(super) fn walk(&self, path: &Path, follow: bool, at: At<'_>) -> FsResult<Walk> {
        let vol = self.volume_index(path, at)?;
        let volume = self.volume_ref(vol, at)?;
        let names = relative_names(volume.info.mount.as_path(), path);
        let mut real = volume.info.mount.as_path().to_path_buf();
        let mut dir = volume.root;
        let Some((last, parents)) = names.split_last() else {
            return Ok(Walk::Found(Loc {
                vol,
                parent: None,
                key: Vec::new(),
                name: OsString::new(),
                ino: Some(dir),
                real,
            }));
        };
        for (index, name) in parents.iter().enumerate() {
            let rest = names.get(index + 1..).unwrap_or_default();
            match self.step(vol, dir, name, &real, rest, at)? {
                Step::Into(child, stored) => {
                    real.push(stored);
                    dir = child;
                }
                Step::Redirect(next) => return Ok(Walk::Redirect(next)),
            }
        }
        self.finish(vol, dir, last, &real, follow, at)
    }

    /// Takes one step into the directory.
    pub(super) fn step(
        &self,
        vol: usize,
        dir: u64,
        name: &OsStr,
        real: &Path,
        rest: &[OsString],
        at: At<'_>,
    ) -> FsResult<Step> {
        let key = self.key_for(vol, name);
        let slot = self
            .entries(vol, dir, at)?
            .get(&key)
            .ok_or_else(|| at.err(FsErrorKind::NotFound))?;
        if let Body::Link { target, .. } = &self.node(vol, slot.ino, at)?.body {
            return Ok(Step::Redirect(redirect(real, target, rest, at)?));
        }
        Ok(Step::Into(slot.ino, slot.name.clone()))
    }

    /// Finishes the walk at the directory.
    pub(super) fn finish(
        &self,
        vol: usize,
        dir: u64,
        name: &OsStr,
        real: &Path,
        follow: bool,
        at: At<'_>,
    ) -> FsResult<Walk> {
        let key = self.key_for(vol, name);
        let Some(slot) = self.entries(vol, dir, at)?.get(&key) else {
            return Ok(Walk::Found(Loc {
                vol,
                parent: Some(dir),
                key,
                name: name.to_os_string(),
                ino: None,
                real: real.join(name),
            }));
        };
        if follow && let Body::Link { target, .. } = &self.node(vol, slot.ino, at)?.body {
            return Ok(Walk::Redirect(redirect(real, target, &[], at)?));
        }
        Ok(Walk::Found(Loc {
            vol,
            parent: Some(dir),
            key,
            name: slot.name.clone(),
            ino: Some(slot.ino),
            real: real.join(&slot.name),
        }))
    }

    /// Allocates a new node with the body and the mode.
    pub(super) fn alloc(&mut self, vol: usize, body: Body, mode: u32, at: At<'_>) -> FsResult<u64> {
        let now = self.now();
        let meta = self.new_meta(mode, now);
        let volume = self.volume_mut(vol, at)?;
        let ino = volume.next_ino;
        volume.next_ino += 1;
        volume.inodes.insert(
            ino,
            Inode {
                body,
                links: 1,
                open: 0,
                lower: false,
                meta,
            },
        );
        Ok(ino)
    }

    /// Updates the times of the directory.
    pub(super) fn touch_dir(&mut self, vol: usize, dir: u64) {
        let now = self.now();
        if let Some(node) = self
            .volumes
            .get_mut(vol)
            .and_then(|volume| volume.inodes.get_mut(&dir))
        {
            node.meta.modified = now;
            node.meta.changed = now;
        }
    }

    /// Inserts the entry into the parent directory.
    pub(super) fn insert_entry(
        &mut self,
        vol: usize,
        parent: u64,
        key: Vec<u8>,
        name: OsString,
        ino: u64,
        at: At<'_>,
    ) -> FsResult<()> {
        self.entries_mut(vol, parent, at)?
            .insert(key, Slot { name, ino });
        self.touch_dir(vol, parent);
        Ok(())
    }

    /// Removes the entry with the key from the parent directory.
    pub(super) fn remove_entry(
        &mut self,
        vol: usize,
        parent: u64,
        key: &[u8],
        at: At<'_>,
    ) -> FsResult<Slot> {
        let slot = self
            .entries_mut(vol, parent, at)?
            .remove(key)
            .ok_or_else(|| at.err(FsErrorKind::NotFound))?;
        self.touch_dir(vol, parent);
        Ok(slot)
    }

    /// Creates a child node in the parent directory.
    pub(super) fn create_child(
        &mut self,
        vol: usize,
        parent: u64,
        name: &OsStr,
        body: Body,
        mode: u32,
        at: At<'_>,
    ) -> FsResult<u64> {
        let key = self.key_for(vol, name);
        if self.entries(vol, parent, at)?.contains_key(&key) {
            return Err(at.err(FsErrorKind::Exists));
        }
        let ino = self.alloc(vol, body, mode, at)?;
        self.insert_entry(vol, parent, key, name.to_os_string(), ino, at)?;
        Ok(ino)
    }

    /// Creates a node at the location.
    pub(super) fn create_at(
        &mut self,
        loc: &Loc,
        body: Body,
        mode: u32,
        at: At<'_>,
    ) -> FsResult<u64> {
        if loc.ino.is_some() {
            return Err(at.err(FsErrorKind::Exists));
        }
        let parent = loc.parent(at)?;
        self.writable(loc.vol, at)?;
        let ino = self.alloc(loc.vol, body, mode, at)?;
        self.insert_entry(loc.vol, parent, loc.key.clone(), loc.name.clone(), ino, at)?;
        Ok(ino)
    }

    /// Creates the chain of the directories with the names.
    pub(super) fn create_chain(
        &mut self,
        vol: usize,
        names: &[OsString],
        at: At<'_>,
    ) -> FsResult<u64> {
        let mut dir = self.volume_ref(vol, at)?.root;
        for name in names {
            let key = self.key_for(vol, name);
            let existing = self.entries(vol, dir, at)?.get(&key).map(|slot| slot.ino);
            dir = if let Some(ino) = existing {
                self.entries(vol, ino, at)?;
                ino
            } else {
                let body = Body::Dir(BTreeMap::new());
                self.create_child(vol, dir, name, body, DEFAULT_DIR_MODE, at)?
            };
        }
        Ok(dir)
    }

    /// Creates the parent directories of the path for seeding.
    pub(super) fn seed_parent(
        &mut self,
        path: &AbsPath,
        at: At<'_>,
    ) -> FsResult<(usize, u64, OsString)> {
        let vol = self.volume_index(path.as_path(), at)?;
        let names = relative_names(
            self.volume_ref(vol, at)?.info.mount.as_path(),
            path.as_path(),
        );
        let (name, parents) = names
            .split_last()
            .ok_or_else(|| at.err(FsErrorKind::Exists))?;
        let parent = self.create_chain(vol, parents, at)?;
        Ok((vol, parent, name.clone()))
    }

    /// Marks the node and its descendants as lower layer nodes.
    pub(super) fn mark_lower(&mut self, vol: usize, ino: u64) {
        let mut pending = vec![ino];
        while let Some(current) = pending.pop() {
            let Some(volume) = self.volumes.get_mut(vol) else {
                return;
            };
            let Some(node) = volume.inodes.get(&current) else {
                continue;
            };
            if let Body::Dir(entries) = &node.body {
                pending.extend(entries.values().map(|slot| slot.ino));
            }
            let freed = if node.lower {
                0
            } else {
                node.exclusive_bytes()
            };
            volume.used = volume.used.saturating_sub(freed);
            if let Some(node) = volume.inodes.get_mut(&current) {
                node.lower = true;
            }
        }
    }

    /// Charges the bytes to the capacity of the volume.
    pub(super) fn charge(&mut self, vol: usize, bytes: u64, at: At<'_>) -> FsResult<()> {
        if bytes == 0 {
            return Ok(());
        }
        let volume = self.volume_mut(vol, at)?;
        let free = volume
            .capacity
            .saturating_sub(volume.used.saturating_add(volume.external));
        if bytes > free {
            return Err(at.err(FsErrorKind::NoSpace));
        }
        if let Some(quota) = volume.quota
            && volume.used.saturating_add(bytes) > quota
        {
            return Err(at.err(FsErrorKind::QuotaExceeded));
        }
        volume.used += bytes;
        Ok(())
    }

    /// Releases the bytes from the capacity of the volume.
    pub(super) fn release(&mut self, vol: usize, bytes: u64) {
        if let Some(volume) = self.volumes.get_mut(vol) {
            volume.used = volume.used.saturating_sub(bytes);
        }
    }

    /// Copies the node of the lower layer up to the upper layer.
    pub(super) fn copy_up(&mut self, vol: usize, ino: u64, at: At<'_>) -> FsResult<()> {
        let node = self.node(vol, ino, at)?;
        if !node.lower || !matches!(node.body, Body::File(_)) {
            return Ok(());
        }
        let bytes = node.allocated();
        self.charge(vol, bytes, at)?;
        self.node_mut(vol, ino, at)?.lower = false;
        self.counters.copy_ups += 1;
        Ok(())
    }

    /// Registers an open handle of the node.
    pub(super) fn open(&mut self, vol: usize, ino: u64) {
        if let Some(node) = self
            .volumes
            .get_mut(vol)
            .and_then(|volume| volume.inodes.get_mut(&ino))
        {
            node.open += 1;
        }
    }

    /// Unregisters an open handle of the node.
    pub(super) fn close(&mut self, vol: usize, ino: u64) {
        if let Some(node) = self
            .volumes
            .get_mut(vol)
            .and_then(|volume| volume.inodes.get_mut(&ino))
        {
            node.open = node.open.saturating_sub(1);
        }
        self.release_if_unused(vol, ino);
    }

    /// Drops one link of the node.
    pub(super) fn drop_link(&mut self, vol: usize, ino: u64) {
        let now = self.now();
        if let Some(node) = self
            .volumes
            .get_mut(vol)
            .and_then(|volume| volume.inodes.get_mut(&ino))
        {
            node.links = node.links.saturating_sub(1);
            node.meta.changed = now;
        }
        self.release_if_unused(vol, ino);
    }

    /// Releases the node when no link and no handle uses it.
    pub(super) fn release_if_unused(&mut self, vol: usize, ino: u64) {
        let Some(volume) = self.volumes.get_mut(vol) else {
            return;
        };
        let unused = volume
            .inodes
            .get(&ino)
            .is_some_and(|node| node.links == 0 && node.open == 0);
        if !unused {
            return;
        }
        if let Some(node) = volume.inodes.remove(&ino) {
            let freed = if node.lower {
                0
            } else {
                node.exclusive_bytes()
            };
            volume.used = volume.used.saturating_sub(freed);
        }
    }

    /// Applies the edit to the target.
    pub(super) fn edit(&mut self, target: Target<'_>, edit: &Edit<'_>, at: At<'_>) -> FsResult<()> {
        let content = self
            .blob(target.vol, target.ino, target.stream)
            .ok_or_else(|| at.err(FsErrorKind::NotFound))?;
        let data_len = content.data.len();
        let shared = Arc::strong_count(content) > 1;
        let new_len = edit.data_len_after(data_len, at)?;
        let charge = if shared {
            new_len
        } else {
            new_len.saturating_sub(data_len)
        };
        self.charge(target.vol, to_u64(charge), at)?;
        if !shared {
            self.release(target.vol, to_u64(data_len.saturating_sub(new_len)));
        }
        let now = self.now();
        let node = self.node_mut(target.vol, target.ino, at)?;
        let content = match target.stream {
            Some(name) => node.meta.streams.get_mut(name),
            None => match &mut node.body {
                Body::File(content) => Some(content),
                Body::Dir(_) | Body::Link { .. } => None,
            },
        }
        .ok_or_else(|| at.err(FsErrorKind::NotFound))?;
        edit.apply(Arc::make_mut(content));
        node.meta.modified = now;
        node.meta.changed = now;
        Ok(())
    }

    /// Returns the metadata of the node.
    pub(super) fn file_meta(&self, vol: usize, ino: u64, at: At<'_>) -> FsResult<FileMeta> {
        let node = self.node(vol, ino, at)?;
        let unix = self.os != Os::Windows;
        Ok(FileMeta {
            kind: node.kind(),
            size: node.size(),
            mode: node.meta.mode,
            uid: unix.then_some(node.meta.uid),
            gid: unix.then_some(node.meta.gid),
            links: node.links,
            modified_ns: node.meta.modified,
            accessed_ns: Some(node.meta.accessed),
            created_ns: Some(node.meta.created),
            changed_ns: Some(node.meta.changed),
            file_id: FileId {
                volume: self.volume_ref(vol, at)?.info.id.dev,
                low: ino,
                high: 0,
            },
            windows_attributes: node.meta.windows_attributes,
        })
    }

    /// Returns the extended metadata of the node.
    pub(super) fn extended_meta(&self, vol: usize, ino: u64, at: At<'_>) -> FsResult<ExtendedMeta> {
        let basic = self.file_meta(vol, ino, at)?;
        let node = self.node(vol, ino, at)?;
        Ok(ExtendedMeta {
            basic,
            xattrs: node
                .meta
                .xattrs
                .iter()
                .map(|(name, value)| Xattr {
                    name: name.clone(),
                    value: value.clone(),
                })
                .collect(),
            acl: node.meta.acl.clone(),
            account_sid: node.meta.account_sid.clone(),
            flags: node.meta.flags,
            streams: node
                .meta
                .streams
                .iter()
                .map(|(name, content)| AlternateStream {
                    name: name.clone(),
                    size: content.len,
                })
                .collect(),
            link_target: match &node.body {
                Body::Link { target, .. } => Some(target.clone()),
                Body::File(_) | Body::Dir(_) => None,
            },
        })
    }

    /// Returns the entries of the directory.
    pub(super) fn list(&self, vol: usize, ino: u64, at: At<'_>) -> FsResult<Vec<DirEntry>> {
        let mut out: Vec<DirEntry> = self
            .entries(vol, ino, at)?
            .values()
            .map(|slot| DirEntry {
                name: slot.name.clone(),
                kind: self.inode(vol, slot.ino).map(Inode::kind),
            })
            .collect();
        out.sort_by(|a, b| a.name.as_encoded_bytes().cmp(b.name.as_encoded_bytes()));
        Ok(out)
    }

    /// Checks that the location is not a mount point.
    pub(super) fn require_unmounted(&self, loc: &Loc, at: At<'_>) -> FsResult<()> {
        let mounted = self
            .volumes
            .iter()
            .any(|volume| volume.info.mount.as_path() == loc.real);
        if mounted || loc.parent.is_none() {
            Err(at.err(FsErrorKind::InUse))
        } else {
            Ok(())
        }
    }

    /// Removes the link at the location.
    pub(super) fn unlink(&mut self, loc: &Loc, at: At<'_>) -> FsResult<()> {
        let parent = loc.parent(at)?;
        let slot = self.remove_entry(loc.vol, parent, &loc.key, at)?;
        self.drop_link(loc.vol, slot.ino);
        Ok(())
    }

    /// Returns whether the node is a directory.
    pub(super) fn is_dir(&self, vol: usize, ino: u64) -> bool {
        self.inode(vol, ino)
            .is_some_and(|node| matches!(node.body, Body::Dir(_)))
    }

    /// Checks that the node can be moved.
    pub(super) fn move_guard(&mut self, vol: usize, ino: u64, at: At<'_>) -> FsResult<()> {
        let node = self.node(vol, ino, at)?;
        if node.lower && matches!(node.body, Body::Dir(_)) {
            return Err(at.err(FsErrorKind::CrossDevice));
        }
        self.copy_up(vol, ino, at)
    }

    /// Renames the path.
    pub(super) fn rename(
        &mut self,
        from: &AbsPath,
        to: &AbsPath,
        mode: RenameMode,
        at: At<'_>,
    ) -> FsResult<()> {
        let src = self.locate(from.as_path(), false, at)?;
        let src_ino = src.existing(at)?;
        self.require_unmounted(&src, at)?;
        let dst = self.locate(to.as_path(), false, at.on(to.as_path()))?;
        let dst_parent = dst.parent(at.on(to.as_path()))?;
        if dst.vol != src.vol {
            return Err(at.err(FsErrorKind::CrossDevice));
        }
        self.writable(src.vol, at)?;
        if mode == RenameMode::NoReplace && !self.features(src.vol).rename_noreplace {
            return Err(at.err(FsErrorKind::Unsupported));
        }
        if self.is_dir(src.vol, src_ino) && dst.real.starts_with(&src.real) && dst.real != src.real
        {
            return Err(at.err(FsErrorKind::InvalidPath));
        }
        if let Some(dst_ino) = dst.ino {
            if dst_ino == src_ino {
                let spelling = to.file_name().unwrap_or_default();
                return self.respell(&src, &dst, spelling, at);
            }
            if mode == RenameMode::NoReplace {
                return Err(at.on(to.as_path()).err(FsErrorKind::Exists));
            }
            self.check_replace(src.vol, src_ino, dst_ino, at.on(to.as_path()))?;
        }
        self.move_guard(src.vol, src_ino, at)?;
        if dst.ino.is_some() {
            self.require_unmounted(&dst, at.on(to.as_path()))?;
            self.unlink(&dst, at.on(to.as_path()))?;
        }
        let slot = self.remove_entry(src.vol, src.parent(at)?, &src.key, at)?;
        self.insert_entry(src.vol, dst_parent, dst.key, dst.name, slot.ino, at)?;
        self.counters.renames += 1;
        Ok(())
    }

    /// Changes the stored spelling of the name at the location.
    pub(super) fn respell(
        &mut self,
        src: &Loc,
        dst: &Loc,
        spelling: &OsStr,
        at: At<'_>,
    ) -> FsResult<()> {
        if src.parent == dst.parent && src.key == dst.key {
            let parent = src.parent(at)?;
            if let Some(slot) = self.entries_mut(src.vol, parent, at)?.get_mut(&src.key) {
                spelling.clone_into(&mut slot.name);
            }
        }
        self.counters.renames += 1;
        Ok(())
    }

    /// Checks that the source can replace the destination.
    pub(super) fn check_replace(&self, vol: usize, src: u64, dst: u64, at: At<'_>) -> FsResult<()> {
        match (self.is_dir(vol, src), self.is_dir(vol, dst)) {
            (true, false) => Err(at.err(FsErrorKind::NotADirectory)),
            (false, true) => Err(at.err(FsErrorKind::IsADirectory)),
            (true, true) if !self.entries(vol, dst, at)?.is_empty() => {
                Err(at.err(FsErrorKind::NotEmpty))
            }
            _ => Ok(()),
        }
    }

    /// Exchanges the two paths.
    pub(super) fn exchange(&mut self, a: &AbsPath, b: &AbsPath, at: At<'_>) -> FsResult<()> {
        let first = self.locate(a.as_path(), false, at)?;
        let first_ino = first.existing(at)?;
        let second = self.locate(b.as_path(), false, at.on(b.as_path()))?;
        let second_ino = second.existing(at.on(b.as_path()))?;
        if first.vol != second.vol {
            return Err(at.err(FsErrorKind::CrossDevice));
        }
        if !self.features(first.vol).exchange {
            return Err(at.err(FsErrorKind::Unsupported));
        }
        self.writable(first.vol, at)?;
        if first_ino == second_ino {
            return Ok(());
        }
        if first.real.starts_with(&second.real) || second.real.starts_with(&first.real) {
            return Err(at.err(FsErrorKind::InvalidPath));
        }
        self.require_unmounted(&first, at)?;
        self.require_unmounted(&second, at.on(b.as_path()))?;
        self.move_guard(first.vol, first_ino, at)?;
        self.move_guard(first.vol, second_ino, at.on(b.as_path()))?;
        self.set_slot(first.vol, first.parent(at)?, &first.key, second_ino, at)?;
        self.set_slot(first.vol, second.parent(at)?, &second.key, first_ino, at)?;
        self.counters.exchanges += 1;
        Ok(())
    }

    /// Sets the slot of the directory entry.
    pub(super) fn set_slot(
        &mut self,
        vol: usize,
        parent: u64,
        key: &[u8],
        ino: u64,
        at: At<'_>,
    ) -> FsResult<()> {
        let slot = self
            .entries_mut(vol, parent, at)?
            .get_mut(key)
            .ok_or_else(|| at.err(FsErrorKind::NotFound))?;
        slot.ino = ino;
        self.touch_dir(vol, parent);
        Ok(())
    }

    /// Returns the location of the existing file at the path.
    pub(super) fn existing_file(&self, path: &AbsPath, at: At<'_>) -> FsResult<Loc> {
        let at = at.on(path.as_path());
        let loc = self.locate(path.as_path(), false, at)?;
        let ino = loc.existing(at)?;
        if self.is_dir(loc.vol, ino) {
            return Err(at.err(FsErrorKind::IsADirectory));
        }
        Ok(loc)
    }

    /// Replaces `target` like `ReplaceFileW`: the replacement takes the
    /// target name and inherits its birth time, Windows attributes, ACL,
    /// account and the alternate streams it lacks; the previous target keeps
    /// its inode under the backup name, replacing an existing backup.
    pub(super) fn replace_with_backup(
        &mut self,
        target: &AbsPath,
        replacement: &AbsPath,
        backup: &AbsPath,
        at: At<'_>,
    ) -> FsResult<()> {
        let old = self.existing_file(target, at)?;
        if !self.features(old.vol).replace_with_backup {
            return Err(at.err(FsErrorKind::Unsupported));
        }
        let new = self.existing_file(replacement, at)?;
        let spare = self.locate(backup.as_path(), false, at.on(backup.as_path()))?;
        if new.vol != old.vol || spare.vol != old.vol {
            return Err(at.err(FsErrorKind::CrossDevice));
        }
        self.writable(old.vol, at)?;
        let (old_ino, new_ino) = (old.existing(at)?, new.existing(at)?);
        if spare.ino.is_some() {
            self.existing_file(backup, at)?;
            self.unlink(&spare, at.on(backup.as_path()))?;
        }
        self.inherit(old.vol, old_ino, new_ino, at)?;
        let backup_loc = self.locate(backup.as_path(), false, at.on(backup.as_path()))?;
        self.remove_entry(new.vol, new.parent(at)?, &new.key, at)?;
        self.set_slot(old.vol, old.parent(at)?, &old.key, new_ino, at)?;
        let backup_parent = backup_loc.parent(at)?;
        self.insert_entry(
            old.vol,
            backup_parent,
            backup_loc.key,
            backup_loc.name,
            old_ino,
            at,
        )?;
        self.counters.replacements += 1;
        Ok(())
    }

    /// Copies the inherited properties of the source node to the target node.
    pub(super) fn inherit(&mut self, vol: usize, from: u64, to: u64, at: At<'_>) -> FsResult<()> {
        let source = self.node(vol, from, at)?.meta.clone();
        let node = self.node_mut(vol, to, at)?;
        node.meta.created = source.created;
        node.meta.windows_attributes = source.windows_attributes;
        node.meta.acl = source.acl;
        node.meta.account_sid = source.account_sid;
        for (name, content) in source.streams {
            node.meta.streams.entry(name).or_insert(content);
        }
        Ok(())
    }

    /// Creates a hard link to the existing file.
    pub(super) fn hard_link(
        &mut self,
        existing: &AbsPath,
        new: &AbsPath,
        at: At<'_>,
    ) -> FsResult<()> {
        let src = self.locate(existing.as_path(), false, at)?;
        let ino = src.existing(at)?;
        if !self.features(src.vol).hardlink {
            return Err(at.err(FsErrorKind::Unsupported));
        }
        if self.is_dir(src.vol, ino) {
            return Err(at.err(FsErrorKind::PermissionDenied));
        }
        let dst = self.locate(new.as_path(), false, at.on(new.as_path()))?;
        if dst.vol != src.vol {
            return Err(at.err(FsErrorKind::CrossDevice));
        }
        if dst.ino.is_some() {
            return Err(at.on(new.as_path()).err(FsErrorKind::Exists));
        }
        self.writable(src.vol, at)?;
        self.copy_up(src.vol, ino, at)?;
        let parent = dst.parent(at)?;
        self.insert_entry(dst.vol, parent, dst.key, dst.name, ino, at)?;
        let now = self.now();
        let node = self.node_mut(src.vol, ino, at)?;
        node.links += 1;
        node.meta.changed = now;
        Ok(())
    }

    /// Returns the location for a new file at the path.
    pub(super) fn new_file_at(&self, path: &AbsPath, at: At<'_>) -> FsResult<Loc> {
        let loc = self.locate(path.as_path(), false, at.on(path.as_path()))?;
        if loc.ino.is_some() {
            return Err(at.on(path.as_path()).err(FsErrorKind::Exists));
        }
        self.writable(loc.vol, at)?;
        Ok(loc)
    }

    /// Clones the source file to the destination.
    pub(super) fn clone_file(&mut self, src: &AbsPath, dst: &AbsPath, at: At<'_>) -> FsResult<()> {
        let source = self.locate(src.as_path(), true, at)?;
        let ino = source.existing(at)?;
        if !self.features(source.vol).reflink {
            return Err(at.err(FsErrorKind::Unsupported));
        }
        self.require_file(source.vol, ino, at)?;
        let target = self.new_file_at(dst, at)?;
        let node = self.node(source.vol, ino, at)?;
        if target.vol != source.vol || node.lower {
            return Err(at.err(FsErrorKind::CrossDevice));
        }
        let (body, mode) = (node.body.clone(), node.meta.mode);
        self.create_at(&target, body, mode, at)?;
        Ok(())
    }

    /// Copies the source file to the destination and returns the number of copied bytes.
    pub(super) fn copy_file(&mut self, src: &AbsPath, dst: &AbsPath, at: At<'_>) -> FsResult<u64> {
        let source = self.locate(src.as_path(), true, at)?;
        let ino = source.existing(at)?;
        self.require_file(source.vol, ino, at)?;
        let target = self.new_file_at(dst, at)?;
        let node = self.node(source.vol, ino, at)?;
        let mode = node.meta.mode;
        let content = self
            .blob(source.vol, ino, None)
            .map(|blob| Blob::clone(blob))
            .unwrap_or_default();
        let keep_streams = self.features(target.vol).alternate_streams;
        let streams: BTreeMap<String, Content> = if keep_streams {
            node.meta
                .streams
                .iter()
                .map(|(name, blob)| (name.clone(), Arc::new(Blob::clone(blob))))
                .collect()
        } else {
            BTreeMap::new()
        };
        let charged =
            content.allocated() + streams.values().map(|blob| blob.allocated()).sum::<u64>();
        let copied = content.len + streams.values().map(|blob| blob.len).sum::<u64>();
        self.charge(target.vol, charged, at.on(dst.as_path()))?;
        let created = self.create_at(&target, Body::File(Arc::new(content)), mode, at)?;
        self.node_mut(target.vol, created, at)?.meta.streams = streams;
        self.counters.bytes_copied += copied;
        Ok(copied)
    }

    /// Removes the tree at the path and returns the statistics.
    pub(super) fn remove_tree(&mut self, path: &AbsPath, at: At<'_>) -> FsResult<RemoveStats> {
        let loc = self.locate(path.as_path(), false, at)?;
        let ino = loc.existing(at)?;
        self.writable(loc.vol, at)?;
        self.require_unmounted(&loc, at)?;
        let nested = self.volumes.iter().any(|volume| {
            let mount = volume.info.mount.as_path();
            mount != loc.real && mount.starts_with(&loc.real)
        });
        if nested {
            return Err(at.err(FsErrorKind::InUse));
        }
        let mut stats = RemoveStats::default();
        let mut order = Vec::new();
        let mut pending = vec![ino];
        while let Some(dir) = pending.pop() {
            let Ok(entries) = self.entries(loc.vol, dir, at) else {
                continue;
            };
            for (key, slot) in entries {
                order.push((dir, key.clone(), slot.ino));
                if self.is_dir(loc.vol, slot.ino) {
                    pending.push(slot.ino);
                }
            }
        }
        for (parent, key, child) in order.into_iter().rev() {
            self.count_removed(loc.vol, child, &mut stats);
            self.remove_entry(loc.vol, parent, &key, at)?;
            self.drop_link(loc.vol, child);
        }
        self.count_removed(loc.vol, ino, &mut stats);
        self.unlink(&loc, at)?;
        Ok(stats)
    }

    /// Counts the removed nodes below the node into the statistics.
    pub(super) fn count_removed(&self, vol: usize, ino: u64, stats: &mut RemoveStats) {
        if let Some(node) = self.inode(vol, ino) {
            if matches!(node.body, Body::Dir(_)) {
                stats.directories += 1;
            } else {
                stats.files += 1;
                stats.bytes += node.size();
            }
        }
    }

    /// Returns whether the account may change the current value to the requested value.
    pub(super) fn may_change_account(
        &self,
        current: u32,
        requested: Option<u32>,
        own: u32,
    ) -> bool {
        requested.is_none_or(|value| {
            value == current || self.uid == ROOT_ACCOUNT || (own != u32::MAX && value == own)
        })
    }

    /// Validates the metadata change of the node.
    pub(super) fn validate_change(
        &self,
        vol: usize,
        node: &Inode,
        change: &MetaChange,
        at: At<'_>,
    ) -> FsResult<()> {
        let features = self.features(vol);
        let unsupported = (!features.xattr
            && (!change.set_xattrs.is_empty() || !change.remove_xattrs.is_empty()))
            || (!features.acl && change.acl.is_some())
            || (self.os == Os::Linux && change.created_ns.is_some())
            || (self.os != Os::Windows
                && (change.set_windows_attributes | change.clear_windows_attributes) != 0);
        if unsupported {
            return Err(at.err(FsErrorKind::Unsupported));
        }
        let allowed = self.may_change_account(node.meta.uid, change.uid, u32::MAX)
            && self.may_change_account(node.meta.gid, change.gid, self.gid);
        if allowed {
            Ok(())
        } else {
            Err(at.err(FsErrorKind::Privilege))
        }
    }

    /// Changes the metadata of the node.
    pub(super) fn set_meta(
        &mut self,
        vol: usize,
        ino: u64,
        change: &MetaChange,
        at: At<'_>,
    ) -> FsResult<()> {
        self.validate_change(vol, self.node(vol, ino, at)?, change, at)?;
        self.copy_up(vol, ino, at)?;
        let now = self.now();
        let node = self.node_mut(vol, ino, at)?;
        let meta = &mut node.meta;
        if let Some(mode) = change.mode {
            meta.mode = mode & PERMISSION_BITS;
        }
        meta.uid = change.uid.unwrap_or(meta.uid);
        meta.gid = change.gid.unwrap_or(meta.gid);
        meta.modified = change.modified_ns.unwrap_or(meta.modified);
        meta.accessed = change.accessed_ns.unwrap_or(meta.accessed);
        meta.created = change.created_ns.unwrap_or(meta.created);
        for xattr in &change.set_xattrs {
            meta.xattrs.insert(xattr.name.clone(), xattr.value.clone());
        }
        for name in &change.remove_xattrs {
            meta.xattrs.remove(name);
        }
        if let Some(acl) = &change.acl {
            meta.acl = Some(acl.clone());
        }
        meta.windows_attributes = (meta.windows_attributes | change.set_windows_attributes)
            & !change.clear_windows_attributes;
        meta.changed = now;
        self.counters.metadata_changes += 1;
        Ok(())
    }

    /// Applies complete metadata and lists the elements that could not be
    /// applied: `account` and `group` without the privilege to change them,
    /// `created` on Linux, `xattr:<name>` and `acl` on volumes without them,
    /// `account_sid` and `windows_attributes` outside Windows, and
    /// `stream:<name>` for streams whose content is missing.
    pub(super) fn apply_extended(
        &mut self,
        vol: usize,
        ino: u64,
        meta: &ExtendedMeta,
        at: At<'_>,
    ) -> FsResult<MetaTransferReport> {
        self.copy_up(vol, ino, at)?;
        let report = self.untransferable(vol, ino, meta, at)?;
        let skipped: HashSet<&str> = report.not_transferred.iter().map(String::as_str).collect();
        let features = self.features(vol);
        let os = self.os;
        let now = self.now();
        let node = self.node_mut(vol, ino, at)?;
        let target = &mut node.meta;
        target.mode = meta.basic.mode & PERMISSION_BITS;
        if !skipped.contains("account") {
            target.uid = meta.basic.uid.unwrap_or(target.uid);
        }
        if !skipped.contains("group") {
            target.gid = meta.basic.gid.unwrap_or(target.gid);
        }
        target.modified = meta.basic.modified_ns;
        target.accessed = meta.basic.accessed_ns.unwrap_or(target.accessed);
        if os != Os::Linux {
            target.created = meta.basic.created_ns.unwrap_or(target.created);
        }
        if features.xattr {
            target.xattrs = meta
                .xattrs
                .iter()
                .map(|xattr| (xattr.name.clone(), xattr.value.clone()))
                .collect();
        }
        if features.acl {
            target.acl.clone_from(&meta.acl);
        }
        if os == Os::Windows {
            target.account_sid.clone_from(&meta.account_sid);
            target.windows_attributes = meta.basic.windows_attributes;
        }
        target.flags = meta.flags;
        if features.alternate_streams {
            target
                .streams
                .retain(|name, _| meta.streams.iter().any(|stream| stream.name == *name));
        }
        target.changed = now;
        self.counters.metadata_changes += 1;
        Ok(report)
    }

    /// Returns the metadata that cannot be transferred to the node.
    pub(super) fn untransferable(
        &self,
        vol: usize,
        ino: u64,
        meta: &ExtendedMeta,
        at: At<'_>,
    ) -> FsResult<MetaTransferReport> {
        let node = self.node(vol, ino, at)?;
        let features = self.features(vol);
        let mut missing = Vec::new();
        if !self.may_change_account(node.meta.uid, meta.basic.uid, u32::MAX) {
            missing.push("account".to_owned());
        }
        if !self.may_change_account(node.meta.gid, meta.basic.gid, self.gid) {
            missing.push("group".to_owned());
        }
        if self.os == Os::Linux
            && meta
                .basic
                .created_ns
                .is_some_and(|time| time != node.meta.created)
        {
            missing.push("created".to_owned());
        }
        if !features.xattr {
            missing.extend(
                meta.xattrs
                    .iter()
                    .map(|xattr| format!("xattr:{}", xattr.name.to_string_lossy())),
            );
        }
        if !features.acl && meta.acl.is_some() {
            missing.push("acl".to_owned());
        }
        if self.os != Os::Windows {
            if meta.account_sid.is_some() {
                missing.push("account_sid".to_owned());
            }
            if meta.basic.windows_attributes != 0 {
                missing.push("windows_attributes".to_owned());
            }
        }
        missing.extend(
            meta.streams
                .iter()
                .filter(|stream| {
                    !features.alternate_streams || !node.meta.streams.contains_key(&stream.name)
                })
                .map(|stream| format!("stream:{}", stream.name)),
        );
        Ok(MetaTransferReport {
            not_transferred: missing,
        })
    }

    /// Returns the snapshot of the tree below the node.
    pub(super) fn snapshot(&self, vol: usize, ino: u64, at: At<'_>) -> FsResult<TreeSnapshot> {
        let mut out = TreeSnapshot::default();
        let mut pending = vec![(String::new(), ino)];
        while let Some((path, current)) = pending.pop() {
            let node = self.node(vol, current, at)?;
            if let Body::Dir(entries) = &node.body {
                for slot in entries.values() {
                    let name = slot.name.to_string_lossy();
                    let child = if path.is_empty() {
                        name.into_owned()
                    } else {
                        format!("{path}/{name}")
                    };
                    pending.push((child, slot.ino));
                }
            }
            out.entries.insert(path, entry_snapshot(node));
        }
        Ok(out)
    }
}

/// Returns the snapshot of the entry of the node.
pub(super) fn entry_snapshot(node: &Inode) -> EntrySnapshot {
    EntrySnapshot {
        kind: node.kind(),
        size: node.size(),
        mode: node.meta.mode,
        uid: node.meta.uid,
        gid: node.meta.gid,
        links: node.links,
        modified_ns: node.meta.modified,
        created_ns: node.meta.created,
        windows_attributes: node.meta.windows_attributes,
        xattrs: node
            .meta
            .xattrs
            .iter()
            .map(|(name, value)| Xattr {
                name: name.clone(),
                value: value.clone(),
            })
            .collect(),
        acl: node.meta.acl.clone(),
        account_sid: node.meta.account_sid.clone(),
        flags: node.meta.flags,
        content: match &node.body {
            Body::File(content) => Some(content.digest()),
            Body::Dir(_) | Body::Link { .. } => None,
        },
        streams: node
            .meta
            .streams
            .iter()
            .map(|(name, content)| (name.clone(), content.digest()))
            .collect(),
        link_target: match &node.body {
            Body::Link { target, .. } => Some(target.clone()),
            Body::File(_) | Body::Dir(_) => None,
        },
    }
}

/// Builds the path that results from redirecting the link.
pub(super) fn redirect(
    base: &Path,
    target: &Path,
    rest: &[OsString],
    at: At<'_>,
) -> FsResult<PathBuf> {
    let mut next = if target.is_absolute() {
        target.to_path_buf()
    } else {
        base.join(target)
    };
    for name in rest {
        next.push(name);
    }
    AbsPath::new(next)
        .map(|path| path.as_path().to_path_buf())
        .map_err(|_| at.err(FsErrorKind::NotFound))
}

/// Converts the file system error into an input and output error.
pub(super) fn to_io(error: FsError) -> io::Error {
    let kind = match error.kind {
        FsErrorKind::NoSpace => io::ErrorKind::StorageFull,
        FsErrorKind::QuotaExceeded => io::ErrorKind::QuotaExceeded,
        FsErrorKind::ReadOnly => io::ErrorKind::ReadOnlyFilesystem,
        FsErrorKind::NotFound => io::ErrorKind::NotFound,
        FsErrorKind::PermissionDenied => io::ErrorKind::PermissionDenied,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(kind, error)
}

/// Returns the new position for the seek target.
pub(super) fn seek_position(current: u64, len: u64, target: SeekFrom) -> io::Result<u64> {
    let (base, offset) = match target {
        SeekFrom::Start(position) => return Ok(position),
        SeekFrom::End(offset) => (len, offset),
        SeekFrom::Current(offset) => (current, offset),
    };
    base.checked_add_signed(offset).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "seek before the start of the file",
        )
    })
}

pub(super) struct MemReader {
    pub(super) shared: Arc<Shared>,
    pub(super) vol: usize,
    pub(super) ino: u64,
    pub(super) stream: Option<String>,
    pub(super) position: u64,
    pub(super) limit: Option<usize>,
}

impl MemReader {
    /// Returns the length of the blob.
    pub(super) fn len(&self) -> u64 {
        lock(&self.shared.state)
            .blob(self.vol, self.ino, self.stream.as_deref())
            .map_or(0, |blob| blob.len)
    }
}

impl Read for MemReader {
    /// Reads bytes into the buffer.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let state = lock(&self.shared.state);
        let count = state
            .blob(self.vol, self.ino, self.stream.as_deref())
            .map_or(0, |blob| blob.read_at(self.position, buf, self.limit));
        self.position += to_u64(count);
        Ok(count)
    }
}

impl Seek for MemReader {
    /// Moves the position of the reader.
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        self.position = seek_position(self.position, self.len(), target)?;
        Ok(self.position)
    }
}

impl ReadHandle for MemReader {
    /// Returns the metadata of the file.
    fn meta(&self) -> FsResult<FileMeta> {
        let state = lock(&self.shared.state);
        state.file_meta(self.vol, self.ino, At::new("meta", Path::new("")))
    }
}

impl Drop for MemReader {
    /// Closes the node when the reader is dropped.
    fn drop(&mut self) {
        lock(&self.shared.state).close(self.vol, self.ino);
    }
}

pub(super) struct MemWriter {
    pub(super) shared: Arc<Shared>,
    pub(super) vol: usize,
    pub(super) ino: u64,
    pub(super) stream: Option<String>,
    pub(super) position: u64,
    pub(super) path: AbsPath,
}

impl MemWriter {
    /// Returns the target that the writer writes to.
    pub(super) fn target(&self) -> Target<'_> {
        Target {
            vol: self.vol,
            ino: self.ino,
            stream: self.stream.as_deref(),
        }
    }

    /// Returns the location of the operation at the path of the writer.
    pub(super) fn at(&self, op: &'static str) -> At<'_> {
        At::new(op, self.path.as_path())
    }
}

impl Write for MemWriter {
    /// Writes the buffer to the file.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut state = lock(&self.shared.state);
        let at = self.at("write");
        state.writable(self.vol, at).map_err(to_io)?;
        let edit = Edit::Write {
            offset: self.position,
            bytes: buf,
        };
        state.edit(self.target(), &edit, at).map_err(to_io)?;
        state.counters.bytes_written += to_u64(buf.len());
        self.position += to_u64(buf.len());
        Ok(buf.len())
    }

    /// Flushes the writer, which has no effect.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for MemWriter {
    /// Moves the position of the writer.
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let len = lock(&self.shared.state)
            .blob(self.vol, self.ino, self.stream.as_deref())
            .map_or(0, |blob| blob.len);
        self.position = seek_position(self.position, len, target)?;
        Ok(self.position)
    }
}

impl WriteHandle for MemWriter {
    /// Returns the path of the writer.
    fn path(&self) -> &AbsPath {
        &self.path
    }

    /// Synchronizes the writer, which has no effect.
    fn sync(&mut self, _durability: Durability) -> FsResult<()> {
        lock(&self.shared.state).counters.file_syncs += 1;
        Ok(())
    }

    /// Sets the length of the file.
    fn set_length(&mut self, length: u64) -> FsResult<()> {
        let mut state = lock(&self.shared.state);
        let at = self.at("set_length");
        state.writable(self.vol, at)?;
        state.edit(self.target(), &Edit::SetLength(length), at)
    }

    /// Applies the extended metadata to the file.
    fn apply_meta(&mut self, meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
        let mut state = lock(&self.shared.state);
        let at = self.at("apply_meta");
        state.writable(self.vol, at)?;
        state.apply_extended(self.vol, self.ino, meta, at)
    }
}

impl Drop for MemWriter {
    /// Closes the node when the writer is dropped.
    fn drop(&mut self) {
        lock(&self.shared.state).close(self.vol, self.ino);
    }
}

pub(super) struct MemLock {
    pub(super) shared: Arc<Shared>,
    pub(super) key: Vec<u8>,
    pub(super) path: AbsPath,
}

impl FileLock for MemLock {
    /// Returns the path of the lock.
    fn path(&self) -> &AbsPath {
        &self.path
    }
}

impl Drop for MemLock {
    /// Releases the lock when it is dropped.
    fn drop(&mut self) {
        lock(&self.shared.locks).remove(&self.key);
        self.shared.released.notify_all();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
