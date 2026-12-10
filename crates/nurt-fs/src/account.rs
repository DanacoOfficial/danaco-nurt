// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-fs::account
// Responsibility:   File system of a process that runs with elevated rights and keeps the log of an ordinary account (Unix systems).
// Dependencies:     account_secure, nurt_contracts, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File system of a process that runs with elevated rights and keeps the
//! log of an ordinary account (Unix systems).
//!
//! The elevated process changes targets with the rights of the administrator
//! and writes the log of the account that asked for the change. The
//! log belongs to the account: every file and directory below it must be
//! created with the user and the group of the account, and the elevated
//! process must not follow a link that the account placed there with more
//! rights than the account has. Windows needs none of this: the backend `self`
//! runs as the same account.
//!
//! [`AccountFs`] works in one of two modes.
//!
//! - **File system identity** (Linux, the default there). A call that concerns
//!   a path of the account (the directories of the log `.nurt`,
//!   `.nurt.trash`, `nurt.log` and `nurt.trash`, and the
//!   state directory of the account) runs with the file system user and group
//!   (`fsuid`, `fsgid`) of the calling thread set to the account, so the
//!   kernel checks every component of the path, a link included, with the
//!   permissions of the account and creates files that the account owns.
//! - **Descriptors** (every other Unix system such as macOS and `doas` or
//!   `sudo` there, and Linux through [`AccountFs::with_descriptors`]). There
//!   is no `fsuid`, so a file is created with
//!   `openat(O_CREAT | O_EXCL | O_NOFOLLOW)` and a directory with `mkdirat`,
//!   relative to the descriptor of its directory, which was opened without
//!   following links and checked to belong to the account; the new entry is
//!   given to the account with `fchown` and `fchmod` (`fchownat` with
//!   `AT_SYMLINK_NOFOLLOW` for a link) before anything is written. Calls that
//!   read, rename, link or remove use the same descriptor: the entry is opened
//!   (`openat` with `O_NOFOLLOW`), examined (`fstatat` with
//!   `AT_SYMLINK_NOFOLLOW`), listed, renamed (`renameat`), linked (`linkat`) or
//!   removed (`unlinkat`) relative to the descriptor of its checked directory,
//!   so a directory of the log that the account swaps for a link after the
//!   check cannot redirect the call. A call that has no form of this kind
//!   (`replace_with_backup`, `clone_file` between two paths of the account,
//!   the alternate streams, a change of the metadata of a link or a special
//!   file) is refused with [`FsErrorKind::Unsupported`] on a path of the
//!   account; the call never falls back to a path. The log copes with
//!   every refusal: it copies the bytes when a clone is refused, and no
//!   volume of Unix reports `replace_with_backup`, so the log never asks
//!   for it. `set_meta` and `restore_meta` of a file or a directory run on the
//!   descriptor of the entry (`fchown`, `fchmod`, `futimens`, `fsetxattr`),
//!   and `create_node` makes the node with `mknodat` relative to the
//!   descriptor of its directory. A link in the last component is never followed, so
//!   `metadata` reports the link itself whatever the [`Follow`] argument says.
//!   The extended metadata of an entry carries its extended attributes and the
//!   target of a link; flags and ACL are not read.
//!
//! In both modes a copy from a target into the log reads the target with
//! the rights of the process and writes the copy as the account, block by
//! block. Operations that would leave a file of the target in the log under
//! its old owner (hard link, clone) are not offered. A rename between a path
//! of the account and any other path ends with the error of a rename across
//! devices, as it would between two volumes, so that the log copies the
//! content instead of moving it.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rustix::fs::FileType;
use sha2::{Digest, Sha256};

use nurt_contracts::fs::{
    AbsPath, ContentHash, DirEntry, Durability, ExtendedMeta, FileKind, FileLock, FileMeta, Follow,
    Fs, FsError, FsErrorKind, FsResult, FsWrite, Holder, LinkKind, MetaChange, MetaTransferReport,
    PathKey, ReadHandle, RemoveStats, RenameMode, SpaceInfo, SpecialKind, SpecialNode, TxScope,
    VolumeId, VolumeInfo, WriteHandle, Xattr,
};

use crate::account_secure::{self, NodeKind, Owner, RenameHow};

/// User and group of an account, and the state directory of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountIdentity {
    /// Numeric user.
    pub uid: u32,
    /// Numeric group.
    pub gid: u32,
    /// State directory of the account.
    pub state_dir: AbsPath,
}

/// Switches the file system user and group of the calling thread and
/// restores them when it is dropped.
#[cfg(target_os = "linux")]
struct FsIdentity {
    previous: Option<(u32, u32)>,
}

#[cfg(target_os = "linux")]
impl FsIdentity {
    /// Switches the file system identity of the thread to the user and the group and returns the guard.
    fn enter(uid: u32, gid: u32) -> Self {
        // SAFETY: `setfsgid` and `setfsuid` take plain numbers, have no
        // memory effects and return the previous value.
        let old_gid = unsafe { libc::setfsgid(gid) };
        // SAFETY: as above.
        let old_uid = unsafe { libc::setfsuid(uid) };
        // The calls return the previous identifier as a signed integer; an
        // identifier above `i32::MAX` is returned as a negative number and
        // must be restored as the same bits, not as the superuser.
        Self {
            previous: Some((old_uid.cast_unsigned(), old_gid.cast_unsigned())),
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for FsIdentity {
    /// Restores the previous file system identity when the guard is dropped.
    fn drop(&mut self) {
        if let Some((uid, gid)) = self.previous.take() {
            // SAFETY: plain numbers, no memory effects.
            unsafe {
                libc::setfsuid(uid);
                libc::setfsgid(gid);
            }
        }
    }
}

/// Runs `f` with the file system identity of `identity` (Linux).
#[cfg(target_os = "linux")]
pub fn as_account<T>(identity: &AccountIdentity, f: impl FnOnce() -> T) -> T {
    let _guard = FsIdentity::enter(identity.uid, identity.gid);
    f()
}

impl AccountIdentity {
    /// Returns the owner that the account describes.
    fn owner(&self) -> Owner<'_> {
        Owner {
            uid: self.uid,
            gid: self.gid,
            state_dir: self.state_dir.as_path(),
        }
    }
}

/// Makes sure that the directories `names` exist directly below the state
/// directory of the account and belong to the account, with the permission
/// bits `0700`.
///
/// The state directory must exist, must not be a link and must belong to the
/// account; a missing directory is created and given to the account, an
/// existing one is checked without following a link.
///
/// # Errors
///
/// Fails with the error of the system call, for example `EPERM` for a
/// directory that another user owns.
pub fn ensure_state_dirs(identity: &AccountIdentity, names: &[&str]) -> std::io::Result<()> {
    let owner = identity.owner();
    let state = account_secure::open_dir(&owner, owner.state_dir)?;
    for name in names {
        account_secure::ensure_dir_in(&owner, &state, OsStr::new(name), 0o700)?;
    }
    Ok(())
}

/// Gives every entry below the state directory of the account that another
/// user owns (for example a file that the elevated process wrote as the
/// administrator) to the account, and returns how many entries were changed.
///
/// Links are given away and never followed, and a mount point is not entered.
///
/// # Errors
///
/// Fails when the state directory is not a directory of the account or when a
/// system call fails.
pub fn hand_over_state(identity: &AccountIdentity) -> std::io::Result<u64> {
    let owner = identity.owner();
    let state = account_secure::open_dir(&owner, owner.state_dir)?;
    account_secure::hand_over_tree(&owner, &state)
}

/// Whether `path` lies in the state directory of the account or in a log
/// directory.
fn is_account_path(identity: &AccountIdentity, path: &AbsPath) -> bool {
    path.starts_with(&identity.state_dir)
        || path
            .as_path()
            .components()
            .any(|part| account_secure::is_trash_name(part.as_os_str()))
}

/// Whether `info` describes a directory that only the administrator can
/// change: it belongs to the user `0` and neither its group nor the other
/// users may write in it.
fn kept_by_administrator(info: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    info.is_dir() && info.uid() == 0 && info.mode() & 0o022 == 0
}

/// Whether the elevated process may create the log directory of the
/// account in `dir`: the mount point of a volume, a directory of the
/// administrator and not a link.
///
/// The mount point of a system volume is such a directory. The account
/// cannot create its log there, so a change that the account asked the
/// administrator to make on that volume would otherwise leave no entry to
/// undo. A directory that other users can write (`/tmp`) is not accepted,
/// because its entries can be swapped by them, and a directory below the
/// mount point (`/etc`) is not accepted, because a log directory there
/// would be a foreign entry of a system directory. A volume whose mount
/// point holds the log of another account keeps the content of its
/// targets through the cascade of preservation instead.
fn administrator_dir(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(info) = std::fs::symlink_metadata(dir) else {
        return false;
    };
    let Ok(parent) = std::fs::metadata(dir.join("..")) else {
        return false;
    };
    let mount_point = parent.dev() != info.dev() || parent.ino() == info.ino();
    mount_point && kept_by_administrator(&info)
}

/// How the process becomes the account for the paths of the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// `fsuid` and `fsgid` of the thread (Linux).
    #[cfg(target_os = "linux")]
    FsIdentity,
    /// Descriptors of checked directories and `fchown` of every new entry.
    Descriptors,
}

/// The file system of the elevated process with the log of an account.
pub struct AccountFs {
    inner: Arc<dyn FsWrite>,
    identity: AccountIdentity,
    mode: Mode,
}

impl std::fmt::Debug for AccountFs {
    /// Formats the value for debug output.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountFs")
            .field("identity", &self.identity)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

/// Unique part of the name of a temporary file.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Longest hint of a temporary name, in bytes.
const TEMP_HINT_MAX: usize = 200;

/// Builds the name of a temporary file from the hint.
fn temp_name(hint: &str) -> String {
    let mut keep = hint.len().min(TEMP_HINT_MAX);
    while !hint.is_char_boundary(keep) {
        keep = keep.saturating_sub(1);
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    format!(
        "{}.{}-{}-{nanos}",
        hint.get(..keep).unwrap_or_default(),
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

impl AccountFs {
    /// Wraps `inner` for the account `identity`; on Linux the file system
    /// identity of the thread is used, elsewhere descriptors.
    #[must_use]
    pub fn new(inner: Arc<dyn FsWrite>, identity: AccountIdentity) -> Self {
        #[cfg(target_os = "linux")]
        let mode = Mode::FsIdentity;
        #[cfg(not(target_os = "linux"))]
        let mode = Mode::Descriptors;
        Self {
            inner,
            identity,
            mode,
        }
    }

    /// Uses descriptors of checked directories instead of the file system
    /// identity of the thread, as on systems that have no `fsuid`.
    #[must_use]
    pub fn with_descriptors(mut self) -> Self {
        self.mode = Mode::Descriptors;
        self
    }

    /// Returns whether the path belongs to the account.
    fn mine(&self, path: &AbsPath) -> bool {
        is_account_path(&self.identity, path)
    }

    /// Whether `path` is handled through descriptors.
    /// Wraps the handle of a file of the account so that metadata applied to
    /// it never gives the file to another user. A copy of a file of the
    /// administrator that lands in the log keeps its permission bits, times
    /// and attributes, but belongs to the account: the account reads the copy
    /// when it undoes the change, and nobody else can.
    fn kept_by_account(
        &self,
        path: &AbsPath,
        handle: Box<dyn WriteHandle>,
    ) -> Box<dyn WriteHandle> {
        #[cfg(target_os = "linux")]
        let by_identity = self.mode == Mode::FsIdentity;
        #[cfg(not(target_os = "linux"))]
        let by_identity = false;
        if by_identity && self.mine(path) {
            Box::new(AccountHandle {
                inner: handle,
                uid: self.identity.uid,
                gid: self.identity.gid,
            })
        } else {
            handle
        }
    }

    /// Returns whether the path is accessed through descriptors.
    fn secure(&self, path: &AbsPath) -> bool {
        self.mode == Mode::Descriptors && self.mine(path)
    }

    /// Returns the owner of the identity.
    fn owner(&self) -> Owner<'_> {
        Owner {
            uid: self.identity.uid,
            gid: self.identity.gid,
            state_dir: self.identity.state_dir.as_path(),
        }
    }

    /// Opens the directory `dir` of the account without following links.
    fn secure_dir(&self, op: &str, dir: &Path) -> FsResult<OwnedFd> {
        account_secure::open_dir(&self.owner(), dir).map_err(|error| io_error(&error, op, dir))
    }

    /// The directory of `path`, opened, and the name in it.
    fn parent_of(&self, op: &str, path: &AbsPath) -> FsResult<(OwnedFd, std::ffi::OsString)> {
        let (parent, name) = account_secure::split(path.as_path())
            .map_err(|error| io_error(&error, op, path.as_path()))?;
        Ok((self.secure_dir(op, parent)?, name.to_owned()))
    }

    /// Whether `path` is the log directory of the account directly below
    /// a directory of the administrator that is not a path of the account.
    fn log_below_administrator(&self, path: &AbsPath) -> bool {
        let Ok((parent, name)) = account_secure::split(path.as_path()) else {
            return false;
        };
        account_secure::is_trash_name(name)
            && !parent
                .components()
                .any(|part| account_secure::is_trash_name(part.as_os_str()))
            && !parent.starts_with(self.identity.state_dir.as_path())
            && administrator_dir(parent)
    }

    /// Creates the log directory `path` in a directory of the
    /// administrator with the rights of the process and gives it to the
    /// account before anything is written in it.
    ///
    /// The directory of `path` is opened first and examined through its
    /// descriptor, so the check and the creation concern the same directory.
    fn create_trash_root(&self, path: &AbsPath, mode: u32) -> FsResult<()> {
        let failed = |error: std::io::Error| io_error(&error, "create_dir", path.as_path());
        let (parent, name) = account_secure::split(path.as_path()).map_err(failed)?;
        let dir = account_secure::open_dir(&self.owner(), parent).map_err(failed)?;
        let info = File::from(dir.try_clone().map_err(failed)?)
            .metadata()
            .map_err(failed)?;
        if !kept_by_administrator(&info) {
            return Err(failed(std::io::Error::from_raw_os_error(libc::EACCES)));
        }
        account_secure::create_dir_in(&self.owner(), &dir, name, mode).map_err(failed)
    }

    /// Runs `f` as the account when `path` is the path of the account. In the
    /// descriptor mode a path of the account is never handed to a call by
    /// path: a call that reaches this function for such a path has no
    /// descriptor form and is refused.
    fn at<T>(&self, op: &str, path: &AbsPath, f: impl FnOnce() -> FsResult<T>) -> FsResult<T> {
        if !self.mine(path) {
            return f();
        }
        match self.mode {
            #[cfg(target_os = "linux")]
            Mode::FsIdentity => as_account(&self.identity, f),
            Mode::Descriptors => Err(Self::unsupported(op, path)),
        }
    }

    /// Creates a file of the account through its directory and returns the
    /// handle.
    fn create_secure(&self, op: &str, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        let (dir, name) = self.parent_of(op, path)?;
        let file = account_secure::create_file_in(&self.owner(), &dir, &name, 0o600)
            .map_err(|error| io_error(&error, op, path.as_path()))?;
        Ok(Box::new(FdWriter {
            file,
            path: path.clone(),
        }))
    }

    /// Builds the error that reports an unsupported operation on the path.
    fn unsupported(op: &str, path: &AbsPath) -> FsError {
        FsError::new(FsErrorKind::Unsupported, op, Some(path.as_path()))
    }

    /// Metadata of an entry of the account, the entry named in its checked
    /// directory.
    fn secure_metadata(&self, op: &str, path: &AbsPath) -> FsResult<FileMeta> {
        let (dir, name) = self.parent_of(op, path)?;
        entry_meta(&dir, &name, op, path.as_path())
    }

    /// Opens a file of the account for reading through its checked directory.
    fn secure_open_read(&self, op: &str, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
        let (dir, name) = self.parent_of(op, path)?;
        let file = account_secure::open_file_for_read(&dir, &name)
            .map_err(|error| io_error(&error, op, path.as_path()))?;
        match fd_meta(file.as_fd(), op, path.as_path())?.kind {
            FileKind::Directory => Err(FsError::new(
                FsErrorKind::IsADirectory,
                op,
                Some(path.as_path()),
            )),
            FileKind::Special => Err(Self::unsupported(op, path)),
            _ => Ok(Box::new(FdReader {
                file,
                path: path.clone(),
            })),
        }
    }

    /// Opens a file or directory of the account to change its metadata
    /// through the open descriptor. A link or a special file is refused: the
    /// entry is examined before it is opened, so a device or a pipe is never
    /// opened, and examined again through the descriptor, so an entry that
    /// changed in between is not changed.
    fn secure_meta_file(&self, op: &str, path: &AbsPath) -> FsResult<File> {
        let (dir, name) = self.parent_of(op, path)?;
        match entry_meta(&dir, &name, op, path.as_path())?.kind {
            FileKind::File | FileKind::Directory => {}
            _ => return Err(Self::unsupported(op, path)),
        }
        let file = account_secure::open_entry(&dir, &name, libc::O_RDONLY | libc::O_NONBLOCK)
            .map(File::from)
            .map_err(|error| io_error(&error, op, path.as_path()))?;
        match fd_meta(file.as_fd(), op, path.as_path())?.kind {
            FileKind::File | FileKind::Directory => Ok(file),
            _ => Err(Self::unsupported(op, path)),
        }
    }

    /// Returns the extended metadata of the path through descriptors.
    fn secure_extended_metadata(&self, op: &str, path: &AbsPath) -> FsResult<ExtendedMeta> {
        let (dir, name) = self.parent_of(op, path)?;
        let basic = entry_meta(&dir, &name, op, path.as_path())?;
        let mut xattrs = Vec::new();
        let mut link_target = None;
        match basic.kind {
            FileKind::Symlink => {
                link_target = Some(
                    account_secure::read_link_in(&dir, &name)
                        .map_err(|error| io_error(&error, op, path.as_path()))?,
                );
            }
            FileKind::File | FileKind::Directory => {
                let mut flags = libc::O_RDONLY | libc::O_NONBLOCK;
                if basic.kind == FileKind::Directory {
                    flags |= libc::O_DIRECTORY;
                }
                let file = account_secure::open_entry(&dir, &name, flags)
                    .map(File::from)
                    .map_err(|error| io_error(&error, op, path.as_path()))?;
                xattrs = account_secure::read_xattrs_of(&file)
                    .map_err(|error| io_error(&error, op, path.as_path()))?
                    .into_iter()
                    .map(|(name, value)| Xattr { name, value })
                    .collect();
            }
            _ => {}
        }
        Ok(ExtendedMeta {
            basic,
            xattrs,
            acl: None,
            account_sid: None,
            flags: None,
            streams: Vec::new(),
            link_target,
        })
    }

    /// Moves or exchanges two entries of the account, each named in its
    /// checked directory.
    fn secure_rename(
        &self,
        op: &str,
        from: &AbsPath,
        to: &AbsPath,
        how: RenameHow,
    ) -> FsResult<()> {
        let (from_dir, from_name) = self.parent_of(op, from)?;
        let (to_dir, to_name) = self.parent_of(op, to)?;
        account_secure::rename_in(&from_dir, &from_name, &to_dir, &to_name, how)
            .map_err(|error| rename_error(&error, op, from, to))
    }

    /// Locks the path through descriptors with the timeout.
    fn secure_lock(&self, path: &AbsPath, timeout: Duration) -> FsResult<Box<dyn FileLock>> {
        const OP: &str = "lock_exclusive";
        let (dir, name) = self.parent_of(OP, path)?;
        let file = account_secure::open_lock_file(&self.owner(), &dir, &name)
            .map_err(|error| io_error(&error, OP, path.as_path()))?;
        let deadline = Instant::now().checked_add(timeout);
        let mut pause = LOCK_FIRST_PAUSE;
        loop {
            match account_secure::try_lock_exclusive(&file) {
                Ok(true) => {
                    return Ok(Box::new(FdLock {
                        _held: file,
                        path: path.clone(),
                    }));
                }
                Ok(false) => {
                    let now = Instant::now();
                    if deadline.is_some_and(|deadline| now >= deadline) {
                        return Err(FsError::new(FsErrorKind::InUse, OP, Some(path.as_path())));
                    }
                    std::thread::sleep(
                        deadline.map_or(pause, |deadline| pause.min(deadline - now)),
                    );
                    pause = (pause * 2).min(LOCK_MAX_PAUSE);
                }
                Err(error) => return Err(io_error(&error, OP, path.as_path())),
            }
        }
    }

    /// Copies block by block: the source is read with the rights of the
    /// process, the destination is created and written as the account.
    fn stream_copy(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64> {
        let mut from = self.open_read(src)?;
        let mut to = self.create_new(scope, dst)?;
        let mut block = vec![0_u8; COPY_BLOCK];
        let mut total = 0_u64;
        loop {
            let read = from
                .read(&mut block)
                .map_err(|error| io_error(&error, "copy_file", src.as_path()))?;
            if read == 0 {
                break;
            }
            let chunk = block.get(..read).unwrap_or_default();
            self.write_as_account(dst, &mut *to, chunk)?;
            total += read as u64;
        }
        self.sync_as_account(dst, &mut *to)?;
        Ok(total)
    }

    /// Writes the content of the path to the handle as the account.
    fn write_as_account(
        &self,
        path: &AbsPath,
        to: &mut dyn WriteHandle,
        bytes: &[u8],
    ) -> FsResult<()> {
        let write = |to: &mut dyn WriteHandle| {
            to.write_all(bytes)
                .map_err(|error| io_error(&error, "copy_file", path.as_path()))
        };
        match self.mode {
            #[cfg(target_os = "linux")]
            Mode::FsIdentity if self.mine(path) => as_account(&self.identity, || write(to)),
            _ => write(to),
        }
    }

    /// Synchronizes the handle of the path as the account.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    fn sync_as_account(&self, path: &AbsPath, to: &mut dyn WriteHandle) -> FsResult<()> {
        match self.mode {
            #[cfg(target_os = "linux")]
            Mode::FsIdentity if self.mine(path) => {
                as_account(&self.identity, || to.sync(Durability::Full))
            }
            _ => to.sync(Durability::Full),
        }
    }
}

/// Pause before the first retry of a lock that another holder has.
const LOCK_FIRST_PAUSE: Duration = Duration::from_millis(2);

/// Longest pause between two attempts to take a lock.
const LOCK_MAX_PAUSE: Duration = Duration::from_millis(100);

/// Metadata of the entry `name` of `dir`, a link in the last component not
/// followed.
#[cfg(target_os = "linux")]
fn entry_meta(dir: &OwnedFd, name: &OsStr, op: &str, report: &Path) -> FsResult<FileMeta> {
    crate::linux::stat_at(dir.as_fd(), Path::new(name), Follow::NoFollow, op, report)
}

/// Metadata of the entry `name` of `dir`, a link in the last component not
/// followed.
#[cfg(target_os = "macos")]
fn entry_meta(dir: &OwnedFd, name: &OsStr, op: &str, report: &Path) -> FsResult<FileMeta> {
    crate::macos::entry_meta(dir.as_fd(), name, op, report)
}

/// Metadata of an open entry.
#[cfg(target_os = "linux")]
fn fd_meta(fd: std::os::fd::BorrowedFd<'_>, op: &str, report: &Path) -> FsResult<FileMeta> {
    crate::linux::stat_fd(fd, op, report)
}

/// Metadata of an open entry.
#[cfg(target_os = "macos")]
fn fd_meta(fd: std::os::fd::BorrowedFd<'_>, op: &str, report: &Path) -> FsResult<FileMeta> {
    crate::macos::fd_meta(fd, op, report)
}

/// Applies a metadata change to an open entry.
#[cfg(target_os = "linux")]
fn apply_change_to(file: &File, change: &MetaChange, report: &Path) -> FsResult<()> {
    crate::linux::set_meta_fd(file.as_fd(), change, report)
}

/// Applies a metadata change to an open entry.
#[cfg(target_os = "macos")]
fn apply_change_to(file: &File, change: &MetaChange, report: &Path) -> FsResult<()> {
    crate::macos::set_meta_file(file, change, report)
}

/// Applies complete metadata to an open entry.
#[cfg(target_os = "linux")]
fn apply_meta_to(file: &File, meta: &ExtendedMeta, report: &Path) -> FsResult<MetaTransferReport> {
    crate::linux::restore_meta_fd(file.as_fd(), meta, report)
}

/// Applies complete metadata to an open entry.
#[cfg(target_os = "macos")]
fn apply_meta_to(file: &File, meta: &ExtendedMeta, report: &Path) -> FsResult<MetaTransferReport> {
    crate::macos::restore_meta_file(file, meta, report)
}

/// Kind of a listed entry.
fn listed_kind(kind: FileType) -> Option<FileKind> {
    match kind {
        FileType::RegularFile => Some(FileKind::File),
        FileType::Directory => Some(FileKind::Directory),
        FileType::Symlink => Some(FileKind::Symlink),
        FileType::Unknown => None,
        _ => Some(FileKind::Special),
    }
}

/// Error of a rename: the destination is named when it is the cause.
fn rename_error(error: &std::io::Error, op: &str, from: &AbsPath, to: &AbsPath) -> FsError {
    let code = error.raw_os_error();
    let inside = to != from && to.as_path().starts_with(from.as_path());
    match code {
        Some(libc::EINVAL | libc::EOPNOTSUPP) if inside => {
            FsError::new(FsErrorKind::InvalidPath, op, Some(to.as_path()))
        }
        Some(libc::EOPNOTSUPP) => FsError::new(FsErrorKind::Unsupported, op, Some(to.as_path())),
        Some(libc::EEXIST) => io_error(error, op, to.as_path()),
        _ => io_error(error, op, from.as_path()),
    }
}

/// Read handle of a file that was opened through a descriptor.
struct FdReader {
    file: File,
    path: AbsPath,
}

impl Read for FdReader {
    /// Reads bytes into the buffer.
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for FdReader {
    /// Moves the position of the file.
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

impl ReadHandle for FdReader {
    /// Returns the metadata of the file.
    fn meta(&self) -> FsResult<FileMeta> {
        fd_meta(self.file.as_fd(), "meta", self.path.as_path())
    }
}

/// Exclusive lock held through the descriptor of a lock file.
struct FdLock {
    _held: File,
    path: AbsPath,
}

impl FileLock for FdLock {
    /// Returns the path of the file.
    fn path(&self) -> &AbsPath {
        &self.path
    }
}

/// Write handle of a file of the account in the mode of the file system
/// identity: metadata is applied with the account as owner and group.
struct AccountHandle {
    inner: Box<dyn WriteHandle>,
    uid: u32,
    gid: u32,
}

impl Write for AccountHandle {
    /// Writes the buffer to the inner handle.
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.inner.write(buf)
    }

    /// Flushes the inner handle.
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

impl Seek for AccountHandle {
    /// Moves the position of the inner handle.
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl WriteHandle for AccountHandle {
    /// Returns the path of the inner handle.
    fn path(&self) -> &AbsPath {
        self.inner.path()
    }

    /// Synchronizes the inner handle with the durability.
    fn sync(&mut self, durability: Durability) -> FsResult<()> {
        self.inner.sync(durability)
    }

    /// Sets the length of the inner handle.
    fn set_length(&mut self, length: u64) -> FsResult<()> {
        self.inner.set_length(length)
    }

    /// Applies the extended metadata to the inner handle.
    fn apply_meta(&mut self, meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
        let mut owned = meta.clone();
        owned.basic.uid = Some(self.uid);
        owned.basic.gid = Some(self.gid);
        self.inner.apply_meta(&owned)
    }
}

/// Write handle of a file that was created through a descriptor.
struct FdWriter {
    file: std::fs::File,
    path: AbsPath,
}

impl Write for FdWriter {
    /// Writes the buffer to the file.
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.file.write(buf)
    }

    /// Flushes the file.
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

impl Seek for FdWriter {
    /// Moves the position of the file.
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

impl WriteHandle for FdWriter {
    /// Returns the path of the file.
    fn path(&self) -> &AbsPath {
        &self.path
    }

    /// Synchronizes the file with the durability.
    fn sync(&mut self, durability: Durability) -> FsResult<()> {
        let result = match durability {
            Durability::Data => self.file.sync_data(),
            Durability::Full => self.file.sync_all(),
        };
        result.map_err(|error| io_error(&error, "sync", self.path.as_path()))
    }

    /// Sets the length of the file.
    fn set_length(&mut self, length: u64) -> FsResult<()> {
        self.file
            .set_len(length)
            .map_err(|error| io_error(&error, "set_length", self.path.as_path()))
    }

    /// The file already belongs to the account; the handle applies nothing
    /// and lists what it left out.
    fn apply_meta(&mut self, _meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
        Ok(MetaTransferReport {
            not_transferred: vec!["account".to_owned()],
        })
    }
}

impl Fs for AccountFs {
    /// Returns the metadata of the path.
    fn metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<FileMeta> {
        if self.secure(path) {
            return self.secure_metadata("metadata", path);
        }
        self.at("metadata", path, || self.inner.metadata(path, follow))
    }

    /// Returns the special node at the path when it is one.
    fn special_node(&self, path: &AbsPath) -> FsResult<Option<SpecialNode>> {
        if self.secure(path) {
            return match self.secure_metadata("special_node", path)?.kind {
                FileKind::Special => Err(Self::unsupported("special_node", path)),
                _ => Ok(None),
            };
        }
        self.at("special_node", path, || self.inner.special_node(path))
    }

    /// Returns the extended metadata of the path.
    fn extended_metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<ExtendedMeta> {
        if self.secure(path) {
            return self.secure_extended_metadata("extended_metadata", path);
        }
        self.at("extended_metadata", path, || {
            self.inner.extended_metadata(path, follow)
        })
    }

    /// Opens the file at the path for reading.
    fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
        if self.secure(path) {
            return self.secure_open_read("open_read", path);
        }
        self.at("open_read", path, || self.inner.open_read(path))
    }

    /// Opens the stream of the file for reading.
    fn open_stream_read(&self, path: &AbsPath, stream: &str) -> FsResult<Box<dyn ReadHandle>> {
        self.at("open_stream_read", path, || {
            self.inner.open_stream_read(path, stream)
        })
    }

    /// Returns the entries of the directory.
    fn read_dir<'a>(
        &'a self,
        path: &AbsPath,
    ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
        if self.secure(path) {
            let dir = self.secure_dir("read_dir", path.as_path())?;
            let entries = account_secure::list_entries(&dir)
                .map_err(|error| io_error(&error, "read_dir", path.as_path()))?;
            let listed: Vec<FsResult<DirEntry>> = entries
                .into_iter()
                .map(|(name, kind)| {
                    Ok(DirEntry {
                        name,
                        kind: listed_kind(kind),
                    })
                })
                .collect();
            return Ok(Box::new(listed.into_iter()));
        }
        self.at("read_dir", path, || self.inner.read_dir(path))
    }

    /// Returns the target of the link.
    fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
        if self.secure(path) {
            let (dir, name) = self.parent_of("read_link", path)?;
            return account_secure::read_link_in(&dir, &name).map_err(|error| {
                if error.raw_os_error() == Some(libc::EINVAL) {
                    FsError::new(FsErrorKind::InvalidPath, "read_link", Some(path.as_path()))
                } else {
                    io_error(&error, "read_link", path.as_path())
                }
            });
        }
        self.at("read_link", path, || self.inner.read_link(path))
    }

    /// Returns the real path of the path.
    fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
        if self.secure(path) {
            return match self.secure_metadata("real_path", path)?.kind {
                FileKind::Symlink => Err(FsError::new(
                    FsErrorKind::Loop,
                    "real_path",
                    Some(path.as_path()),
                )),
                _ => Ok(path.clone()),
            };
        }
        self.at("real_path", path, || self.inner.real_path(path))
    }

    /// Returns the content hash of the file at the path.
    fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
        if self.secure(path) {
            let mut handle = self.secure_open_read("content_hash", path)?;
            let mut hasher = Sha256::new();
            let mut buffer = vec![0_u8; COPY_BLOCK];
            loop {
                match handle.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => hasher.update(buffer.get(..read).unwrap_or_default()),
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(error) => return Err(io_error(&error, "content_hash", path.as_path())),
                }
            }
            return Ok(ContentHash(hasher.finalize().into()));
        }
        self.at("content_hash", path, || self.inner.content_hash(path))
    }

    /// Returns the information about the volume of the path.
    fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
        self.inner.volume(path)
    }

    /// Returns the space of the volume.
    fn space(&self, volume: &VolumeId) -> FsResult<SpaceInfo> {
        self.inner.space(volume)
    }

    /// Returns the key of the path.
    fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
        self.inner.path_key(path)
    }

    /// Returns the holders of the path.
    fn holders(&self, path: &AbsPath) -> FsResult<Vec<Holder>> {
        self.inner.holders(path)
    }

    /// The log is created by the account, so the directory must be
    /// writable for the account, not for the administrator. A directory of
    /// the administrator outside the paths of the account is also reported
    /// as writable: the elevated process creates the log directory there
    /// and gives it to the account (see [`FsWrite::create_dir`] of this type).
    fn can_write_dir(&self, dir: &AbsPath) -> FsResult<bool> {
        match self.mode {
            #[cfg(target_os = "linux")]
            Mode::FsIdentity => {
                let own = as_account(&self.identity, || self.inner.can_write_dir(dir))?;
                Ok(own || (!self.mine(dir) && administrator_dir(dir.as_path())))
            }
            Mode::Descriptors => {
                if !self.mine(dir) {
                    return self.inner.can_write_dir(dir);
                }
                let fd = self.secure_dir("can_write_dir", dir.as_path())?;
                let meta = std::fs::File::from(fd)
                    .metadata()
                    .map_err(|error| io_error(&error, "can_write_dir", dir.as_path()))?;
                let mode = std::os::unix::fs::PermissionsExt::mode(&meta.permissions());
                Ok(mode & 0o300 == 0o300)
            }
        }
    }

    /// The log and the state directory belong to the account, not to the
    /// administrator that runs the process.
    fn log_owner(&self) -> Option<u32> {
        Some(self.identity.uid)
    }
}

/// Error of a call made through the standard library.
fn io_error(error: &std::io::Error, op: &str, path: &Path) -> FsError {
    if let Some(code) = error.raw_os_error() {
        return os_error(code, op, path);
    }
    let kind = match error.kind() {
        std::io::ErrorKind::NotFound => FsErrorKind::NotFound,
        std::io::ErrorKind::PermissionDenied => FsErrorKind::PermissionDenied,
        std::io::ErrorKind::AlreadyExists => FsErrorKind::Exists,
        _ => FsErrorKind::Io,
    };
    let mut failure = FsError::new(kind, op, Some(path));
    failure.os_code = error.raw_os_error();
    failure
}

/// Error of a failed system call, classified with the `errno` values of the
/// system.
#[cfg(target_os = "macos")]
fn os_error(code: i32, op: &str, path: &Path) -> FsError {
    crate::macos::errno_error(code, crate::macos::ErrnoContext::Plain, op, Some(path))
}

/// Error of a failed system call, classified with the `errno` values of the
/// system.
#[cfg(not(target_os = "macos"))]
fn os_error(code: i32, op: &str, path: &Path) -> FsError {
    crate::linux::errno_error(code, crate::linux::ErrnoContext::Plain, op, Some(path))
}

/// Block size of a copy from a target into the log.
const COPY_BLOCK: usize = 256 * 1024;

impl FsWrite for AccountFs {
    /// Creates a temporary file in the directory.
    fn create_temp_in(
        &self,
        scope: &TxScope,
        dir: &AbsPath,
        name_hint: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        if self.secure(dir) {
            const ATTEMPTS: usize = 16;
            let mut last = None;
            for _ in 0..ATTEMPTS {
                let path = dir.join_name(&temp_name(name_hint))?;
                match self.create_secure("create_temp_in", &path) {
                    Err(error) if error.kind == FsErrorKind::Exists => last = Some(error),
                    other => return other,
                }
            }
            return Err(last.unwrap_or_else(|| Self::unsupported("create_temp_in", dir)));
        }
        self.at("create_temp_in", dir, || {
            self.inner.create_temp_in(scope, dir, name_hint)
        })
        .map(|handle| self.kept_by_account(dir, handle))
    }

    /// Creates a new file at the path.
    fn create_new(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        if self.secure(path) {
            return self.create_secure("create_new", path);
        }
        self.at("create_new", path, || self.inner.create_new(scope, path))
            .map(|handle| self.kept_by_account(path, handle))
    }

    /// Opens the file for writing in place.
    fn open_in_place(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        if self.secure(path) {
            let (dir, name) = self.parent_of("open_in_place", path)?;
            let file = account_secure::open_file_for_write(&dir, &name)
                .map_err(|error| io_error(&error, "open_in_place", path.as_path()))?;
            return Ok(Box::new(FdWriter {
                file,
                path: path.clone(),
            }));
        }
        self.at("open_in_place", path, || {
            self.inner.open_in_place(scope, path)
        })
        .map(|handle| self.kept_by_account(path, handle))
    }

    /// Opens the stream of the file for writing.
    fn open_stream_write(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        stream: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        self.at("open_stream_write", path, || {
            self.inner.open_stream_write(scope, path, stream)
        })
    }

    /// Renames the path.
    fn rename(
        &self,
        scope: &TxScope,
        from: &AbsPath,
        to: &AbsPath,
        mode: RenameMode,
    ) -> FsResult<()> {
        if self.secure(from) && self.secure(to) {
            let how = match mode {
                RenameMode::Replace => RenameHow::Replace,
                RenameMode::NoReplace => RenameHow::NoReplace,
            };
            return self.secure_rename("rename", from, to, how);
        }
        match (self.mine(from), self.mine(to)) {
            (true, true) => self.at("rename", from, || {
                self.at("rename", to, || self.inner.rename(scope, from, to, mode))
            }),
            (false, false) => self.inner.rename(scope, from, to, mode),
            _ => Err(FsError::new(
                FsErrorKind::CrossDevice,
                "rename",
                Some(to.as_path()),
            )),
        }
    }

    /// Exchanges the two paths.
    fn exchange(&self, scope: &TxScope, a: &AbsPath, b: &AbsPath) -> FsResult<()> {
        if self.secure(a) && self.secure(b) {
            return self.secure_rename("exchange", a, b, RenameHow::Exchange);
        }
        match (self.mine(a), self.mine(b)) {
            (true, true) => self.at("exchange", a, || {
                self.at("exchange", b, || self.inner.exchange(scope, a, b))
            }),
            (false, false) => self.inner.exchange(scope, a, b),
            _ => Err(Self::unsupported("exchange", b)),
        }
    }

    /// Replaces the target with the new file and keeps a backup.
    fn replace_with_backup(
        &self,
        scope: &TxScope,
        target: &AbsPath,
        replacement: &AbsPath,
        backup: &AbsPath,
    ) -> FsResult<()> {
        let mine = [self.mine(target), self.mine(replacement), self.mine(backup)];
        if mine == [false; 3] {
            return self
                .inner
                .replace_with_backup(scope, target, replacement, backup);
        }
        if mine != [true; 3] {
            return Err(Self::unsupported("replace_with_backup", target));
        }
        self.at("replace_with_backup", target, || {
            self.at("replace_with_backup", replacement, || {
                self.at("replace_with_backup", backup, || {
                    self.inner
                        .replace_with_backup(scope, target, replacement, backup)
                })
            })
        })
    }

    /// Creates a hard link.
    fn hard_link(&self, scope: &TxScope, existing: &AbsPath, new: &AbsPath) -> FsResult<()> {
        if self.secure(existing) && self.secure(new) {
            let (from_dir, from_name) = self.parent_of("hard_link", existing)?;
            let (to_dir, to_name) = self.parent_of("hard_link", new)?;
            return account_secure::link_in(&from_dir, &from_name, &to_dir, &to_name)
                .map_err(|error| io_error(&error, "hard_link", new.as_path()));
        }
        match (self.mine(existing), self.mine(new)) {
            (true, true) => self.at("hard_link", existing, || {
                self.at("hard_link", new, || {
                    self.inner.hard_link(scope, existing, new)
                })
            }),
            (false, false) => self.inner.hard_link(scope, existing, new),
            _ => Err(Self::unsupported("hard_link", new)),
        }
    }

    /// Clones the file.
    fn clone_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<()> {
        match (self.mine(src), self.mine(dst)) {
            (true, true) if self.mode == Mode::Descriptors => {
                Err(Self::unsupported("clone_file", dst))
            }
            (true, true) => self.at("clone_file", src, || {
                self.at("clone_file", dst, || self.inner.clone_file(scope, src, dst))
            }),
            (false, false) => self.inner.clone_file(scope, src, dst),
            _ => Err(Self::unsupported("clone_file", dst)),
        }
    }

    /// Copies the file and returns the number of copied bytes.
    fn copy_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64> {
        match (self.mine(src), self.mine(dst)) {
            (true, true) if self.mode != Mode::Descriptors => self.at("copy_file", src, || {
                self.at("copy_file", dst, || self.inner.copy_file(scope, src, dst))
            }),
            (false, false) => self.inner.copy_file(scope, src, dst),
            _ => self.stream_copy(scope, src, dst),
        }
    }

    /// Removes the file.
    fn remove_file(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        if self.secure(path) {
            let (dir, name) = self.parent_of("remove_file", path)?;
            return account_secure::unlink_entry(&dir, &name, false)
                .map_err(|error| io_error(&error, "remove_file", path.as_path()));
        }
        self.at("remove_file", path, || self.inner.remove_file(scope, path))
    }

    /// Removes the directory.
    fn remove_dir(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        if self.secure(path) {
            let (dir, name) = self.parent_of("remove_dir", path)?;
            return account_secure::unlink_entry(&dir, &name, true)
                .map_err(|error| io_error(&error, "remove_dir", path.as_path()));
        }
        self.at("remove_dir", path, || self.inner.remove_dir(scope, path))
    }

    /// Removes the tree.
    fn remove_tree(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        parallelism: usize,
    ) -> FsResult<RemoveStats> {
        if self.secure(path) {
            let (dir, name) = self.parent_of("remove_tree", path)?;
            let removed = account_secure::remove_tree_in(&dir, &name)
                .map_err(|error| io_error(&error, "remove_tree", path.as_path()))?;
            return Ok(RemoveStats {
                files: removed.files,
                directories: removed.directories,
                bytes: removed.bytes,
            });
        }
        self.at("remove_tree", path, || {
            self.inner.remove_tree(scope, path, parallelism)
        })
    }

    /// Creates the directory `path` with `mode`: the trash root below the administrator is created through its own path, a path in a secure account area through the identity of the account, and any other path through the wrapped file system.
    ///
    /// # Errors
    ///
    /// Returns the error of the creation or of the resolution of the parent directory.
    fn create_dir(&self, scope: &TxScope, path: &AbsPath, mode: u32) -> FsResult<()> {
        if self.log_below_administrator(path) {
            return self.create_trash_root(path, mode);
        }
        if self.secure(path) {
            let (dir, name) = self.parent_of("create_dir", path)?;
            return account_secure::create_dir_in(&self.owner(), &dir, &name, mode)
                .map_err(|error| io_error(&error, "create_dir", path.as_path()));
        }
        self.at("create_dir", path, || {
            self.inner.create_dir(scope, path, mode)
        })
    }

    /// Creates the special node at the path.
    fn create_node(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        node: SpecialNode,
        mode: Option<u32>,
    ) -> FsResult<()> {
        if self.secure(path) {
            let kind = match node.kind {
                SpecialKind::Fifo => NodeKind::Fifo,
                SpecialKind::Char => NodeKind::Char(node.major, node.minor),
                SpecialKind::Block => NodeKind::Block(node.major, node.minor),
                _ => return Err(Self::unsupported("create_node", path)),
            };
            let (dir, name) = self.parent_of("create_node", path)?;
            return account_secure::create_node_in(&dir, &name, kind, mode.unwrap_or(0o666))
                .map_err(|error| match error.raw_os_error() {
                    Some(libc::EOPNOTSUPP) => Self::unsupported("create_node", path),
                    _ => io_error(&error, "create_node", path.as_path()),
                });
        }
        self.at("create_node", path, || {
            self.inner.create_node(scope, path, node, mode)
        })
    }

    /// Creates the link to the target.
    fn create_link(
        &self,
        scope: &TxScope,
        target: &Path,
        link: &AbsPath,
        kind: LinkKind,
    ) -> FsResult<()> {
        if self.secure(link) {
            if kind == LinkKind::Junction {
                return Err(Self::unsupported("create_link", link));
            }
            let (dir, name) = self.parent_of("create_link", link)?;
            return account_secure::symlink_in(&self.owner(), &dir, &name, target)
                .map_err(|error| io_error(&error, "create_link", link.as_path()));
        }
        self.at("create_link", link, || {
            self.inner.create_link(scope, target, link, kind)
        })
    }

    /// Changes the metadata of the path.
    fn set_meta(&self, scope: &TxScope, path: &AbsPath, change: &MetaChange) -> FsResult<()> {
        if self.secure(path) {
            let file = self.secure_meta_file("set_meta", path)?;
            return apply_change_to(&file, change, path.as_path());
        }
        self.at("set_meta", path, || {
            self.inner.set_meta(scope, path, change)
        })
    }

    /// Restores the metadata of the path.
    fn restore_meta(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        meta: &ExtendedMeta,
    ) -> FsResult<MetaTransferReport> {
        if self.secure(path) {
            let file = self.secure_meta_file("restore_meta", path)?;
            return apply_meta_to(&file, meta, path.as_path());
        }
        self.at("restore_meta", path, || {
            self.inner.restore_meta(scope, path, meta)
        })
    }

    /// Truncates the file to the length.
    fn truncate(&self, scope: &TxScope, path: &AbsPath, length: u64) -> FsResult<()> {
        if self.secure(path) {
            let (dir, name) = self.parent_of("truncate", path)?;
            return account_secure::open_file_for_write(&dir, &name)
                .and_then(|file| file.set_len(length))
                .map_err(|error| io_error(&error, "truncate", path.as_path()));
        }
        self.at("truncate", path, || {
            self.inner.truncate(scope, path, length)
        })
    }

    /// Synchronizes the directory.
    fn sync_dir(&self, scope: &TxScope, dir: &AbsPath) -> FsResult<()> {
        if self.secure(dir) {
            let handle = File::from(self.secure_dir("sync_dir", dir.as_path())?);
            return handle
                .sync_all()
                .map_err(|error| io_error(&error, "sync_dir", dir.as_path()));
        }
        self.at("sync_dir", dir, || self.inner.sync_dir(scope, dir))
    }

    /// Locks the path exclusively.
    fn lock_exclusive(&self, path: &AbsPath, timeout: Duration) -> FsResult<Box<dyn FileLock>> {
        if self.secure(path) {
            return self.secure_lock(path, timeout);
        }
        self.at("lock_exclusive", path, || {
            self.inner.lock_exclusive(path, timeout)
        })
    }

    /// Locks the path exclusively when no other process holds it.
    fn lock_exclusive_without_holders(
        &self,
        path: &AbsPath,
        timeout: Duration,
    ) -> FsResult<Box<dyn FileLock>> {
        if self.secure(path) {
            return self.secure_lock(path, timeout);
        }
        self.at("lock_exclusive", path, || {
            self.inner.lock_exclusive_without_holders(path, timeout)
        })
    }

    /// Marks the path as hidden.
    fn mark_hidden(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        if self.secure(path) {
            return self.secure_metadata("mark_hidden", path).map(drop);
        }
        self.at("mark_hidden", path, || self.inner.mark_hidden(scope, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the account identity used by the tests.
    fn identity() -> AccountIdentity {
        AccountIdentity {
            uid: 1000,
            gid: 1000,
            state_dir: AbsPath::new("/home/user/.local/state/nurt").unwrap(),
        }
    }

    /// Handle that records the metadata it is asked to apply.
    struct Recording {
        path: AbsPath,
        applied: std::sync::Arc<std::sync::Mutex<Vec<ExtendedMeta>>>,
    }

    impl Write for Recording {
        /// Accepts the buffer without storing it.
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            Ok(buf.len())
        }

        /// Flushes the handle, which has no effect.
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Recording {
        /// Accepts the position and returns zero.
        fn seek(&mut self, _pos: SeekFrom) -> std::io::Result<u64> {
            Ok(0)
        }
    }

    impl WriteHandle for Recording {
        /// Returns the path of the handle.
        fn path(&self) -> &AbsPath {
            &self.path
        }

        /// Accepts the synchronization, which has no effect.
        fn sync(&mut self, _durability: Durability) -> FsResult<()> {
            Ok(())
        }

        /// Accepts the length, which has no effect.
        fn set_length(&mut self, _length: u64) -> FsResult<()> {
            Ok(())
        }

        /// Records the applied extended metadata.
        fn apply_meta(&mut self, meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
            self.applied.lock().unwrap().push(meta.clone());
            Ok(MetaTransferReport::default())
        }
    }

    /// Covers the case: metadata applied to a file of the account keeps the account as owner.
    #[test]
    fn metadata_applied_to_a_file_of_the_account_keeps_the_account_as_owner() {
        let applied = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let path = AbsPath::new("/home/user/.local/state/nurt/.nurt/ops/1/blobs/0.blob").unwrap();
        let mut handle = AccountHandle {
            inner: Box::new(Recording {
                path: path.clone(),
                applied: applied.clone(),
            }),
            uid: 1000,
            gid: 1000,
        };
        let source = tempfile::NamedTempFile::new().unwrap();
        let source_path = AbsPath::new(source.path()).unwrap();
        let mut meta = crate::linux::LinuxFs::default()
            .extended_metadata(&source_path, Follow::NoFollow)
            .unwrap();
        meta.basic.uid = Some(0);
        meta.basic.gid = Some(0);
        handle.apply_meta(&meta).unwrap();
        let seen = applied.lock().unwrap();
        assert_eq!(seen[0].basic.uid, Some(1000));
        assert_eq!(seen[0].basic.gid, Some(1000));
        assert_eq!(seen[0].basic.mode, meta.basic.mode);
    }

    /// Checks that only a mount point of the administrator takes the log of an account.
    #[test]
    fn only_a_mount_point_of_the_administrator_takes_the_log_of_an_account() {
        assert!(administrator_dir(Path::new("/")));
        assert!(!administrator_dir(Path::new("/etc")));
        assert!(!administrator_dir(&std::env::temp_dir()));
        let own = tempfile::tempdir().unwrap();
        assert!(!administrator_dir(own.path()));
        assert!(!administrator_dir(&own.path().join("missing")));
    }

    /// Checks that trash directories and the state directory belong to the account.
    #[test]
    fn trash_directories_and_the_state_directory_belong_to_the_account() {
        let who = identity();
        let path = |text: &str| AbsPath::new(text).unwrap();
        assert!(is_account_path(&who, &path("/.nurt/ops/1/op.json")));
        assert!(is_account_path(&who, &path("/home/user/.nurt")));
        assert!(is_account_path(
            &who,
            &path("/home/user/.local/state/nurt/user-config.toml")
        ));
        assert!(!is_account_path(&who, &path("/etc/hosts")));
        assert!(!is_account_path(&who, &path("/etc/.nurt-tmp-1-1")));
    }

    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    /// Returns the transaction scope of operation 1 with the maintenance purpose, which the tests of this module use.
    #[allow(clippy::disallowed_methods, reason = "tests stand in for the log")]
    fn scope() -> TxScope {
        TxScope::new_for_log(
            nurt_contracts::log::OpId(1),
            nurt_contracts::fs::ScopePurpose::Maintenance,
        )
    }

    /// Changes the owner of the path to the user and the group.
    fn chown(path: &Path, uid: u32, gid: u32) {
        let text = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        // SAFETY: `text` is a valid C string that lives through the call.
        assert_eq!(unsafe { libc::chown(text.as_ptr(), uid, gid) }, 0);
    }

    /// Checks that the copy of a root only file is owned by the account and links are not followed.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs root"]
    fn the_copy_of_a_root_only_file_is_owned_by_the_account_and_links_are_not_followed() {
        const ACCOUNT: u32 = 54_321;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        chown(&state, ACCOUNT, ACCOUNT);
        let secret = dir.path().join("secret");
        std::fs::write(&secret, b"root only").unwrap();
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
        let who = AccountIdentity {
            uid: ACCOUNT,
            gid: ACCOUNT,
            state_dir: AbsPath::new(&state).unwrap(),
        };
        let fs = AccountFs::new(crate::system_fs(), who);
        let log = AbsPath::new(state.join(".nurt")).unwrap();
        fs.create_dir(&scope(), &log, 0o700).unwrap();
        let copy = log.join_name("blob").unwrap();
        let source = AbsPath::new(&secret).unwrap();
        assert_eq!(fs.copy_file(&scope(), &source, &copy).unwrap(), 9);
        let meta = std::fs::metadata(copy.as_path()).unwrap();
        assert_eq!((meta.uid(), meta.gid()), (ACCOUNT, ACCOUNT));
        assert_eq!(std::fs::metadata(log.as_path()).unwrap().uid(), ACCOUNT);

        // A link that the account puts in its log to a directory that only
        // the administrator may write is not followed with more rights.
        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, state.join(".nurt/link")).unwrap();
        let through = AbsPath::new(state.join(".nurt/link/planted")).unwrap();
        assert!(fs.create_new(&scope(), &through).is_err());
        assert!(!outside.join("planted").exists());
    }

    /// The account of the test is the user that runs it, so `fchown` to it
    /// needs no administrator.
    fn own_identity(state: &Path) -> AccountIdentity {
        // SAFETY: `geteuid` and `getegid` take no arguments and cannot fail.
        let (uid, gid) = unsafe { (libc::geteuid(), libc::getegid()) };
        AccountIdentity {
            uid,
            gid,
            state_dir: AbsPath::new(state).unwrap(),
        }
    }

    /// Builds the file system of the account that uses descriptors.
    fn descriptor_fs(state: &Path) -> AccountFs {
        AccountFs::new(crate::system_fs(), own_identity(state)).with_descriptors()
    }

    /// Checks that descriptors create the log tree owned by the account.
    #[test]
    fn descriptors_create_the_log_tree_owned_by_the_account() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let fs = descriptor_fs(&state);
        let log = AbsPath::new(state.join(".nurt")).unwrap();
        fs.create_dir(&scope(), &log, 0o700).unwrap();
        let file = log.join_name("entry.json").unwrap();
        let mut handle = fs.create_new(&scope(), &file).unwrap();
        handle.write_all(b"{}").unwrap();
        handle.sync(Durability::Full).unwrap();
        let temp = fs.create_temp_in(&scope(), &log, "part").unwrap();
        assert!(temp.path().as_path().starts_with(log.as_path()));
        let meta = std::fs::metadata(file.as_path()).unwrap();
        let uid = own_identity(&state).uid;
        assert_eq!(meta.uid(), uid);
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(file.as_path()).unwrap(), b"{}");
        assert!(fs.can_write_dir(&log).unwrap());
        assert!(fs.create_new(&scope(), &file).is_err());
    }

    /// Checks that descriptors copy a target into the log.
    #[test]
    fn descriptors_copy_a_target_into_the_log() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let source = dir.path().join("target");
        std::fs::write(&source, b"before").unwrap();
        let fs = descriptor_fs(&state);
        let copy = AbsPath::new(state.join("copy")).unwrap();
        let from = AbsPath::new(&source).unwrap();
        assert_eq!(fs.copy_file(&scope(), &from, &copy).unwrap(), 6);
        assert_eq!(std::fs::read(copy.as_path()).unwrap(), b"before");
        let other = AbsPath::new(dir.path().join("moved")).unwrap();
        assert!(
            fs.rename(&scope(), &copy, &other, RenameMode::Replace)
                .is_err()
        );
        assert!(fs.hard_link(&scope(), &from, &copy).is_err());
    }

    /// Checks that descriptors refuse a link in the log chain.
    #[test]
    fn descriptors_refuse_a_link_in_the_log_chain() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        let outside = dir.path().join("outside");
        std::fs::create_dir(&state).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, state.join(".nurt")).unwrap();
        let fs = descriptor_fs(&state);
        let planted = AbsPath::new(state.join(".nurt/planted")).unwrap();
        assert!(fs.create_new(&scope(), &planted).is_err());
        assert!(
            fs.create_dir(&scope(), &planted, 0o700).is_err(),
            "a directory must not be created through the link"
        );
        assert!(fs.metadata(&planted, Follow::NoFollow).is_err());
        assert!(!outside.join("planted").exists());
    }

    /// Covers the case: descriptors leave paths of targets to the inner file system.
    #[test]
    fn descriptors_leave_paths_of_targets_to_the_inner_file_system() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let fs = descriptor_fs(&state);
        let target = AbsPath::new(dir.path().join("target.txt")).unwrap();
        fs.create_new(&scope(), &target).unwrap();
        assert!(target.as_path().exists());
        let made = AbsPath::new(dir.path().join("made")).unwrap();
        fs.create_dir(&scope(), &made, 0o755).unwrap();
        assert!(made.as_path().is_dir());
    }

    /// Checks that descriptors give a root made copy to another account and refuse its links.
    #[test]
    #[ignore = "needs root"]
    fn descriptors_give_a_root_made_copy_to_another_account_and_refuse_its_links() {
        const ACCOUNT: u32 = 54_322;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        chown(&state, ACCOUNT, ACCOUNT);
        let secret = dir.path().join("secret");
        std::fs::write(&secret, b"root only").unwrap();
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
        let who = AccountIdentity {
            uid: ACCOUNT,
            gid: ACCOUNT,
            state_dir: AbsPath::new(&state).unwrap(),
        };
        let fs = AccountFs::new(crate::system_fs(), who).with_descriptors();
        let log = AbsPath::new(state.join(".nurt")).unwrap();
        fs.create_dir(&scope(), &log, 0o700).unwrap();
        let copy = log.join_name("blob").unwrap();
        let source = AbsPath::new(&secret).unwrap();
        assert_eq!(fs.copy_file(&scope(), &source, &copy).unwrap(), 9);
        let meta = std::fs::metadata(copy.as_path()).unwrap();
        assert_eq!((meta.uid(), meta.gid()), (ACCOUNT, ACCOUNT));
        assert_eq!(std::fs::metadata(log.as_path()).unwrap().uid(), ACCOUNT);
        let temp = fs.create_temp_in(&scope(), &log, "part").unwrap();
        assert_eq!(
            std::fs::metadata(temp.path().as_path()).unwrap().uid(),
            ACCOUNT
        );

        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, state.join(".nurt/link")).unwrap();
        let through = AbsPath::new(state.join(".nurt/link/planted")).unwrap();
        assert!(fs.create_new(&scope(), &through).is_err());
        assert!(fs.create_dir(&scope(), &through, 0o700).is_err());
        assert!(!outside.join("planted").exists());
    }

    /// Covers the case: the state areas are ensured and nothing is handed over in a tree of the account.
    #[test]
    fn the_state_areas_are_ensured_and_nothing_is_handed_over_in_a_tree_of_the_account() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let who = own_identity(&state);
        ensure_state_dirs(&who, &["spool", "jobs"]).unwrap();
        ensure_state_dirs(&who, &["spool", "jobs"]).unwrap();
        std::fs::write(state.join("jobs/j1"), b"{}").unwrap();
        assert!(state.join("spool").is_dir() && state.join("jobs").is_dir());
        assert_eq!(hand_over_state(&who).unwrap(), 0);
    }

    /// Covers the case: what the administrator wrote below the state directory is given to the account.
    #[test]
    #[ignore = "needs root"]
    fn what_the_administrator_wrote_below_the_state_directory_is_given_to_the_account() {
        const ACCOUNT: u32 = 54_323;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        chown(&state, ACCOUNT, ACCOUNT);
        let who = AccountIdentity {
            uid: ACCOUNT,
            gid: ACCOUNT,
            state_dir: AbsPath::new(&state).unwrap(),
        };
        ensure_state_dirs(&who, &["jobs"]).unwrap();
        assert_eq!(
            std::fs::metadata(state.join("jobs")).unwrap().uid(),
            ACCOUNT
        );
        let written = state.join("jobs/j1");
        std::fs::write(&written, b"{}").unwrap();
        let outside = dir.path().join("outside");
        std::fs::write(&outside, b"kept").unwrap();
        std::os::unix::fs::symlink(&outside, state.join("jobs/link")).unwrap();
        assert_eq!(std::fs::metadata(&written).unwrap().uid(), 0);
        assert_eq!(hand_over_state(&who).unwrap(), 2);
        assert_eq!(std::fs::metadata(&written).unwrap().uid(), ACCOUNT);
        assert_eq!(std::fs::metadata(&outside).unwrap().uid(), 0);
        assert_eq!(hand_over_state(&who).unwrap(), 0);
    }

    /// Checks that a rename between a target and the trash is reported as across devices.
    #[test]
    fn a_rename_between_a_target_and_the_trash_is_reported_as_across_devices() {
        for descriptors in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let state = dir.path().join("state");
            std::fs::create_dir(&state).unwrap();
            let mut fs = AccountFs::new(crate::system_fs(), own_identity(&state));
            if descriptors {
                fs = fs.with_descriptors();
            }
            let log = AbsPath::new(state.join(".nurt")).unwrap();
            fs.create_dir(&scope(), &log, 0o700).unwrap();
            let blob = log.join_name("blob").unwrap();
            let target = AbsPath::new(dir.path().join("target")).unwrap();
            std::fs::write(target.as_path(), b"previous").unwrap();

            let into = fs
                .rename(&scope(), &target, &blob, RenameMode::NoReplace)
                .unwrap_err();
            assert_eq!(into.kind, FsErrorKind::CrossDevice);
            assert!(target.as_path().exists() && !blob.as_path().exists());

            assert_eq!(fs.copy_file(&scope(), &target, &blob).unwrap(), 8);
            let back = AbsPath::new(dir.path().join("back")).unwrap();
            let out = fs
                .rename(&scope(), &blob, &back, RenameMode::NoReplace)
                .unwrap_err();
            assert_eq!(out.kind, FsErrorKind::CrossDevice);
            assert!(blob.as_path().exists() && !back.as_path().exists());
            assert_eq!(std::fs::read(blob.as_path()).unwrap(), b"previous");

            let plain = AbsPath::new(dir.path().join("plain")).unwrap();
            fs.rename(&scope(), &target, &plain, RenameMode::NoReplace)
                .unwrap();
            assert!(plain.as_path().exists());
        }
    }

    /// State directory whose `.nurt/ops` is a link to a directory
    /// outside it, as the account can leave it between the check of a chain
    /// and a call: the file system, the planted path of a file, the directory
    /// outside and the path of the log directory.
    fn planted_link(root: &Path) -> (AccountFs, AbsPath, PathBuf, PathBuf) {
        let state = root.join("state");
        let outside = root.join("outside");
        std::fs::create_dir_all(state.join(".nurt")).unwrap();
        std::fs::create_dir_all(outside.join("tree")).unwrap();
        for name in ["file", "other"] {
            std::fs::write(outside.join(name), b"outside").unwrap();
        }
        std::fs::write(outside.join("tree/leaf"), b"outside").unwrap();
        let ops = state.join(".nurt/ops");
        std::os::unix::fs::symlink(&outside, &ops).unwrap();
        let file = AbsPath::new(ops.join("file")).unwrap();
        (descriptor_fs(&state), file, outside, ops)
    }

    /// Checks that the files outside the account are untouched.
    fn untouched(outside: &Path) {
        for name in ["file", "other", "tree/leaf"] {
            assert_eq!(std::fs::read(outside.join(name)).unwrap(), b"outside");
        }
        assert_eq!(std::fs::read_dir(outside).unwrap().count(), 3);
    }

    /// Checks that descriptors do not read through a link in the log chain.
    #[test]
    fn descriptors_do_not_read_through_a_link_in_the_log_chain() {
        let root = tempfile::tempdir().unwrap();
        let (fs, file, outside, ops) = planted_link(root.path());
        let ops = AbsPath::new(ops).unwrap();
        assert!(fs.open_read(&file).is_err());
        assert!(fs.content_hash(&file).is_err());
        assert!(fs.metadata(&file, Follow::NoFollow).is_err());
        assert!(fs.metadata(&file, Follow::Follow).is_err());
        assert!(fs.extended_metadata(&file, Follow::NoFollow).is_err());
        assert!(fs.special_node(&file).is_err());
        assert!(fs.read_link(&file).is_err());
        assert!(fs.real_path(&file).is_err());
        assert!(fs.read_dir(&ops).is_err());
        untouched(&outside);
    }

    /// Checks that descriptors do not change in place through a link in the trash chain.
    #[test]
    fn descriptors_do_not_change_in_place_through_a_link_in_the_trash_chain() {
        let root = tempfile::tempdir().unwrap();
        let (fs, file, outside, ops) = planted_link(root.path());
        let ops = AbsPath::new(ops).unwrap();
        assert!(fs.sync_dir(&scope(), &ops).is_err());
        assert!(fs.mark_hidden(&scope(), &file).is_err());
        assert!(
            fs.lock_exclusive(&file, Duration::from_millis(1)).is_err(),
            "no lock file may be made or locked through the link"
        );
        assert!(fs.open_in_place(&scope(), &file).is_err());
        assert!(fs.truncate(&scope(), &file, 0).is_err());
        assert!(
            fs.set_meta(&scope(), &file, &MetaChange::default())
                .is_err()
        );
        let meta = crate::system_fs()
            .extended_metadata(
                &AbsPath::new(outside.join("other")).unwrap(),
                Follow::NoFollow,
            )
            .unwrap();
        assert!(fs.restore_meta(&scope(), &file, &meta).is_err());
        assert!(
            fs.create_node(&scope(), &file, SpecialNode::fifo(), Some(0o600))
                .is_err()
        );
        untouched(&outside);
    }

    /// Checks that descriptors do not move or remove through a link in the log chain.
    #[test]
    fn descriptors_do_not_move_or_remove_through_a_link_in_the_log_chain() {
        let root = tempfile::tempdir().unwrap();
        let (fs, file, outside, ops) = planted_link(root.path());
        let state = root.path().join("state");
        let other = AbsPath::new(ops.join("other")).unwrap();
        let tree = AbsPath::new(ops.join("tree")).unwrap();
        let inside = AbsPath::new(state.join("inside")).unwrap();
        std::fs::write(inside.as_path(), b"inside").unwrap();
        for mode in [RenameMode::Replace, RenameMode::NoReplace] {
            assert!(fs.rename(&scope(), &file, &other, mode).is_err());
            assert!(fs.rename(&scope(), &inside, &other, mode).is_err());
            assert!(fs.rename(&scope(), &file, &inside, mode).is_err());
        }
        assert!(fs.exchange(&scope(), &file, &other).is_err());
        assert!(fs.exchange(&scope(), &inside, &other).is_err());
        assert!(fs.hard_link(&scope(), &file, &other).is_err());
        assert!(fs.hard_link(&scope(), &inside, &other).is_err());
        assert!(fs.remove_file(&scope(), &file).is_err());
        assert!(fs.remove_dir(&scope(), &tree).is_err());
        assert!(fs.remove_tree(&scope(), &tree, 2).is_err());
        assert!(fs.copy_file(&scope(), &file, &inside).is_err());
        assert!(
            fs.replace_with_backup(&scope(), &file, &other, &inside)
                .is_err()
        );
        assert_eq!(std::fs::read(inside.as_path()).unwrap(), b"inside");
        untouched(&outside);
    }

    /// Checks that descriptors read move and remove inside the log.
    #[test]
    fn descriptors_read_move_and_remove_inside_the_log() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        let ops = state.join(".nurt/ops");
        std::fs::create_dir_all(&ops).unwrap();
        std::fs::write(ops.join("file"), b"inside").unwrap();
        let fs = descriptor_fs(&state);
        let path = |name: &str| AbsPath::new(ops.join(name)).unwrap();
        assert_eq!(
            fs.metadata(&path("file"), Follow::NoFollow).unwrap().size,
            6
        );
        let mut text = String::new();
        fs.open_read(&path("file"))
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "inside");
        assert_eq!(
            fs.content_hash(&path("file")).unwrap(),
            fs.content_hash(&path("file")).unwrap()
        );
        assert!(
            fs.extended_metadata(&path("file"), Follow::NoFollow)
                .unwrap()
                .link_target
                .is_none()
        );
        fs.rename(
            &scope(),
            &path("file"),
            &path("moved"),
            RenameMode::NoReplace,
        )
        .unwrap();
        fs.truncate(&scope(), &path("moved"), 2).unwrap();
        assert_eq!(
            fs.metadata(&path("moved"), Follow::NoFollow).unwrap().size,
            2
        );
        fs.hard_link(&scope(), &path("moved"), &path("linked"))
            .unwrap();
        fs.exchange(&scope(), &path("moved"), &path("linked"))
            .unwrap();
        let names: Vec<_> = fs
            .read_dir(&AbsPath::new(&ops).unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().name)
            .collect();
        assert_eq!(names.len(), 2);
        fs.remove_file(&scope(), &path("linked")).unwrap();
        fs.remove_file(&scope(), &path("moved")).unwrap();
        assert!(fs.metadata(&path("moved"), Follow::NoFollow).is_err());
        fs.create_dir(&scope(), &path("tree"), 0o700).unwrap();
        fs.create_new(&scope(), &path("tree/leaf")).unwrap();
        let stats = fs.remove_tree(&scope(), &path("tree"), 2).unwrap();
        assert_eq!((stats.files, stats.directories), (1, 1));
        let lock = fs
            .lock_exclusive(&path("lock"), Duration::from_secs(5))
            .unwrap();
        assert!(
            fs.lock_exclusive(&path("lock"), Duration::from_millis(5))
                .is_err()
        );
        drop(lock);
        // A process started by another test between the open and the close of
        // the descriptor can hold the lock until it executes its program.
        fs.lock_exclusive(&path("lock"), Duration::from_secs(5))
            .unwrap();
    }

    const ATTRIBUTE: &str = "user.nurt-account-test";

    /// Returns the value of the test attribute of the path when it is set.
    fn attribute_of(path: &Path) -> Option<Vec<u8>> {
        xattr::get(path, ATTRIBUTE).ok().flatten()
    }

    /// Covers the case: descriptors change metadata and restore it on the open entry.
    #[test]
    fn descriptors_change_metadata_and_restore_it_on_the_open_entry() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        let ops = state.join(".nurt/ops");
        std::fs::create_dir_all(&ops).unwrap();
        let file = ops.join("file");
        std::fs::write(&file, b"inside").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        if xattr::set(&file, ATTRIBUTE, b"before").is_err() {
            return;
        }
        let fs = descriptor_fs(&state);
        let target = AbsPath::new(&file).unwrap();
        let kept = fs.extended_metadata(&target, Follow::NoFollow).unwrap();
        assert_eq!(kept.xattrs.len(), 1);

        let change = MetaChange {
            mode: Some(0o600),
            set_xattrs: vec![Xattr {
                name: ATTRIBUTE.into(),
                value: b"after".to_vec(),
            }],
            modified_ns: Some(1_000_000_000),
            ..MetaChange::default()
        };
        fs.set_meta(&scope(), &target, &change).unwrap();
        let now = std::fs::metadata(&file).unwrap();
        assert_eq!(now.permissions().mode() & 0o777, 0o600);
        assert_eq!(now.mtime(), 1);
        assert_eq!(attribute_of(&file).as_deref(), Some(&b"after"[..]));

        let report = fs.restore_meta(&scope(), &target, &kept).unwrap();
        assert!(report.is_complete(), "{report:?}");
        let back = std::fs::metadata(&file).unwrap();
        assert_eq!(back.permissions().mode() & 0o777, 0o640);
        assert_eq!(attribute_of(&file).as_deref(), Some(&b"before"[..]));
        assert_eq!(std::fs::read(&file).unwrap(), b"inside");

        let link = ops.join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let through = AbsPath::new(&link).unwrap();
        assert!(fs.set_meta(&scope(), &through, &change).is_err());
        assert!(fs.restore_meta(&scope(), &through, &kept).is_err());
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }

    /// Covers the case: descriptors make a named pipe with the requested mode.
    #[test]
    fn descriptors_make_a_named_pipe_with_the_requested_mode() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        let ops = state.join(".nurt/ops");
        std::fs::create_dir_all(&ops).unwrap();
        let fs = descriptor_fs(&state);
        let pipe = AbsPath::new(ops.join("pipe")).unwrap();
        fs.create_node(&scope(), &pipe, SpecialNode::fifo(), Some(0o660))
            .unwrap();
        let made = std::fs::symlink_metadata(pipe.as_path()).unwrap();
        assert!(std::os::unix::fs::FileTypeExt::is_fifo(&made.file_type()));
        assert_eq!(made.permissions().mode() & 0o777, 0o660);
        assert!(
            fs.create_node(&scope(), &pipe, SpecialNode::fifo(), None)
                .is_err(),
            "an existing name is not replaced"
        );
        assert!(fs.metadata(&pipe, Follow::NoFollow).is_ok());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
