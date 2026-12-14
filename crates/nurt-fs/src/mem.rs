// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-fs::mem
// Responsibility:   Deterministic in-memory file system implementing the mutating interface.
// Dependencies:     nurt_contracts, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Deterministic in-memory file system implementing the mutating interface.
//!
//! [`MemFs`] implements [`Fs`] and [`FsWrite`] with the reference semantics
//! required of test implementations:
//!
//! * Entries are inodes. A name refers to an inode; hard links share one
//!   inode, and open handles refer to the inode, not to the name, so a handle
//!   opened before a rename or an exchange keeps writing the same content
//!   under its new name.
//! * File identities are assigned from 1 upwards per volume (the volume root
//!   is 1); a rename keeps the identity. Timestamps come from the injected
//!   [`Clock`]; a content change sets the modification and status change
//!   times to the current wall time.
//! * [`Fs::read_dir`] returns entries in byte order of their stored names.
//! * Names are compared by [`key::name_key`] with the emulated system and the
//!   case sensitivity of the volume.
//! * Space is accounted per volume in materialised bytes: a file consists of
//!   materialised bytes followed by a zero-filled tail, so
//!   [`WriteHandle::set_length`] creates sparse files. Clones share content
//!   until one side is modified; hard links share the inode. A write that
//!   does not fit fails with [`FsErrorKind::NoSpace`] or, when the volume has
//!   a quota, [`FsErrorKind::QuotaExceeded`].
//! * Overlay volumes emulate a read-only lower layer: entries marked with
//!   [`MemFs::seed_lower`] are not charged, renaming a lower directory fails
//!   with [`FsErrorKind::CrossDevice`], and modifying a lower file first copies
//!   it to the upper layer, which charges its size.
//! * The file system is always durable: [`WriteHandle::sync`] and
//!   [`FsWrite::sync_dir`] only count calls. Loss of unsynchronised writes is
//!   modelled by wrappers over [`FsWrite`].
//!
//! Permission bits decide [`Fs::can_write_dir`] only. Changing the account
//! of an entry requires the configured account `0`.
//!
//! # Examples
//!
//! ```
//! use std::io::Read;
//! use nurt_contracts::fs::{AbsPath, Fs};
//! use nurt_fs::mem::MemFs;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let fs = MemFs::new()?;
//! # let root = if cfg!(windows) { "C:" } else { "" };
//! let path = AbsPath::new(format!("{root}/data/note.txt"))?;
//! fs.seed_file(&path, b"hello")?;
//! let mut text = String::new();
//! fs.open_read(&path)?.read_to_string(&mut text)?;
//! assert_eq!(text, "hello");
//! # Ok(())
//! # }
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::env::{Clock, Os};
use nurt_contracts::fs::{
    AbsPath, AlternateStream, ContentHash, DirEntry, Durability, ExtendedMeta, FileId, FileKind,
    FileLock, FileMeta, Follow, Fs, FsError, FsErrorKind, FsFeatures, FsResult, FsWrite, Holder,
    LinkKind, MetaChange, MetaTransferReport, PathKey, ReadHandle, RemoveStats, RenameMode,
    SpaceInfo, TxScope, VolumeId, VolumeInfo, VolumeKind, WriteHandle, Xattr,
};
use sha2::{Digest, Sha256};

use crate::clock::VirtualClock;
use crate::key;

/// Capacity of a volume unless configured otherwise: 1 TiB.
pub const DEFAULT_CAPACITY: u64 = 1 << 40;

/// Account (user and group id) of a file system unless configured otherwise.
pub const DEFAULT_ACCOUNT: u32 = 1000;

const ROOT_ACCOUNT: u32 = 0;
const DEFAULT_FILE_MODE: u32 = 0o644;
const DEFAULT_DIR_MODE: u32 = 0o755;
const LINK_MODE: u32 = 0o777;
const PERMISSION_BITS: u32 = 0o7777;
const WRITE_AND_SEARCH: u32 = 0o3;
const OWNER_SHIFT: u32 = 6;
const GROUP_SHIFT: u32 = 3;
const MAX_LINK_HOPS: usize = 40;
const HASH_CHUNK: usize = 64 * 1024;
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
const FILE_ATTRIBUTE_NOT_CONTENT_INDEXED: u32 = 0x2000;
const MACOS_UF_HIDDEN: u64 = 0x8000;
const MEMFS_TYPE: &str = "memfs";
const OVERLAY_TYPE: &str = "overlay";

const POSIX_FEATURES: FsFeatures = FsFeatures {
    exchange: true,
    rename_noreplace: true,
    replace_with_backup: false,
    hardlink: true,
    reflink: true,
    xattr: true,
    acl: true,
    alternate_streams: false,
    durable_metadata: true,
    case_sensitive: true,
    decomposes_names: false,
};

const WINDOWS_FEATURES: FsFeatures = FsFeatures {
    exchange: false,
    rename_noreplace: true,
    replace_with_backup: true,
    hardlink: true,
    reflink: false,
    xattr: false,
    acl: true,
    alternate_streams: true,
    durable_metadata: true,
    case_sensitive: false,
    decomposes_names: false,
};

const OVERLAY_FEATURES: FsFeatures = FsFeatures {
    reflink: false,
    ..POSIX_FEATURES
};

/// Configuration of one volume of a [`MemFs`].
///
/// | Preset | Kind | Features |
/// |---|---|---|
/// | [`posix`](Self::posix) | fixed | exchange, no-replace rename, hard links, clones, extended attributes, ACLs, case-sensitive |
/// | [`windows`](Self::windows) | fixed | no-replace rename, replace with backup, hard links, ACLs, alternate streams, case-insensitive |
/// | [`overlay`](Self::overlay) | overlay | as `posix`, without clones |
///
/// Every preset has [`DEFAULT_CAPACITY`], no quota, a non-rotational medium
/// and is writable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeSpec {
    mount: AbsPath,
    fs_type: String,
    kind: VolumeKind,
    features: FsFeatures,
    rotational: bool,
    read_only: bool,
    capacity: u64,
    quota: Option<u64>,
    uuid: Option<String>,
}

impl VolumeSpec {
    /// Builds the volume preset with the mount point, the type, the kind and the features.
    fn preset(mount: AbsPath, fs_type: &str, kind: VolumeKind, features: FsFeatures) -> Self {
        Self {
            mount,
            fs_type: fs_type.to_owned(),
            kind,
            features,
            rotational: false,
            read_only: false,
            capacity: DEFAULT_CAPACITY,
            quota: None,
            uuid: None,
        }
    }

    /// Volume with the features of a POSIX file system.
    #[must_use]
    pub fn posix(mount: AbsPath) -> Self {
        Self::preset(mount, MEMFS_TYPE, VolumeKind::Fixed, POSIX_FEATURES)
    }

    /// Volume with the features of NTFS.
    #[must_use]
    pub fn windows(mount: AbsPath) -> Self {
        Self::preset(mount, MEMFS_TYPE, VolumeKind::Fixed, WINDOWS_FEATURES)
    }

    /// Overlay volume (container root) with an emulated lower layer.
    #[must_use]
    pub fn overlay(mount: AbsPath) -> Self {
        Self::preset(mount, OVERLAY_TYPE, VolumeKind::Overlay, OVERLAY_FEATURES)
    }

    /// Replaces the feature set.
    #[must_use]
    pub fn with_features(mut self, features: FsFeatures) -> Self {
        self.features = features;
        self
    }

    /// Sets the capacity in bytes.
    #[must_use]
    pub fn with_capacity(mut self, bytes: u64) -> Self {
        self.capacity = bytes;
        self
    }

    /// Sets the quota of the account in bytes.
    #[must_use]
    pub fn with_quota(mut self, bytes: u64) -> Self {
        self.quota = Some(bytes);
        self
    }

    /// Sets the volume class.
    #[must_use]
    pub fn with_kind(mut self, kind: VolumeKind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets the file system type name reported by [`Fs::volume`].
    #[must_use]
    pub fn with_fs_type(mut self, fs_type: &str) -> Self {
        fs_type.clone_into(&mut self.fs_type);
        self
    }

    /// Sets the volume UUID reported in [`VolumeId::uuid`].
    #[must_use]
    pub fn with_uuid(mut self, uuid: &str) -> Self {
        self.uuid = Some(uuid.to_owned());
        self
    }

    /// Marks the medium as rotational.
    #[must_use]
    pub fn with_rotational(mut self, rotational: bool) -> Self {
        self.rotational = rotational;
        self
    }

    /// Mounts the volume read-only; every mutation fails with
    /// [`FsErrorKind::ReadOnly`].
    #[must_use]
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

/// Builder of a [`MemFs`].
///
/// Defaults: emulated system Linux, account [`DEFAULT_ACCOUNT`], a
/// [`VirtualClock`] at [`VirtualClock::DEFAULT_START`], and one
/// [`VolumeSpec::posix`] volume at the root of the host (`/`, or `C:\` on
/// Windows) when no volume is added.
pub struct MemFsBuilder {
    os: Os,
    clock: Option<Arc<dyn Clock>>,
    uid: u32,
    gid: u32,
    volumes: Vec<VolumeSpec>,
}

impl fmt::Debug for MemFsBuilder {
    /// Formats the value for debug output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemFsBuilder")
            .field("os", &self.os)
            .field("uid", &self.uid)
            .field("gid", &self.gid)
            .field("volumes", &self.volumes)
            .finish_non_exhaustive()
    }
}

impl MemFsBuilder {
    /// Emulated operating system: selects the name key ([`key::name_key`]),
    /// junction support and the metadata elements that can be set.
    #[must_use]
    pub fn os(mut self, os: Os) -> Self {
        self.os = os;
        self
    }

    /// Clock for timestamps.
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Account that owns new entries and whose permissions
    /// [`Fs::can_write_dir`] evaluates.
    #[must_use]
    pub fn account(mut self, uid: u32, gid: u32) -> Self {
        self.uid = uid;
        self.gid = gid;
        self
    }

    /// Adds a volume. Volumes may be nested; a path belongs to the volume
    /// with the longest matching mount point, and mount points are created
    /// as directories in the enclosing volume.
    #[must_use]
    pub fn volume(mut self, spec: VolumeSpec) -> Self {
        self.volumes.push(spec);
        self
    }

    /// Builds the file system.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::InvalidPath`] when two volumes share a mount
    /// point, and with [`FsErrorKind::NoSpace`] when a mount point does not
    /// fit in its enclosing volume.
    pub fn build(self) -> FsResult<MemFs> {
        let clock = self
            .clock
            .unwrap_or_else(|| Arc::new(VirtualClock::default()));
        let specs = if self.volumes.is_empty() {
            vec![VolumeSpec::posix(host_root()?)]
        } else {
            self.volumes
        };
        let mut state = State {
            os: self.os,
            uid: self.uid,
            gid: self.gid,
            clock,
            volumes: Vec::with_capacity(specs.len()),
            temp_counter: 0,
            faults: Vec::new(),
            holders: HashMap::new(),
            read_limits: HashMap::new(),
            counters: MemCounters::default(),
        };
        let mut mounts = HashSet::new();
        for spec in specs {
            if !mounts.insert(spec.mount.clone()) {
                return Err(FsError::new(
                    FsErrorKind::InvalidPath,
                    "mem_volume",
                    Some(spec.mount.as_path()),
                ));
            }
            state.add_volume(spec);
        }
        state.create_mount_points()?;
        Ok(MemFs {
            shared: Arc::new(Shared {
                state: Mutex::new(state),
                locks: Mutex::new(HashSet::new()),
                released: Condvar::new(),
            }),
        })
    }
}

/// Returns the root of the host file system.
fn host_root() -> FsResult<AbsPath> {
    AbsPath::new(if cfg!(windows) { r"C:\" } else { "/" })
}

/// Counters of operations, for assertions on the cost of an operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemCounters {
    /// Bytes written through write handles.
    pub bytes_written: u64,
    /// Bytes copied by [`FsWrite::copy_file`].
    pub bytes_copied: u64,
    /// Successful [`FsWrite::rename`] calls.
    pub renames: u64,
    /// Successful [`FsWrite::exchange`] calls.
    pub exchanges: u64,
    /// Successful [`FsWrite::replace_with_backup`] calls.
    pub replacements: u64,
    /// [`WriteHandle::sync`] calls.
    pub file_syncs: u64,
    /// [`FsWrite::sync_dir`] calls.
    pub dir_syncs: u64,
    /// Successful metadata changes ([`FsWrite::set_meta`],
    /// [`FsWrite::restore_meta`], [`WriteHandle::apply_meta`],
    /// [`FsWrite::mark_hidden`]).
    pub metadata_changes: u64,
    /// Lower-layer files copied to the upper layer of an overlay volume.
    pub copy_ups: u64,
}

/// Fault injected into a [`MemFs`].
///
/// The fault applies to calls of the operation `op` (the method name of
/// [`Fs`] or [`FsWrite`], for example `"rename"`), or of every operation when
/// `op` is `None`, on `path` as compared by the volume's name key. A fault of
/// kind [`FsErrorKind::InUse`] carries the holders configured with
/// [`MemFs::set_holders`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemFault {
    /// Path the fault applies to.
    pub path: AbsPath,
    /// Operation the fault applies to; `None` for every operation.
    pub op: Option<String>,
    /// Error kind reported.
    pub kind: FsErrorKind,
    /// Whether the fault applies to every matching call instead of only the
    /// next one.
    pub persistent: bool,
}

impl MemFault {
    /// Fault of the next call of `op` on `path`.
    #[must_use]
    pub fn once(path: AbsPath, op: &str, kind: FsErrorKind) -> Self {
        Self {
            path,
            op: Some(op.to_owned()),
            kind,
            persistent: false,
        }
    }

    /// Fault of every call of `op` on `path`, or of every operation when `op`
    /// is `None`.
    #[must_use]
    pub fn persistent(path: AbsPath, op: Option<&str>, kind: FsErrorKind) -> Self {
        Self {
            path,
            op: op.map(str::to_owned),
            kind,
            persistent: true,
        }
    }
}

/// State of one entry in a [`TreeSnapshot`].
///
/// File identity, access time and status change time are not part of the
/// snapshot: restoring an entry may legitimately change them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySnapshot {
    /// Entry kind.
    pub kind: FileKind,
    /// Logical size in bytes.
    pub size: u64,
    /// Permission bits.
    pub mode: u32,
    /// User id of the entry.
    pub uid: u32,
    /// Group id of the entry.
    pub gid: u32,
    /// Number of hard links.
    pub links: u64,
    /// Modification time, nanoseconds since the Unix epoch.
    pub modified_ns: i64,
    /// Birth time, nanoseconds since the Unix epoch.
    pub created_ns: i64,
    /// Windows attribute bits.
    pub windows_attributes: u32,
    /// Extended attributes in name order.
    pub xattrs: Vec<Xattr>,
    /// ACL in platform form.
    pub acl: Option<Vec<u8>>,
    /// Security identifier of the account.
    pub account_sid: Option<String>,
    /// File flags.
    pub flags: Option<u64>,
    /// Content digest of a file.
    pub content: Option<ContentHash>,
    /// Alternate streams with their content digests, in name order.
    pub streams: Vec<(String, ContentHash)>,
    /// Target of a link.
    pub link_target: Option<PathBuf>,
}

/// Content digests and metadata of every entry of a tree, keyed by the path
/// relative to the tree root with `/` separators (the root itself is `""`).
///
/// Taken by [`MemFs::snapshot`] to compare the state before an operation with
/// the state after undoing it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeSnapshot {
    /// Entries by relative path.
    pub entries: BTreeMap<String, EntrySnapshot>,
}

impl TreeSnapshot {
    /// Relative paths whose entries differ between `self` and `other`,
    /// including entries present in only one of them, in byte order.
    #[must_use]
    pub fn diff(&self, other: &TreeSnapshot) -> Vec<String> {
        let paths: BTreeSet<&String> = self.entries.keys().chain(other.entries.keys()).collect();
        paths
            .into_iter()
            .filter(|path| self.entries.get(*path) != other.entries.get(*path))
            .cloned()
            .collect()
    }
}

/// Deterministic in-memory file system.
///
/// Clones share the same file system. See the [module documentation](self)
/// for the semantics.
#[derive(Clone)]
pub struct MemFs {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    locks: Mutex<HashSet<Vec<u8>>>,
    released: Condvar,
}

impl fmt::Debug for MemFs {
    /// Formats the value for debug output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemFs").finish_non_exhaustive()
    }
}

/// Locks the mutex and returns the guard, also when the mutex is poisoned.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MemFs {
    /// File system with the default configuration of [`MemFsBuilder`].
    ///
    /// # Errors
    ///
    /// Fails as [`MemFsBuilder::build`].
    pub fn new() -> FsResult<Self> {
        Self::builder().build()
    }

    /// Builder with the default configuration.
    #[must_use]
    pub fn builder() -> MemFsBuilder {
        MemFsBuilder {
            os: Os::Linux,
            clock: None,
            uid: DEFAULT_ACCOUNT,
            gid: DEFAULT_ACCOUNT,
            volumes: Vec::new(),
        }
    }

    /// Returns the guard of the state.
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.shared.state)
    }

    /// Runs the operation on the state for the path.
    fn run<T>(
        &self,
        op: &'static str,
        path: &AbsPath,
        body: impl FnOnce(&mut State, At<'_>) -> FsResult<T>,
    ) -> FsResult<T> {
        let mut state = self.state();
        state.check_fault(op, path.as_path())?;
        body(&mut state, At::new(op, path.as_path()))
    }

    /// Counters accumulated since creation or the last
    /// [`reset_counters`](Self::reset_counters).
    #[must_use]
    pub fn counters(&self) -> MemCounters {
        self.state().counters
    }

    /// Sets all counters to zero.
    pub fn reset_counters(&self) {
        self.state().counters = MemCounters::default();
    }

    /// Creates a file with `content`, creating missing parent directories.
    /// Setup bypasses [`FsWrite`] and needs no transaction scope.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Exists`] when the entry exists, with
    /// [`FsErrorKind::NotADirectory`] when a parent is not a directory, with
    /// [`FsErrorKind::NotFound`] outside every volume and with
    /// [`FsErrorKind::NoSpace`] when the content does not fit.
    pub fn seed_file(&self, path: &AbsPath, content: &[u8]) -> FsResult<()> {
        let mut state = self.state();
        let at = At::new("seed_file", path.as_path());
        let (vol, parent, name) = state.seed_parent(path, at)?;
        state.charge(vol, to_u64(content.len()), at)?;
        let blob = Blob {
            data: content.to_vec(),
            len: to_u64(content.len()),
        };
        let body = Body::File(Arc::new(blob));
        state.create_child(vol, parent, &name, body, DEFAULT_FILE_MODE, at)?;
        Ok(())
    }

    /// Creates a directory and its missing parents; an existing directory is
    /// kept.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotADirectory`] when an entry on the path is
    /// not a directory and with [`FsErrorKind::NotFound`] outside every
    /// volume.
    pub fn seed_dir(&self, path: &AbsPath) -> FsResult<()> {
        let mut state = self.state();
        let at = At::new("seed_dir", path.as_path());
        let vol = state.volume_index(path.as_path(), at)?;
        let names = relative_names(
            state.volume_ref(vol, at)?.info.mount.as_path(),
            path.as_path(),
        );
        state.create_chain(vol, &names, at).map(|_| ())
    }

    /// Creates a symbolic link to `target`, creating missing parent
    /// directories.
    ///
    /// # Errors
    ///
    /// Fails as [`seed_file`](Self::seed_file).
    pub fn seed_symlink(&self, path: &AbsPath, target: &Path) -> FsResult<()> {
        let mut state = self.state();
        let at = At::new("seed_symlink", path.as_path());
        let (vol, parent, name) = state.seed_parent(path, at)?;
        let body = Body::Link {
            target: target.to_path_buf(),
            kind: LinkKind::SymlinkFile,
        };
        state.create_child(vol, parent, &name, body, LINK_MODE, at)?;
        Ok(())
    }

    /// Marks an entry and everything below it as part of the lower layer of
    /// an overlay volume. Marked files stop being charged to the volume.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] for a missing entry and with
    /// [`FsErrorKind::Unsupported`] on a volume that is not an overlay.
    pub fn seed_lower(&self, path: &AbsPath) -> FsResult<()> {
        let mut state = self.state();
        let at = At::new("seed_lower", path.as_path());
        let loc = state.locate(path.as_path(), false, at)?;
        let ino = loc.existing(at)?;
        if state.volume_ref(loc.vol, at)?.info.kind != VolumeKind::Overlay {
            return Err(at.err(FsErrorKind::Unsupported));
        }
        state.mark_lower(loc.vol, ino);
        Ok(())
    }

    /// Simulates another program filling or freeing the volume of `path` so
    /// that exactly `available` bytes remain free.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] outside every volume.
    pub fn set_available(&self, path: &AbsPath, available: u64) -> FsResult<()> {
        let mut state = self.state();
        let at = At::new("set_available", path.as_path());
        let vol = state.volume_index(path.as_path(), at)?;
        let volume = state.volume_mut(vol, at)?;
        volume.external = volume
            .capacity
            .saturating_sub(volume.used)
            .saturating_sub(available);
        Ok(())
    }

    /// Sets the processes reported by [`Fs::holders`] for `path` and attached
    /// to [`FsErrorKind::InUse`] faults on it.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] outside every volume.
    pub fn set_holders(&self, path: &AbsPath, holders: Vec<Holder>) -> FsResult<()> {
        let mut state = self.state();
        let key = state.fault_key(path.as_path(), At::new("set_holders", path.as_path()))?;
        state.holders.insert(key, holders);
        Ok(())
    }

    /// Injects a fault.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] when the path lies outside every
    /// volume.
    pub fn inject(&self, fault: MemFault) -> FsResult<()> {
        let mut state = self.state();
        let key = state.fault_key(
            fault.path.as_path(),
            At::new("inject", fault.path.as_path()),
        )?;
        state.faults.push(FaultRule {
            key,
            op: fault.op,
            kind: fault.kind,
            persistent: fault.persistent,
        });
        Ok(())
    }

    /// Refuses every operation on `path` with
    /// [`FsErrorKind::PermissionDenied`]; [`Fs::can_write_dir`] reports
    /// `false` for it.
    ///
    /// # Errors
    ///
    /// Fails as [`inject`](Self::inject).
    pub fn deny_access(&self, path: &AbsPath) -> FsResult<()> {
        self.inject(MemFault::persistent(
            path.clone(),
            None,
            FsErrorKind::PermissionDenied,
        ))
    }

    /// Removes every injected fault.
    pub fn clear_faults(&self) {
        self.state().faults.clear();
    }

    /// Limits every read call of handles opened on `path` afterwards to no
    /// more than `max_bytes` bytes (short reads).
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] outside every volume.
    pub fn limit_reads(&self, path: &AbsPath, max_bytes: usize) -> FsResult<()> {
        let mut state = self.state();
        let key = state.fault_key(path.as_path(), At::new("limit_reads", path.as_path()))?;
        state.read_limits.insert(key, max_bytes.max(1));
        Ok(())
    }

    /// Snapshot of the tree at `root`, without following links.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] when `root` does not exist.
    pub fn snapshot(&self, root: &AbsPath) -> FsResult<TreeSnapshot> {
        let state = self.state();
        let at = At::new("snapshot", root.as_path());
        let loc = state.locate(root.as_path(), false, at)?;
        let ino = loc.existing(at)?;
        state.snapshot(loc.vol, ino, at)
    }

    /// Opens a reader for the path.
    fn open_reader(
        &self,
        op: &'static str,
        path: &AbsPath,
        stream: Option<&str>,
    ) -> FsResult<Box<dyn ReadHandle>> {
        let (vol, ino, limit) = self.run(op, path, |state, at| {
            let loc = state.locate(path.as_path(), true, at)?;
            let ino = loc.existing(at)?;
            state.require_file(loc.vol, ino, at)?;
            if let Some(name) = stream {
                state.require_streams(loc.vol, at)?;
                if !state
                    .node(loc.vol, ino, at)?
                    .meta
                    .streams
                    .contains_key(name)
                {
                    return Err(at.err(FsErrorKind::NotFound));
                }
            }
            state.open(loc.vol, ino);
            let limit = state.read_limit(path.as_path());
            Ok((loc.vol, ino, limit))
        })?;
        Ok(Box::new(MemReader {
            shared: Arc::clone(&self.shared),
            vol,
            ino,
            stream: stream.map(str::to_owned),
            position: 0,
            limit,
        }))
    }

    /// Builds the writer for the node of the volume.
    fn writer(
        &self,
        vol: usize,
        ino: u64,
        stream: Option<&str>,
        path: AbsPath,
    ) -> Box<dyn WriteHandle> {
        Box::new(MemWriter {
            shared: Arc::clone(&self.shared),
            vol,
            ino,
            stream: stream.map(str::to_owned),
            position: 0,
            path,
        })
    }
}

impl Fs for MemFs {
    /// Returns the metadata of the path.
    fn metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<FileMeta> {
        self.run("metadata", path, |state, at| {
            let loc = state.locate(path.as_path(), follow == Follow::Follow, at)?;
            state.file_meta(loc.vol, loc.existing(at)?, at)
        })
    }

    /// Returns the extended metadata of the path.
    fn extended_metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<ExtendedMeta> {
        self.run("extended_metadata", path, |state, at| {
            let loc = state.locate(path.as_path(), follow == Follow::Follow, at)?;
            state.extended_meta(loc.vol, loc.existing(at)?, at)
        })
    }

    /// Opens the file at the path for reading.
    fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
        self.open_reader("open_read", path, None)
    }

    /// Opens the stream of the file for reading.
    fn open_stream_read(&self, path: &AbsPath, stream: &str) -> FsResult<Box<dyn ReadHandle>> {
        self.open_reader("open_stream_read", path, Some(stream))
    }

    /// Returns the entries of the directory.
    fn read_dir<'a>(
        &'a self,
        path: &AbsPath,
    ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
        let entries = self.run("read_dir", path, |state, at| {
            let loc = state.locate(path.as_path(), true, at)?;
            state.list(loc.vol, loc.existing(at)?, at)
        })?;
        Ok(Box::new(entries.into_iter().map(Ok)))
    }

    /// Returns the target of the link.
    fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
        self.run("read_link", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            match &state.node(loc.vol, loc.existing(at)?, at)?.body {
                Body::Link { target, .. } => Ok(target.clone()),
                Body::File(_) | Body::Dir(_) => Err(at.err(FsErrorKind::InvalidPath)),
            }
        })
    }

    /// Returns the real path of the path.
    fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
        self.run("real_path", path, |state, at| {
            let loc = state.locate(path.as_path(), true, at)?;
            loc.existing(at)?;
            AbsPath::new(loc.real)
        })
    }

    /// Returns the content hash of the file.
    fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
        self.run("content_hash", path, |state, at| {
            let loc = state.locate(path.as_path(), true, at)?;
            let ino = loc.existing(at)?;
            state.require_file(loc.vol, ino, at)?;
            let blob = state
                .blob(loc.vol, ino, None)
                .ok_or_else(|| at.err(FsErrorKind::Io))?;
            Ok(blob.digest())
        })
    }

    /// Returns the information about the volume of the path.
    fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
        self.run("volume", path, |state, at| {
            let mut probe = Some(path.clone());
            while let Some(current) = probe {
                if let Ok(loc) = state.locate(current.as_path(), true, at)
                    && loc.ino.is_some()
                {
                    return Ok(state.volume_ref(loc.vol, at)?.info.clone());
                }
                probe = current.parent();
            }
            let vol = state.volume_index(path.as_path(), at)?;
            Ok(state.volume_ref(vol, at)?.info.clone())
        })
    }

    /// Returns the space of the volume.
    fn space(&self, volume: &VolumeId) -> FsResult<SpaceInfo> {
        let state = self.state();
        state
            .volumes
            .iter()
            .find(|candidate| candidate.info.id == *volume)
            .map(Volume::space)
            .ok_or_else(|| FsError::new(FsErrorKind::NotFound, "space", None))
    }

    /// Returns the key of the path.
    fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
        self.run("path_key", path, |state, at| {
            state.fault_key(path.as_path(), at)
        })
    }

    /// Returns the holders of the path.
    fn holders(&self, path: &AbsPath) -> FsResult<Vec<Holder>> {
        self.run("holders", path, |state, at| {
            state.locate(path.as_path(), false, at)?.existing(at)?;
            Ok(state.holders_of(path.as_path()))
        })
    }

    /// Returns whether the directory is writable.
    fn can_write_dir(&self, dir: &AbsPath) -> FsResult<bool> {
        let state = self.state();
        let at = At::new("can_write_dir", dir.as_path());
        let loc = state.locate(dir.as_path(), true, at)?;
        let ino = loc.existing(at)?;
        let node = state.node(loc.vol, ino, at)?;
        if !matches!(node.body, Body::Dir(_)) {
            return Err(at.err(FsErrorKind::NotADirectory));
        }
        if state.volume_ref(loc.vol, at)?.info.read_only || state.denied(dir.as_path()) {
            return Ok(false);
        }
        Ok(state.may_write(node))
    }
}

impl FsWrite for MemFs {
    /// Creates a temporary file in the directory.
    fn create_temp_in(
        &self,
        _scope: &TxScope,
        dir: &AbsPath,
        name_hint: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        let (vol, ino, path) = self.run("create_temp_in", dir, |state, at| {
            if !valid_name(name_hint) {
                return Err(at.err(FsErrorKind::InvalidPath));
            }
            let loc = state.locate(dir.as_path(), true, at)?;
            let parent = loc.existing(at)?;
            state.writable(loc.vol, at)?;
            loop {
                state.temp_counter += 1;
                let name = format!("{name_hint}.{}", state.temp_counter);
                let key = state.key_for(loc.vol, OsStr::new(&name));
                let exists = state.entries(loc.vol, parent, at)?.contains_key(&key);
                if !exists {
                    let body = Body::File(Arc::default());
                    let ino = state.create_child(
                        loc.vol,
                        parent,
                        OsStr::new(&name),
                        body,
                        DEFAULT_FILE_MODE,
                        at,
                    )?;
                    state.open(loc.vol, ino);
                    let path = AbsPath::new(loc.real.join(&name))?;
                    return Ok((loc.vol, ino, path));
                }
            }
        })?;
        Ok(self.writer(vol, ino, None, path))
    }

    /// Creates a new file at the path.
    fn create_new(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        let (vol, ino) = self.run("create_new", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = state.create_at(&loc, Body::File(Arc::default()), DEFAULT_FILE_MODE, at)?;
            state.open(loc.vol, ino);
            Ok((loc.vol, ino))
        })?;
        Ok(self.writer(vol, ino, None, path.clone()))
    }

    /// Opens the file for writing in place.
    fn open_in_place(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        let (vol, ino) = self.run("open_in_place", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = loc.existing(at)?;
            state.require_file_not_link(loc.vol, ino, at)?;
            state.writable(loc.vol, at)?;
            state.copy_up(loc.vol, ino, at)?;
            state.open(loc.vol, ino);
            Ok((loc.vol, ino))
        })?;
        Ok(self.writer(vol, ino, None, path.clone()))
    }

    /// Opens the stream of the file for writing.
    fn open_stream_write(
        &self,
        _scope: &TxScope,
        path: &AbsPath,
        stream: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        let (vol, ino) = self.run("open_stream_write", path, |state, at| {
            state.require_streams(state.volume_index(path.as_path(), at)?, at)?;
            if !valid_name(stream) || stream.contains(':') {
                return Err(at.err(FsErrorKind::InvalidPath));
            }
            let loc = state.locate(path.as_path(), true, at)?;
            let ino = loc.existing(at)?;
            state.require_file(loc.vol, ino, at)?;
            state.writable(loc.vol, at)?;
            state.copy_up(loc.vol, ino, at)?;
            state
                .node_mut(loc.vol, ino, at)?
                .meta
                .streams
                .entry(stream.to_owned())
                .or_default();
            state.open(loc.vol, ino);
            Ok((loc.vol, ino))
        })?;
        Ok(self.writer(vol, ino, Some(stream), path.clone()))
    }

    /// Renames the path.
    fn rename(
        &self,
        _scope: &TxScope,
        from: &AbsPath,
        to: &AbsPath,
        mode: RenameMode,
    ) -> FsResult<()> {
        self.run("rename", from, |state, at| {
            state.check_fault("rename", to.as_path())?;
            state.rename(from, to, mode, at)
        })
    }

    /// Exchanges the two paths.
    fn exchange(&self, _scope: &TxScope, a: &AbsPath, b: &AbsPath) -> FsResult<()> {
        self.run("exchange", a, |state, at| {
            state.check_fault("exchange", b.as_path())?;
            state.exchange(a, b, at)
        })
    }

    /// Replaces the target with the new file and keeps a backup.
    fn replace_with_backup(
        &self,
        _scope: &TxScope,
        target: &AbsPath,
        replacement: &AbsPath,
        backup: &AbsPath,
    ) -> FsResult<()> {
        self.run("replace_with_backup", target, |state, at| {
            state.check_fault("replace_with_backup", replacement.as_path())?;
            state.check_fault("replace_with_backup", backup.as_path())?;
            state.replace_with_backup(target, replacement, backup, at)
        })
    }

    /// Creates a hard link.
    fn hard_link(&self, _scope: &TxScope, existing: &AbsPath, new: &AbsPath) -> FsResult<()> {
        self.run("hard_link", existing, |state, at| {
            state.check_fault("hard_link", new.as_path())?;
            state.hard_link(existing, new, at)
        })
    }

    /// Clones the file.
    fn clone_file(&self, _scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<()> {
        self.run("clone_file", src, |state, at| {
            state.check_fault("clone_file", dst.as_path())?;
            state.clone_file(src, dst, at)
        })
    }

    /// Copies the file and returns the number of copied bytes.
    fn copy_file(&self, _scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64> {
        self.run("copy_file", src, |state, at| {
            state.check_fault("copy_file", dst.as_path())?;
            state.copy_file(src, dst, at)
        })
    }

    /// Removes the file.
    fn remove_file(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        self.run("remove_file", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = loc.existing(at)?;
            if matches!(state.node(loc.vol, ino, at)?.body, Body::Dir(_)) {
                return Err(at.err(FsErrorKind::IsADirectory));
            }
            state.writable(loc.vol, at)?;
            state.unlink(&loc, at)
        })
    }

    /// Removes the directory.
    fn remove_dir(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        self.run("remove_dir", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = loc.existing(at)?;
            if !state.entries(loc.vol, ino, at)?.is_empty() {
                return Err(at.err(FsErrorKind::NotEmpty));
            }
            state.writable(loc.vol, at)?;
            state.require_unmounted(&loc, at)?;
            state.unlink(&loc, at)
        })
    }

    /// Removes the tree.
    fn remove_tree(
        &self,
        _scope: &TxScope,
        path: &AbsPath,
        _parallelism: usize,
    ) -> FsResult<RemoveStats> {
        self.run("remove_tree", path, |state, at| state.remove_tree(path, at))
    }

    /// Creates the directory with the mode.
    fn create_dir(&self, _scope: &TxScope, path: &AbsPath, mode: u32) -> FsResult<()> {
        self.run("create_dir", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let body = Body::Dir(BTreeMap::new());
            state
                .create_at(&loc, body, mode & PERMISSION_BITS, at)
                .map(|_| ())
        })
    }

    /// Creates the link to the target.
    fn create_link(
        &self,
        _scope: &TxScope,
        target: &Path,
        link: &AbsPath,
        kind: LinkKind,
    ) -> FsResult<()> {
        self.run("create_link", link, |state, at| {
            if kind == LinkKind::Junction {
                if state.os != Os::Windows {
                    return Err(at.err(FsErrorKind::Unsupported));
                }
                if !target.is_absolute() {
                    return Err(at.err(FsErrorKind::InvalidPath));
                }
            }
            let loc = state.locate(link.as_path(), false, at)?;
            let body = Body::Link {
                target: target.to_path_buf(),
                kind,
            };
            state.create_at(&loc, body, LINK_MODE, at).map(|_| ())
        })
    }

    /// Changes the metadata of the path.
    fn set_meta(&self, _scope: &TxScope, path: &AbsPath, change: &MetaChange) -> FsResult<()> {
        self.run("set_meta", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = loc.existing(at)?;
            state.writable(loc.vol, at)?;
            state.set_meta(loc.vol, ino, change, at)
        })
    }

    /// Restores the metadata of the path.
    fn restore_meta(
        &self,
        _scope: &TxScope,
        path: &AbsPath,
        meta: &ExtendedMeta,
    ) -> FsResult<MetaTransferReport> {
        self.run("restore_meta", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = loc.existing(at)?;
            state.writable(loc.vol, at)?;
            state.apply_extended(loc.vol, ino, meta, at)
        })
    }

    /// Truncates the file to the length.
    fn truncate(&self, _scope: &TxScope, path: &AbsPath, length: u64) -> FsResult<()> {
        self.run("truncate", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = loc.existing(at)?;
            state.require_file_not_link(loc.vol, ino, at)?;
            state.writable(loc.vol, at)?;
            state.copy_up(loc.vol, ino, at)?;
            state.edit(
                Target {
                    vol: loc.vol,
                    ino,
                    stream: None,
                },
                &Edit::SetLength(length),
                at,
            )
        })
    }

    /// Synchronizes the directory.
    fn sync_dir(&self, _scope: &TxScope, dir: &AbsPath) -> FsResult<()> {
        self.run("sync_dir", dir, |state, at| {
            let loc = state.locate(dir.as_path(), true, at)?;
            state.entries(loc.vol, loc.existing(at)?, at)?;
            state.counters.dir_syncs += 1;
            Ok(())
        })
    }

    /// Locks the path exclusively.
    fn lock_exclusive(&self, path: &AbsPath, timeout: Duration) -> FsResult<Box<dyn FileLock>> {
        let key = self.run("lock_exclusive", path, |state, at| {
            let loc = state.locate(path.as_path(), true, at)?;
            match loc.ino {
                Some(ino) => state.require_file(loc.vol, ino, at)?,
                None => {
                    state.create_at(&loc, Body::File(Arc::default()), DEFAULT_FILE_MODE, at)?;
                }
            }
            state.fault_key(path.as_path(), at)
        })?;
        let deadline = Instant::now().checked_add(timeout);
        let mut held = lock(&self.shared.locks);
        while held.contains(&key.0) {
            let remaining = deadline.map_or(Duration::MAX, |deadline| {
                deadline.saturating_duration_since(Instant::now())
            });
            if remaining.is_zero() {
                return Err(FsError::new(
                    FsErrorKind::InUse,
                    "lock_exclusive",
                    Some(path.as_path()),
                ));
            }
            held = self
                .shared
                .released
                .wait_timeout(held, remaining)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        held.insert(key.0.clone());
        Ok(Box::new(MemLock {
            shared: Arc::clone(&self.shared),
            key: key.0,
            path: path.clone(),
        }))
    }

    /// Marks the path as hidden.
    fn mark_hidden(&self, _scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        self.run("mark_hidden", path, |state, at| {
            let loc = state.locate(path.as_path(), false, at)?;
            let ino = loc.existing(at)?;
            state.writable(loc.vol, at)?;
            state.copy_up(loc.vol, ino, at)?;
            let os = state.os;
            let node = state.node_mut(loc.vol, ino, at)?;
            match os {
                Os::Windows => {
                    node.meta.windows_attributes |= FILE_ATTRIBUTE_HIDDEN
                        | FILE_ATTRIBUTE_SYSTEM
                        | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED;
                }
                Os::Macos => {
                    node.meta.flags = Some(node.meta.flags.unwrap_or(0) | MACOS_UF_HIDDEN);
                }
                _ => {}
            }
            state.counters.metadata_changes += 1;
            Ok(())
        })
    }
}

#[derive(Clone, Copy)]
struct At<'a> {
    op: &'static str,
    path: &'a Path,
}

impl<'a> At<'a> {
    /// Creates the location of the operation and the path.
    fn new(op: &'static str, path: &'a Path) -> Self {
        Self { op, path }
    }

    /// Builds the error of the kind for the location.
    fn err(self, kind: FsErrorKind) -> FsError {
        FsError::new(kind, self.op, Some(self.path))
    }

    /// Returns the location with another path.
    fn on(self, path: &'a Path) -> Self {
        Self { op: self.op, path }
    }
}

/// Converts the number into a 64-bit number, saturating at the maximum.
fn to_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// Returns whether the name is a valid name of an entry.
fn valid_name(name: &str) -> bool {
    !(name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']))
}

/// Returns the names of the path below the mount point.
fn relative_names(mount: &Path, path: &Path) -> Vec<OsString> {
    path.strip_prefix(mount)
        .map(|rest| {
            rest.components()
                .filter_map(|component| match component {
                    Component::Normal(name) => Some(name.to_os_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Converts the nanoseconds into a 64-bit number, saturating at the limits.
fn clamp_nanos(nanos: i128) -> i64 {
    i64::try_from(nanos).unwrap_or(if nanos < 0 { i64::MIN } else { i64::MAX })
}

#[derive(Debug, Clone, Default)]
struct Blob {
    data: Vec<u8>,
    len: u64,
}

impl Blob {
    /// Returns the number of allocated bytes.
    fn allocated(&self) -> u64 {
        to_u64(self.data.len())
    }

    /// Reads bytes at the position into the buffer and returns their number.
    fn read_at(&self, position: u64, buf: &mut [u8], limit: Option<usize>) -> usize {
        if position >= self.len {
            return 0;
        }
        let available = usize::try_from(self.len - position).unwrap_or(usize::MAX);
        let count = buf.len().min(available).min(limit.unwrap_or(usize::MAX));
        let start = usize::try_from(position).unwrap_or(usize::MAX);
        for (offset, byte) in buf.iter_mut().take(count).enumerate() {
            *byte = start
                .checked_add(offset)
                .and_then(|index| self.data.get(index))
                .copied()
                .unwrap_or(0);
        }
        count
    }

    /// Returns the content hash of the data.
    fn digest(&self) -> ContentHash {
        static ZEROS: [u8; HASH_CHUNK] = [0; HASH_CHUNK];
        let mut hasher = Sha256::new();
        hasher.update(&self.data);
        let zeros = &ZEROS;
        let mut tail = self.len.saturating_sub(self.allocated());
        while tail > 0 {
            let step = usize::try_from(tail).unwrap_or(HASH_CHUNK).min(HASH_CHUNK);
            hasher.update(zeros.get(..step).unwrap_or_default());
            tail -= to_u64(step);
        }
        ContentHash(hasher.finalize().into())
    }
}

type Content = Arc<Blob>;

#[derive(Debug, Clone)]
struct Slot {
    name: OsString,
    ino: u64,
}

#[derive(Debug, Clone)]
enum Body {
    File(Content),
    Dir(BTreeMap<Vec<u8>, Slot>),
    Link { target: PathBuf, kind: LinkKind },
}

#[derive(Debug, Clone)]
struct Meta {
    mode: u32,
    uid: u32,
    gid: u32,
    modified: i64,
    accessed: i64,
    changed: i64,
    created: i64,
    xattrs: BTreeMap<OsString, Vec<u8>>,
    acl: Option<Vec<u8>>,
    account_sid: Option<String>,
    flags: Option<u64>,
    windows_attributes: u32,
    streams: BTreeMap<String, Content>,
}

#[derive(Debug, Clone)]
struct Inode {
    body: Body,
    links: u64,
    open: u64,
    lower: bool,
    meta: Meta,
}

impl Inode {
    /// Returns the kind of the node.
    fn kind(&self) -> FileKind {
        match &self.body {
            Body::File(_) => FileKind::File,
            Body::Dir(_) => FileKind::Directory,
            Body::Link {
                kind: LinkKind::Junction,
                ..
            } => FileKind::Junction,
            Body::Link { .. } => FileKind::Symlink,
        }
    }

    /// Returns the size of the node.
    fn size(&self) -> u64 {
        match &self.body {
            Body::File(content) => content.len,
            Body::Dir(_) => 0,
            Body::Link { target, .. } => to_u64(target.as_os_str().len()),
        }
    }

    /// Returns the blobs held by the node.
    fn blobs(&self) -> impl Iterator<Item = &Content> {
        let content = match &self.body {
            Body::File(content) => Some(content),
            Body::Dir(_) | Body::Link { .. } => None,
        };
        content.into_iter().chain(self.meta.streams.values())
    }

    /// Bytes charged to this inode that no other inode shares.
    fn exclusive_bytes(&self) -> u64 {
        self.blobs()
            .filter(|blob| Arc::strong_count(blob) == 1)
            .map(|blob| blob.allocated())
            .sum()
    }

    /// Returns the number of bytes allocated by the node.
    fn allocated(&self) -> u64 {
        self.blobs().map(|blob| blob.allocated()).sum()
    }
}

struct Volume {
    info: VolumeInfo,
    capacity: u64,
    quota: Option<u64>,
    used: u64,
    external: u64,
    next_ino: u64,
    root: u64,
    inodes: HashMap<u64, Inode>,
}

impl Volume {
    /// Returns the space of the volume.
    fn space(&self) -> SpaceInfo {
        let free = self
            .capacity
            .saturating_sub(self.used.saturating_add(self.external));
        let quota_remaining = self.quota.map(|quota| quota.saturating_sub(self.used));
        SpaceInfo {
            total: self
                .quota
                .map_or(self.capacity, |quota| quota.min(self.capacity)),
            available: quota_remaining.map_or(free, |remaining| remaining.min(free)),
            quota_remaining,
            quota_limit: self.quota,
            purgeable_system: None,
        }
    }
}

#[derive(Debug, Clone)]
struct FaultRule {
    key: PathKey,
    op: Option<String>,
    kind: FsErrorKind,
    persistent: bool,
}

struct State {
    os: Os,
    uid: u32,
    gid: u32,
    clock: Arc<dyn Clock>,
    volumes: Vec<Volume>,
    temp_counter: u64,
    faults: Vec<FaultRule>,
    holders: HashMap<PathKey, Vec<Holder>>,
    read_limits: HashMap<PathKey, usize>,
    counters: MemCounters,
}

/// Result of resolving a path: the entry, or the place where it would be
/// created.
struct Loc {
    vol: usize,
    parent: Option<u64>,
    key: Vec<u8>,
    name: OsString,
    ino: Option<u64>,
    real: PathBuf,
}

impl Loc {
    /// Returns the identifier of the existing node or an error when it does not exist.
    fn existing(&self, at: At<'_>) -> FsResult<u64> {
        self.ino.ok_or_else(|| at.err(FsErrorKind::NotFound))
    }

    /// Returns the identifier of the parent or an error when there is none.
    fn parent(&self, at: At<'_>) -> FsResult<u64> {
        self.parent.ok_or_else(|| at.err(FsErrorKind::InUse))
    }
}

enum Walk {
    Found(Loc),
    Redirect(PathBuf),
}

enum Step {
    Into(u64, OsString),
    Redirect(PathBuf),
}

#[derive(Clone, Copy)]
struct Target<'a> {
    vol: usize,
    ino: u64,
    stream: Option<&'a str>,
}

enum Edit<'a> {
    Write { offset: u64, bytes: &'a [u8] },
    SetLength(u64),
}

impl Edit<'_> {
    /// Returns the length of the data after the change.
    fn data_len_after(&self, data_len: usize, at: At<'_>) -> FsResult<usize> {
        match self {
            Self::Write { offset, bytes } => usize::try_from(*offset)
                .ok()
                .and_then(|start| start.checked_add(bytes.len()))
                .map(|end| end.max(data_len))
                .ok_or_else(|| at.err(FsErrorKind::NoSpace)),
            Self::SetLength(length) => {
                Ok(usize::try_from(*length).map_or(data_len, |length| length.min(data_len)))
            }
        }
    }

    /// Applies the change to the blob.
    fn apply(&self, blob: &mut Blob) {
        match self {
            Self::Write { offset, bytes } => {
                let start = usize::try_from(*offset).unwrap_or(usize::MAX);
                let end = start.saturating_add(bytes.len());
                if blob.data.len() < end {
                    blob.data.resize(end, 0);
                }
                if let Some(range) = blob.data.get_mut(start..end) {
                    range.copy_from_slice(bytes);
                }
                blob.len = blob.len.max(to_u64(end));
            }
            Self::SetLength(length) => {
                let keep = usize::try_from(*length).unwrap_or(usize::MAX);
                blob.data.truncate(keep);
                blob.len = *length;
            }
        }
    }
}

mod tree_operations;
use self::tree_operations::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
