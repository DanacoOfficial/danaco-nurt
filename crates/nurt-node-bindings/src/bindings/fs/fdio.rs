// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/fdio.rs
// Responsibility:   Descriptor level input and output of the fs binding (open, read, write, fstat and relatives).
// Dependencies:     std, libc (Unix)
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Descriptor level input and output.
//!
//! Node hands integer descriptors to scripts. On Unix they are the descriptors
//! of the operating system, so that a child process started with
//! `stdio: [fd]` and other bindings see the same files. On Windows the
//! descriptors are the numbers of a table of open files, as the C runtime
//! numbers them for libuv.
//!
//! The module holds no policy: it opens, reads, writes and closes. Changes of
//! the file system by path go through `nurt-fs` in [`ops`](super::ops).

use std::io;

/// Flags of `open(2)` in the numbering of the platform; the same numbers
/// `fs.constants` exports.
pub(crate) mod flags {
    /// Open for reading only.
    pub(crate) const O_RDONLY: i32 = 0;
    /// Open for writing only.
    pub(crate) const O_WRONLY: i32 = 1;
    /// Open for reading and writing.
    pub(crate) const O_RDWR: i32 = 2;
    /// Mask of the access mode.
    pub(crate) const O_ACCMODE: i32 = 3;

    /// Create the file when it does not exist.
    #[cfg(unix)]
    pub(crate) const O_CREAT: i32 = libc::O_CREAT;
    /// Fail when the file exists and `O_CREAT` is set.
    #[cfg(unix)]
    pub(crate) const O_EXCL: i32 = libc::O_EXCL;
    /// Truncate the file to zero length.
    #[cfg(unix)]
    pub(crate) const O_TRUNC: i32 = libc::O_TRUNC;
    /// Append every write to the end of the file.
    #[cfg(unix)]
    pub(crate) const O_APPEND: i32 = libc::O_APPEND;

    /// Create the file when it does not exist.
    #[cfg(windows)]
    pub(crate) const O_CREAT: i32 = 0x100;
    /// Fail when the file exists and `O_CREAT` is set.
    #[cfg(windows)]
    pub(crate) const O_EXCL: i32 = 0x400;
    /// Truncate the file to zero length.
    #[cfg(windows)]
    pub(crate) const O_TRUNC: i32 = 0x200;
    /// Append every write to the end of the file.
    #[cfg(windows)]
    pub(crate) const O_APPEND: i32 = 0x8;
}

/// `true` when the flags ask for a change of the file: writing, creating,
/// truncating or appending.
pub(crate) fn flags_change_file(open_flags: i32) -> bool {
    open_flags & flags::O_ACCMODE != flags::O_RDONLY
        || open_flags & (flags::O_CREAT | flags::O_TRUNC | flags::O_APPEND) != 0
}

#[cfg(unix)]
mod imp {
    #![allow(
        unsafe_code,
        reason = "descriptor level system calls: every block states its safety conditions"
    )]

    use std::ffi::CString;
    use std::fs::Metadata;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use super::super::stat::StatFsRecord;

    /// Largest transfer of one system call; larger requests are shortened.
    const MAX_TRANSFER: usize = 0x7fff_f000;

    /// Converts the path to a C string.
    fn c_path(path: &Path) -> io::Result<CString> {
        CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))
    }

    /// Converts the result of a call to a result.
    fn check(result: libc::c_int) -> io::Result<()> {
        if result == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Repeats the call while it is interrupted.
    fn retry<T>(mut call: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        loop {
            match call() {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                other => return other,
            }
        }
    }

    /// Opens a file; the descriptor is not inherited by child processes.
    pub(crate) fn open(path: &Path, open_flags: i32, mode: u32) -> io::Result<i32> {
        let c_path = c_path(path)?;
        retry(|| {
            // SAFETY: `c_path` is a NUL terminated string that lives for the
            // whole call; the mode is passed as the unsigned int that the
            // variadic `open` reads.
            let fd = unsafe {
                libc::open(
                    c_path.as_ptr(),
                    open_flags | libc::O_CLOEXEC,
                    mode as libc::c_uint,
                )
            };
            if fd == -1 {
                Err(io::Error::last_os_error())
            } else {
                Ok(fd)
            }
        })
    }

    /// Closes a descriptor.
    pub(crate) fn close(fd: i32) -> io::Result<()> {
        // SAFETY: closing an integer descriptor has no memory effects; an
        // invalid descriptor makes the call fail with EBADF.
        let result = unsafe { libc::close(fd) };
        if result == -1 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                return Ok(());
            }
            return Err(error);
        }
        Ok(())
    }

    /// Reads at the position, or at the current position of the descriptor
    /// when `position` is `None`.
    pub(crate) fn read(fd: i32, buffer: &mut [u8], position: Option<u64>) -> io::Result<usize> {
        let length = buffer.len().min(MAX_TRANSFER);
        retry(|| {
            // SAFETY: `buffer` is a writable region of at least `length`
            // bytes for the whole call.
            let count = unsafe {
                match position {
                    Some(at) => {
                        libc::pread(fd, buffer.as_mut_ptr().cast(), length, num_traits::AsPrimitive::<libc::off_t>::as_(at))
                    }
                    None => libc::read(fd, buffer.as_mut_ptr().cast(), length),
                }
            };
            if count < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(num_traits::AsPrimitive::<usize>::as_(count))
            }
        })
    }

    /// Writes at the position, or at the current position of the descriptor
    /// when `position` is `None`.
    pub(crate) fn write(fd: i32, buffer: &[u8], position: Option<u64>) -> io::Result<usize> {
        let length = buffer.len().min(MAX_TRANSFER);
        retry(|| {
            // SAFETY: `buffer` is a readable region of at least `length`
            // bytes for the whole call.
            let count = unsafe {
                match position {
                    Some(at) => libc::pwrite(fd, buffer.as_ptr().cast(), length, num_traits::AsPrimitive::<libc::off_t>::as_(at)),
                    None => libc::write(fd, buffer.as_ptr().cast(), length),
                }
            };
            if count < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(num_traits::AsPrimitive::<usize>::as_(count))
            }
        })
    }

    /// Metadata of an open descriptor.
    pub(crate) fn fstat(fd: i32) -> io::Result<Metadata> {
        use std::os::fd::FromRawFd;
        // SAFETY: the descriptor stays owned by the caller; `ManuallyDrop`
        // keeps the temporary `File` from closing it.
        let file = std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(fd) });
        file.metadata()
    }

    /// Flushes data and metadata to the device.
    pub(crate) fn fsync(fd: i32) -> io::Result<()> {
        // SAFETY: no memory is passed.
        retry(|| check(unsafe { libc::fsync(fd) }))
    }

    /// Flushes the data of the file; on systems without `fdatasync` it is
    /// `fsync`.
    pub(crate) fn fdatasync(fd: i32) -> io::Result<()> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            // SAFETY: no memory is passed.
            retry(|| check(unsafe { libc::fdatasync(fd) }))
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            fsync(fd)
        }
    }

    /// Sets the length of an open file.
    pub(crate) fn ftruncate(fd: i32, length: u64) -> io::Result<()> {
        // SAFETY: no memory is passed.
        retry(|| check(unsafe { libc::ftruncate(fd, num_traits::AsPrimitive::<libc::off_t>::as_(length)) }))
    }

    /// Changes the permission bits of an open file.
    pub(crate) fn fchmod(fd: i32, mode: u32) -> io::Result<()> {
        // SAFETY: no memory is passed.
        retry(|| check(unsafe { libc::fchmod(fd, mode as libc::mode_t) }))
    }

    /// Changes the owner of an open file.
    pub(crate) fn fchown(fd: i32, uid: u32, gid: u32) -> io::Result<()> {
        // SAFETY: no memory is passed.
        retry(|| check(unsafe { libc::fchown(fd, uid as libc::uid_t, gid as libc::gid_t) }))
    }

    /// Changes the owner of a path; `follow` selects `chown` or `lchown`.
    pub(crate) fn chown(path: &Path, uid: u32, gid: u32, follow: bool) -> io::Result<()> {
        let c_path = c_path(path)?;
        retry(|| {
            // SAFETY: `c_path` is a NUL terminated string that lives for the
            // whole call.
            check(unsafe {
                if follow {
                    libc::chown(c_path.as_ptr(), uid as libc::uid_t, gid as libc::gid_t)
                } else {
                    libc::lchown(c_path.as_ptr(), uid as libc::uid_t, gid as libc::gid_t)
                }
            })
        })
    }

    /// Converts the seconds to a time specification.
    fn timespec_of(seconds: f64) -> libc::timespec {
        // SAFETY: `timespec` is a plain structure of integers; all-zero is a
        // valid value.
        let mut spec: libc::timespec = unsafe { std::mem::zeroed() };
        let whole = seconds.floor();
        let nanos = ((seconds - whole) * 1e9).round().clamp(0.0, 999_999_999.0);
        spec.tv_sec = num_traits::AsPrimitive::<_>::as_(whole);
        spec.tv_nsec = num_traits::AsPrimitive::<_>::as_(nanos);
        spec
    }

    /// Sets the access and modification times (seconds since the epoch) of
    /// an open file.
    pub(crate) fn futimes(fd: i32, atime: f64, mtime: f64) -> io::Result<()> {
        let times = [timespec_of(atime), timespec_of(mtime)];
        // SAFETY: `times` holds the two `timespec` values the call reads.
        retry(|| check(unsafe { libc::futimens(fd, times.as_ptr()) }))
    }

    /// Sets the times of a path; `follow` false changes a symbolic link
    /// itself.
    pub(crate) fn utimes_at(path: &Path, atime: f64, mtime: f64, follow: bool) -> io::Result<()> {
        let c_path = c_path(path)?;
        let times = [timespec_of(atime), timespec_of(mtime)];
        let flag = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
        retry(|| {
            // SAFETY: `c_path` is a NUL terminated string and `times` holds the
            // two `timespec` values the call reads; both live for the whole call.
            check(unsafe { libc::utimensat(libc::AT_FDCWD, c_path.as_ptr(), times.as_ptr(), flag) })
        })
    }

    /// Checks the access of the process to a path; `mode` is a combination
    /// of `F_OK`, `R_OK`, `W_OK` and `X_OK`.
    pub(crate) fn access(path: &Path, mode: i32) -> io::Result<()> {
        let c_path = c_path(path)?;
        // SAFETY: `c_path` is a NUL terminated string that lives for the
        // whole call.
        retry(|| check(unsafe { libc::access(c_path.as_ptr(), mode) }))
    }

    /// Permission bits that the process removes from new files.
    pub(crate) fn process_umask() -> u32 {
        // SAFETY: `umask` only exchanges the mask of the process; the old
        // value is restored at once.
        let mask = unsafe { libc::umask(0o022) };
        // SAFETY: as above.
        unsafe { libc::umask(mask) };
        mask as u32
    }

    /// Figures of the file system that holds a path.
    pub(crate) fn statfs(path: &Path) -> io::Result<StatFsRecord> {
        let c_path = c_path(path)?;
        // SAFETY: `statfs` is a plain structure of integers; all-zero is a
        // valid value that the call overwrites.
        let mut data: libc::statfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c_path` is a NUL terminated string and `data` is a valid
        // writable structure; both live for the whole call.
        retry(|| check(unsafe { libc::statfs(c_path.as_ptr(), &mut data) }))?;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let fragment = data.f_frsize as i64;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let fragment = data.f_bsize as i64;
        Ok(StatFsRecord {
            fields: [
                data.f_type as i64,
                data.f_bsize as i64,
                fragment,
                num_traits::AsPrimitive::<i64>::as_(data.f_blocks),
                num_traits::AsPrimitive::<i64>::as_(data.f_bfree),
                num_traits::AsPrimitive::<i64>::as_(data.f_bavail),
                num_traits::AsPrimitive::<i64>::as_(data.f_files),
                num_traits::AsPrimitive::<i64>::as_(data.f_ffree),
            ],
        })
    }
}

#[cfg(windows)]
mod imp {
    use std::collections::BTreeMap;
    use std::fs::{File, Metadata, OpenOptions};
    use std::io::{self, Read, Write};
    use std::os::windows::fs::{FileExt, OpenOptionsExt};
    use std::path::Path;
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::flags;

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FIRST_DESCRIPTOR: i32 = 3;

    type Table = Mutex<BTreeMap<i32, Arc<File>>>;

    /// Returns the table of the open files.
    fn table() -> &'static Table {
        static TABLE: OnceLock<Table> = OnceLock::new();
        TABLE.get_or_init(|| Mutex::new(BTreeMap::new()))
    }

    /// Returns the file of the descriptor.
    fn lookup(fd: i32) -> io::Result<Arc<File>> {
        let guard = table().lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .get(&fd)
            .cloned()
            .ok_or_else(|| io::Error::from_raw_os_error(6))
    }

    /// Opens a file and returns the number under which the table holds it.
    pub(crate) fn open(path: &Path, open_flags: i32, _mode: u32) -> io::Result<i32> {
        let access = open_flags & flags::O_ACCMODE;
        let create = open_flags & flags::O_CREAT != 0;
        let exclusive = open_flags & flags::O_EXCL != 0;
        let truncate = open_flags & flags::O_TRUNC != 0;
        let append = open_flags & flags::O_APPEND != 0;
        let mut options = OpenOptions::new();
        match access {
            flags::O_RDONLY => {
                options.read(true);
                if create || truncate {
                    options.write(true);
                }
            }
            flags::O_WRONLY => {
                options.write(true);
            }
            _ => {
                options.read(true).write(true);
            }
        }
        if append {
            options.append(true);
        }
        if create && exclusive {
            options.create_new(true);
        } else if create {
            options.create(true);
        }
        if truncate && !append {
            options.truncate(true);
        }
        options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        let file = options.open(path)?;
        let mut guard = table().lock().unwrap_or_else(PoisonError::into_inner);
        let mut fd = FIRST_DESCRIPTOR;
        while guard.contains_key(&fd) {
            fd += 1;
        }
        guard.insert(fd, Arc::new(file));
        Ok(fd)
    }

    /// Takes over a `HANDLE` of the operating system as a descriptor of the
    /// table, as `_open_osfhandle` does for `fs.createReadStream` with
    /// `windowsHandle`: closing the descriptor closes the handle.
    pub(crate) fn adopt_handle(handle: isize) -> io::Result<i32> {
        use std::os::windows::io::{FromRawHandle, RawHandle};
        // 0 and INVALID_HANDLE_VALUE (-1) name no object; ERROR_INVALID_HANDLE.
        if handle == 0 || handle == -1 {
            return Err(io::Error::from_raw_os_error(6));
        }
        // SAFETY: the caller gives the ownership of an open handle to the
        // descriptor, as `_open_osfhandle` requires; the table closes it once.
        #[allow(unsafe_code, reason = "the handle of `windowsHandle` becomes a file, as `_open_osfhandle` does")]
        let file = unsafe { File::from_raw_handle(handle as RawHandle) };
        let mut guard = table().lock().unwrap_or_else(PoisonError::into_inner);
        let mut fd = FIRST_DESCRIPTOR;
        while guard.contains_key(&fd) {
            fd += 1;
        }
        guard.insert(fd, Arc::new(file));
        Ok(fd)
    }

    /// Closes a descriptor of the table.
    pub(crate) fn close(fd: i32) -> io::Result<()> {
        let mut guard = table().lock().unwrap_or_else(PoisonError::into_inner);
        match guard.remove(&fd) {
            Some(_) => Ok(()),
            None => Err(io::Error::from_raw_os_error(6)),
        }
    }

    /// Reads at the position, or at the current position when `position` is
    /// `None`; descriptor 0 reads the standard input.
    pub(crate) fn read(fd: i32, buffer: &mut [u8], position: Option<u64>) -> io::Result<usize> {
        if fd == 0 {
            return io::stdin().read(buffer);
        }
        let file = lookup(fd)?;
        match position {
            Some(at) => file.seek_read(buffer, at),
            None => (&*file).read(buffer),
        }
    }

    /// Writes at the position, or at the current position when `position` is
    /// `None`; descriptors 1 and 2 write the standard streams.
    pub(crate) fn write(fd: i32, buffer: &[u8], position: Option<u64>) -> io::Result<usize> {
        match fd {
            1 => {
                let mut out = io::stdout().lock();
                let count = out.write(buffer)?;
                out.flush()?;
                return Ok(count);
            }
            2 => {
                let mut err = io::stderr().lock();
                let count = err.write(buffer)?;
                err.flush()?;
                return Ok(count);
            }
            _ => {}
        }
        let file = lookup(fd)?;
        match position {
            Some(at) => file.seek_write(buffer, at),
            None => (&*file).write(buffer),
        }
    }

    /// Metadata of an open file.
    pub(crate) fn fstat(fd: i32) -> io::Result<Metadata> {
        lookup(fd)?.metadata()
    }

    /// Flushes data and metadata to the device.
    pub(crate) fn fsync(fd: i32) -> io::Result<()> {
        lookup(fd)?.sync_all()
    }

    /// Flushes the data of the file.
    pub(crate) fn fdatasync(fd: i32) -> io::Result<()> {
        lookup(fd)?.sync_data()
    }

    /// Sets the length of an open file.
    pub(crate) fn ftruncate(fd: i32, length: u64) -> io::Result<()> {
        lookup(fd)?.set_len(length)
    }

    /// Sets or clears the read-only attribute of an open file.
    pub(crate) fn fchmod(fd: i32, mode: u32) -> io::Result<()> {
        let file = lookup(fd)?;
        let mut permissions = file.metadata()?.permissions();
        permissions.set_readonly(mode & 0o200 == 0);
        file.set_permissions(permissions)
    }

    /// Ownership does not exist on Windows; the call succeeds, as in libuv.
    pub(crate) fn fchown(fd: i32, _uid: u32, _gid: u32) -> io::Result<()> {
        lookup(fd).map(|_| ())
    }

    /// Ownership does not exist on Windows; the call succeeds, as in libuv.
    pub(crate) fn chown(_path: &Path, _uid: u32, _gid: u32, _follow: bool) -> io::Result<()> {
        Ok(())
    }

    /// Converts the seconds to a system time.
    fn system_time(seconds: f64) -> SystemTime {
        if seconds >= 0.0 {
            UNIX_EPOCH + Duration::from_secs_f64(seconds)
        } else {
            UNIX_EPOCH - Duration::from_secs_f64(-seconds)
        }
    }

    /// Sets the access and modification times (seconds since the epoch) of
    /// an open file.
    pub(crate) fn futimes(fd: i32, atime: f64, mtime: f64) -> io::Result<()> {
        let times = std::fs::FileTimes::new()
            .set_accessed(system_time(atime))
            .set_modified(system_time(mtime));
        lookup(fd)?.set_times(times)
    }

    /// Sets the times of a path; a link is always followed on Windows.
    pub(crate) fn utimes_at(path: &Path, atime: f64, mtime: f64, _follow: bool) -> io::Result<()> {
        let times = std::fs::FileTimes::new()
            .set_accessed(system_time(atime))
            .set_modified(system_time(mtime));
        OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?
            .set_times(times)
    }

    /// Checks that a path exists and, for write access, is not read-only.
    pub(crate) fn access(path: &Path, mode: i32) -> io::Result<()> {
        let meta = std::fs::metadata(path)?;
        if mode & 2 != 0 && !meta.is_dir() && meta.permissions().readonly() {
            return Err(io::Error::from_raw_os_error(5));
        }
        Ok(())
    }

    /// Permission bits that the process removes from new files; Windows has
    /// no mask.
    pub(crate) fn process_umask() -> u32 {
        0
    }
}

pub(crate) use imp::*;

/// Reads from the current position of a descriptor until the end of the
/// file or until `limit` bytes were read.
pub(crate) fn read_to_end_from(fd: i32, limit: Option<usize>) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let wanted = match limit {
            Some(max) if data.len() >= max => break,
            Some(max) => chunk.len().min(max - data.len()),
            None => chunk.len(),
        };
        let count = read(fd, chunk.get_mut(..wanted).unwrap_or_default(), None)?;
        if count == 0 {
            break;
        }
        data.extend_from_slice(chunk.get(..count).unwrap_or_default());
    }
    Ok(data)
}

/// Writes the whole of `bytes` to a descriptor.
pub(crate) fn write_all_to(fd: i32, bytes: &[u8], position: Option<u64>) -> io::Result<()> {
    let mut written = 0usize;
    while written < bytes.len() {
        let at = position.map(|start| start + written as u64);
        let count = write(fd, bytes.get(written..).unwrap_or_default(), at)?;
        if count == 0 {
            return Err(io::Error::from(io::ErrorKind::WriteZero));
        }
        written += count;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
