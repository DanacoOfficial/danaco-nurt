// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-crashfs::crash
// Responsibility:   File system model that simulates power loss.
// Dependencies:     nurt_contracts, nurt_fs, serde, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File system model that simulates power loss.
//!
//! [`CrashFs`] implements [`Fs`] and [`FsWrite`] in memory and keeps two
//! images of every volume: the live image seen by callers and the durable
//! image that survives a crash. Every mutation changes the live image at once
//! and is queued as a pending operation. Flushes move pending operations into
//! the durable image following the persistence rules of a [`CrashProfile`]:
//! file content and size become durable through [`WriteHandle::sync`],
//! directory entries through [`FsWrite::sync_dir`] of every directory they
//! change. [`CrashFs::crash`] builds the image after power loss from the
//! durable image and a seeded selection of pending operations, including torn
//! writes, and continues from it as a restarted system.
//!
//! Results depend only on the seed and on the sequence of calls.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nurt_contracts::fs::{
    AbsPath, ContentHash, DirEntry, Durability, ExtendedMeta, FileId, FileKind, FileLock, FileMeta,
    Follow, Fs, FsError, FsErrorKind, FsFeatures, FsResult, FsWrite, Holder, LinkKind, MetaChange,
    MetaTransferReport, PathKey, ReadHandle, RemoveStats, RenameMode, SpaceInfo, TxScope, VolumeId,
    VolumeInfo, VolumeKind, WriteHandle, Xattr,
};
use nurt_fs::failpoint::{SeededFailpoints, SplitMix64};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

type NodeId = u64;

/// Hasher of node numbers: they are sequential integers, so one multiplication
/// spreads them; the default keyed hash costs several times more per lookup
/// and the model resolves a path through one lookup per component.
#[derive(Default)]
struct NodeHasher(u64);

impl std::hash::Hasher for NodeHasher {
    /// Returns the value of the hash.
    fn finish(&self) -> u64 {
        self.0
    }

    /// Feeds the bytes into the hash.
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0.rotate_left(8) ^ u64::from(*byte)).wrapping_mul(NODE_HASH_MULTIPLIER);
        }
    }

    /// Feeds the number into the hash.
    fn write_u64(&mut self, value: u64) {
        self.0 = value.wrapping_mul(NODE_HASH_MULTIPLIER);
    }
}

/// Odd 64-bit constant of the golden-ratio multiplicative hash.
const NODE_HASH_MULTIPLIER: u64 = 0x9E37_79B9_7F4A_7C15;

type NodeMap = HashMap<NodeId, Node, std::hash::BuildHasherDefault<NodeHasher>>;

const ROOT_NODE: NodeId = 1;
const FIRST_DEVICE: u64 = 0x0800;
const PER_MILLION: u64 = 1_000_000;
/// Probability that a kept data write is torn, per million.
const TORN_PER_MILLION: u32 = 250_000;
/// Start of the model clock: 2026-01-01T00:00:00Z.
const CLOCK_START_NS: i64 = 1_767_225_600_000_000_000;
/// Model clock step per mutating call.
const CLOCK_TICK_NS: i64 = 1_000_000;
/// Symbolic link depth at which resolution fails with `Loop`, as `MAXSYMLINKS`
/// on Linux.
const MAX_LINK_DEPTH: u32 = 40;
const DEFAULT_FILE_MODE: u32 = 0o644;
const DEFAULT_DIR_MODE: u32 = 0o755;
const LINK_MODE: u32 = 0o777;
const DEFAULT_UID: u32 = 1000;
const DEFAULT_GID: u32 = 1000;
const DEFAULT_CAPACITY_BYTES: u64 = 1 << 30;
const DEFAULT_CAPACITY_INODES: u64 = 1 << 20;
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
const FILE_ATTRIBUTE_NOT_CONTENT_INDEXED: u32 = 0x2000;
const SEED_STRIDE: u64 = 0x9E37_79B9_7F4A_7C15;

/// Persistence semantics applied when building the image after a crash.
///
/// Profiles other than [`CrashProfile::PosixWorstCase`] approximate the
/// documented behaviour of a file system and serve to compare the model with
/// samples taken on that file system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrashProfile {
    /// Only what POSIX guarantees: any subset of unflushed operations
    /// survives, writes may be torn at any byte, and a file flush makes no
    /// directory entry durable.
    PosixWorstCase,
    /// The ext4 file system with `data=ordered`: metadata is journaled in
    /// order, and file data written before a log commit is flushed with
    /// it.
    Ext4Ordered,
    /// XFS: metadata is recorded in order, file data is written back
    /// independently.
    Xfs,
    /// Btrfs: every operation is persisted in order by copy-on-write
    /// transactions; no torn writes.
    Btrfs,
    /// NTFS: metadata is journaled in order, file data is not.
    Ntfs,
    /// APFS: metadata is persisted in order; only a full flush
    /// (`F_FULLFSYNC`) makes file data durable.
    Apfs,
}

impl CrashProfile {
    /// Every profile.
    pub const ALL: [CrashProfile; 6] = [
        Self::PosixWorstCase,
        Self::Ext4Ordered,
        Self::Xfs,
        Self::Btrfs,
        Self::Ntfs,
        Self::Apfs,
    ];

    /// Stable snake-case name, equal to the serialized form.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PosixWorstCase => "posix_worst_case",
            Self::Ext4Ordered => "ext4_ordered",
            Self::Xfs => "xfs",
            Self::Btrfs => "btrfs",
            Self::Ntfs => "ntfs",
            Self::Apfs => "apfs",
        }
    }

    /// Returns the rules that decide how this profile orders, tears and persists writes when a crash is simulated.
    fn rules(self) -> ProfileRules {
        let logged = ProfileRules {
            order: Order::MetadataPrefix,
            data_with_commit: false,
            torn_sector: Some(SECTOR),
            flush_commits_metadata: true,
            data_sync_durable: true,
        };
        match self {
            Self::PosixWorstCase => ProfileRules {
                order: Order::Unordered,
                data_with_commit: false,
                torn_sector: Some(1),
                flush_commits_metadata: false,
                data_sync_durable: true,
            },
            Self::Ext4Ordered => ProfileRules {
                data_with_commit: true,
                ..logged
            },
            Self::Xfs | Self::Ntfs => logged,
            Self::Btrfs => ProfileRules {
                order: Order::Global,
                torn_sector: None,
                ..logged
            },
            Self::Apfs => ProfileRules {
                data_sync_durable: false,
                ..logged
            },
        }
    }
}

/// Sector size used for torn writes on recorded profiles.
const SECTOR: u64 = 512;

#[derive(Clone, Copy, Debug)]
enum Order {
    Unordered,
    MetadataPrefix,
    Global,
}

#[derive(Clone, Copy, Debug)]
struct ProfileRules {
    order: Order,
    data_with_commit: bool,
    torn_sector: Option<u64>,
    flush_commits_metadata: bool,
    data_sync_durable: bool,
}

/// Description of one simulated volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeSpec {
    /// Mount point; the volume root directory.
    pub mount: AbsPath,
    /// File system type name reported by [`Fs::volume`].
    pub fs_type: String,
    /// Volume class.
    pub kind: VolumeKind,
    /// Capabilities; disabled capabilities fail with
    /// [`FsErrorKind::Unsupported`].
    pub features: FsFeatures,
    /// Capacity in bytes of file content.
    pub capacity_bytes: u64,
    /// Capacity in entries, the root directory included.
    pub capacity_inodes: u64,
    /// Account quota in bytes; exceeding it fails with
    /// [`FsErrorKind::QuotaExceeded`].
    pub quota_bytes: Option<u64>,
}

impl VolumeSpec {
    /// Local fixed volume with every capability except replacement with a
    /// backup name and alternate streams, 1 GiB and 2^20 entries.
    #[must_use]
    pub fn new(mount: AbsPath) -> Self {
        Self {
            mount,
            fs_type: "crashfs".to_owned(),
            kind: VolumeKind::Fixed,
            features: FsFeatures {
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
            },
            capacity_bytes: DEFAULT_CAPACITY_BYTES,
            capacity_inodes: DEFAULT_CAPACITY_INODES,
            quota_bytes: None,
        }
    }

    /// Sets the capacity in bytes.
    #[must_use]
    pub fn with_capacity(mut self, bytes: u64, inodes: u64) -> Self {
        self.capacity_bytes = bytes;
        self.capacity_inodes = inodes;
        self
    }

    /// Sets the account quota in bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_contracts::fs::{AbsPath, Fs};
    /// use nurt_crashfs::crash::{CrashFs, CrashProfile, VolumeSpec};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let root = AbsPath::new(if cfg!(windows) { "C:\\vol" } else { "/vol" })?;
    /// let spec = VolumeSpec::new(root.clone()).with_quota(1 << 20);
    /// let fs = CrashFs::new(CrashProfile::PosixWorstCase, 7, vec![spec])?;
    /// let space = fs.space(&fs.volume(&root)?.id)?;
    /// assert_eq!(space.quota_limit, Some(1 << 20));
    /// assert_eq!(space.total, 1 << 20);
    /// # Ok(())
    /// # }
    /// ```
    /// The example shows the use of `with_quota`.
    #[must_use]
    pub fn with_quota(mut self, bytes: u64) -> Self {
        self.quota_bytes = Some(bytes);
        self
    }

    /// Replaces the capabilities.
    #[must_use]
    pub fn with_features(mut self, features: FsFeatures) -> Self {
        self.features = features;
        self
    }
}

/// Counters of file system work, kept across crashes until reset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashStats {
    /// Mutating calls, flushes and handle writes; each is a crash point.
    pub calls: u64,
    /// Renames, including replacement with a backup name.
    pub renames: u64,
    /// Name exchanges.
    pub exchanges: u64,
    /// Bytes written through handles.
    pub bytes_written: u64,
    /// Bytes copied by [`FsWrite::copy_file`].
    pub bytes_copied: u64,
    /// Clones made by [`FsWrite::clone_file`].
    pub clones: u64,
    /// Entries removed.
    pub removals: u64,
    /// File flushes.
    pub file_syncs: u64,
    /// Directory flushes.
    pub dir_syncs: u64,
    /// Simulated crashes.
    pub crashes: u64,
}

/// Outcome of [`CrashFs::crash`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashSummary {
    /// Seed of the selection of pending operations.
    pub seed: u64,
    /// Pending operations at the crash.
    pub pending: u64,
    /// Pending operations that reached the image.
    pub applied: u64,
    /// Writes that reached the image only in part.
    pub torn: u64,
}

/// Simulated file system kept in memory. A simulated crash discards
/// unflushed operations.
///
/// Mutations take a [`TxScope`] as the trait requires and do not inspect it.
/// After the call armed by [`CrashFs::arm_crash_at_call`] is reached, or once
/// the attached failpoint registry has crashed, every call fails with
/// [`FsErrorKind::Io`] until [`CrashFs::crash`] restarts the system.
///
/// # Examples
///
/// ```
/// use std::io::Write;
///
/// use nurt_contracts::fs::{AbsPath, Durability, Fs, FsWrite, ScopePurpose, TxScope};
/// use nurt_contracts::log::OpId;
/// use nurt_crashfs::crash::{CrashFs, CrashProfile, VolumeSpec};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let root = AbsPath::new(if cfg!(windows) { "C:\\vol" } else { "/vol" })?;
/// let fs = CrashFs::new(CrashProfile::PosixWorstCase, 7, vec![VolumeSpec::new(root.clone())])?;
/// let scope = TxScope::new_for_log(OpId(1), ScopePurpose::Maintenance);
/// let mut file = fs.create_new(&scope, &root.join_name("a")?)?;
/// file.write_all(b"data")?;
/// file.sync(Durability::Data)?;
/// fs.crash();
/// let entry = fs.metadata(&root.join_name("a")?, nurt_contracts::fs::Follow::NoFollow);
/// assert!(entry.is_err(), "the directory entry was not flushed");
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct CrashFs {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
}

impl Shared {
    /// Locks the state of the file system.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
struct State {
    profile: CrashProfile,
    seed: u64,
    volumes: Vec<Volume>,
    next_ino: NodeId,
    clock_ns: i64,
    stats: CrashStats,
    crash_at: Option<u64>,
    halted: bool,
    generation: u64,
    temp_counter: u64,
    locks: HashSet<PathBuf>,
    failpoints: Option<Arc<SeededFailpoints>>,
}

#[derive(Debug)]
struct Volume {
    spec: VolumeSpec,
    dev: u64,
    live: Image,
    durable: Image,
    pending: Vec<Pending>,
    inits: NodeMap,
    next_seq: u64,
}

#[derive(Clone, Debug)]
struct Image {
    nodes: NodeMap,
    used_bytes: u64,
    used_inodes: u64,
}

#[derive(Clone, Debug)]
struct Node {
    body: Body,
    meta: Meta,
    nlink: u64,
    /// Sequence number of the last operation that set the times of the node.
    stamp: u64,
}

#[derive(Clone, Debug)]
enum Body {
    File(Arc<Vec<u8>>),
    Dir(BTreeMap<OsString, NodeId>),
    Link(PathBuf, LinkKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Meta {
    mode: u32,
    uid: u32,
    gid: u32,
    modified_ns: i64,
    accessed_ns: i64,
    created_ns: i64,
    changed_ns: i64,
    xattrs: Vec<Xattr>,
    acl: Option<Vec<u8>>,
    flags: Option<u64>,
    windows_attributes: u32,
}

impl Meta {
    /// Creates the node metadata with the mode and the time.
    fn new(mode: u32, now: i64) -> Self {
        Self {
            mode,
            uid: DEFAULT_UID,
            gid: DEFAULT_GID,
            modified_ns: now,
            accessed_ns: now,
            created_ns: now,
            changed_ns: now,
            xattrs: Vec::new(),
            acl: None,
            flags: None,
            windows_attributes: 0,
        }
    }
}

#[derive(Clone, Debug)]
struct Pending {
    seq: u64,
    op: Op,
    unsynced_dirs: Vec<NodeId>,
}

#[derive(Clone, Debug)]
struct Entry {
    dir: NodeId,
    name: OsString,
}

#[derive(Clone, Debug)]
enum Op {
    Write {
        id: NodeId,
        offset: u64,
        data: Vec<u8>,
        time: i64,
    },
    SetLen {
        id: NodeId,
        length: u64,
        time: i64,
    },
    Content {
        id: NodeId,
        data: Arc<Vec<u8>>,
    },
    Meta {
        id: NodeId,
        meta: Box<Meta>,
    },
    Link {
        at: Entry,
        id: NodeId,
    },
    Unlink {
        at: Entry,
        id: NodeId,
    },
    Rename {
        from: Entry,
        to: Entry,
        id: NodeId,
    },
    Exchange {
        a: Entry,
        a_id: NodeId,
        b: Entry,
        b_id: NodeId,
    },
    ReplaceWithBackup {
        target: Entry,
        target_id: NodeId,
        replacement: Entry,
        replacement_id: NodeId,
        backup: Entry,
    },
}

impl Op {
    /// Reports whether the operation changes file data.
    fn is_data(&self) -> bool {
        matches!(
            self,
            Self::Write { .. } | Self::SetLen { .. } | Self::Content { .. }
        )
    }

    /// Returns the node whose data the operation changes, if any.
    fn data_node(&self) -> Option<NodeId> {
        match self {
            Self::Write { id, .. } | Self::SetLen { id, .. } | Self::Content { id, .. } => {
                Some(*id)
            }
            _ => None,
        }
    }

    /// Returns the directories that the operation changes.
    fn dirs(&self) -> Vec<NodeId> {
        let mut dirs = match self {
            Self::Link { at, .. } | Self::Unlink { at, .. } => vec![at.dir],
            Self::Rename { from, to, .. } => vec![from.dir, to.dir],
            Self::Exchange { a, b, .. } => vec![a.dir, b.dir],
            Self::ReplaceWithBackup {
                target,
                replacement,
                backup,
                ..
            } => vec![target.dir, replacement.dir, backup.dir],
            _ => Vec::new(),
        };
        dirs.sort_unstable();
        dirs.dedup();
        dirs
    }
}

impl Image {
    /// Creates the volume state with a root directory at the time.
    fn new(now: i64) -> Self {
        let mut nodes = NodeMap::default();
        nodes.insert(
            ROOT_NODE,
            Node {
                body: Body::Dir(BTreeMap::new()),
                meta: Meta::new(DEFAULT_DIR_MODE, now),
                nlink: 1,
                stamp: 0,
            },
        );
        Self {
            nodes,
            used_bytes: 0,
            used_inodes: 1,
        }
    }

    /// Ensures the node exists, creating it from the initial nodes when needed.
    fn ensure(&mut self, id: NodeId, inits: &NodeMap) -> bool {
        if self.nodes.contains_key(&id) {
            return true;
        }
        match inits.get(&id) {
            Some(init) => {
                let mut node = init.clone();
                node.nlink = 0;
                self.nodes.insert(id, node);
                true
            }
            None => false,
        }
    }

    /// Returns the node that the directory entry refers to.
    fn entry(&self, at: &Entry) -> Option<NodeId> {
        match self.nodes.get(&at.dir).map(|node| &node.body) {
            Some(Body::Dir(entries)) => entries.get(&at.name).copied(),
            _ => None,
        }
    }

    /// Returns the size of the node in bytes.
    fn node_size(node: &Node) -> u64 {
        match &node.body {
            Body::File(data) => data.len() as u64,
            _ => 0,
        }
    }

    /// Increases or decreases the link count of the node.
    fn adjust_links(&mut self, id: NodeId, increment: bool) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        let size = Self::node_size(node);
        if increment {
            node.nlink += 1;
            if node.nlink == 1 {
                self.used_bytes += size;
                self.used_inodes += 1;
            }
        } else if node.nlink > 0 {
            node.nlink -= 1;
            if node.nlink == 0 {
                self.used_bytes = self.used_bytes.saturating_sub(size);
                self.used_inodes = self.used_inodes.saturating_sub(1);
            }
        }
    }

    /// Sets the directory entry to the node or removes it.
    fn set_entry(&mut self, at: &Entry, id: Option<NodeId>, inits: &NodeMap) {
        if !self.ensure(at.dir, inits) {
            return;
        }
        if let Some(id) = id
            && !self.ensure(id, inits)
        {
            return;
        }
        let Some(Body::Dir(entries)) = self.nodes.get_mut(&at.dir).map(|node| &mut node.body)
        else {
            return;
        };
        let old = match id {
            Some(id) => entries.insert(at.name.clone(), id),
            None => entries.remove(&at.name),
        };
        if old == id {
            return;
        }
        if let Some(old) = old {
            self.adjust_links(old, false);
        }
        if let Some(id) = id {
            self.adjust_links(id, true);
        }
    }

    /// Changes the data of the node.
    fn set_data(&mut self, id: NodeId, change: impl FnOnce(&mut Vec<u8>)) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        let Body::File(data) = &mut node.body else {
            return;
        };
        let before = data.len() as u64;
        change(Arc::make_mut(data));
        let after = data.len() as u64;
        if node.nlink > 0 {
            self.used_bytes = (self.used_bytes + after).saturating_sub(before);
        }
    }

    /// Applies the pending operation, which may be torn.
    fn apply(&mut self, pending: &Pending, inits: &NodeMap, torn: Option<usize>) {
        let seq = pending.seq;
        match &pending.op {
            Op::Write {
                id,
                offset,
                data,
                time,
            } => {
                if !self.ensure(*id, inits) {
                    return;
                }
                let bytes = torn.map_or(data.as_slice(), |prefix| {
                    data.get(..prefix).unwrap_or(data.as_slice())
                });
                // Model of ext4 with `data=ordered`: the size of a file after
                // a crash is the one of the last persisted inode, and bytes
                // beyond it are not visible. The size grows only with data
                // that became durable, so a write that persisted no byte, as
                // a write torn at a sector border before its first sector,
                // changes neither the size nor the times.
                if bytes.is_empty() {
                    return;
                }
                self.set_data(*id, |content| write_at(content, *offset, bytes));
                self.touch(*id, *time, seq);
            }
            Op::SetLen { id, length, time } => {
                if self.ensure(*id, inits) {
                    let length = usize::try_from(*length).unwrap_or(usize::MAX);
                    self.set_data(*id, |content| content.resize(length, 0));
                    self.touch(*id, *time, seq);
                }
            }
            Op::Content { id, data } => {
                if self.ensure(*id, inits) {
                    self.set_data(*id, |content| content.clone_from(data));
                }
            }
            Op::Meta { id, meta } => {
                if self.ensure(*id, inits)
                    && let Some(node) = self.nodes.get_mut(id)
                {
                    let (modified_ns, changed_ns) = (node.meta.modified_ns, node.meta.changed_ns);
                    node.meta = (**meta).clone();
                    if node.stamp > seq {
                        // A later write is durable already; the snapshot taken
                        // before it must not move the times back.
                        node.meta.modified_ns = modified_ns;
                        node.meta.changed_ns = changed_ns;
                    } else {
                        node.stamp = seq;
                    }
                }
            }
            op => self.apply_entries(op, inits),
        }
    }

    /// Applies the changes of entries made by the operation.
    fn apply_entries(&mut self, op: &Op, inits: &NodeMap) {
        match op {
            Op::Link { at, id } => self.set_entry(at, Some(*id), inits),
            Op::Unlink { at, id } => {
                if self.entry(at) == Some(*id) {
                    self.set_entry(at, None, inits);
                }
            }
            Op::Rename { from, to, id } => self.move_entry(from, to, *id, inits),
            Op::Exchange { a, a_id, b, b_id } => {
                self.set_entry(a, Some(*b_id), inits);
                self.set_entry(b, Some(*a_id), inits);
            }
            Op::ReplaceWithBackup {
                target,
                target_id,
                replacement,
                replacement_id,
                backup,
            } => {
                self.move_entry(target, backup, *target_id, inits);
                self.move_entry(replacement, target, *replacement_id, inits);
            }
            _ => {}
        }
    }

    /// A persisted rename sets the destination even when the creation of the
    /// source never reached the image; the source name is removed only while
    /// it still denotes the renamed entry.
    fn move_entry(&mut self, from: &Entry, to: &Entry, id: NodeId, inits: &NodeMap) {
        self.set_entry(to, Some(id), inits);
        if self.entry(from) == Some(id) {
            self.set_entry(from, None, inits);
        }
    }

    /// Sets the times of a node unless a later operation already set them:
    /// a flush may persist a metadata operation ahead of an earlier write,
    /// and the write must not move the times back.
    fn touch(&mut self, id: NodeId, time: i64, seq: u64) {
        if let Some(node) = self.nodes.get_mut(&id)
            && seq >= node.stamp
        {
            node.meta.modified_ns = time;
            node.meta.changed_ns = time;
            node.stamp = seq;
        }
    }

    /// Removes the nodes that cannot be reached from the root.
    fn collect_garbage(&mut self) {
        let mut reachable = HashSet::new();
        let mut stack = vec![ROOT_NODE];
        while let Some(id) = stack.pop() {
            if !reachable.insert(id) {
                continue;
            }
            if let Some(Body::Dir(entries)) = self.nodes.get(&id).map(|node| &node.body) {
                stack.extend(entries.values().copied());
            }
        }
        self.nodes.retain(|id, _| reachable.contains(id));
        let mut links: HashMap<NodeId, u64> = HashMap::new();
        links.insert(ROOT_NODE, 1);
        for node in self.nodes.values() {
            if let Body::Dir(entries) = &node.body {
                for child in entries.values() {
                    *links.entry(*child).or_insert(0) += 1;
                }
            }
        }
        let mut bytes = 0;
        for (id, node) in &mut self.nodes {
            node.nlink = links.get(id).copied().unwrap_or(0);
            bytes += Self::node_size(node);
        }
        self.used_bytes = bytes;
        self.used_inodes = self.nodes.len() as u64;
    }
}

/// Writes the bytes into the content at the offset, extending it when needed.
fn write_at(content: &mut Vec<u8>, offset: u64, bytes: &[u8]) {
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    let end = start.saturating_add(bytes.len());
    if content.len() < end {
        content.resize(end, 0);
    }
    if let Some(slot) = content.get_mut(start..end) {
        slot.copy_from_slice(bytes);
    }
}

/// Creates the file system error for the operation and path.
fn error(kind: FsErrorKind, op: &str, path: &AbsPath) -> FsError {
    FsError::new(kind, op, Some(path.as_path()))
}

/// Converts the file system error into an input and output error.
fn io_error(err: FsError) -> io::Error {
    let kind = match err.kind {
        FsErrorKind::NoSpace | FsErrorKind::QuotaExceeded => io::ErrorKind::StorageFull,
        FsErrorKind::Interrupted => io::ErrorKind::Interrupted,
        FsErrorKind::NotFound => io::ErrorKind::NotFound,
        FsErrorKind::PermissionDenied => io::ErrorKind::PermissionDenied,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(kind, err)
}

/// Location of an entry in the live image.
#[derive(Clone, Debug)]
struct Located {
    vol: usize,
    id: NodeId,
    parent: Option<Entry>,
    path: AbsPath,
}

/// Parent directory and name for an entry to create or replace.
#[derive(Clone, Debug)]
struct Slot {
    vol: usize,
    at: Entry,
    existing: Option<NodeId>,
}

impl State {
    /// Advances the clock and returns the time.
    fn now(&mut self) -> i64 {
        self.clock_ns += CLOCK_TICK_NS;
        self.clock_ns
    }

    /// Returns the volume at the index or an error.
    fn volume_at(&self, vol: usize, op: &str, path: &AbsPath) -> FsResult<&Volume> {
        self.volumes
            .get(vol)
            .ok_or_else(|| error(FsErrorKind::Io, op, path))
    }

    /// Creates the error returned when the file system is halted.
    fn halted_error(op: &str, path: &AbsPath) -> FsError {
        error(FsErrorKind::Io, op, path)
    }

    /// Reports whether the file system has stopped.
    fn is_stopped(&mut self) -> bool {
        if !self.halted
            && let Some(failpoints) = &self.failpoints
            && failpoints.is_crashed()
        {
            self.halted = true;
        }
        self.halted
    }

    /// Counts a crash point and fails when the system is stopped.
    fn enter(&mut self, op: &str, path: &AbsPath) -> FsResult<()> {
        if self.is_stopped() {
            return Err(Self::halted_error(op, path));
        }
        self.stats.calls += 1;
        if self.crash_at.is_some_and(|at| self.stats.calls >= at) {
            self.halt();
            return Err(Self::halted_error(op, path));
        }
        Ok(())
    }

    /// Halts the file system.
    fn halt(&mut self) {
        self.halted = true;
        if let Some(failpoints) = &self.failpoints {
            failpoints.mark_crashed();
        }
    }

    /// Checks that a read is allowed.
    fn check_read(&mut self, op: &str, path: &AbsPath) -> FsResult<()> {
        if self.is_stopped() {
            return Err(Self::halted_error(op, path));
        }
        Ok(())
    }

    /// Returns the index of the volume that holds the path.
    fn volume_of(&self, path: &AbsPath) -> Option<usize> {
        self.volumes
            .iter()
            .enumerate()
            .filter(|(_, volume)| path.starts_with(&volume.spec.mount))
            // Mounts that are all prefixes of one path are nested, so the
            // longest one is the one with the most components.
            .max_by_key(|(_, volume)| volume.spec.mount.as_path().as_os_str().len())
            .map(|(index, _)| index)
    }

    /// Returns the names of the path below the mount point.
    fn names<'a>(mount: &AbsPath, path: &'a AbsPath) -> Vec<&'a OsStr> {
        path.as_path()
            .strip_prefix(mount.as_path())
            .map(|rest| {
                rest.components()
                    .filter_map(|component| match component {
                        Component::Normal(name) => Some(name),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Resolves the path to a node.
    fn resolve(&self, path: &AbsPath, follow: Follow, op: &str) -> FsResult<Located> {
        self.resolve_depth(path, follow, op, 0)
    }

    /// Resolves the path to a node with the depth of the links followed so far.
    fn resolve_depth(
        &self,
        path: &AbsPath,
        follow: Follow,
        op: &str,
        depth: u32,
    ) -> FsResult<Located> {
        if depth > MAX_LINK_DEPTH {
            return Err(error(FsErrorKind::Loop, op, path));
        }
        let vol = self
            .volume_of(path)
            .ok_or_else(|| error(FsErrorKind::NotFound, op, path))?;
        let volume = self.volume_at(vol, op, path)?;
        let names = Self::names(&volume.spec.mount, path);
        let mut current = ROOT_NODE;
        let mut current_body = volume.live.nodes.get(&current).map(|node| &node.body);
        let mut parent = None;
        for (index, name) in names.iter().enumerate() {
            let Some(Body::Dir(entries)) = current_body else {
                return Err(error(FsErrorKind::NotADirectory, op, path));
            };
            let child = *entries
                .get(*name)
                .ok_or_else(|| error(FsErrorKind::NotFound, op, path))?;
            let child_body = volume.live.nodes.get(&child).map(|node| &node.body);
            let last = index + 1 == names.len();
            if let Some(Body::Link(target, _)) = child_body
                && (!last || follow == Follow::Follow)
            {
                let rest = names.get(index + 1..).unwrap_or_default();
                let mut prefix = volume.spec.mount.clone();
                for passed in names.iter().take(index) {
                    prefix = Self::join(&prefix, passed, op, path)?;
                }
                let next = Self::link_path(&prefix, target, rest, op, path)?;
                return self.resolve_depth(&next, follow, op, depth + 1);
            }
            parent = Some((current, index));
            current = child;
            current_body = child_body;
        }
        Ok(Located {
            vol,
            id: current,
            parent: parent.and_then(|(dir, index)| {
                names.get(index).map(|name| Entry {
                    dir,
                    name: (*name).to_os_string(),
                })
            }),
            path: path.clone(),
        })
    }

    /// Joins the name to the base path.
    fn join(base: &AbsPath, name: &OsStr, op: &str, path: &AbsPath) -> FsResult<AbsPath> {
        AbsPath::new(base.as_path().join(name))
            .map_err(|_| error(FsErrorKind::InvalidPath, op, path))
    }

    /// Resolves the target of a symbolic link relative to the directory.
    fn link_path(
        dir: &AbsPath,
        target: &Path,
        rest: &[&OsStr],
        op: &str,
        path: &AbsPath,
    ) -> FsResult<AbsPath> {
        let mut next = if target.is_absolute() {
            target.to_path_buf()
        } else {
            dir.as_path().join(target)
        };
        for name in rest {
            next.push(name);
        }
        AbsPath::new(next).map_err(|_| error(FsErrorKind::InvalidPath, op, path))
    }

    /// Returns the node of the located path.
    fn node(&self, located: &Located) -> FsResult<&Node> {
        self.volumes
            .get(located.vol)
            .and_then(|volume| volume.live.nodes.get(&located.id))
            .ok_or_else(|| error(FsErrorKind::NotFound, "lookup", &located.path))
    }

    /// Parent directory (links followed) and name of `path`.
    fn slot(&self, path: &AbsPath, op: &str) -> FsResult<Slot> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(error(FsErrorKind::InvalidPath, op, path));
        };
        let dir = self.resolve(&parent, Follow::Follow, op)?;
        if self.volume_of(path) != Some(dir.vol) {
            return Err(error(FsErrorKind::InvalidPath, op, path));
        }
        let Body::Dir(entries) = &self.node(&dir)?.body else {
            return Err(error(FsErrorKind::NotADirectory, op, path));
        };
        Ok(Slot {
            vol: dir.vol,
            existing: entries.get(name).copied(),
            at: Entry {
                dir: dir.id,
                name: name.to_os_string(),
            },
        })
    }

    /// Returns the slot of the path and the existing node.
    fn existing_slot(&self, path: &AbsPath, op: &str) -> FsResult<(Slot, NodeId)> {
        let slot = self.slot(path, op)?;
        let id = slot
            .existing
            .ok_or_else(|| error(FsErrorKind::NotFound, op, path))?;
        Ok((slot, id))
    }

    /// Returns the file metadata of the node.
    fn file_meta(&self, vol: usize, id: NodeId, node: &Node) -> FileMeta {
        let kind = match &node.body {
            Body::File(_) => FileKind::File,
            Body::Dir(_) => FileKind::Directory,
            Body::Link(_, LinkKind::Junction) => FileKind::Junction,
            Body::Link(..) => FileKind::Symlink,
        };
        let size = match &node.body {
            Body::File(data) => data.len() as u64,
            Body::Link(target, _) => target.as_os_str().len() as u64,
            Body::Dir(_) => 0,
        };
        FileMeta {
            kind,
            size,
            mode: node.meta.mode,
            uid: Some(node.meta.uid),
            gid: Some(node.meta.gid),
            links: node.nlink,
            modified_ns: node.meta.modified_ns,
            accessed_ns: Some(node.meta.accessed_ns),
            created_ns: Some(node.meta.created_ns),
            changed_ns: Some(node.meta.changed_ns),
            file_id: FileId {
                volume: self.volumes.get(vol).map_or(0, |volume| volume.dev),
                low: id,
                high: 0,
            },
            windows_attributes: node.meta.windows_attributes,
        }
    }

    /// Checks that the volume has space for the bytes.
    fn check_space(
        &self,
        vol: usize,
        bytes: u64,
        inodes: u64,
        op: &str,
        path: &AbsPath,
    ) -> FsResult<()> {
        let volume = self.volume_at(vol, op, path)?;
        let live = &volume.live;
        if live.used_inodes.saturating_add(inodes) > volume.spec.capacity_inodes
            || live.used_bytes.saturating_add(bytes) > volume.spec.capacity_bytes
        {
            return Err(error(FsErrorKind::NoSpace, op, path));
        }
        if volume
            .spec
            .quota_bytes
            .is_some_and(|quota| live.used_bytes.saturating_add(bytes) > quota)
        {
            return Err(error(FsErrorKind::QuotaExceeded, op, path));
        }
        Ok(())
    }

    /// Adds the operation to the pending ones of the volume.
    fn push(&mut self, vol: usize, op: Op) {
        let Some(volume) = self.volumes.get_mut(vol) else {
            return;
        };
        let seq = volume.next_seq;
        volume.next_seq += 1;
        let unsynced_dirs = op.dirs();
        let pending = Pending {
            seq,
            op,
            unsynced_dirs,
        };
        volume.live.apply(&pending, &volume.inits, None);
        volume.pending.push(pending);
    }

    /// Creates a node with the body and the mode.
    fn new_node(&mut self, vol: usize, body: Body, mode: u32) -> NodeId {
        let now = self.now();
        let id = self.next_ino;
        self.next_ino += 1;
        let node = Node {
            body,
            meta: Meta::new(mode, now),
            nlink: 0,
            stamp: 0,
        };
        if let Some(volume) = self.volumes.get_mut(vol) {
            volume.live.nodes.insert(id, node.clone());
            volume.inits.insert(id, node);
        }
        id
    }

    /// Creates a file in the slot.
    fn create_file(&mut self, slot: &Slot, path: &AbsPath, op: &str) -> FsResult<NodeId> {
        if slot.existing.is_some() {
            return Err(error(FsErrorKind::Exists, op, path));
        }
        self.check_space(slot.vol, 0, 1, op, path)?;
        let id = self.new_node(
            slot.vol,
            Body::File(Arc::new(Vec::new())),
            DEFAULT_FILE_MODE,
        );
        self.push(
            slot.vol,
            Op::Link {
                at: slot.at.clone(),
                id,
            },
        );
        Ok(id)
    }

    /// Makes the selected pending operations durable.
    fn make_durable(&mut self, vol: usize, selected: impl Fn(&Pending) -> bool) {
        let Some(volume) = self.volumes.get_mut(vol) else {
            return;
        };
        let (durable, rest): (Vec<Pending>, Vec<Pending>) = volume
            .pending
            .drain(..)
            .partition(|pending| selected(pending));
        for pending in &durable {
            volume.durable.apply(pending, &volume.inits, None);
        }
        volume.pending = rest;
    }

    /// Commits the pending metadata operations.
    fn commit_metadata(&mut self, vol: usize) {
        let rules = self.profile.rules();
        let everything = rules.data_with_commit || matches!(rules.order, Order::Global);
        self.make_durable(vol, |pending| everything || !pending.op.is_data());
    }

    /// Synchronises the file according to the durability.
    fn sync_file(&mut self, vol: usize, id: NodeId, durability: Durability) {
        self.stats.file_syncs += 1;
        let rules = self.profile.rules();
        if durability == Durability::Data && !rules.data_sync_durable {
            return;
        }
        if rules.flush_commits_metadata {
            self.commit_metadata(vol);
        }
        let full = durability == Durability::Full;
        self.make_durable(vol, |pending| match &pending.op {
            Op::Meta { id: target, .. } => full && *target == id,
            op => op.data_node() == Some(id),
        });
    }

    /// Synchronises the directory.
    fn sync_dir(&mut self, vol: usize, dir: NodeId) {
        self.stats.dir_syncs += 1;
        if self.profile.rules().flush_commits_metadata {
            self.commit_metadata(vol);
            return;
        }
        if let Some(volume) = self.volumes.get_mut(vol) {
            for pending in &mut volume.pending {
                pending.unsynced_dirs.retain(|unsynced| *unsynced != dir);
            }
        }
        self.make_durable(vol, |pending| match &pending.op {
            Op::Meta { id, .. } => *id == dir,
            op => !op.is_data() && pending.unsynced_dirs.is_empty(),
        });
    }

    /// Simulates a crash and returns its summary.
    fn crash(&mut self) -> CrashSummary {
        let seed = self.seed ^ (self.stats.crashes + 1).wrapping_mul(SEED_STRIDE);
        let mut rng = SplitMix64::new(seed);
        let rules = self.profile.rules();
        let mut summary = CrashSummary {
            seed,
            pending: 0,
            applied: 0,
            torn: 0,
        };
        for volume in &mut self.volumes {
            let mut image = std::mem::replace(&mut volume.durable, Image::new(CLOCK_START_NS));
            let selection = select(&volume.pending, rules, &mut rng);
            summary.pending += volume.pending.len() as u64;
            for (pending, choice) in volume.pending.iter().zip(selection) {
                if let Choice::Apply(torn) = choice {
                    summary.applied += 1;
                    summary.torn += u64::from(torn.is_some());
                    image.apply(pending, &volume.inits, torn);
                }
            }
            image.collect_garbage();
            volume.live = image.clone();
            volume.durable = image;
            volume.pending.clear();
            volume.inits.clear();
        }
        self.stats.crashes += 1;
        self.generation += 1;
        self.halted = false;
        self.crash_at = None;
        self.failpoints = None;
        self.locks.clear();
        summary
    }
}

#[derive(Clone, Copy, Debug)]
enum Choice {
    Skip,
    Apply(Option<usize>),
}

/// Returns the length that survives of a torn write.
fn torn_length(op: &Op, sector: Option<u64>, rng: &mut SplitMix64) -> Option<usize> {
    let (Op::Write { data, .. }, Some(sector)) = (op, sector) else {
        return None;
    };
    if data.is_empty() || !rng.chance(TORN_PER_MILLION) {
        return None;
    }
    let prefix = rng.below(data.len() as u64);
    usize::try_from(prefix - prefix % sector).ok()
}

/// Selects the pending operations that survive a crash.
fn select(pending: &[Pending], rules: ProfileRules, rng: &mut SplitMix64) -> Vec<Choice> {
    let keep = u32::try_from(rng.below(PER_MILLION + 1)).unwrap_or(u32::MAX);
    match rules.order {
        Order::Unordered => pending
            .iter()
            .map(|item| {
                if rng.chance(keep) {
                    Choice::Apply(torn_length(&item.op, rules.torn_sector, rng))
                } else {
                    Choice::Skip
                }
            })
            .collect(),
        Order::Global => {
            let cut = rng.below(pending.len() as u64 + 1);
            (0..pending.len() as u64)
                .map(|index| {
                    if index < cut {
                        Choice::Apply(None)
                    } else {
                        Choice::Skip
                    }
                })
                .collect()
        }
        Order::MetadataPrefix => select_prefix(pending, rules, keep, rng),
    }
}

/// Metadata survives as a prefix of its log; file data survives
/// independently, except that data written before the last committed
/// metadata operation is durable when the profile flushes it with commits.
fn select_prefix(
    pending: &[Pending],
    rules: ProfileRules,
    keep: u32,
    rng: &mut SplitMix64,
) -> Vec<Choice> {
    let metadata = pending.iter().filter(|item| !item.op.is_data()).count() as u64;
    let cut = rng.below(metadata + 1);
    let boundary = cut
        .checked_sub(1)
        .and_then(|last| usize::try_from(last).ok())
        .and_then(|last| pending.iter().filter(|item| !item.op.is_data()).nth(last))
        .map_or(0, |item| item.seq);
    let mut seen = 0;
    pending
        .iter()
        .map(|item| {
            if !item.op.is_data() {
                seen += 1;
                return if seen <= cut {
                    Choice::Apply(None)
                } else {
                    Choice::Skip
                };
            }
            if rules.data_with_commit && item.seq < boundary {
                return Choice::Apply(None);
            }
            if rng.chance(keep) {
                Choice::Apply(torn_length(&item.op, rules.torn_sector, rng))
            } else {
                Choice::Skip
            }
        })
        .collect()
}

mod filesystem;
#[cfg(test)]
use self::filesystem::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
