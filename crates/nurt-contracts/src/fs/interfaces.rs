// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::fs::interfaces
// Responsibility:   Errors, handles and the interfaces of the file system, of the providers and of the registry access.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Process holding a file open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Holder {
    /// Process id.
    pub pid: u32,
    /// Process name.
    pub name: String,
}

/// Classified file system error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FsErrorKind {
    /// Entry does not exist.
    NotFound,
    /// Access denied by permissions.
    PermissionDenied,
    /// Operation requires a privilege the account lacks.
    Privilege,
    /// Destination exists.
    Exists,
    /// Entry is in use (Windows sharing violation, busy mount).
    InUse,
    /// No space left on the volume.
    NoSpace,
    /// Account quota exceeded.
    QuotaExceeded,
    /// Source and destination are on different volumes or layers.
    CrossDevice,
    /// Operation not supported by the file system or system version.
    Unsupported,
    /// The entry changed since it was read.
    Stale,
    /// Read-only file system.
    ReadOnly,
    /// Path is invalid for this system.
    InvalidPath,
    /// A directory was expected.
    NotADirectory,
    /// A non-directory was expected.
    IsADirectory,
    /// Directory not empty.
    NotEmpty,
    /// Name or path too long.
    NameTooLong,
    /// Too many levels of symbolic links.
    Loop,
    /// Interrupted; may be retried.
    Interrupted,
    /// Any other input/output error.
    Io,
}

impl FsErrorKind {
    /// Stable identifier of the language error code for this kind, as
    /// returned by [`ErrorCode::as_str`](crate::error::ErrorCode::as_str).
    ///
    /// Kinds without a code of their own map to `E_IO`; the kind itself is
    /// kept in the error details so that callers can distinguish them.
    pub fn code_id(self) -> &'static str {
        match self {
            Self::NotFound => "E_NOT_FOUND",
            Self::PermissionDenied | Self::ReadOnly => "E_PERMISSION",
            Self::Privilege => "E_PRIVILEGE",
            Self::Exists => "E_EXISTS",
            Self::InUse => "E_IN_USE",
            Self::NoSpace | Self::QuotaExceeded => "E_NO_SPACE",
            Self::Stale => "E_STALE",
            Self::CrossDevice
            | Self::Unsupported
            | Self::InvalidPath
            | Self::NotADirectory
            | Self::IsADirectory
            | Self::NotEmpty
            | Self::NameTooLong
            | Self::Loop
            | Self::Interrupted
            | Self::Io => "E_IO",
        }
    }

    /// Stable snake-case name of the kind, used in error details.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::PermissionDenied => "permission_denied",
            Self::Privilege => "privilege",
            Self::Exists => "exists",
            Self::InUse => "in_use",
            Self::NoSpace => "no_space",
            Self::QuotaExceeded => "quota_exceeded",
            Self::CrossDevice => "cross_device",
            Self::Unsupported => "unsupported",
            Self::Stale => "stale",
            Self::ReadOnly => "read_only",
            Self::InvalidPath => "invalid_path",
            Self::NotADirectory => "not_a_directory",
            Self::IsADirectory => "is_a_directory",
            Self::NotEmpty => "not_empty",
            Self::NameTooLong => "name_too_long",
            Self::Loop => "loop",
            Self::Interrupted => "interrupted",
            Self::Io => "io",
        }
    }
}

/// File system error with context.
///
/// Converted to the language error ([`Error`](crate::error::Error)) with the
/// code given by [`FsErrorKind::code_id`]; `kind`, `op`, `path`, `os_error`
/// and `holders` become error details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FsError {
    /// Classification.
    pub kind: FsErrorKind,
    /// Name of the failing operation (for example `rename`, `exchange`).
    pub op: String,
    /// Path concerned.
    pub path: Option<PathBuf>,
    /// Raw operating system error code.
    pub os_code: Option<i32>,
    /// Processes holding the entry, for [`FsErrorKind::InUse`].
    pub holders: Vec<Holder>,
}

impl FsError {
    /// Creates an error without an operating system code.
    pub fn new(kind: FsErrorKind, op: &str, path: Option<&Path>) -> Self {
        Self {
            kind,
            op: op.to_owned(),
            path: path.map(Path::to_path_buf),
            os_code: None,
            holders: Vec::new(),
        }
    }

    /// Stable identifier of the language error code, as given by
    /// [`FsErrorKind::code_id`].
    pub fn code_id(&self) -> &'static str {
        self.kind.code_id()
    }
}

impl fmt::Display for FsError {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} ({}) in {}",
            self.code_id(),
            self.kind.as_str(),
            self.op
        )?;
        if let Some(path) = &self.path {
            write!(f, ": {}", path.display())?;
        }
        Ok(())
    }
}

impl std::error::Error for FsError {}

/// Durability level of a flush.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Durability {
    /// Data and the metadata needed to read it (`fdatasync`).
    Data,
    /// Data and all metadata; on macOS `F_FULLFSYNC`, on Windows
    /// `FlushFileBuffers`.
    Full,
}

/// Rename mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RenameMode {
    /// Replace an existing destination atomically.
    Replace,
    /// Fail with [`FsErrorKind::Exists`] when the destination exists.
    NoReplace,
}

/// Kind of link to create.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// Symbolic link to a file.
    SymlinkFile,
    /// Symbolic link to a directory.
    SymlinkDirectory,
    /// Windows junction.
    Junction,
}

/// Statistics of a recursive removal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemoveStats {
    /// Files removed.
    pub files: u64,
    /// Directories removed.
    pub directories: u64,
    /// Logical bytes removed.
    pub bytes: u64,
}

/// Open file for reading.
pub trait ReadHandle: io::Read + io::Seek + Send + Sync {
    /// Metadata of the open file.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Io`] when the handle cannot be queried.
    fn meta(&self) -> FsResult<FileMeta>;

    /// Whole content mapped in memory, when the back end provides a mapping.
    ///
    /// The default returns `None`; callers then read through [`io::Read`].
    fn as_bytes(&self) -> Option<&[u8]> {
        None
    }
}

/// Open file for writing, created by [`FsWrite::create_temp_in`],
/// [`FsWrite::open_in_place`] or
/// [`MutationTx::stage`](crate::log::MutationTx::stage).
pub trait WriteHandle: io::Write + io::Seek + Send + Sync {
    /// Path of the file.
    fn path(&self) -> &AbsPath;

    /// Flushes to stable storage.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Io`] or [`FsErrorKind::NoSpace`].
    fn sync(&mut self, durability: Durability) -> FsResult<()>;

    /// Sets the file length.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Io`] or [`FsErrorKind::NoSpace`].
    fn set_length(&mut self, length: u64) -> FsResult<()>;

    /// Applies metadata through the open handle (`fchown`, `fchmod`,
    /// `fsetxattr`, security descriptor) and reports what could not be
    /// applied.
    ///
    /// # Errors
    ///
    /// Fails with an [`FsError`] when the handle itself fails; elements that
    /// are refused individually are listed in the report instead.
    fn apply_meta(&mut self, meta: &ExtendedMeta) -> FsResult<MetaTransferReport>;
}

/// Advisory exclusive lock (`flock`, `LockFileEx`); released on drop.
pub trait FileLock: Send + Sync {
    /// Path of the lock file.
    fn path(&self) -> &AbsPath;
}

/// Proof that a mutation transaction is active.
///
/// Every [`FsWrite`] and [`ProviderWrite`] method requires a scope. Only
/// log and space implementations create scopes; other crates are denied
/// the constructor by the workspace lint configuration. In test builds the
/// auditing file system wrapper verifies that the operation of the scope is
/// in progress and panics otherwise, which detects mutations made outside a
/// transaction.
///
/// A scope is a capability, not data: it is neither cloneable nor
/// serializable.
#[derive(Debug)]
pub struct TxScope {
    op: OpId,
    purpose: ScopePurpose,
}

/// Why a scope exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScopePurpose {
    /// Preserving and applying a user operation.
    Operation,
    /// Recovery after a crash.
    Recovery,
    /// Reclaiming expired entries.
    Reclaim,
    /// Maintaining the log directory itself.
    Maintenance,
}

impl TxScope {
    /// Creates a scope. Reserved for log and space implementations.
    pub fn new_for_log(op: OpId, purpose: ScopePurpose) -> Self {
        Self { op, purpose }
    }

    /// Operation the scope belongs to.
    pub fn op(&self) -> OpId {
        self.op
    }

    /// Purpose of the scope.
    pub fn purpose(&self) -> ScopePurpose {
        self.purpose
    }
}

/// Read-only file system interface available to all command implementations.
///
/// Every method takes absolute paths and never changes the file system.
/// Implementations are platform back ends and virtual file systems for tests.
///
/// Every method reports failures as [`FsError`]. The kind for each failure
/// condition is the same on all systems: a missing entry or missing parent is
/// [`FsErrorKind::NotFound`], a file used as a directory component is
/// [`FsErrorKind::NotADirectory`], a refused access is
/// [`FsErrorKind::PermissionDenied`], and a sharing violation is
/// [`FsErrorKind::InUse`] with `holders` filled when known.
pub trait Fs: Send + Sync {
    /// Metadata of an entry.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`], [`FsErrorKind::NotADirectory`],
    /// [`FsErrorKind::PermissionDenied`], [`FsErrorKind::Loop`] (with
    /// [`Follow::Follow`]) or [`FsErrorKind::Io`].
    fn metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<FileMeta>;

    /// Kind and device numbers of a special entry (named pipe or device
    /// node), or `None` for any other entry and for a volume that does not
    /// report them.
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::metadata`].
    fn special_node(&self, path: &AbsPath) -> FsResult<Option<SpecialNode>> {
        let _ = path;
        Ok(None)
    }

    /// Complete metadata for exact restoration (extended attributes, ACL,
    /// flags, alternate streams, link target).
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::metadata`]; elements unsupported by the volume are
    /// returned empty, not as errors.
    fn extended_metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<ExtendedMeta>;

    /// Opens a file for reading, following symbolic links.
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::metadata`], with [`FsErrorKind::IsADirectory`] for a
    /// directory, with [`FsErrorKind::Unsupported`] for a special file (a
    /// device, FIFO or socket), which is refused without waiting for a
    /// writer, and with [`FsErrorKind::InUse`] for a file locked against
    /// reading.
    fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>>;

    /// Opens an alternate data stream for reading.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Unsupported`] outside Windows or on volumes
    /// without streams, and with [`FsErrorKind::NotFound`] for a missing
    /// stream.
    fn open_stream_read(&self, path: &AbsPath, stream: &str) -> FsResult<Box<dyn ReadHandle>>;

    /// Lists a directory without recursion.
    ///
    /// The order is unspecified for platform back ends (callers sort); test
    /// implementations return entries in byte order of their names. The
    /// entries `.` and `..` are never returned.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`], [`FsErrorKind::NotADirectory`]
    /// or [`FsErrorKind::PermissionDenied`]; errors of individual entries are
    /// yielded by the iterator.
    fn read_dir<'a>(
        &'a self,
        path: &AbsPath,
    ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>>;

    /// Target of a symbolic link or junction, as stored in the link.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`], and with
    /// [`FsErrorKind::InvalidPath`] when the entry is not a link.
    fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf>;

    /// Real path: links resolved and every component in the spelling stored
    /// by the file system (used to report case aliases and followed links).
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::metadata`] with [`Follow::Follow`].
    fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath>;

    /// SHA-256 of file content.
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::open_read`].
    fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash>;

    /// Volume that contains `path`. The path itself need not exist; the
    /// nearest existing ancestor decides.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] only when no ancestor exists, and
    /// with [`FsErrorKind::Io`].
    fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo>;

    /// Space figures of a volume.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] for an unknown volume, and with
    /// [`FsErrorKind::Io`].
    fn space(&self, volume: &VolumeId) -> FsResult<SpaceInfo>;

    /// Identity key of a path on its volume.
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::volume`].
    fn path_key(&self, path: &AbsPath) -> FsResult<PathKey>;

    /// Processes holding the entry open; empty when unknown.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`]; an unsupported query yields an
    /// empty list, not an error.
    fn holders(&self, path: &AbsPath) -> FsResult<Vec<Holder>>;

    /// Whether the account may create entries in `dir`.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] or [`FsErrorKind::NotADirectory`].
    fn can_write_dir(&self, dir: &AbsPath) -> FsResult<bool>;

    /// Numeric user that owns what this file system writes in the log
    /// and in the state directory: the effective user of the process, or the
    /// account whose log a process of the administrator keeps. The log
    /// refuses a log directory or a state directory of another user, so
    /// that a process of the administrator never writes files of its own into
    /// the log of an account. `None` where ownership is not compared
    /// (Windows, file systems of tests).
    fn log_owner(&self) -> Option<u32> {
        None
    }

    /// Entity tag of an entry, without content hash.
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::metadata`].
    fn etag(&self, path: &AbsPath, follow: Follow) -> FsResult<Etag> {
        self.metadata(path, follow).map(|meta| meta.etag())
    }

    /// Whether two paths are on the same volume and under the same mount
    /// point. Two mount points of one file system (a bind mount) are not the
    /// same volume here: the system refuses a rename between them as a move
    /// across devices.
    ///
    /// # Errors
    ///
    /// Fails as [`Fs::volume`].
    fn same_volume(&self, a: &AbsPath, b: &AbsPath) -> FsResult<bool> {
        let (first, second) = (self.volume(a)?, self.volume(b)?);
        Ok(first.id == second.id && first.mount == second.mount)
    }
}

/// Mutating file system interface.
///
/// Implemented by platform back ends and by test wrappers (fault injection,
/// crash simulation, mutation audit). Held only by log and space
/// implementations; command implementations change data through
/// [`MutationTx`](crate::log::MutationTx).
///
/// A method documented as atomic leaves, after a crash, either the previous
/// or the new state of the names it changes, never a mixture. Other methods
/// rely on the log protocol for recovery.
pub trait FsWrite: Fs {
    /// Creates a new file with a unique name derived from `name_hint` in `dir`
    /// (`O_EXCL`, `CREATE_NEW`).
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] for a missing directory, with
    /// [`FsErrorKind::PermissionDenied`] or with [`FsErrorKind::NoSpace`].
    fn create_temp_in(
        &self,
        scope: &TxScope,
        dir: &AbsPath,
        name_hint: &str,
    ) -> FsResult<Box<dyn WriteHandle>>;

    /// Creates a file at exactly `path`, failing when it exists (used for
    /// lock files whose names other programs expect, such as `index.lock`).
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Exists`] when the file exists, and as
    /// [`FsWrite::create_temp_in`] otherwise.
    fn create_new(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>>;

    /// Opens an existing file for in-place writing (used when a file has more
    /// than one hard link, so that every name sees the new content).
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`], [`FsErrorKind::PermissionDenied`]
    /// or [`FsErrorKind::InUse`], and with [`FsErrorKind::Loop`] when `path`
    /// is a symbolic link: the link is not followed. `truncate` refuses a link
    /// the same way.
    fn open_in_place(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>>;

    /// Opens an alternate data stream for writing.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Unsupported`] outside Windows.
    fn open_stream_write(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        stream: &str,
    ) -> FsResult<Box<dyn WriteHandle>>;

    /// Renames within one volume; atomic.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::CrossDevice`] across volumes or overlay
    /// layers, with [`FsErrorKind::Exists`] for [`RenameMode::NoReplace`],
    /// with [`FsErrorKind::InvalidPath`] for a directory moved into its own
    /// subtree and with [`FsErrorKind::InUse`].
    fn rename(
        &self,
        scope: &TxScope,
        from: &AbsPath,
        to: &AbsPath,
        mode: RenameMode,
    ) -> FsResult<()>;

    /// Atomically exchanges two names (`renameat2(RENAME_EXCHANGE)`,
    /// `renamex_np(RENAME_SWAP)`).
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Unsupported`] when the volume cannot
    /// exchange names.
    fn exchange(&self, scope: &TxScope, a: &AbsPath, b: &AbsPath) -> FsResult<()>;

    /// Replaces `target` by `replacement`, keeping the old file under
    /// `backup` (`ReplaceFileW`); atomic for `target`.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Unsupported`] outside Windows.
    fn replace_with_backup(
        &self,
        scope: &TxScope,
        target: &AbsPath,
        replacement: &AbsPath,
        backup: &AbsPath,
    ) -> FsResult<()>;

    /// Creates a hard link `new` to `existing`.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Unsupported`], [`FsErrorKind::CrossDevice`]
    /// or [`FsErrorKind::Exists`].
    fn hard_link(&self, scope: &TxScope, existing: &AbsPath, new: &AbsPath) -> FsResult<()>;

    /// Clones `src` to the new file `dst`, sharing blocks.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Unsupported`] when the volume cannot clone,
    /// and with [`FsErrorKind::Exists`] when `dst` exists.
    fn clone_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<()>;

    /// Copies bytes of `src` to the new file `dst`, including alternate data
    /// streams, and returns the number of copied bytes.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NoSpace`], and with [`FsErrorKind::Exists`]
    /// when `dst` exists.
    fn copy_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64>;

    /// Removes a non-directory entry (a link is removed, not followed).
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`], [`FsErrorKind::IsADirectory`] or
    /// [`FsErrorKind::InUse`].
    fn remove_file(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()>;

    /// Removes an empty directory.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotEmpty`] or [`FsErrorKind::NotADirectory`].
    fn remove_dir(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()>;

    /// Removes a tree bottom-up with up to `parallelism` workers, never
    /// descending into symbolic links, junctions or other reparse points.
    ///
    /// # Errors
    ///
    /// Fails with the first error encountered; entries removed before it stay
    /// removed.
    fn remove_tree(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        parallelism: usize,
    ) -> FsResult<RemoveStats>;

    /// Creates a directory with the given permission bits.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Exists`], and with [`FsErrorKind::NotFound`]
    /// for a missing parent.
    fn create_dir(&self, scope: &TxScope, path: &AbsPath, mode: u32) -> FsResult<()>;

    /// Creates a named pipe or a device node. With `mode` the permission bits
    /// are set exactly, without following a symbolic link; without it the
    /// umask of the process applies to the default `0666`.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Exists`], with [`FsErrorKind::NotFound`] for
    /// a missing parent, with [`FsErrorKind::Privilege`] or
    /// [`FsErrorKind::PermissionDenied`] for a device node without the
    /// privilege, and with [`FsErrorKind::Unsupported`] on a volume or a
    /// system without such entries (the default).
    fn create_node(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        node: SpecialNode,
        mode: Option<u32>,
    ) -> FsResult<()> {
        let _ = (scope, node, mode);
        Err(FsError::new(
            FsErrorKind::Unsupported,
            "create_node",
            Some(path.as_path()),
        ))
    }

    /// Creates a symbolic link or junction at `link` pointing to `target`.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Exists`], and with [`FsErrorKind::Privilege`]
    /// on Windows without the symbolic link privilege.
    fn create_link(
        &self,
        scope: &TxScope,
        target: &Path,
        link: &AbsPath,
        kind: LinkKind,
    ) -> FsResult<()>;

    /// Changes metadata of an entry.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::PermissionDenied`], [`FsErrorKind::Privilege`]
    /// or, for elements the volume lacks, [`FsErrorKind::Unsupported`].
    fn set_meta(&self, scope: &TxScope, path: &AbsPath, change: &MetaChange) -> FsResult<()>;

    /// Restores complete metadata of an entry and reports what could not be
    /// restored.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`]; elements refused individually are
    /// listed in the report instead.
    fn restore_meta(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        meta: &ExtendedMeta,
    ) -> FsResult<MetaTransferReport>;

    /// Changes the length of a file.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] or [`FsErrorKind::NoSpace`].
    fn truncate(&self, scope: &TxScope, path: &AbsPath, length: u64) -> FsResult<()>;

    /// Flushes a directory so that renames and creations in it are durable.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Io`].
    fn sync_dir(&self, scope: &TxScope, dir: &AbsPath) -> FsResult<()>;

    /// Flushes the content of `files` and then the directories `dirs`, so
    /// that every listed file holds its content durably and every rename or
    /// creation in the listed directories is durable.
    ///
    /// The default implementation flushes each file through a write handle,
    /// then each directory with [`FsWrite::sync_dir`]; a file that cannot be
    /// opened for writing (read-only permission bits) is flushed through its
    /// directory. A backend that can flush many entries at once, such as a
    /// whole-volume flush, overrides it for long lists. The durability
    /// guarantee is the same, only the number of flushes differs.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] when a listed directory does not
    /// exist, and, when entries are flushed one by one, when a listed file does
    /// not exist; with [`FsErrorKind::Io`] or [`FsErrorKind::NoSpace`] when a
    /// flush fails.
    fn sync_paths(&self, scope: &TxScope, files: &[AbsPath], dirs: &[AbsPath]) -> FsResult<()> {
        for file in files {
            match self.open_in_place(scope, file) {
                Ok(mut handle) => handle.sync(Durability::Full)?,
                Err(error) if error.kind == FsErrorKind::PermissionDenied => {
                    if let Some(parent) = file.parent() {
                        self.sync_dir(scope, &parent)?;
                    }
                }
                Err(error) => return Err(error),
            }
        }
        for dir in dirs {
            self.sync_dir(scope, dir)?;
        }
        Ok(())
    }

    /// Takes an exclusive advisory lock on `path`, creating the file when
    /// needed, and waits no longer than `timeout`.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::InUse`] when the lock is not obtained in
    /// time.
    fn lock_exclusive(&self, path: &AbsPath, timeout: Duration) -> FsResult<Box<dyn FileLock>>;

    /// As [`FsWrite::lock_exclusive`], for a caller that takes a busy lock as
    /// an answer and does not report it: the error of a lock that is not
    /// obtained in time carries no list of the processes that hold the file.
    /// Finding them reads the descriptors of every process of the machine, a
    /// cost that grows with the number of processes and that such a caller
    /// would discard. The default implementation is
    /// [`FsWrite::lock_exclusive`].
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::InUse`] when the lock is not obtained in
    /// time.
    fn lock_exclusive_without_holders(
        &self,
        path: &AbsPath,
        timeout: Duration,
    ) -> FsResult<Box<dyn FileLock>> {
        self.lock_exclusive(path, timeout)
    }

    /// Sets hidden, system and not-content-indexed attributes on Windows and
    /// equivalent markers elsewhere; used for the log directory.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`].
    fn mark_hidden(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()>;
}

/// Scheme of a provider, without the trailing colon (`registry`, `env`,
/// `archive`).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct ProviderScheme(pub String);

/// Key inside a provider: a path of segments and an optional value name (for
/// the registry: hive, keys and value name).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct ProviderKey {
    /// Scheme of the provider.
    pub scheme: ProviderScheme,
    /// Key segments from the root.
    pub segments: Vec<String>,
    /// Value name inside the key; `None` addresses the key itself.
    pub value: Option<String>,
}

/// Typed value stored by a provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ProviderValue {
    /// Text value (`REG_SZ`, environment variable).
    Text(String),
    /// Text with unexpanded references (`REG_EXPAND_SZ`).
    ExpandableText(String),
    /// List of texts (`REG_MULTI_SZ`).
    TextList(Vec<String>),
    /// Unsigned 32-bit number (`REG_DWORD`).
    U32(u32),
    /// Unsigned 64-bit number (`REG_QWORD`).
    U64(u64),
    /// Raw bytes (`REG_BINARY` and other types) with the platform type code.
    Binary {
        /// Platform type code.
        raw_type: u32,
        /// Bytes.
        bytes: Vec<u8>,
    },
}

/// Preserved state of a key or value, sufficient for exact restoration
/// (including absence).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProviderSnapshot {
    /// Key the snapshot was taken of.
    pub key: ProviderKey,
    /// Whether the key or value existed.
    pub existed: bool,
    /// Value, when a value was addressed and existed.
    pub value: Option<ProviderValue>,
    /// Complete subtree in a provider-defined serialized form, when a key was
    /// addressed (values, subkeys, security descriptor).
    pub subtree: Option<Vec<u8>>,
}

/// Capabilities of a provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProviderCaps {
    /// Values can be changed.
    pub writable: bool,
    /// Keys form a hierarchy.
    pub hierarchical: bool,
    /// Changes persist beyond the current process.
    pub persistent: bool,
}

/// One child returned by [`Provider::list`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProviderChild {
    /// Full key of the child.
    pub key: ProviderKey,
    /// True for a key (container), false for a value.
    pub is_key: bool,
}

/// Read interface of a provider of path-like resources.
///
/// Errors use [`FsError`] with the same kinds as files:
/// [`FsErrorKind::NotFound`] for a missing key and
/// [`FsErrorKind::PermissionDenied`] for a refused access.
pub trait Provider: Send + Sync {
    /// Scheme handled by this provider.
    fn scheme(&self) -> ProviderScheme;

    /// Capabilities.
    fn caps(&self) -> ProviderCaps;

    /// Reads a value; `None` when it does not exist.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::PermissionDenied`] or [`FsErrorKind::Io`].
    fn get(&self, key: &ProviderKey) -> FsResult<Option<ProviderValue>>;

    /// Lists children of a key.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] for a missing key.
    fn list(&self, key: &ProviderKey) -> FsResult<Vec<ProviderChild>>;

    /// Takes a snapshot of a key or value for preservation.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::PermissionDenied`] or [`FsErrorKind::Io`]; a
    /// missing key yields a snapshot with `existed: false`, not an error.
    fn snapshot(&self, key: &ProviderKey) -> FsResult<ProviderSnapshot>;
}

/// Write interface of a provider, used only by log implementations.
pub trait ProviderWrite: Provider {
    /// Sets a value, creating missing keys.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::PermissionDenied`] or
    /// [`FsErrorKind::Privilege`].
    fn set(&self, scope: &TxScope, key: &ProviderKey, value: &ProviderValue) -> FsResult<()>;

    /// Removes a value, or a key with its subtree.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::NotFound`] or
    /// [`FsErrorKind::PermissionDenied`].
    fn remove(&self, scope: &TxScope, key: &ProviderKey) -> FsResult<()>;

    /// Restores the exact state captured by a snapshot, including absence.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::PermissionDenied`] or [`FsErrorKind::Io`].
    fn restore(&self, scope: &TxScope, snapshot: &ProviderSnapshot) -> FsResult<()>;

    /// Copies a key with its subtree, or a value, to `to`, creating the
    /// missing keys above it. A provider that cannot copy keeps the default,
    /// which fails.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::Unsupported`] by default; providers fail
    /// with [`FsErrorKind::NotFound`] for a missing source and
    /// [`FsErrorKind::Exists`] for an existing destination.
    fn duplicate(&self, scope: &TxScope, from: &ProviderKey, to: &ProviderKey) -> FsResult<()> {
        let _ = (scope, from, to);
        Err(FsError::new(FsErrorKind::Unsupported, "copy", None))
    }
}

/// Kind of a registry address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryKind {
    /// A key, which holds subkeys and values.
    Key,
    /// A value of a key; the default value has the empty name.
    Value,
}

/// Key or value of the registry, as the provider key the log declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryTarget {
    /// Address in the form of the provider: the root key and the keys in
    /// `segments`, the name of the value in `value`.
    pub key: ProviderKey,
    /// Whether the address names a key or a value.
    pub kind: RegistryKind,
}

/// Kind of a node found by [`RegistryAccess::walk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryNodeKind {
    /// A key.
    Key,
    /// A symbolic link key, which is reported but not entered.
    Link,
    /// A value.
    Value,
}

/// Key or value below a walked key.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistryNode {
    /// The `entry` record of a key or the `registry_value` record of a value.
    pub record: crate::value::Record,
    /// Kind of the node.
    pub kind: RegistryNodeKind,
    /// Name of the key or value; empty for the default value.
    pub name: String,
    /// Path below the walked key, with `/` between the segments.
    pub relative: String,
}

/// Read access to the Windows registry for the file commands, which address
/// it with `registry:` paths.
///
/// The host registers an implementation in the extensions of the execution
/// context; where none is registered the registry does not exist and the
/// commands reject `registry:` paths with `E_OS_ONLY`. Changes are not made
/// here: the commands declare them to the log as targets of a provider
/// key, and the log writes them through [`ProviderWrite`].
///
/// # Errors
///
/// Every method fails with `E_INVALID_VALUE` for a path that does not parse
/// and with the code of the [`FsErrorKind`] of the failure otherwise.
pub trait RegistryAccess: Send + Sync {
    /// The `registry_value` record of the value a path names.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` (kind `is_a_directory`) when the path names a key
    /// and with `E_NOT_FOUND` when it names nothing.
    fn read_value(&self, path: &str) -> crate::error::Result<crate::value::Record>;

    /// Description of a key (an `entry` record) or of a value (a
    /// `registry_value` record); `None` when the path names nothing.
    ///
    /// # Errors
    ///
    /// Fails with the errors of the registry other than `E_NOT_FOUND`.
    fn describe(&self, path: &str) -> crate::error::Result<Option<crate::value::Record>>;

    /// Keys and values below a key, depth first, down to `max_depth`
    /// levels, or without a limit for `None`; symbolic link keys are
    /// reported and not entered.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` for a missing key and `E_IO` (kind
    /// `not_a_directory`) when the path names a value.
    fn walk(&self, path: &str, max_depth: Option<u32>) -> crate::error::Result<Vec<RegistryNode>>;

    /// The key or value a path names, which must exist.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` when the path names nothing.
    fn locate(&self, path: &str) -> crate::error::Result<RegistryTarget>;

    /// The address a path names read as `kind`, whether or not it exists.
    ///
    /// # Errors
    ///
    /// Fails with `E_INVALID_VALUE` when the path cannot name that kind, for
    /// example a value at the root key.
    fn address(&self, path: &str, kind: RegistryKind) -> crate::error::Result<RegistryTarget>;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
