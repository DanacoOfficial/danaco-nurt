// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/ops.rs
// Responsibility:   The operations of the fs binding on owned data, usable on the loop and on the thread pool.
// Dependencies:     std, nurt_fs, crate::bindings::fs::{plan, fdio, stat, errmap, codec}
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The operations of the `fs` binding.
//!
//! Every function takes owned arguments and returns a [`Reply`] or an
//! [`FsFailure`]. They touch no JavaScript value, so the same function runs
//! inline for a synchronous call and on the thread pool for a callback or a
//! promise. `request` of the parent module turns the reply into a JavaScript
//! value on the thread of the loop.

use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

use nurt_contracts::fs::LinkKind;
use nurt_js::{JsResult, Scope, Value};

use super::codec::{Encoding, path_bytes};
use super::constants::{UV_DIRENT_DIR, UV_DIRENT_FILE, UV_DIRENT_LINK, UV_DIRENT_UNKNOWN};
#[cfg(unix)]
use super::constants::{UV_DIRENT_BLOCK, UV_DIRENT_CHAR, UV_DIRENT_FIFO, UV_DIRENT_SOCKET};
use super::errmap::{FsFailure, OpResult, named, uv_failure, uv_failure2};
use super::fdio::{self, flags};
use super::plan::{self, Step};
use super::stat::{StatFsRecord, StatRecord};
use crate::uv::{self, UvException};

/// Code that builds a JavaScript value on the thread of the loop, for a
/// result that is more than data (a handle object, for instance). The code
/// travels from the thread pool, so it holds no engine value, only
/// [`Persistent`](nurt_js::Persistent) handles and plain data.
#[allow(clippy::type_complexity, reason = "the closure type is the whole contract of the builder")]
pub struct Builder(pub Box<dyn FnOnce(&mut dyn Scope) -> JsResult<Value> + Send>);

impl std::fmt::Debug for Builder {
    /// Writes the description of the failure.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Builder")
    }
}

/// The result of an operation, before it becomes a JavaScript value.
#[derive(Debug)]
pub enum Reply {
    /// `undefined`.
    Undefined,
    /// `null`.
    Null,
    /// The entries that `DirHandle.read` returns: names and types in turn.
    DirEntries {
        /// Name and `UV_DIRENT_*` of every entry.
        entries: Vec<(Vec<u8>, u8)>,
        /// Encoding of the names.
        encoding: Encoding,
    },
    /// A value that the loop builds.
    Build(Builder),
    /// An integer.
    Int(i64),
    /// A boolean.
    Bool(bool),
    /// UTF-8 text.
    Text(String),
    /// The bytes of a name in the encoding the caller asked for.
    Named(Vec<u8>, Encoding),
    /// A `Buffer` with the bytes.
    Bytes(Vec<u8>),
    /// A stat record.
    Stat(StatRecord),
    /// A statfs record.
    StatFs(StatFsRecord),
    /// The names of a directory and, when asked for, their types.
    Names {
        /// Names in the encoding.
        names: Vec<Vec<u8>>,
        /// `UV_DIRENT_*` of every name.
        types: Option<Vec<u8>>,
        /// Encoding of the names.
        encoding: Encoding,
    },
    /// The result of a recursive read of a directory.
    Recursive {
        /// Entries; relative paths without types, plain names with types.
        names: Vec<Vec<u8>>,
        /// Types, when asked for.
        types: Option<Vec<u8>>,
        /// Number of entries of every directory.
        counts: Vec<u32>,
        /// Relative path of every directory.
        dirs: Vec<Vec<u8>>,
        /// Encoding of the names.
        encoding: Encoding,
    },
    /// Bytes for the buffer of a read.
    ReadInto(Vec<u8>),
    /// Bytes for the buffers of a vectored read, one chunk per buffer.
    ReadIntoMany(Vec<Vec<u8>>),
    /// A file descriptor.
    Fd(i32),
    /// A file descriptor that becomes a `FileHandle`.
    FileHandle(i32),
    /// A path and a descriptor of a temporary file.
    Temp {
        /// Path in the encoding.
        path: Vec<u8>,
        /// Encoding of the path.
        encoding: Encoding,
        /// Descriptor.
        fd: i32,
    },
    /// The result of `ReadFileJob`.
    ReadFile {
        /// The content when the file was read whole.
        buffer: Option<Vec<u8>>,
        /// The open descriptor when the file was handed back, otherwise -1.
        fd: i32,
        /// Size of the file that was handed back.
        size: u64,
        /// Failure of `close`.
        close_error: Option<UvException>,
    },
    /// A special file met by a copy: its kind and path.
    CopySpecial {
        /// `socket`, `fifo` or `unknown`.
        kind: &'static str,
        /// Path of the entry.
        path: String,
    },
}

/// Text of a path for messages.
pub fn text_of(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Builds the failure of an input or output error on the path.
fn io_failure(error: &io::Error, syscall: &str, path: &Path) -> FsFailure {
    uv_failure(uv::from_io_error(error), syscall, &text_of(path))
}

/// Builds the failure of an input or output error on a descriptor.
fn fd_failure(error: &io::Error, syscall: &str) -> FsFailure {
    FsFailure::Uv(UvException::new(uv::from_io_error(error), syscall))
}

/// Builds the failure of the plan with the error number and the path.
fn plan_failure(errno: i32, syscall: &str, path: &Path) -> FsFailure {
    uv_failure(errno, syscall, &text_of(path))
}

/// Builds the failure of the plan with the error number and two paths.
fn plan_failure2(errno: i32, syscall: &str, path: &Path, dest: &Path) -> FsFailure {
    uv_failure2(errno, syscall, &text_of(path), &text_of(dest))
}

/// Name of the system call to report for a failed whole-file write: the
/// errors that come from the data are `write`, all others are `open`.
fn write_syscall(errno: i32) -> &'static str {
    if [
        named("ENOSPC"),
        named("EIO"),
        named("EFBIG"),
        named("EDQUOT"),
    ]
    .contains(&errno)
    {
        "write"
    } else {
        "open"
    }
}

// ----- stat -----------------------------------------------------------------

/// Adds the identity of the platform to the record.
#[cfg(windows)]
fn with_platform_identity(record: StatRecord, path: &Path, follow: bool) -> StatRecord {
    use nurt_contracts::fs::Follow;
    let Ok(absolute) = plan::absolute_path(path) else {
        return record;
    };
    let Ok(target) = nurt_contracts::fs::AbsPath::new(absolute) else {
        return record;
    };
    let fs = nurt_fs::system_fs();
    let mode = if follow {
        Follow::Follow
    } else {
        Follow::NoFollow
    };
    match fs.metadata(&target, mode) {
        Ok(meta) => record.with_identity(meta.file_id.volume, meta.file_id.low, meta.links),
        Err(_) => record,
    }
}

/// Returns the record unchanged, because the platform adds no identity.
#[cfg(not(windows))]
fn with_platform_identity(record: StatRecord, _path: &Path, _follow: bool) -> StatRecord {
    record
}

/// `stat` and `lstat`.
pub fn stat_path(path: &Path, follow: bool) -> OpResult<StatRecord> {
    let syscall = if follow { "stat" } else { "lstat" };
    let meta = if follow {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    }
    .map_err(|error| io_failure(&error, syscall, path))?;
    Ok(with_platform_identity(
        StatRecord::from_metadata(&meta),
        path,
        follow,
    ))
}

/// `fstat`.
pub fn stat_fd(fd: i32) -> OpResult<StatRecord> {
    let meta: Metadata = fdio::fstat(fd).map_err(|error| fd_failure(&error, "fstat"))?;
    Ok(StatRecord::from_metadata(&meta))
}

/// `statfs`.
pub fn statfs_path(path: &Path) -> OpResult<StatFsRecord> {
    #[cfg(unix)]
    {
        fdio::statfs(path).map_err(|error| io_failure(&error, "statfs", path))
    }
    #[cfg(windows)]
    {
        use nurt_contracts::fs::AbsPath;
        let absolute =
            plan::absolute_path(path).map_err(|errno| plan_failure(errno, "statfs", path))?;
        let target =
            AbsPath::new(absolute).map_err(|_| plan_failure(named("EINVAL"), "statfs", path))?;
        let fs = nurt_fs::system_fs();
        let volume = fs
            .volume(&target)
            .map_err(|error| plan_failure(super::errmap::fs_errno(&error), "statfs", path))?;
        let space = fs
            .space(&volume.id)
            .map_err(|error| plan_failure(super::errmap::fs_errno(&error), "statfs", path))?;
        let block = 4096i64;
        Ok(StatFsRecord {
            fields: [
                0,
                block,
                block,
                (space.total / 4096) as i64,
                (space.available / 4096) as i64,
                (space.available / 4096) as i64,
                0,
                0,
            ],
        })
    }
}

/// `access`.
pub fn access_path(path: &Path, mode: i32) -> OpResult<()> {
    fdio::access(path, mode).map_err(|error| io_failure(&error, "access", path))
}

/// `existsSync`: `true` when the path can be reached.
pub fn exists_path(path: &Path) -> bool {
    std::fs::metadata(path).is_ok()
}

/// `internalModuleStat`: 0 for a file, 1 for a directory, a negative libuv
/// code for an error.
pub fn module_stat(path: &Path) -> i64 {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_dir() => 1,
        Ok(_) => 0,
        Err(error) => i64::from(uv::from_io_error(&error)),
    }
}

/// `getFormatOfExtensionlessFile`: 1 for a file that starts with the
/// WebAssembly magic number, 0 otherwise.
pub fn extensionless_format(path: &Path) -> i64 {
    let Ok(fd) = fdio::open(path, flags::O_RDONLY, 0) else {
        return 0;
    };
    let mut signature = [0u8; 4];
    let read = fdio::read(fd, &mut signature, Some(0));
    fdio::close(fd).ok();
    match read {
        Ok(4) if signature == [0x00, 0x61, 0x73, 0x6d] => 1,
        _ => 0,
    }
}

// ----- descriptors ----------------------------------------------------------

/// `open`: returns the descriptor. With the log active, a file that is
/// opened for writing gets a log entry that is closed with the
/// descriptor.
pub fn open_file(path: &Path, open_flags: i32, mode: u32) -> OpResult<i32> {
    let pending = plan::begin_open_write(path, open_flags);
    match fdio::open(path, open_flags, mode) {
        Ok(fd) => {
            if let Some(entry) = pending {
                plan::attach_open_write(fd, entry);
            }
            Ok(fd)
        }
        Err(error) => {
            if let Some(entry) = pending {
                plan::abort_open_write(entry);
            }
            Err(io_failure(&error, "open", path))
        }
    }
}

/// `close`.
pub fn close_fd(fd: i32) -> OpResult<()> {
    let result = fdio::close(fd).map_err(|error| fd_failure(&error, "close"));
    plan::finish_open_write(fd);
    result
}

/// `read`: bytes read at `position` (the current position when `None`).
pub fn read_fd(fd: i32, length: usize, position: Option<u64>) -> OpResult<Vec<u8>> {
    let mut data = vec![0u8; length];
    let count = fdio::read(fd, &mut data, position).map_err(|error| fd_failure(&error, "read"))?;
    data.truncate(count);
    Ok(data)
}

/// `readBuffers`: reads into chunks of the given sizes in turn.
pub fn read_fd_many(fd: i32, sizes: &[usize], position: Option<u64>) -> OpResult<Vec<Vec<u8>>> {
    let mut chunks = Vec::with_capacity(sizes.len());
    let mut at = position;
    for size in sizes {
        let chunk = read_fd(fd, *size, at)?;
        let count = chunk.len();
        let short = count < *size;
        if let Some(start) = at {
            at = Some(start + count as u64);
        }
        chunks.push(chunk);
        if short {
            break;
        }
    }
    Ok(chunks)
}

/// `writeBuffer` and `writeString`: the number of bytes written.
pub fn write_fd(fd: i32, bytes: &[u8], position: Option<u64>) -> OpResult<usize> {
    fdio::write(fd, bytes, position).map_err(|error| fd_failure(&error, "write"))
}

/// `writeBuffers`: writes the chunks one after the other.
pub fn write_fd_many(fd: i32, chunks: &[Vec<u8>], position: Option<u64>) -> OpResult<usize> {
    let mut total = 0usize;
    let mut at = position;
    for chunk in chunks {
        let mut written = 0usize;
        while written < chunk.len() {
            let count = write_fd(
                fd,
                chunk.get(written..).unwrap_or_default(),
                at.map(|start| start + written as u64),
            )?;
            if count == 0 {
                break;
            }
            written += count;
        }
        total += written;
        if let Some(start) = at {
            at = Some(start + written as u64);
        }
    }
    Ok(total)
}

/// `ftruncate`.
pub fn truncate_fd(fd: i32, length: u64) -> OpResult<()> {
    fdio::ftruncate(fd, length).map_err(|error| fd_failure(&error, "ftruncate"))
}

/// `fsync`.
pub fn sync_fd(fd: i32) -> OpResult<()> {
    fdio::fsync(fd).map_err(|error| fd_failure(&error, "fsync"))
}

/// `fdatasync`.
pub fn data_sync_fd(fd: i32) -> OpResult<()> {
    fdio::fdatasync(fd).map_err(|error| fd_failure(&error, "fdatasync"))
}

/// `fchmod`.
pub fn chmod_fd(fd: i32, mode: u32) -> OpResult<()> {
    fdio::fchmod(fd, mode).map_err(|error| fd_failure(&error, "fchmod"))
}

/// `fchown`.
pub fn chown_fd(fd: i32, uid: u32, gid: u32) -> OpResult<()> {
    fdio::fchown(fd, uid, gid).map_err(|error| fd_failure(&error, "fchown"))
}

/// `futimes`.
pub fn utimes_fd(fd: i32, atime: f64, mtime: f64) -> OpResult<()> {
    fdio::futimes(fd, atime, mtime).map_err(|error| fd_failure(&error, "futime"))
}

// ----- whole files ----------------------------------------------------------

/// `readFileUtf8` for a descriptor: everything from the current position.
pub fn read_fd_to_end(fd: i32) -> OpResult<Vec<u8>> {
    fdio::read_to_end_from(fd, None).map_err(|error| fd_failure(&error, "read"))
}

/// `readFileUtf8` for a path.
pub fn read_path_to_end(path: &Path, open_flags: i32) -> OpResult<Vec<u8>> {
    let fd =
        fdio::open(path, open_flags, 0o666).map_err(|error| io_failure(&error, "open", path))?;
    let data = fdio::read_to_end_from(fd, None);
    let closed = fdio::close(fd);
    let data = data.map_err(|error| fd_failure(&error, "read"))?;
    closed.map_err(|error| fd_failure(&error, "close"))?;
    Ok(data)
}

/// `writeFileUtf8` and `WriteFileJob` for a path.
pub fn write_path(path: &Path, bytes: Vec<u8>, open_flags: i32, mode: u32) -> OpResult<()> {
    plan::execute(
        "writeFile",
        vec![Step::WriteFile {
            path: path.to_path_buf(),
            bytes,
            flags: open_flags,
            mode,
        }],
    )
    .map_err(|errno| plan_failure(errno, write_syscall(errno), path))
}

/// `writeFileUtf8` for a descriptor.
pub fn write_fd_all(fd: i32, bytes: &[u8]) -> OpResult<()> {
    fdio::write_all_to(fd, bytes, None).map_err(|error| fd_failure(&error, "write"))
}

/// `ReadFileJob`: opens a file, reads it whole when it is a regular file of
/// at most `limit` bytes, and otherwise hands the open descriptor back.
pub fn read_file_job(path: &Path, open_flags: i32, limit: u64) -> OpResult<Reply> {
    let fd =
        fdio::open(path, open_flags, 0o666).map_err(|error| io_failure(&error, "open", path))?;
    let meta = match fdio::fstat(fd) {
        Ok(meta) => meta,
        Err(error) => {
            fdio::close(fd).ok();
            return Err(fd_failure(&error, "fstat"));
        }
    };
    let regular = meta.is_file();
    let size = if regular { meta.len() } else { 0 };
    if size > limit || !regular {
        return Ok(Reply::ReadFile {
            buffer: None,
            fd,
            size,
            close_error: None,
        });
    }
    let data = fdio::read_to_end_from(fd, None);
    let closed = fdio::close(fd);
    match data {
        Ok(buffer) => Ok(Reply::ReadFile {
            buffer: Some(buffer),
            fd: -1,
            size,
            close_error: closed
                .err()
                .map(|error| UvException::from_io(&error, "close")),
        }),
        Err(error) => Err(fd_failure(&error, "read")),
    }
}

// ----- directories ----------------------------------------------------------

/// `mkdir` without recursion.
pub fn mkdir_one(path: &Path, mode: u32) -> OpResult<()> {
    plan::execute(
        "mkdir",
        vec![Step::Mkdir {
            path: path.to_path_buf(),
            mode,
        }],
    )
    .map_err(|errno| plan_failure(errno, "mkdir", path))
}

/// `mkdir` with `recursive: true`: creates the missing directories and
/// returns the first one that was created.
pub fn mkdir_all(path: &Path, mode: u32) -> OpResult<Option<PathBuf>> {
    let mut missing: Vec<PathBuf> = Vec::new();
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            break;
        }
        match std::fs::metadata(ancestor) {
            Ok(meta) if meta.is_dir() => break,
            Ok(_) if ancestor == path => {
                return Err(plan_failure(named("EEXIST"), "mkdir", path));
            }
            Ok(_) => return Err(plan_failure(named("ENOTDIR"), "mkdir", path)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                missing.push(ancestor.to_path_buf());
            }
            Err(error) => return Err(io_failure(&error, "mkdir", path)),
        }
    }
    if missing.is_empty() {
        return Ok(None);
    }
    missing.reverse();
    let first = missing.first().cloned();
    let steps = missing
        .into_iter()
        .map(|directory| Step::Mkdir {
            path: directory,
            mode,
        })
        .collect();
    plan::execute("mkdir", steps).map_err(|errno| plan_failure(errno, "mkdir", path))?;
    Ok(first)
}

const TEMP_SYMBOLS: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// Returns a random suffix of a name.
fn random_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| num_traits::AsPrimitive::<u64>::as_(elapsed.as_nanos()));
    let mut state = nanos
        ^ (u64::from(std::process::id()) << 32)
        ^ COUNTER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
    let mut text = String::with_capacity(6);
    for _ in 0..6 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        text.push(char::from(TEMP_SYMBOLS.get((state % 62) as usize).copied().unwrap_or(b'0')));
    }
    text
}

/// Returns a temporary path with the prefix.
fn temporary_path(prefix: &Path) -> PathBuf {
    let mut bytes = path_bytes(prefix);
    bytes.extend_from_slice(random_suffix().as_bytes());
    super::codec::path_from_bytes(bytes)
}

/// `mkdtemp`: creates a directory named `prefix` plus six random symbols.
pub fn make_temp_dir(prefix: &Path, encoding: Encoding) -> OpResult<Reply> {
    for _ in 0..100 {
        let candidate = temporary_path(prefix);
        match plan::execute(
            "mkdtemp",
            vec![Step::Mkdir {
                path: candidate.clone(),
                mode: 0o700,
            }],
        ) {
            Ok(()) => return Ok(Reply::Named(path_bytes(&candidate), encoding)),
            Err(errno) if errno == named("EEXIST") => {}
            Err(errno) => {
                let template = format!("{}XXXXXX", text_of(prefix));
                return Err(uv_failure(errno, "mkdtemp", &template));
            }
        }
    }
    let template = format!("{}XXXXXX", text_of(prefix));
    Err(uv_failure(named("EEXIST"), "mkdtemp", &template))
}

/// `mkstemp`: creates and opens a file named `prefix` plus six random
/// symbols.
pub fn make_temp_file(prefix: &Path, encoding: Encoding) -> OpResult<Reply> {
    for _ in 0..100 {
        let candidate = temporary_path(prefix);
        let created = plan::execute(
            "mkstemp",
            vec![Step::WriteFile {
                path: candidate.clone(),
                bytes: Vec::new(),
                flags: flags::O_CREAT | flags::O_EXCL | flags::O_RDWR,
                mode: 0o600,
            }],
        );
        match created {
            Ok(()) => {
                let fd = fdio::open(&candidate, flags::O_RDWR, 0o600)
                    .map_err(|error| io_failure(&error, "mkstemp", &candidate))?;
                return Ok(Reply::Temp {
                    path: path_bytes(&candidate),
                    encoding,
                    fd,
                });
            }
            Err(errno) if errno == named("EEXIST") => {}
            Err(errno) => {
                let template = format!("{}XXXXXX", text_of(prefix));
                return Err(uv_failure(errno, "mkstemp", &template));
            }
        }
    }
    let template = format!("{}XXXXXX", text_of(prefix));
    Err(uv_failure(named("EEXIST"), "mkstemp", &template))
}

/// `rmdir`.
pub fn remove_dir(path: &Path) -> OpResult<()> {
    plan::execute(
        "rmdir",
        vec![Step::RemoveDir {
            path: path.to_path_buf(),
        }],
    )
    .map_err(|errno| plan_failure(errno, "rmdir", path))
}

/// `unlink`.
pub fn remove_file(path: &Path) -> OpResult<()> {
    plan::execute(
        "unlink",
        vec![Step::RemoveFile {
            path: path.to_path_buf(),
        }],
    )
    .map_err(|errno| plan_failure(errno, "unlink", path))
}

/// `rmSync`: removes a file, a link or, with `recursive`, a tree. A missing
/// path is not an error. The errors that can pass (busy, not empty, too many
/// open files, not permitted) are retried `max_retries` times.
pub fn remove_tree(
    path: &Path,
    max_retries: u32,
    recursive: bool,
    retry_delay_ms: u64,
) -> OpResult<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_failure(&error, "rm", path)),
    };
    if meta.is_dir() && !recursive {
        return Err(FsFailure::coded(
            "ERR_FS_EISDIR",
            format!("Path is a directory: {}", text_of(path)),
        ));
    }
    let retryable: Vec<i32> = ["EBUSY", "EMFILE", "ENFILE", "ENOTEMPTY", "EPERM"]
        .iter()
        .map(|name| named(name))
        .collect();
    let mut attempt = 0u32;
    loop {
        let steps = if meta.is_dir() {
            vec![Step::RemoveTree {
                path: path.to_path_buf(),
            }]
        } else {
            vec![Step::RemoveFile {
                path: path.to_path_buf(),
            }]
        };
        match plan::execute("rm", steps) {
            Ok(()) => return Ok(()),
            Err(errno) if errno == named("ENOENT") => return Ok(()),
            Err(errno) if retryable.contains(&errno) && attempt < max_retries => {
                attempt += 1;
                if retry_delay_ms > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(
                        retry_delay_ms * u64::from(attempt),
                    ));
                }
            }
            Err(errno) => return Err(plan_failure(errno, "rm", path)),
        }
    }
}

/// `rename`.
pub fn rename_path(from: &Path, to: &Path) -> OpResult<()> {
    plan::execute(
        "rename",
        vec![Step::Rename {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        }],
    )
    .map_err(|errno| plan_failure2(errno, "rename", from, to))
}

/// `copyFile`.
pub fn copy_file(src: &Path, dst: &Path, mode: i32) -> OpResult<()> {
    plan::execute(
        "copyFile",
        vec![Step::CopyFile {
            src: src.to_path_buf(),
            dst: dst.to_path_buf(),
            mode,
        }],
    )
    .map_err(|errno| plan_failure2(errno, "copyfile", src, dst))
}

/// `symlink`: `target` is stored in the link at `link`. `link_flags` has
/// `UV_FS_SYMLINK_DIR` (1) or `UV_FS_SYMLINK_JUNCTION` (2).
pub fn symlink_path(target: &Path, link: &Path, link_flags: i32) -> OpResult<()> {
    let kind = if link_flags & 2 != 0 {
        LinkKind::Junction
    } else if link_flags & 1 != 0 {
        LinkKind::SymlinkDirectory
    } else {
        LinkKind::SymlinkFile
    };
    plan::execute(
        "symlink",
        vec![Step::Symlink {
            target: target.to_path_buf(),
            link: link.to_path_buf(),
            kind,
        }],
    )
    .map_err(|errno| plan_failure2(errno, "symlink", target, link))
}

/// `link`.
pub fn hard_link_path(existing: &Path, new: &Path) -> OpResult<()> {
    plan::execute(
        "link",
        vec![Step::HardLink {
            existing: existing.to_path_buf(),
            new: new.to_path_buf(),
        }],
    )
    .map_err(|errno| plan_failure2(errno, "link", existing, new))
}

/// `readlink`.
pub fn read_link_path(path: &Path, encoding: Encoding) -> OpResult<Reply> {
    let target = std::fs::read_link(path).map_err(|error| io_failure(&error, "readlink", path))?;
    Ok(Reply::Named(path_bytes(&target), encoding))
}

/// Removes the long path prefix that Windows adds to canonical paths.
pub fn simplified(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.get(1) == Some(&b':') {
            return PathBuf::from(rest);
        }
    }
    path
}

/// `realpath`.
pub fn real_path(path: &Path, encoding: Encoding) -> OpResult<Reply> {
    let real = std::fs::canonicalize(path).map_err(|error| io_failure(&error, "realpath", path))?;
    Ok(Reply::Named(path_bytes(&simplified(real)), encoding))
}

/// `chmod`.
pub fn chmod_path(path: &Path, mode: u32) -> OpResult<()> {
    plan::execute(
        "chmod",
        vec![Step::Chmod {
            path: path.to_path_buf(),
            mode,
        }],
    )
    .map_err(|errno| plan_failure(errno, "chmod", path))
}

/// `chown` and `lchown`.
pub fn chown_path(path: &Path, uid: u32, gid: u32, follow: bool) -> OpResult<()> {
    let syscall = if follow { "chown" } else { "lchown" };
    if follow {
        plan::execute(
            "chown",
            vec![Step::Chown {
                path: path.to_path_buf(),
                uid,
                gid,
            }],
        )
        .map_err(|errno| plan_failure(errno, syscall, path))
    } else {
        fdio::chown(path, uid, gid, false).map_err(|error| io_failure(&error, syscall, path))
    }
}

/// `utimes` and `lutimes`.
pub fn utimes_path(path: &Path, atime: f64, mtime: f64, follow: bool) -> OpResult<()> {
    if follow {
        plan::execute(
            "utimes",
            vec![Step::Utimes {
                path: path.to_path_buf(),
                atime,
                mtime,
            }],
        )
        .map_err(|errno| plan_failure(errno, "utime", path))
    } else {
        fdio::utimes_at(path, atime, mtime, false)
            .map_err(|error| io_failure(&error, "lutime", path))
    }
}

/// Type of a directory entry in the numbering of libuv.
pub fn dirent_type(kind: &std::fs::FileType) -> u8 {
    if kind.is_symlink() {
        return UV_DIRENT_LINK;
    }
    if kind.is_dir() {
        return UV_DIRENT_DIR;
    }
    if kind.is_file() {
        return UV_DIRENT_FILE;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if kind.is_fifo() {
            return UV_DIRENT_FIFO;
        }
        if kind.is_socket() {
            return UV_DIRENT_SOCKET;
        }
        if kind.is_char_device() {
            return UV_DIRENT_CHAR;
        }
        if kind.is_block_device() {
            return UV_DIRENT_BLOCK;
        }
    }
    UV_DIRENT_UNKNOWN
}

/// The entries of a directory, sorted by name as `scandir` returns them,
/// with their types.
pub fn scan_dir(path: &Path) -> io::Result<Vec<(Vec<u8>, u8)>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let kind = match entry.file_type() {
            Ok(kind) => dirent_type(&kind),
            Err(_) => UV_DIRENT_UNKNOWN,
        };
        entries.push((path_bytes(Path::new(&entry.file_name())), kind));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(entries)
}

/// `readdir`.
pub fn read_dir(path: &Path, encoding: Encoding, with_types: bool) -> OpResult<Reply> {
    let entries = scan_dir(path).map_err(|error| io_failure(&error, "scandir", path))?;
    let types = with_types.then(|| entries.iter().map(|entry| entry.1).collect());
    let names = entries.into_iter().map(|entry| entry.0).collect();
    Ok(Reply::Names {
        names,
        types,
        encoding,
    })
}

/// Joins the name to the directory.
fn join_relative(directory: &[u8], name: &[u8]) -> Vec<u8> {
    if directory.is_empty() {
        return name.to_vec();
    }
    let mut joined = directory.to_vec();
    joined.push(std::path::MAIN_SEPARATOR as u8);
    joined.extend_from_slice(name);
    joined
}

/// `readdirRecursive`: walks the tree breadth first.
pub fn read_dir_recursive(path: &Path, encoding: Encoding, with_types: bool) -> OpResult<Reply> {
    let mut names: Vec<Vec<u8>> = Vec::new();
    let mut types: Vec<u8> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut dirs: Vec<Vec<u8>> = Vec::new();
    let mut queue: std::collections::VecDeque<Vec<u8>> = std::collections::VecDeque::new();
    let mut visited: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    queue.push_back(Vec::new());
    while let Some(relative) = queue.pop_front() {
        let directory = if relative.is_empty() {
            path.to_path_buf()
        } else {
            path.join(super::codec::path_from_bytes(relative.clone()))
        };
        if let Ok(real) = std::fs::canonicalize(&directory)
            && !visited.insert(real) {
                continue;
            }
        let entries =
            scan_dir(&directory).map_err(|error| io_failure(&error, "scandir", &directory))?;
        counts.push(num_traits::AsPrimitive::<u32>::as_(entries.len()));
        dirs.push(relative.clone());
        for (name, kind) in entries {
            let child_relative = join_relative(&relative, &name);
            let child = path.join(super::codec::path_from_bytes(child_relative.clone()));
            let descend = match kind {
                UV_DIRENT_DIR => true,
                UV_DIRENT_LINK | UV_DIRENT_UNKNOWN => {
                    std::fs::metadata(&child).is_ok_and(|meta| meta.is_dir())
                }
                _ => false,
            };
            if with_types {
                names.push(name);
                types.push(kind);
            } else {
                names.push(child_relative.clone());
            }
            if descend {
                queue.push_back(child_relative);
            }
        }
    }
    if with_types {
        Ok(Reply::Recursive {
            names,
            types: Some(types),
            counts,
            dirs,
            encoding,
        })
    } else {
        Ok(Reply::Names {
            names,
            types: None,
            encoding,
        })
    }
}

/// `legacyMainResolve`: index of the first candidate that is a file.
pub fn legacy_main_resolve(package: &Path, main: Option<&str>) -> Option<i64> {
    const EXTENSIONS: [&str; 10] = [
        "",
        ".js",
        ".json",
        ".node",
        "/index.js",
        "/index.json",
        "/index.node",
        ".js",
        ".json",
        ".node",
    ];
    let is_file = |candidate: &str| std::fs::metadata(candidate).is_ok_and(|meta| !meta.is_dir());
    if let Some(main) = main {
        let initial = text_of(&package.join(main));
        for (index, extension) in EXTENSIONS.iter().take(7).enumerate() {
            if is_file(&format!("{initial}{extension}")) {
                return Some(num_traits::AsPrimitive::<i64>::as_(index));
            }
        }
    }
    let fallback = text_of(&package.join("index"));
    for (index, extension) in EXTENSIONS.iter().enumerate().skip(7) {
        if is_file(&format!("{fallback}{extension}")) {
            return Some(num_traits::AsPrimitive::<i64>::as_(index));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{simplified, write_syscall};
    use crate::bindings::fs::errmap::named;
    use std::path::PathBuf;

    /// Covers the case: data errors of a whole file write are reported as write.
    #[test]
    fn data_errors_of_a_whole_file_write_are_reported_as_write() {
        assert_eq!(write_syscall(named("ENOSPC")), "write");
        assert_eq!(write_syscall(named("ENOENT")), "open");
    }

    /// Covers the case: the long path prefix is removed from drive paths.
    #[test]
    fn the_long_path_prefix_is_removed_from_drive_paths() {
        assert_eq!(
            simplified(PathBuf::from(r"\\?\C:\temp\a")),
            PathBuf::from(r"C:\temp\a")
        );
        assert_eq!(
            simplified(PathBuf::from(r"\\?\UNC\host\share")),
            PathBuf::from(r"\\host\share")
        );
        assert_eq!(simplified(PathBuf::from("/tmp/a")), PathBuf::from("/tmp/a"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
