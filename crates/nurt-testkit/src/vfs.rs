// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-testkit::vfs
// Responsibility:   In-memory file system with the reference semantics of test implementations.
// Dependencies:     nurt_contracts, unicode_normalization
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! In-memory file system with the reference semantics of test implementations.
//!
//! [`VirtualFs`] implements [`Fs`] and [`FsWrite`] as specified for test
//! implementations in the log specification of the repository:
//!
//! * one error kind per failure condition (a missing entry or parent is
//!   [`FsErrorKind::NotFound`], a file used as a directory component is
//!   [`FsErrorKind::NotADirectory`], and so on);
//! * [`Fs::read_dir`] returns entries in byte order of their names;
//! * every content change sets the modification time to the wall time of the
//!   injected [`Clock`] and changes nothing else;
//! * file identities are assigned from 1 upwards per volume (the root
//!   directory of a volume has identity 1); a rename keeps the identity;
//! * the entity tag is `(size, modified_ns, file_id)` and
//!   [`Fs::content_hash`] is SHA-256 of the content;
//! * faults are injected per path and operation ([`Fault`]) and apply to the
//!   next matching call only, unless made persistent.
//!
//! Every successful [`FsWrite`] call is recorded with the operation of its
//! [`TxScope`] ([`VirtualFs::mutations`]), so that tests can assert that all
//! changes went through a transaction. The setup methods
//! ([`VirtualFs::write_file`], [`VirtualFs::create_dir_all`], ...) prepare
//! fixtures without a scope and are not recorded.
//!
//! Names on volumes configured as case-insensitive are compared after
//! Unicode lower-case mapping. Names on volumes with
//! [`FsFeatures::decomposes_names`] are stored and compared in Unicode
//! normalization form D, as on HFS+. Names that are not valid UTF-8 are
//! stored and compared byte for byte on every volume.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nurt_contracts::env::Clock;
use nurt_contracts::fs::{
    AbsPath, AlternateStream, ContentHash, DirEntry, ExtendedMeta, FileId, FileKind, FileLock,
    FileMeta, Follow, Fs, FsError, FsErrorKind, FsFeatures, FsResult, FsWrite, Holder, LinkKind,
    MetaChange, MetaTransferReport, PathKey, ReadHandle, RemoveStats, RenameMode, ScopePurpose,
    SpaceInfo, SpecialNode, TxScope, VolumeId, VolumeInfo, VolumeKind, WriteHandle, Xattr,
};
use nurt_contracts::log::OpId;
use unicode_normalization::UnicodeNormalization;

use crate::hash::sha256;

/// Largest number of symbolic links followed while resolving one path;
/// one more yields [`FsErrorKind::Loop`].
pub const MAX_LINK_HOPS: u32 = 40;

/// Capacity reported by [`Fs::space`] for volumes without a configured
/// capacity: 1 TiB.
pub const DEFAULT_CAPACITY: u64 = 1 << 40;

/// User id of the default account.
pub const DEFAULT_UID: u32 = 1000;

/// Group id of the default account.
pub const DEFAULT_GID: u32 = 1000;

/// Permission bits of directories created by the setup methods.
pub const DEFAULT_DIR_MODE: u32 = 0o755;

/// Permission bits of files created by [`FsWrite::create_new`] and the setup
/// methods.
pub const DEFAULT_FILE_MODE: u32 = 0o644;

/// Permission bits of files created by [`FsWrite::create_temp_in`].
pub const TEMP_FILE_MODE: u32 = 0o600;

/// Permission bits of symbolic links and junctions.
pub const LINK_MODE: u32 = 0o777;

const MODE_OWNER_WRITE: u32 = 0o200;
const MODE_GROUP_WRITE: u32 = 0o020;
const MODE_OTHER_WRITE: u32 = 0o002;
const SUPERUSER_UID: u32 = 0;

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
const FILE_ATTRIBUTE_NOT_CONTENT_INDEXED: u32 = 0x2000;

/// Path of the virtual root volume in the native form of the host.
fn native_root() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from("C:\\")
    } else {
        PathBuf::from("/")
    }
}

/// Absolute path from a POSIX-style text, in the native form of the host.
///
/// On Windows the drive `C:` is prepended, so that tests written with
/// `/data/file.txt` address the same entry on every system.
///
/// Fails with [`FsErrorKind::InvalidPath`] when `text` does not start with
/// `/` or escapes the root with `..`.
///
/// ```
/// use nurt_testkit::vfs::test_path;
///
/// let path = test_path("/data/report.txt").unwrap();
/// assert_eq!(path.file_name().and_then(|name| name.to_str()), Some("report.txt"));
/// assert!(test_path("relative/path").is_err());
/// ```
/// The example shows the use of `test_path`.
pub fn test_path(text: &str) -> FsResult<AbsPath> {
    if !text.starts_with('/') {
        return Err(FsError::new(
            FsErrorKind::InvalidPath,
            "test_path",
            Some(Path::new(text)),
        ));
    }
    if cfg!(windows) {
        AbsPath::new(format!("C:{text}"))
    } else {
        AbsPath::new(text)
    }
}

/// Settings of one virtual volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeConfig {
    /// File system type name reported by [`Fs::volume`].
    pub fs_type: String,
    /// Volume class.
    pub kind: VolumeKind,
    /// Capabilities; they decide which operations fail with
    /// [`FsErrorKind::Unsupported`] and how names are compared.
    pub features: FsFeatures,
    /// Rotational medium.
    pub rotational: bool,
    /// Read-only volume: every mutation fails with [`FsErrorKind::ReadOnly`].
    pub read_only: bool,
    /// Capacity in bytes; writes beyond it fail with
    /// [`FsErrorKind::NoSpace`]. `None` reports [`DEFAULT_CAPACITY`] and never
    /// runs out of space.
    pub capacity: Option<u64>,
    /// File system UUID.
    pub uuid: Option<String>,
}

impl VolumeConfig {
    /// Capabilities of a default volume: case-sensitive names, exchange,
    /// rename without replacement, hard links, extended attributes and
    /// durable metadata; no clones, ACLs, alternate streams or replacement
    /// with backup.
    #[must_use]
    pub fn default_features() -> FsFeatures {
        FsFeatures {
            exchange: true,
            rename_noreplace: true,
            replace_with_backup: false,
            hardlink: true,
            reflink: false,
            xattr: true,
            acl: false,
            alternate_streams: false,
            durable_metadata: true,
            case_sensitive: true,
            decomposes_names: false,
        }
    }
}

impl Default for VolumeConfig {
    /// Creates the default configuration of a volume.
    fn default() -> Self {
        Self {
            fs_type: "vfs".to_owned(),
            kind: VolumeKind::Fixed,
            features: Self::default_features(),
            rotational: false,
            read_only: false,
            capacity: None,
            uuid: None,
        }
    }
}

/// Effect of an injected fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaultEffect {
    /// The matching call fails with this kind and these holders.
    Error {
        /// Error kind.
        kind: FsErrorKind,
        /// Processes reported in [`FsError::holders`].
        holders: Vec<Holder>,
    },
    /// Handles opened by the matching `open_read` or `open_stream_read` call
    /// return no more than `max` bytes per read and expose no mapped content.
    ShortReads {
        /// Largest number of bytes per read call; at least one.
        max: usize,
    },
}

/// Fault injected into [`VirtualFs`] for one path.
///
/// A fault matches a call when the path given to the call equals the fault
/// path (lexically) and the operation name equals the fault operation (the
/// method name, for example `rename` or `open_read`), or the fault applies
/// to every operation. A fault applies to the next matching call only unless
/// made [`persistent`](Fault::persistent).
///
/// ```
/// use nurt_contracts::fs::{Follow, Fs, FsErrorKind};
/// use nurt_testkit::vfs::{Fault, VirtualFs, test_path};
///
/// let fs = VirtualFs::default();
/// let path = test_path("/data/a.txt").unwrap();
/// fs.write_file(&path, b"one").unwrap();
/// fs.inject(Fault::error(&path, "metadata", FsErrorKind::PermissionDenied));
///
/// let first = fs.metadata(&path, Follow::Follow).unwrap_err();
/// assert_eq!(first.kind, FsErrorKind::PermissionDenied);
/// assert!(fs.metadata(&path, Follow::Follow).is_ok());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// Path the fault applies to.
    pub path: AbsPath,
    /// Operation name; `None` matches every operation.
    pub op: Option<String>,
    /// Effect.
    pub effect: FaultEffect,
    /// The fault stays after it matched.
    pub persistent: bool,
}

impl Fault {
    /// Error of `kind` for the next call of `op` on `path`.
    #[must_use]
    pub fn error(path: &AbsPath, op: &str, kind: FsErrorKind) -> Self {
        Self {
            path: path.clone(),
            op: Some(op.to_owned()),
            effect: FaultEffect::Error {
                kind,
                holders: Vec::new(),
            },
            persistent: false,
        }
    }

    /// Error of `kind` for the next call of any operation on `path`.
    #[must_use]
    pub fn any_op(path: &AbsPath, kind: FsErrorKind) -> Self {
        Self {
            op: None,
            ..Self::error(path, "", kind)
        }
    }

    /// Sharing violation ([`FsErrorKind::InUse`]) for the next call of `op`
    /// on `path`, reporting `holders`.
    #[must_use]
    pub fn in_use(path: &AbsPath, op: &str, holders: Vec<Holder>) -> Self {
        Self {
            effect: FaultEffect::Error {
                kind: FsErrorKind::InUse,
                holders,
            },
            ..Self::error(path, op, FsErrorKind::InUse)
        }
    }

    /// Short reads of no more than `max` bytes (at least one) for the next file
    /// opened for reading at `path`.
    #[must_use]
    pub fn short_reads(path: &AbsPath, max: usize) -> Self {
        Self {
            path: path.clone(),
            op: Some("open_read".to_owned()),
            effect: FaultEffect::ShortReads { max: max.max(1) },
            persistent: false,
        }
    }

    /// The same fault, applying to every matching call.
    #[must_use]
    pub fn persistent(mut self) -> Self {
        self.persistent = true;
        self
    }

    /// Reports whether the fault matches the operation and the path.
    fn matches(&self, op: &str, path: &Path) -> bool {
        self.path.as_path() == path && self.op.as_deref().is_none_or(|known| known == op)
    }
}

/// One successful mutation recorded by [`VirtualFs`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationRecord {
    /// Name of the [`FsWrite`] method.
    pub op: String,
    /// Paths given to the call, in parameter order.
    pub paths: Vec<AbsPath>,
    /// Operation of the scope the call was made with.
    pub scope_op: OpId,
    /// Purpose of the scope.
    pub purpose: ScopePurpose,
}

#[derive(Debug, Clone)]
struct Inode {
    kind: FileKind,
    content: Vec<u8>,
    mode: u32,
    uid: u32,
    gid: u32,
    links: u64,
    modified_ns: i64,
    accessed_ns: i64,
    created_ns: i64,
    changed_ns: i64,
    windows_attributes: u32,
    xattrs: Vec<Xattr>,
    acl: Option<Vec<u8>>,
    flags: Option<u64>,
    link_target: Option<PathBuf>,
    streams: BTreeMap<String, Vec<u8>>,
    node: Option<SpecialNode>,
}

impl Inode {
    /// Creates an inode of the kind.
    fn new(kind: FileKind, mode: u32, account: Account, now: i64) -> Self {
        Self {
            kind,
            content: Vec::new(),
            mode,
            uid: account.uid,
            gid: account.gid,
            links: 1,
            modified_ns: now,
            accessed_ns: now,
            created_ns: now,
            changed_ns: now,
            windows_attributes: 0,
            xattrs: Vec::new(),
            acl: None,
            flags: None,
            link_target: None,
            streams: BTreeMap::new(),
            node: None,
        }
    }

    /// Reports whether the inode is a directory.
    fn is_dir(&self) -> bool {
        self.kind == FileKind::Directory
    }

    /// Reports whether the inode is a link.
    fn is_link(&self) -> bool {
        matches!(self.kind, FileKind::Symlink | FileKind::Junction)
    }

    /// Returns the size of the inode.
    fn size(&self) -> u64 {
        match self.kind {
            FileKind::File => to_u64(self.content.len()),
            FileKind::Symlink | FileKind::Junction => self
                .link_target
                .as_ref()
                .map_or(0, |target| to_u64(target.as_os_str().len())),
            _ => 0,
        }
    }

    /// Returns the number of bytes stored in all streams.
    fn stored_bytes(&self) -> u64 {
        let streams: u64 = self.streams.values().map(|data| to_u64(data.len())).sum();
        to_u64(self.content.len()).saturating_add(streams)
    }
}

#[derive(Debug, Clone)]
struct Name {
    stored: OsString,
    inode: u64,
}

type Key = Vec<OsString>;

#[derive(Debug, Clone)]
struct VolumeSettings {
    id: VolumeId,
    fs_type: String,
    kind: VolumeKind,
    features: FsFeatures,
    rotational: bool,
    read_only: bool,
}

#[derive(Debug)]
struct Volume {
    mount: PathBuf,
    info: VolumeSettings,
    capacity: Option<u64>,
    names: BTreeMap<Key, Name>,
    inodes: BTreeMap<u64, Inode>,
    next_id: u64,
}

impl Volume {
    /// Returns the folded form of the name for comparison.
    fn fold(&self, name: &OsStr) -> OsString {
        let features = self.info.features;
        if features.case_sensitive && !features.decomposes_names {
            return name.to_owned();
        }
        let Some(text) = name.to_str() else {
            return name.to_owned();
        };
        let text: String = if features.decomposes_names {
            text.nfd().collect()
        } else {
            text.to_owned()
        };
        if features.case_sensitive {
            OsString::from(text)
        } else {
            OsString::from(text.to_lowercase())
        }
    }

    /// Returns the form of the name that is stored.
    fn stored(&self, name: &OsStr) -> OsString {
        match name.to_str() {
            Some(text) if self.info.features.decomposes_names => {
                OsString::from(text.nfd().collect::<String>())
            }
            _ => name.to_owned(),
        }
    }

    /// Allocates the next inode number.
    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    /// Looks up the name and the inode of the key.
    fn lookup(&self, key: &[OsString]) -> Option<(&Name, &Inode)> {
        let name = self.names.get(key)?;
        let inode = self.inodes.get(&name.inode)?;
        Some((name, inode))
    }

    /// Returns the inode at the key.
    fn inode_at(&self, key: &[OsString]) -> Option<&Inode> {
        self.lookup(key).map(|(_, inode)| inode)
    }

    /// Returns the inode at the key for modification.
    fn inode_mut_at(&mut self, key: &[OsString]) -> Option<&mut Inode> {
        let id = self.names.get(key)?.inode;
        self.inodes.get_mut(&id)
    }

    /// Returns the keys of the subtree.
    fn subtree(&self, key: &[OsString]) -> Vec<Key> {
        self.names
            .range(key.to_vec()..)
            .take_while(|(candidate, _)| candidate.starts_with(key))
            .map(|(candidate, _)| candidate.clone())
            .collect()
    }

    /// Returns the children of the key.
    fn children(&self, key: &[OsString]) -> Vec<(OsString, FileKind)> {
        let depth = key.len() + 1;
        let mut out: Vec<(OsString, FileKind)> = self
            .names
            .range(key.to_vec()..)
            .take_while(|(candidate, _)| candidate.starts_with(key))
            .filter(|(candidate, _)| candidate.len() == depth)
            .filter_map(|(_, name)| {
                self.inodes
                    .get(&name.inode)
                    .map(|inode| (name.stored.clone(), inode.kind))
            })
            .collect();
        out.sort_by(|left, right| left.0.as_encoded_bytes().cmp(right.0.as_encoded_bytes()));
        out
    }

    /// Returns the number of bytes used by the volume.
    fn used(&self) -> u64 {
        self.inodes.values().map(Inode::stored_bytes).sum()
    }

    /// Checks that the volume has room for the growth.
    fn ensure_room(&self, grow: u64, op: &str, path: &Path) -> FsResult<()> {
        match self.capacity {
            Some(capacity) if self.used().saturating_add(grow) > capacity => {
                Err(FsError::new(FsErrorKind::NoSpace, op, Some(path)))
            }
            _ => Ok(()),
        }
    }

    /// Sets the modification and change times of the directory that holds
    /// `key`, as every system does when an entry is added or removed.
    fn touch_parent(&mut self, key: &[OsString], now: i64) {
        if let Some((_, parent)) = key.split_last()
            && let Some(inode) = self.inode_mut_at(parent)
        {
            inode.modified_ns = now;
            inode.changed_ns = now;
        }
    }

    /// Removes the name and, when it was the last, its inode.
    fn unlink(&mut self, key: &[OsString], now: i64) {
        if let Some(name) = self.names.remove(key) {
            let drop_inode = match self.inodes.get_mut(&name.inode) {
                Some(inode) => {
                    inode.links = inode.links.saturating_sub(1);
                    inode.changed_ns = now;
                    inode.links == 0
                }
                None => false,
            };
            if drop_inode {
                self.inodes.remove(&name.inode);
            }
            self.touch_parent(key, now);
        }
    }

    /// Moves the subtree to the new key.
    fn move_subtree(&mut self, from: &[OsString], to: &[OsString], stored: OsString, now: i64) {
        let stored = self.stored(&stored);
        let keys = self.subtree(from);
        let mut moved = Vec::with_capacity(keys.len());
        for key in keys {
            if let Some(name) = self.names.remove(&key) {
                let mut target = to.to_vec();
                target.extend_from_slice(key.get(from.len()..).unwrap_or_default());
                moved.push((target, name));
            }
        }
        for (key, mut name) in moved {
            if key.len() == to.len() {
                name.stored.clone_from(&stored);
            }
            self.names.insert(key, name);
        }
        if let Some(inode) = self.inode_mut_at(to) {
            inode.changed_ns = now;
        }
        self.touch_parent(from, now);
        self.touch_parent(to, now);
    }

    /// Returns the identifier of the file of the inode.
    fn file_id(&self, inode: u64) -> FileId {
        FileId {
            volume: self.info.id.dev,
            low: inode,
            high: 0,
        }
    }

    /// Builds the metadata of the inode.
    fn meta(&self, id: u64, inode: &Inode) -> FileMeta {
        FileMeta {
            kind: inode.kind,
            size: inode.size(),
            mode: inode.mode,
            uid: Some(inode.uid),
            gid: Some(inode.gid),
            links: inode.links,
            modified_ns: inode.modified_ns,
            accessed_ns: Some(inode.accessed_ns),
            created_ns: Some(inode.created_ns),
            changed_ns: Some(inode.changed_ns),
            file_id: self.file_id(id),
            windows_attributes: inode.windows_attributes,
        }
    }

    /// Builds the extended metadata of the inode.
    fn extended(&self, id: u64, inode: &Inode) -> ExtendedMeta {
        ExtendedMeta {
            basic: self.meta(id, inode),
            xattrs: inode.xattrs.clone(),
            acl: inode.acl.clone(),
            account_sid: None,
            flags: inode.flags,
            streams: inode
                .streams
                .iter()
                .map(|(name, data)| AlternateStream {
                    name: name.clone(),
                    size: to_u64(data.len()),
                })
                .collect(),
            link_target: inode.link_target.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Account {
    uid: u32,
    gid: u32,
}

#[derive(Debug)]
struct State {
    volumes: Vec<Volume>,
    faults: Vec<Fault>,
    holders: Vec<(AbsPath, Vec<Holder>)>,
    account: Account,
    locks: Vec<AbsPath>,
    log: Vec<MutationRecord>,
    temp_counter: u64,
}

/// Location of an existing or resolved entry.
#[derive(Debug, Clone)]
struct Resolved {
    vol: usize,
    key: Key,
    real: PathBuf,
    exists: bool,
}

/// Location of a name inside an existing, writable directory; the last
/// component is not followed.
#[derive(Debug, Clone)]
struct Slot {
    vol: usize,
    key: Key,
    name: OsString,
}

enum Part {
    Root(PathBuf),
    Parent,
    Name(OsString),
}

/// Splits the path into its parts.
fn parts(path: &Path) -> Vec<Part> {
    let mut root = PathBuf::new();
    let mut rest = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => root.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => rest.push(Part::Parent),
            Component::Normal(name) => rest.push(Part::Name(name.to_owned())),
        }
    }
    let mut out = Vec::with_capacity(rest.len() + 1);
    if !root.as_os_str().is_empty() {
        out.push(Part::Root(root));
    }
    out.extend(rest);
    out
}

/// Converts the length to a 64-bit number, saturating at the maximum.
fn to_u64(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}

/// Builds the file system error.
fn fs_error(kind: FsErrorKind, op: &str, path: &Path) -> FsError {
    FsError::new(kind, op, Some(path))
}

impl State {
    /// Returns the index of the volume that holds the path.
    fn volume_of(&self, path: &Path) -> Option<usize> {
        self.volumes
            .iter()
            .enumerate()
            .filter(|(_, volume)| path.starts_with(&volume.mount))
            .max_by_key(|(_, volume)| volume.mount.components().count())
            .map(|(index, _)| index)
    }

    /// Splits the path into the volume and the key.
    fn split(&self, path: &Path) -> Option<(usize, Key)> {
        let vol = self.volume_of(path)?;
        let volume = self.volumes.get(vol)?;
        let rest = path.strip_prefix(&volume.mount).ok()?;
        let key = rest
            .components()
            .filter_map(|component| match component {
                Component::Normal(name) => Some(volume.fold(name)),
                _ => None,
            })
            .collect();
        Some((vol, key))
    }

    /// Applies the faults that match the operation.
    fn check_fault(&mut self, op: &str, path: &Path) -> FsResult<()> {
        let Some(index) = self.faults.iter().position(|fault| {
            fault.matches(op, path) && matches!(fault.effect, FaultEffect::Error { .. })
        }) else {
            return Ok(());
        };
        let Some(fault) = self.take_fault(index) else {
            return Ok(());
        };
        match fault.effect {
            FaultEffect::Error { kind, holders } => {
                let mut error = fs_error(kind, op, path);
                error.holders = holders;
                Err(error)
            }
            FaultEffect::ShortReads { .. } => Ok(()),
        }
    }

    /// Fault `index`: a copy when it is persistent, otherwise the fault itself,
    /// which is then spent.
    fn take_fault(&mut self, index: usize) -> Option<Fault> {
        if self.faults.get(index)?.persistent {
            self.faults.get(index).cloned()
        } else {
            Some(self.faults.remove(index))
        }
    }

    /// Takes the number of bytes of a scripted short read.
    fn take_short_reads(&mut self, op: &str, path: &Path) -> Option<usize> {
        let index = self.faults.iter().position(|fault| {
            fault.matches(op, path) && matches!(fault.effect, FaultEffect::ShortReads { .. })
        })?;
        let fault = self.take_fault(index)?;
        match fault.effect {
            FaultEffect::ShortReads { max } => Some(max),
            FaultEffect::Error { .. } => None,
        }
    }

    /// Resolves the path, following links.
    fn resolve(&self, path: &Path, follow_last: bool, op: &str) -> FsResult<Resolved> {
        let not_found = || fs_error(FsErrorKind::NotFound, op, path);
        let mut queue: VecDeque<Part> = parts(path).into();
        let mut current = PathBuf::new();
        let mut hops = 0_u32;
        while let Some(part) = queue.pop_front() {
            match part {
                Part::Root(root) => current = root,
                Part::Parent => {
                    if current.parent().is_some() {
                        current.pop();
                    }
                }
                Part::Name(name) => {
                    let last = queue.is_empty();
                    self.require_directory(&current, op, path)?;
                    let candidate = current.join(&name);
                    let (vol, key) = self.split(&candidate).ok_or_else(not_found)?;
                    let Some((entry, inode)) =
                        self.volumes.get(vol).and_then(|volume| volume.lookup(&key))
                    else {
                        if last {
                            return Ok(Resolved {
                                vol,
                                key,
                                real: candidate,
                                exists: false,
                            });
                        }
                        return Err(not_found());
                    };
                    if inode.is_link() && (!last || follow_last) {
                        hops += 1;
                        if hops > MAX_LINK_HOPS {
                            return Err(fs_error(FsErrorKind::Loop, op, path));
                        }
                        let target = inode.link_target.clone().unwrap_or_default();
                        for part in parts(&target).into_iter().rev() {
                            queue.push_front(part);
                        }
                    } else {
                        // The root of a mounted volume stores no name; the
                        // mount point keeps the spelling of the path.
                        if entry.stored.is_empty() {
                            current.push(&name);
                        } else {
                            current.push(&entry.stored);
                        }
                        if last {
                            return Ok(Resolved {
                                vol,
                                key,
                                real: current,
                                exists: true,
                            });
                        }
                    }
                }
            }
        }
        self.resolved_end(current, op, path)
    }

    /// Checks that `current` names an existing directory, the place where the next component of `path` is looked up.
    fn require_directory(&self, current: &Path, op: &str, path: &Path) -> FsResult<()> {
        let not_found = || fs_error(FsErrorKind::NotFound, op, path);
        let (vol, key) = self.split(current).ok_or_else(not_found)?;
        let dir = self
            .volumes
            .get(vol)
            .and_then(|volume| volume.inode_at(&key))
            .ok_or_else(not_found)?;
        if !dir.is_dir() {
            return Err(fs_error(FsErrorKind::NotADirectory, op, path));
        }
        Ok(())
    }

    /// The location that a walk over every component of `path` ended at: the real path `current` and whether an inode lies there.
    fn resolved_end(&self, current: PathBuf, op: &str, path: &Path) -> FsResult<Resolved> {
        let not_found = || fs_error(FsErrorKind::NotFound, op, path);
        let (vol, key) = self.split(&current).ok_or_else(not_found)?;
        let exists = self
            .volumes
            .get(vol)
            .is_some_and(|volume| volume.inode_at(&key).is_some());
        Ok(Resolved {
            vol,
            key,
            real: current,
            exists,
        })
    }

    /// Resolves the path and requires that it exists.
    fn existing(&self, path: &Path, follow: bool, op: &str) -> FsResult<Resolved> {
        let resolved = self.resolve(path, follow, op)?;
        if resolved.exists {
            Ok(resolved)
        } else {
            Err(fs_error(FsErrorKind::NotFound, op, path))
        }
    }

    /// Volume `vol`, or a `NotFound` error of `op` on `path` when it does not
    /// exist.
    fn volume_at(&self, vol: usize, op: &str, path: &Path) -> FsResult<&Volume> {
        self.volumes
            .get(vol)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, path))
    }

    /// Mutable form of [`State::volume_at`].
    fn volume_at_mut(&mut self, vol: usize, op: &str, path: &Path) -> FsResult<&mut Volume> {
        self.volumes
            .get_mut(vol)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, path))
    }

    /// Returns the inode of the resolved path.
    fn inode(&self, at: &Resolved) -> Option<(u64, &Inode)> {
        let volume = self.volumes.get(at.vol)?;
        let name = volume.names.get(&at.key)?;
        volume
            .inodes
            .get(&name.inode)
            .map(|inode| (name.inode, inode))
    }

    /// Reports whether the inode can be written.
    fn can_write(&self, vol: usize, inode: &Inode) -> bool {
        if self
            .volumes
            .get(vol)
            .is_none_or(|volume| volume.info.read_only)
        {
            return false;
        }
        let account = self.account;
        if account.uid == SUPERUSER_UID {
            return true;
        }
        let bit = if inode.uid == account.uid {
            MODE_OWNER_WRITE
        } else if inode.gid == account.gid {
            MODE_GROUP_WRITE
        } else {
            MODE_OTHER_WRITE
        };
        inode.mode & bit != 0
    }

    /// Checks that the volume is writable.
    fn writable_volume(&self, vol: usize, op: &str, path: &Path) -> FsResult<()> {
        match self.volumes.get(vol) {
            Some(volume) if volume.info.read_only => Err(fs_error(FsErrorKind::ReadOnly, op, path)),
            Some(_) => Ok(()),
            None => Err(fs_error(FsErrorKind::NotFound, op, path)),
        }
    }

    /// Returns the slot of the path.
    fn slot(&self, path: &AbsPath, op: &str) -> FsResult<Slot> {
        let native = path.as_path();
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(fs_error(FsErrorKind::InUse, op, native));
        };
        let dir = self.existing(parent.as_path(), true, op)?;
        let Some((_, dir_inode)) = self.inode(&dir) else {
            return Err(fs_error(FsErrorKind::NotFound, op, native));
        };
        if !dir_inode.is_dir() {
            return Err(fs_error(FsErrorKind::NotADirectory, op, native));
        }
        let (vol, key) = self
            .split(&dir.real.join(name))
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, native))?;
        if key.is_empty() {
            return Err(fs_error(FsErrorKind::InUse, op, native));
        }
        self.writable_volume(vol, op, native)?;
        if !self.can_write(dir.vol, dir_inode) {
            return Err(fs_error(FsErrorKind::PermissionDenied, op, native));
        }
        Ok(Slot {
            vol,
            key,
            name: name.to_owned(),
        })
    }

    /// Returns the inode of the slot.
    fn slot_inode(&self, slot: &Slot) -> Option<(u64, &Inode)> {
        let volume = self.volumes.get(slot.vol)?;
        let name = volume.names.get(&slot.key)?;
        volume
            .inodes
            .get(&name.inode)
            .map(|inode| (name.inode, inode))
    }

    /// Inserts the inode into the slot.
    fn insert(&mut self, slot: &Slot, inode: Inode, op: &str, path: &Path) -> FsResult<u64> {
        let volume = self
            .volumes
            .get_mut(slot.vol)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, path))?;
        let created = inode.created_ns;
        let id = volume.alloc_id();
        volume.inodes.insert(id, inode);
        let stored = volume.stored(&slot.name);
        volume
            .names
            .insert(slot.key.clone(), Name { stored, inode: id });
        volume.touch_parent(&slot.key, created);
        Ok(id)
    }

    /// Records the mutation in the log.
    fn record(&mut self, scope: &TxScope, op: &str, paths: &[&AbsPath]) {
        self.log.push(MutationRecord {
            op: op.to_owned(),
            paths: paths.iter().map(|path| (*path).clone()).collect(),
            scope_op: scope.op(),
            purpose: scope.purpose(),
        });
    }
}

struct Shared {
    state: Mutex<State>,
    clock: Arc<dyn Clock>,
}

impl Shared {
    /// Locks the state of the file system.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the current time in nanoseconds.
    fn now(&self) -> i64 {
        let raw = self.clock.now().unix_nanos();
        i64::try_from(raw).unwrap_or(if raw < 0 { i64::MIN } else { i64::MAX })
    }
}

/// In-memory file system for tests.
///
/// The file system starts with one volume mounted at the root of the host
/// notation (`/`, or `C:\` on Windows) with [`VolumeConfig::default`];
/// further volumes are added with [`VirtualFs::add_volume`]. The default
/// account has user id [`DEFAULT_UID`] and group id [`DEFAULT_GID`] and owns
/// the root directory.
///
/// ```
/// use std::sync::Arc;
///
/// use nurt_contracts::fs::{Follow, Fs, FileKind};
/// use nurt_testkit::clock::VirtualClock;
/// use nurt_testkit::vfs::{VirtualFs, test_path};
///
/// let fs = VirtualFs::new(Arc::new(VirtualClock::new()));
/// let file = test_path("/project/src/main.rs").unwrap();
/// fs.write_file(&file, b"fn main() {}\n").unwrap();
///
/// let meta = fs.metadata(&file, Follow::Follow).unwrap();
/// assert_eq!(meta.kind, FileKind::File);
/// assert_eq!(meta.size, 13);
/// let names: Vec<_> = fs
///     .read_dir(&test_path("/project").unwrap())
///     .unwrap()
///     .map(|entry| entry.unwrap().name)
///     .collect();
/// assert_eq!(names, ["src"]);
/// ```
pub struct VirtualFs {
    shared: Arc<Shared>,
}

impl VirtualFs {
    /// File system with a default root volume and the given clock.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self::with_root(clock, VolumeConfig::default())
    }

    /// File system whose root volume uses `config`.
    #[must_use]
    pub fn with_root(clock: Arc<dyn Clock>, config: VolumeConfig) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                volumes: Vec::new(),
                faults: Vec::new(),
                holders: Vec::new(),
                account: Account {
                    uid: DEFAULT_UID,
                    gid: DEFAULT_GID,
                },
                locks: Vec::new(),
                log: Vec::new(),
                temp_counter: 0,
            }),
            clock,
        });
        let fs = Self { shared };
        let now = fs.shared.now();
        let root = native_root();
        fs.lock().volumes.push(new_volume(
            root,
            1,
            config,
            now,
            Account {
                uid: DEFAULT_UID,
                gid: DEFAULT_GID,
            },
        ));
        fs
    }

    /// Locks the shared state.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.shared.lock()
    }

    /// Mounts a new, empty volume at `mount` and returns its identity.
    ///
    /// Missing directories up to the mount point are created on the
    /// enclosing volume, so that listings of the parent show the mount point.
    /// Volume device numbers are assigned from 1 upwards.
    ///
    /// Fails with [`FsErrorKind::Exists`] when a volume is already mounted at
    /// `mount`, and as [`VirtualFs::create_dir_all`] for the mount point.
    pub fn add_volume(&self, mount: &AbsPath, config: VolumeConfig) -> FsResult<VolumeId> {
        if self
            .lock()
            .volumes
            .iter()
            .any(|volume| volume.mount == mount.as_path())
        {
            return Err(fs_error(FsErrorKind::Exists, "add_volume", mount.as_path()));
        }
        self.create_dir_all(mount)?;
        let now = self.shared.now();
        let mut state = self.lock();
        let dev = to_u64(state.volumes.len()).saturating_add(1);
        let account = state.account;
        let volume = new_volume(mount.as_path().to_path_buf(), dev, config, now, account);
        let id = volume.info.id.clone();
        state.volumes.push(volume);
        Ok(id)
    }

    /// Root of the default volume.
    ///
    /// Fails with [`FsErrorKind::InvalidPath`] only when the native root is
    /// not absolute, which does not happen on supported systems.
    pub fn root(&self) -> FsResult<AbsPath> {
        AbsPath::new(native_root())
    }

    /// Sets the account used for new entries and for
    /// [`Fs::can_write_dir`]; user id 0 may write everywhere except on
    /// read-only volumes.
    pub fn set_account(&self, uid: u32, gid: u32) {
        self.lock().account = Account { uid, gid };
    }

    /// Injects a fault.
    pub fn inject(&self, fault: Fault) {
        self.lock().faults.push(fault);
    }

    /// Removes every injected fault.
    pub fn clear_faults(&self) {
        self.lock().faults.clear();
    }

    /// Sets the processes reported by [`Fs::holders`] for `path`.
    pub fn set_holders(&self, path: &AbsPath, holders: Vec<Holder>) {
        let mut state = self.lock();
        state.holders.retain(|(known, _)| known != path);
        state.holders.push((path.clone(), holders));
    }

    /// Successful [`FsWrite`] calls, in call order.
    #[must_use]
    pub fn mutations(&self) -> Vec<MutationRecord> {
        self.lock().log.clone()
    }

    /// Creates a directory and its missing parents with
    /// [`DEFAULT_DIR_MODE`], without a scope and without recording.
    ///
    /// Fails with [`FsErrorKind::NotADirectory`] when a component is not a
    /// directory, and with [`FsErrorKind::Loop`] for a cycle of links.
    pub fn create_dir_all(&self, path: &AbsPath) -> FsResult<()> {
        let now = self.shared.now();
        let mut state = self.lock();
        let mut chain = Vec::new();
        let mut cursor = Some(path.clone());
        while let Some(current) = cursor {
            let resolved = match state.resolve(current.as_path(), true, "create_dir_all") {
                Ok(resolved) => Some(resolved),
                Err(error) if error.kind == FsErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            if let Some(resolved) = resolved.filter(|resolved| resolved.exists) {
                let is_dir = state
                    .inode(&resolved)
                    .is_some_and(|(_, inode)| inode.is_dir());
                if !is_dir {
                    return Err(fs_error(
                        FsErrorKind::NotADirectory,
                        "create_dir_all",
                        path.as_path(),
                    ));
                }
                break;
            }
            cursor = current.parent();
            chain.push(current);
        }
        let account = state.account;
        for dir in chain.into_iter().rev() {
            let resolved = state.resolve(dir.as_path(), true, "create_dir_all")?;
            let name = dir.file_name().map(OsStr::to_owned).unwrap_or_default();
            let slot = Slot {
                vol: resolved.vol,
                key: resolved.key,
                name,
            };
            state.insert(
                &slot,
                Inode::new(FileKind::Directory, DEFAULT_DIR_MODE, account, now),
                "create_dir_all",
                dir.as_path(),
            )?;
        }
        Ok(())
    }

    /// Writes a file with missing parents, without a scope and without
    /// recording. An existing file keeps its identity and metadata; its
    /// content is replaced and its modification time set to the current
    /// wall time.
    ///
    /// Fails with [`FsErrorKind::IsADirectory`] when `path` is a directory,
    /// and as [`VirtualFs::create_dir_all`] for the parents.
    pub fn write_file(&self, path: &AbsPath, content: &[u8]) -> FsResult<()> {
        if let Some(parent) = path.parent() {
            self.create_dir_all(&parent)?;
        }
        let now = self.shared.now();
        let mut state = self.lock();
        let resolved = state.resolve(path.as_path(), true, "write_file")?;
        let account = state.account;
        let Some(volume) = state.volumes.get_mut(resolved.vol) else {
            return Err(fs_error(
                FsErrorKind::NotFound,
                "write_file",
                path.as_path(),
            ));
        };
        if let Some(inode) = volume.inode_mut_at(&resolved.key) {
            if inode.kind != FileKind::File {
                return Err(fs_error(
                    FsErrorKind::IsADirectory,
                    "write_file",
                    path.as_path(),
                ));
            }
            inode.content = content.to_vec();
            inode.modified_ns = now;
            inode.changed_ns = now;
            return Ok(());
        }
        let mut inode = Inode::new(FileKind::File, DEFAULT_FILE_MODE, account, now);
        inode.content = content.to_vec();
        let name = resolved
            .real
            .file_name()
            .map(OsStr::to_owned)
            .unwrap_or_default();
        state.insert(
            &Slot {
                vol: resolved.vol,
                key: resolved.key,
                name,
            },
            inode,
            "write_file",
            path.as_path(),
        )?;
        Ok(())
    }

    /// Creates a symbolic link with missing parents, without a scope and
    /// without recording.
    ///
    /// Fails with [`FsErrorKind::Exists`] when `link` exists, and as
    /// [`VirtualFs::create_dir_all`] for the parents.
    pub fn symlink(&self, target: impl Into<PathBuf>, link: &AbsPath) -> FsResult<()> {
        if let Some(parent) = link.parent() {
            self.create_dir_all(&parent)?;
        }
        let now = self.shared.now();
        let mut state = self.lock();
        let resolved = state.resolve(link.as_path(), false, "symlink")?;
        if resolved.exists {
            return Err(fs_error(FsErrorKind::Exists, "symlink", link.as_path()));
        }
        let mut inode = Inode::new(FileKind::Symlink, LINK_MODE, state.account, now);
        inode.link_target = Some(target.into());
        let name = link.file_name().map(OsStr::to_owned).unwrap_or_default();
        state.insert(
            &Slot {
                vol: resolved.vol,
                key: resolved.key,
                name,
            },
            inode,
            "symlink",
            link.as_path(),
        )?;
        Ok(())
    }

    /// Content of a file, following links.
    ///
    /// Fails with [`FsErrorKind::NotFound`] and with
    /// [`FsErrorKind::IsADirectory`] for a directory.
    pub fn read_file(&self, path: &AbsPath) -> FsResult<Vec<u8>> {
        let state = self.lock();
        let resolved = state.existing(path.as_path(), true, "read_file")?;
        match state.inode(&resolved) {
            Some((_, inode)) if inode.kind == FileKind::File => Ok(inode.content.clone()),
            Some(_) => Err(fs_error(
                FsErrorKind::IsADirectory,
                "read_file",
                path.as_path(),
            )),
            None => Err(fs_error(FsErrorKind::NotFound, "read_file", path.as_path())),
        }
    }

    /// Whether an entry exists at `path`, without following a link in the
    /// last component.
    #[must_use]
    pub fn exists(&self, path: &AbsPath) -> bool {
        self.lock()
            .resolve(path.as_path(), false, "exists")
            .is_ok_and(|resolved| resolved.exists)
    }

    /// Sets the permission bits of an entry, without a scope and without
    /// recording.
    ///
    /// Fails with [`FsErrorKind::NotFound`].
    pub fn set_mode(&self, path: &AbsPath, mode: u32) -> FsResult<()> {
        self.setup_inode(path, "set_mode", |inode| inode.mode = mode)
    }

    /// Sets the user and group ids of an entry, without a scope and without
    /// recording.
    ///
    /// Fails with [`FsErrorKind::NotFound`].
    pub fn set_ids(&self, path: &AbsPath, uid: u32, gid: u32) -> FsResult<()> {
        self.setup_inode(path, "set_ids", |inode| {
            inode.uid = uid;
            inode.gid = gid;
        })
    }

    /// Sets the modification time of an entry in nanoseconds since the Unix
    /// epoch, without a scope and without recording.
    ///
    /// Fails with [`FsErrorKind::NotFound`].
    pub fn set_modified(&self, path: &AbsPath, modified_ns: i64) -> FsResult<()> {
        self.setup_inode(path, "set_modified", |inode| {
            inode.modified_ns = modified_ns;
        })
    }

    /// Removes an entry, a directory with everything below it, without a
    /// scope and without recording; a link in the last component is removed
    /// itself.
    ///
    /// Fails with [`FsErrorKind::NotFound`], and with [`FsErrorKind::InUse`]
    /// for the root of a volume.
    pub fn remove_entry(&self, path: &AbsPath) -> FsResult<()> {
        let now = self.shared.now();
        let mut state = self.lock();
        let resolved = state.existing(path.as_path(), false, "remove_entry")?;
        if resolved.key.is_empty() {
            return Err(fs_error(FsErrorKind::InUse, "remove_entry", path.as_path()));
        }
        let volume = state.volume_at_mut(resolved.vol, "remove_entry", path.as_path())?;
        for key in volume.subtree(&resolved.key).into_iter().rev() {
            volume.unlink(&key, now);
        }
        Ok(())
    }

    /// Creates a special file (a device, socket or named pipe; the kind is
    /// not distinguished) with missing parents, without a scope and without
    /// recording.
    ///
    /// Fails with [`FsErrorKind::Exists`] when `path` exists, and as
    /// [`VirtualFs::create_dir_all`] for the parents.
    pub fn create_special(&self, path: &AbsPath) -> FsResult<()> {
        if let Some(parent) = path.parent() {
            self.create_dir_all(&parent)?;
        }
        let now = self.shared.now();
        let mut state = self.lock();
        let resolved = state.resolve(path.as_path(), false, "create_special")?;
        if resolved.exists {
            return Err(fs_error(
                FsErrorKind::Exists,
                "create_special",
                path.as_path(),
            ));
        }
        let inode = Inode::new(FileKind::Special, DEFAULT_FILE_MODE, state.account, now);
        let name = path.file_name().map(OsStr::to_owned).unwrap_or_default();
        state.insert(
            &Slot {
                vol: resolved.vol,
                key: resolved.key,
                name,
            },
            inode,
            "create_special",
            path.as_path(),
        )?;
        Ok(())
    }

    /// Creates a named pipe or device node with permission bits `mode`,
    /// with its parents.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Exists`] when `path` exists, and as
    /// [`VirtualFs::create_dir_all`] for the parents.
    pub fn create_special_node(
        &self,
        path: &AbsPath,
        node: SpecialNode,
        mode: u32,
    ) -> FsResult<()> {
        if let Some(parent) = path.parent() {
            self.create_dir_all(&parent)?;
        }
        let now = self.shared.now();
        let mut state = self.lock();
        let resolved = state.resolve(path.as_path(), false, "create_special_node")?;
        if resolved.exists {
            return Err(fs_error(
                FsErrorKind::Exists,
                "create_special_node",
                path.as_path(),
            ));
        }
        let mut inode = Inode::new(FileKind::Special, mode, state.account, now);
        inode.node = Some(node);
        let name = path.file_name().map(OsStr::to_owned).unwrap_or_default();
        state.insert(
            &Slot {
                vol: resolved.vol,
                key: resolved.key,
                name,
            },
            inode,
            "create_special_node",
            path.as_path(),
        )?;
        Ok(())
    }

    /// Returns the inode that the path resolves to.
    fn setup_inode(
        &self,
        path: &AbsPath,
        op: &str,
        change: impl FnOnce(&mut Inode),
    ) -> FsResult<()> {
        let mut state = self.lock();
        let resolved = state.existing(path.as_path(), false, op)?;
        let inode = state
            .volume_at_mut(resolved.vol, op, path.as_path())?
            .inode_mut_at(&resolved.key)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, path.as_path()))?;
        change(inode);
        Ok(())
    }

    /// Opens a reader of the file.
    fn open_reader(
        &self,
        path: &AbsPath,
        stream: Option<&str>,
        op: &str,
    ) -> FsResult<Box<dyn ReadHandle>> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault(op, native)?;
        let max_chunk = state.take_short_reads("open_read", native);
        let resolved = state.existing(native, true, op)?;
        let volume = state.volume_at(resolved.vol, op, native)?;
        if stream.is_some() && !volume.info.features.alternate_streams {
            return Err(fs_error(FsErrorKind::Unsupported, op, native));
        }
        let Some((id, inode)) = state.inode(&resolved) else {
            return Err(fs_error(FsErrorKind::NotFound, op, native));
        };
        if inode.is_dir() {
            return Err(fs_error(FsErrorKind::IsADirectory, op, native));
        }
        let data = match stream {
            Some(name) => inode
                .streams
                .get(name)
                .cloned()
                .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, native))?,
            None => inode.content.clone(),
        };
        Ok(Box::new(VfsReader {
            data,
            position: 0,
            meta: volume.meta(id, inode),
            max_chunk,
        }))
    }

    /// Opens a writer of the file.
    fn open_writer(
        &self,
        scope: &TxScope,
        op: &str,
        path: &AbsPath,
        stream: Option<String>,
    ) -> FsResult<Box<dyn WriteHandle>> {
        let native = path.as_path();
        let mut state = self.lock();
        state.check_fault(op, native)?;
        let resolved = state.existing(native, true, op)?;
        state.writable_volume(resolved.vol, op, native)?;
        let alternate_streams = state
            .volume_at(resolved.vol, op, native)?
            .info
            .features
            .alternate_streams;
        if stream.is_some() && !alternate_streams {
            return Err(fs_error(FsErrorKind::Unsupported, op, native));
        }
        let Some((id, inode)) = state.inode(&resolved) else {
            return Err(fs_error(FsErrorKind::NotFound, op, native));
        };
        if inode.is_dir() {
            return Err(fs_error(FsErrorKind::IsADirectory, op, native));
        }
        if !state.can_write(resolved.vol, inode) {
            return Err(fs_error(FsErrorKind::PermissionDenied, op, native));
        }
        if let Some(name) = &stream
            && let Some(inode) = state
                .volumes
                .get_mut(resolved.vol)
                .and_then(|volume| volume.inodes.get_mut(&id))
        {
            inode.streams.entry(name.clone()).or_default();
        }
        state.record(scope, op, &[path]);
        Ok(Box::new(VfsWriter {
            shared: Arc::clone(&self.shared),
            vol: resolved.vol,
            inode: id,
            stream,
            path: path.clone(),
            position: 0,
        }))
    }

    /// Creates the file.
    fn create_file(
        &self,
        scope: &TxScope,
        op: &str,
        path: &AbsPath,
        mode: u32,
    ) -> FsResult<Box<dyn WriteHandle>> {
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, path.as_path())?;
        let slot = state.slot(path, op)?;
        if state.slot_inode(&slot).is_some() {
            return Err(fs_error(FsErrorKind::Exists, op, path.as_path()));
        }
        let inode = Inode::new(FileKind::File, mode, state.account, now);
        let id = state.insert(&slot, inode, op, path.as_path())?;
        state.record(scope, op, &[path]);
        Ok(Box::new(VfsWriter {
            shared: Arc::clone(&self.shared),
            vol: slot.vol,
            inode: id,
            stream: None,
            path: path.clone(),
            position: 0,
        }))
    }

    /// Changes the inode at the path.
    fn change_inode(
        &self,
        scope: &TxScope,
        op: &str,
        path: &AbsPath,
        follow: bool,
        change: impl FnOnce(&mut Volume, u64, i64) -> FsResult<()>,
    ) -> FsResult<()> {
        let native = path.as_path();
        let now = self.shared.now();
        let mut state = self.lock();
        state.check_fault(op, native)?;
        let resolved = state.existing(native, follow, op)?;
        state.writable_volume(resolved.vol, op, native)?;
        let id = state
            .inode(&resolved)
            .map(|(id, _)| id)
            .ok_or_else(|| fs_error(FsErrorKind::NotFound, op, native))?;
        let volume = state.volume_at_mut(resolved.vol, op, native)?;
        change(volume, id, now)?;
        if let Some(inode) = volume.inodes.get_mut(&id) {
            inode.changed_ns = now;
        }
        state.record(scope, op, &[path]);
        Ok(())
    }
}

/// Creates a volume from the configuration.
fn new_volume(
    mount: PathBuf,
    dev: u64,
    config: VolumeConfig,
    now: i64,
    account: Account,
) -> Volume {
    let info = VolumeSettings {
        id: VolumeId {
            dev,
            uuid: config.uuid,
            subvolume: 0,
        },
        fs_type: config.fs_type,
        kind: config.kind,
        features: config.features,
        rotational: config.rotational,
        read_only: config.read_only,
    };
    let mut volume = Volume {
        mount,
        info,
        capacity: config.capacity,
        names: BTreeMap::new(),
        inodes: BTreeMap::new(),
        next_id: 1,
    };
    let id = volume.alloc_id();
    volume.inodes.insert(
        id,
        Inode::new(FileKind::Directory, DEFAULT_DIR_MODE, account, now),
    );
    volume.names.insert(
        Vec::new(),
        Name {
            stored: OsString::new(),
            inode: id,
        },
    );
    volume
}

impl Default for VirtualFs {
    /// File system with a default root volume and a new
    /// [`VirtualClock`](crate::clock::VirtualClock).
    fn default() -> Self {
        Self::new(Arc::new(crate::clock::VirtualClock::new()))
    }
}

impl fmt::Debug for VirtualFs {
    /// Writes the debug description of the file system.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.lock();
        f.debug_struct("VirtualFs")
            .field("volumes", &state.volumes.len())
            .field("faults", &state.faults.len())
            .field("mutations", &state.log.len())
            .finish_non_exhaustive()
    }
}

mod filesystem;
use self::filesystem::*;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
