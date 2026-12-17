// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-fs::linux::handle
// Responsibility:   Open files returned by the Linux back end.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Open files returned by the Linux back end.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsFd, OwnedFd};

use nurt_contracts::fs::{
    AbsPath, Durability, ExtendedMeta, FileLock, FileMeta, FsResult, MetaTransferReport,
    ReadHandle, WriteHandle,
};

use super::meta::{Target, Transfer, stat_fd};
use super::sys::{retry, sys_error};

/// File opened for reading.
pub(super) struct LinuxReadHandle {
    file: File,
    path: AbsPath,
}

impl LinuxReadHandle {
    /// Creates the read handle from the descriptor and the path.
    pub(super) fn new(fd: OwnedFd, path: AbsPath) -> Self {
        Self {
            file: File::from(fd),
            path,
        }
    }
}

impl Read for LinuxReadHandle {
    /// Reads bytes into the buffer.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for LinuxReadHandle {
    /// Moves the position of the file.
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.file.seek(pos)
    }
}

impl ReadHandle for LinuxReadHandle {
    /// Returns the metadata of the file.
    fn meta(&self) -> FsResult<FileMeta> {
        stat_fd(self.file.as_fd(), "meta", self.path.as_path())
    }
}

/// File opened for writing.
pub(super) struct LinuxWriteHandle {
    file: File,
    path: AbsPath,
}

impl LinuxWriteHandle {
    /// Creates the write handle from the descriptor and the path.
    pub(super) fn new(fd: OwnedFd, path: AbsPath) -> Self {
        Self {
            file: File::from(fd),
            path,
        }
    }
}

impl Write for LinuxWriteHandle {
    /// Writes the buffer to the file.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }

    /// Flushes the file.
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Seek for LinuxWriteHandle {
    /// Moves the position of the file.
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.file.seek(pos)
    }
}

impl WriteHandle for LinuxWriteHandle {
    /// Returns the path of the file.
    fn path(&self) -> &AbsPath {
        &self.path
    }

    /// Synchronizes the file with the durability. A special file that does
    /// not support synchronization (`EINVAL`, for example `/dev/null`) has no
    /// data to make durable, so the call succeeds.
    fn sync(&mut self, durability: Durability) -> FsResult<()> {
        let fd = self.file.as_fd();
        let result = match durability {
            Durability::Data => retry(|| rustix::fs::fdatasync(fd)),
            Durability::Full => retry(|| rustix::fs::fsync(fd)),
        };
        match result {
            Err(rustix::io::Errno::INVAL) => Ok(()),
            result => result.map_err(|errno| sys_error(errno, "sync", self.path.as_path())),
        }
    }

    /// Sets the length of the file.
    fn set_length(&mut self, length: u64) -> FsResult<()> {
        retry(|| rustix::fs::ftruncate(self.file.as_fd(), length))
            .map_err(|errno| sys_error(errno, "set_length", self.path.as_path()))
    }

    /// Applies the extended metadata to the file.
    fn apply_meta(&mut self, meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
        let fd = self.file.as_fd();
        Transfer {
            target: Target::Fd(fd),
            flags_fd: Some(fd),
            symlink: false,
            report: self.path.as_path(),
        }
        .apply(meta)
    }
}

/// Exclusive `flock` lock; the kernel releases it when the descriptor is
/// closed, including when the process is killed.
pub(super) struct LinuxFileLock {
    _fd: OwnedFd,
    path: AbsPath,
}

impl LinuxFileLock {
    /// Creates the lock from the descriptor and the path.
    pub(super) fn new(fd: OwnedFd, path: AbsPath) -> Self {
        Self { _fd: fd, path }
    }
}

impl FileLock for LinuxFileLock {
    /// Returns the path of the lock.
    fn path(&self) -> &AbsPath {
        &self.path
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
