// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/wasi.rs
// Responsibility:   The internalBinding('wasi') binding: the WASI class with the system calls of wasi_snapshot_preview1.
// Dependencies:     nurt_js, crate::bindings::webassembly, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `wasi` binding.
//!
//! `lib/wasi.js` constructs `new WASI(args, env, preopens, stdio)` and uses the
//! object as the import namespace `wasi_snapshot_preview1` of a WebAssembly
//! instance: every own enumerable function of the object is a system call. The
//! system calls read and write the linear memory that `_setMemory(memory)`
//! received, through `crate::bindings::webassembly::with_memory`.
//!
//! Implemented: the arguments and the environment, the clocks, random bytes,
//! `proc_exit`, `sched_yield`, `poll_oneoff` (clock subscriptions; descriptor
//! subscriptions are ready at once), the descriptors of standard input, output
//! and error, regular files and directories (`fd_*`, `path_*`) below the
//! preopened directories, and the reading of directories. Sockets, hard links
//! and symbolic links answer `ENOSYS` or `ENOTSUP`. A path that leaves its
//! preopened directory answers `ENOTCAPABLE`. The rights of a descriptor are
//! not tracked; the access mode follows the requested rights.

#![allow(
    unsafe_code,
    reason = "a descriptor number from the embedder is borrowed once to duplicate it"
)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use nurt_js::{JsResult, PropertyKey, Scope, ScopeExt, Value};

use crate::bindings::webassembly::with_memory;
use crate::environment::Environment;
use crate::errors;

const ESUCCESS: u32 = 0;
const EBADF: u32 = 8;
const EEXIST: u32 = 20;
const EFAULT: u32 = 21;
const EINVAL: u32 = 28;
const EIO: u32 = 29;
const EISDIR: u32 = 31;
const ENOENT: u32 = 44;
const ENOSYS: u32 = 52;
const ENOTDIR: u32 = 54;
const ENOTEMPTY: u32 = 55;
const ENOTSUP: u32 = 58;
const EACCES: u32 = 2;
const ENOTCAPABLE: u32 = 76;

const FILETYPE_UNKNOWN: u8 = 0;
const FILETYPE_CHARACTER_DEVICE: u8 = 2;
const FILETYPE_DIRECTORY: u8 = 3;
const FILETYPE_REGULAR_FILE: u8 = 4;
const FILETYPE_SYMBOLIC_LINK: u8 = 7;

/// The rights that allow writing.
const WRITE_RIGHTS: u64 = (1 << 6) | (1 << 8) | (1 << 22);

enum Descriptor {
    Standard(i32),
    File { file: File, append: bool },
    Directory { host: PathBuf, guest: Option<String> },
}

struct Wasi {
    args: Vec<String>,
    environment: Vec<String>,
    stdio: [i32; 3],
    memory: Cell<Option<usize>>,
    descriptors: RefCell<BTreeMap<u32, Descriptor>>,
    next: Cell<u32>,
}

/// The WASI errno of an I/O error.
fn errno_of(error: &std::io::Error) -> u32 {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::NotFound => ENOENT,
        ErrorKind::PermissionDenied => EACCES,
        ErrorKind::AlreadyExists => EEXIST,
        ErrorKind::InvalidInput => EINVAL,
        ErrorKind::DirectoryNotEmpty => ENOTEMPTY,
        ErrorKind::NotADirectory => ENOTDIR,
        ErrorKind::IsADirectory => EISDIR,
        ErrorKind::Unsupported => ENOTSUP,
        _ => EIO,
    }
}

/// Converts the input and output result into a result with a WASI error code.
fn io<T>(result: std::io::Result<T>) -> Result<T, u32> {
    result.map_err(|error| errno_of(&error))
}

/// Reads the 32-bit number at the given position of the memory.
fn u32_at(memory: &[u8], position: u32) -> Result<u32, u32> {
    let start = position as usize;
    let bytes = memory.get(start..start + 4).and_then(<[u8]>::first_chunk::<4>).ok_or(EFAULT)?;
    Ok(u32::from_le_bytes(*bytes))
}

/// Writes the bytes at the given position of the memory.
fn put(memory: &mut [u8], position: u32, bytes: &[u8]) -> Result<(), u32> {
    let start = position as usize;
    memory.get_mut(start..start + bytes.len()).ok_or(EFAULT)?.copy_from_slice(bytes);
    Ok(())
}

/// Writes the 32-bit number at the given position of the memory.
fn put_u32(memory: &mut [u8], position: u32, value: u32) -> Result<(), u32> {
    put(memory, position, &value.to_le_bytes())
}

/// Writes the 64-bit number at the given position of the memory.
fn put_u64(memory: &mut [u8], position: u32, value: u64) -> Result<(), u32> {
    put(memory, position, &value.to_le_bytes())
}

/// Returns the part of the memory that starts at the given position and has the given length.
fn slice(memory: &[u8], position: u32, length: u32) -> Result<&[u8], u32> {
    let start = position as usize;
    memory.get(start..start + length as usize).ok_or(EFAULT)
}

/// The scatter and gather list at `list`: (address, length) pairs.
fn vectors(memory: &[u8], list: u32, count: u32) -> Result<Vec<(u32, u32)>, u32> {
    let mut found = Vec::new();
    for position in 0..count {
        let base = list.checked_add(position * 8).ok_or(EFAULT)?;
        found.push((u32_at(memory, base)?, u32_at(memory, base + 4)?));
    }
    Ok(found)
}

/// Converts the given time into nanoseconds since the Unix epoch.
fn nanoseconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX))
}

/// Returns the WASI file type code of the given metadata.
fn filetype(metadata: &std::fs::Metadata) -> u8 {
    let kind = metadata.file_type();
    if kind.is_dir() {
        FILETYPE_DIRECTORY
    } else if kind.is_file() {
        FILETYPE_REGULAR_FILE
    } else if kind.is_symlink() {
        FILETYPE_SYMBOLIC_LINK
    } else {
        FILETYPE_UNKNOWN
    }
}

fn filestat(metadata: &std::fs::Metadata) -> [u8; 64] {
    let mut out = [0_u8; 64];
    #[cfg(unix)]
    let (device, inode, links) = {
        use std::os::unix::fs::MetadataExt;
        (metadata.dev(), metadata.ino(), metadata.nlink())
    };
    #[cfg(not(unix))]
    let (device, inode, links) = (0_u64, 0_u64, 1_u64);
    out[0..8].copy_from_slice(&device.to_le_bytes());
    out[8..16].copy_from_slice(&inode.to_le_bytes());
    out[16] = filetype(metadata);
    out[24..32].copy_from_slice(&links.to_le_bytes());
    out[32..40].copy_from_slice(&metadata.len().to_le_bytes());
    let times = [metadata.accessed(), metadata.modified(), metadata.modified()];
    for (index, time) in times.iter().enumerate() {
        let value = time.as_ref().map_or(0, |time| nanoseconds(*time));
        let start = 40 + index * 8;
        if let Some(slot) = out.get_mut(start..start + 8) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
    out
}

/// A host path below `root` for the guest path `path`, or `ENOTCAPABLE` when
/// the path leaves the directory.
fn resolve(root: &Path, path: &str) -> Result<PathBuf, u32> {
    let mut resolved = root.to_path_buf();
    let mut depth = 0_usize;
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => {
                resolved.push(part);
                depth += 1;
            }
            Component::ParentDir => {
                if depth == 0 {
                    return Err(ENOTCAPABLE);
                }
                resolved.pop();
                depth -= 1;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return Err(ENOTCAPABLE),
        }
    }
    Ok(resolved)
}

/// Returns the host file for the given descriptor.
#[cfg(unix)]
fn host_file(fd: i32) -> std::io::Result<File> {
    use std::os::fd::BorrowedFd;
    if fd < 0 {
        return Err(std::io::Error::from_raw_os_error(libc::EBADF));
    }
    // SAFETY: the descriptor is only borrowed to duplicate it; a closed
    // descriptor makes the duplication fail with EBADF.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    Ok(File::from(borrowed.try_clone_to_owned()?))
}

/// Returns an error because the platform does not support host descriptors.
#[cfg(not(unix))]
fn host_file(_fd: i32) -> std::io::Result<File> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

impl Wasi {
    /// Returns the identifier of the guest memory when it is set.
    fn memory_id(&self) -> Result<usize, u32> {
        self.memory.get().ok_or(EINVAL)
    }

    /// Runs the action on the guest memory.
    fn with_mem<R>(&self, action: impl FnOnce(&mut [u8]) -> Result<R, u32>) -> Result<R, u32> {
        let id = self.memory_id()?;
        with_memory(id, action).ok_or(EFAULT)?
    }

    /// Adds the descriptor to the table and returns its number.
    fn add(&self, descriptor: Descriptor) -> u32 {
        let number = self.next.get();
        self.next.set(number + 1);
        self.descriptors.borrow_mut().insert(number, descriptor);
        number
    }

    /// Returns the host path of the directory with the given descriptor number.
    fn directory(&self, fd: u32) -> Result<PathBuf, u32> {
        match self.descriptors.borrow().get(&fd) {
            Some(Descriptor::Directory { host, .. }) => Ok(host.clone()),
            Some(_) => Err(ENOTDIR),
            None => Err(EBADF),
        }
    }

    /// Reads the guest path stored at the given pointer and length of the memory.
    fn guest_path(&self, memory: &[u8], pointer: u32, length: u32) -> Result<String, u32> {
        String::from_utf8(slice(memory, pointer, length)?.to_vec()).map_err(|_| EINVAL)
    }

    /// Writes `data` to the descriptor `fd`.
    fn write_all(&self, fd: u32, data: &[u8], position: Option<u64>) -> Result<usize, u32> {
        let mut table = self.descriptors.borrow_mut();
        match table.get_mut(&fd).ok_or(EBADF)? {
            Descriptor::Standard(host) => {
                match host {
                    1 => {
                        let mut out = std::io::stdout().lock();
                        io(out.write_all(data))?;
                        io(out.flush())?;
                    }
                    2 => {
                        let mut out = std::io::stderr().lock();
                        io(out.write_all(data))?;
                        io(out.flush())?;
                    }
                    other => {
                        let mut file = io(host_file(*other))?;
                        io(file.write_all(data))?;
                    }
                }
                Ok(data.len())
            }
            Descriptor::File { file, append } => {
                if let Some(position) = position {
                    io(file.seek(SeekFrom::Start(position)))?;
                } else if *append {
                    io(file.seek(SeekFrom::End(0)))?;
                }
                io(file.write_all(data))?;
                Ok(data.len())
            }
            Descriptor::Directory { .. } => Err(EISDIR),
        }
    }

    /// Reads up to the given number of bytes from the descriptor, optionally at the given position.
    fn read_some(&self, fd: u32, length: usize, position: Option<u64>) -> Result<Vec<u8>, u32> {
        let mut table = self.descriptors.borrow_mut();
        let mut buffer = vec![0_u8; length];
        let count = match table.get_mut(&fd).ok_or(EBADF)? {
            Descriptor::Standard(host) => {
                if *host == 0 {
                    io(std::io::stdin().read(&mut buffer))?
                } else {
                    let mut file = io(host_file(*host))?;
                    io(file.read(&mut buffer))?
                }
            }
            Descriptor::File { file, .. } => {
                if let Some(position) = position {
                    io(file.seek(SeekFrom::Start(position)))?;
                }
                io(file.read(&mut buffer))?
            }
            Descriptor::Directory { .. } => return Err(EISDIR),
        };
        buffer.truncate(count);
        Ok(buffer)
    }

    /// Calls the WASI function with the given name and arguments.
    #[allow(clippy::cognitive_complexity, reason = "one table of the system calls")]
    fn call(&self, scope: &mut dyn Scope, name: &str, a: &[u64]) -> JsResult<u32> {
        let arg = |index: usize| a.get(index).copied().unwrap_or(0);
        let fd = num_traits::AsPrimitive::<u32>::as_(arg(0));
        let result = match name {
            "args_sizes_get" => self.sizes(&self.args, num_traits::AsPrimitive::<u32>::as_(arg(0)), num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "args_get" => self.strings(&self.args, num_traits::AsPrimitive::<u32>::as_(arg(0)), num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "environ_sizes_get" => self.sizes(&self.environment, num_traits::AsPrimitive::<u32>::as_(arg(0)), num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "environ_get" => self.strings(&self.environment, num_traits::AsPrimitive::<u32>::as_(arg(0)), num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "clock_res_get" => self.with_mem(|memory| put_u64(memory, num_traits::AsPrimitive::<u32>::as_(arg(1)), 1_000)),
            "clock_time_get" => {
                let value = match arg(0) {
                    0 | 2 | 3 => nanoseconds(SystemTime::now()),
                    _ => nanoseconds_monotonic(),
                };
                self.with_mem(|memory| put_u64(memory, num_traits::AsPrimitive::<u32>::as_(arg(2)), value))
            }
            "random_get" => {
                let mut bytes = vec![0_u8; num_traits::AsPrimitive::<usize>::as_(arg(1))];
                getrandom::fill(&mut bytes).ok();
                self.with_mem(|memory| put(memory, num_traits::AsPrimitive::<u32>::as_(arg(0)), &bytes))
            }
            "sched_yield" | "fd_sync" | "fd_datasync" | "fd_advise" | "fd_fdstat_set_flags"
            | "fd_fdstat_set_rights" | "fd_allocate" | "fd_filestat_set_times" | "path_filestat_set_times"
            | "proc_raise" => {
                if matches!(name, "sched_yield" | "proc_raise") || self.descriptors.borrow().contains_key(&fd) {
                    Ok(())
                } else {
                    Err(EBADF)
                }
            }
            "proc_exit" => {
                let global = scope.global();
                let process = scope.get_named(global, "process")?;
                let exit = scope.get_named(process, "exit")?;
                let code = scope.number(arg(0) as f64);
                scope.call(exit, process, &[code])?;
                Ok(())
            }
            "fd_close" => self.descriptors.borrow_mut().remove(&fd).map(|_| ()).ok_or(EBADF),
            "fd_renumber" => {
                let mut table = self.descriptors.borrow_mut();
                match table.remove(&fd) {
                    Some(descriptor) => {
                        table.insert(num_traits::AsPrimitive::<u32>::as_(arg(1)), descriptor);
                        Ok(())
                    }
                    None => Err(EBADF),
                }
            }
            "fd_write" | "fd_pwrite" => {
                let positioned = name == "fd_pwrite";
                self.fd_write(fd, num_traits::AsPrimitive::<u32>::as_(arg(1)), num_traits::AsPrimitive::<u32>::as_(arg(2)), positioned, arg(3), num_traits::AsPrimitive::<u32>::as_(arg(if positioned { 4 } else { 3 })))
            }
            "fd_read" | "fd_pread" => {
                let positioned = name == "fd_pread";
                self.fd_read(fd, num_traits::AsPrimitive::<u32>::as_(arg(1)), num_traits::AsPrimitive::<u32>::as_(arg(2)), positioned, arg(3), num_traits::AsPrimitive::<u32>::as_(arg(if positioned { 4 } else { 3 })))
            }
            "fd_seek" => self.fd_seek(fd, num_traits::AsPrimitive::<i64>::as_(arg(1)), num_traits::AsPrimitive::<u32>::as_(arg(2)), num_traits::AsPrimitive::<u32>::as_(arg(3))),
            "fd_tell" => self.fd_seek(fd, 0, 1, num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "fd_fdstat_get" => self.fd_fdstat_get(fd, num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "fd_filestat_get" => self.fd_filestat_get(fd, num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "fd_filestat_set_size" => {
                let mut table = self.descriptors.borrow_mut();
                match table.get_mut(&fd) {
                    Some(Descriptor::File { file, .. }) => io(file.set_len(arg(1))),
                    Some(_) => Err(EISDIR),
                    None => Err(EBADF),
                }
            }
            "fd_prestat_get" => self.fd_prestat_get(fd, num_traits::AsPrimitive::<u32>::as_(arg(1))),
            "fd_prestat_dir_name" => self.fd_prestat_dir_name(fd, num_traits::AsPrimitive::<u32>::as_(arg(1)), num_traits::AsPrimitive::<u32>::as_(arg(2))),
            "fd_readdir" => self.fd_readdir(fd, num_traits::AsPrimitive::<u32>::as_(arg(1)), num_traits::AsPrimitive::<u32>::as_(arg(2)), arg(3), num_traits::AsPrimitive::<u32>::as_(arg(4))),
            "path_open" => self.path_open(a),
            "path_filestat_get" => self.path_filestat_get(fd, num_traits::AsPrimitive::<u32>::as_(arg(1)), num_traits::AsPrimitive::<u32>::as_(arg(2)), num_traits::AsPrimitive::<u32>::as_(arg(3)), num_traits::AsPrimitive::<u32>::as_(arg(4))),
            "path_create_directory" | "path_remove_directory" | "path_unlink_file" => {
                self.path_simple(name, fd, num_traits::AsPrimitive::<u32>::as_(arg(1)), num_traits::AsPrimitive::<u32>::as_(arg(2)))
            }
            "path_rename" => self.path_rename(a),
            "path_readlink" | "path_symlink" | "path_link" => Err(ENOTSUP),
            "poll_oneoff" => self.poll_oneoff(a),
            _ => Err(ENOSYS),
        };
        Ok(match result {
            Ok(()) => ESUCCESS,
            Err(code) => code,
        })
    }

    /// Writes the sizes of the given strings and their number into the memory.
    fn sizes(&self, items: &[String], count_at: u32, size_at: u32) -> Result<(), u32> {
        let size: usize = items.iter().map(|item| item.len() + 1).sum();
        self.with_mem(|memory| {
            put_u32(memory, count_at, num_traits::AsPrimitive::<u32>::as_(items.len()))?;
            put_u32(memory, size_at, num_traits::AsPrimitive::<u32>::as_(size))
        })
    }

    /// Writes the given strings and their pointers into the memory.
    fn strings(&self, items: &[String], pointers: u32, buffer: u32) -> Result<(), u32> {
        self.with_mem(|memory| {
            let mut cursor = buffer;
            for (index, item) in items.iter().enumerate() {
                put_u32(memory, pointers + num_traits::AsPrimitive::<u32>::as_(index) * 4, cursor)?;
                put(memory, cursor, item.as_bytes())?;
                put(memory, cursor + num_traits::AsPrimitive::<u32>::as_(item.len()), &[0])?;
                cursor += num_traits::AsPrimitive::<u32>::as_(item.len()) + 1;
            }
            Ok(())
        })
    }

    /// Writes the buffers of the list to the descriptor and stores the number of written bytes.
    fn fd_write(&self, fd: u32, list: u32, count: u32, positioned: bool, offset: u64, result: u32) -> Result<(), u32> {
        let (data, vectors) = self.with_mem(|memory| {
            let vectors = vectors(memory, list, count)?;
            let mut data = Vec::new();
            for (address, length) in &vectors {
                data.extend_from_slice(slice(memory, *address, *length)?);
            }
            Ok((data, vectors))
        })?;
        let _ = vectors;
        let written = self.write_all(fd, &data, positioned.then_some(offset))?;
        self.with_mem(|memory| put_u32(memory, result, num_traits::AsPrimitive::<u32>::as_(written)))
    }

    /// Reads from the descriptor into the buffers of the list and stores the number of read bytes.
    fn fd_read(&self, fd: u32, list: u32, count: u32, positioned: bool, offset: u64, result: u32) -> Result<(), u32> {
        let vectors = self.with_mem(|memory| vectors(memory, list, count))?;
        let total: usize = vectors.iter().map(|(_, length)| *length as usize).sum();
        let data = self.read_some(fd, total, positioned.then_some(offset))?;
        self.with_mem(|memory| {
            let mut position = 0_usize;
            for (address, length) in &vectors {
                let take = (*length as usize).min(data.len() - position);
                put(memory, *address, data.get(position..position + take).unwrap_or_default())?;
                position += take;
            }
            put_u32(memory, result, num_traits::AsPrimitive::<u32>::as_(data.len()))
        })
    }

    /// Moves the position of the descriptor and stores the new position.
    fn fd_seek(&self, fd: u32, offset: i64, whence: u32, result: u32) -> Result<(), u32> {
        let position = {
            let mut table = self.descriptors.borrow_mut();
            match table.get_mut(&fd).ok_or(EBADF)? {
                Descriptor::File { file, .. } => {
                    let from = match whence {
                        0 => SeekFrom::Start(num_traits::AsPrimitive::<u64>::as_(offset)),
                        1 => SeekFrom::Current(offset),
                        _ => SeekFrom::End(offset),
                    };
                    io(file.seek(from))?
                }
                Descriptor::Standard(_) => return Err(29),
                Descriptor::Directory { .. } => return Err(EISDIR),
            }
        };
        self.with_mem(|memory| put_u64(memory, result, position))
    }

    /// Stores the status of the descriptor in the memory.
    fn fd_fdstat_get(&self, fd: u32, result: u32) -> Result<(), u32> {
        let table = self.descriptors.borrow();
        let kind = match table.get(&fd).ok_or(EBADF)? {
            Descriptor::Standard(_) => FILETYPE_CHARACTER_DEVICE,
            Descriptor::File { .. } => FILETYPE_REGULAR_FILE,
            Descriptor::Directory { .. } => FILETYPE_DIRECTORY,
        };
        let mut out = [0_u8; 24];
        out[0] = kind;
        out[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
        out[16..24].copy_from_slice(&u64::MAX.to_le_bytes());
        drop(table);
        self.with_mem(|memory| put(memory, result, &out))
    }

    /// Stores the file status of the descriptor in the memory.
    fn fd_filestat_get(&self, fd: u32, result: u32) -> Result<(), u32> {
        let metadata = {
            let table = self.descriptors.borrow();
            match table.get(&fd).ok_or(EBADF)? {
                Descriptor::Standard(host) => {
                    let mut out = [0_u8; 64];
                    out[16] = FILETYPE_CHARACTER_DEVICE;
                    let _ = host;
                    return self.with_mem(|memory| put(memory, result, &out));
                }
                Descriptor::File { file, .. } => io(file.metadata())?,
                Descriptor::Directory { host, .. } => io(std::fs::metadata(host))?,
            }
        };
        self.with_mem(|memory| put(memory, result, &filestat(&metadata)))
    }

    /// Stores the pre-opened directory information of the descriptor in the memory.
    fn fd_prestat_get(&self, fd: u32, result: u32) -> Result<(), u32> {
        let table = self.descriptors.borrow();
        match table.get(&fd) {
            Some(Descriptor::Directory { guest: Some(name), .. }) => {
                let mut out = [0_u8; 8];
                out[4..8].copy_from_slice(&num_traits::AsPrimitive::<u32>::as_(name.len()).to_le_bytes());
                drop(table);
                self.with_mem(|memory| put(memory, result, &out))
            }
            Some(_) => Err(EINVAL),
            None => Err(EBADF),
        }
    }

    /// Stores the name of the pre-opened directory of the descriptor in the memory.
    fn fd_prestat_dir_name(&self, fd: u32, path: u32, length: u32) -> Result<(), u32> {
        let table = self.descriptors.borrow();
        match table.get(&fd) {
            Some(Descriptor::Directory { guest: Some(name), .. }) => {
                let bytes = name
                    .as_bytes()
                    .get(..name.len().min(length as usize))
                    .unwrap_or_default()
                    .to_vec();
                drop(table);
                self.with_mem(|memory| put(memory, path, &bytes))
            }
            Some(_) => Err(EINVAL),
            None => Err(EBADF),
        }
    }

    /// Stores the directory entries of the descriptor in the buffer, starting at the cookie.
    fn fd_readdir(&self, fd: u32, buffer: u32, length: u32, cookie: u64, result: u32) -> Result<(), u32> {
        let host = self.directory(fd)?;
        let mut names: Vec<(String, u8, u64)> = vec![(".".to_owned(), FILETYPE_DIRECTORY, 0), ("..".to_owned(), FILETYPE_DIRECTORY, 0)];
        for entry in io(std::fs::read_dir(&host))? {
            let entry = io(entry)?;
            let metadata = entry.metadata().ok();
            #[cfg(unix)]
            let inode = {
                use std::os::unix::fs::MetadataExt;
                metadata.as_ref().map_or(0, MetadataExt::ino)
            };
            #[cfg(not(unix))]
            let inode = 0;
            names.push((
                entry.file_name().to_string_lossy().into_owned(),
                metadata.as_ref().map_or(FILETYPE_UNKNOWN, filetype),
                inode,
            ));
        }
        let mut out: Vec<u8> = Vec::new();
        for (index, (name, kind, inode)) in names.iter().enumerate().skip(num_traits::AsPrimitive::<usize>::as_(cookie)) {
            let mut header = [0_u8; 24];
            header[0..8].copy_from_slice(&(index as u64 + 1).to_le_bytes());
            header[8..16].copy_from_slice(&inode.to_le_bytes());
            header[16..20].copy_from_slice(&num_traits::AsPrimitive::<u32>::as_(name.len()).to_le_bytes());
            header[20] = *kind;
            out.extend_from_slice(&header);
            out.extend_from_slice(name.as_bytes());
            if out.len() >= length as usize {
                break;
            }
        }
        out.truncate(length as usize);
        let used = num_traits::AsPrimitive::<u32>::as_(out.len());
        self.with_mem(|memory| {
            put(memory, buffer, &out)?;
            put_u32(memory, result, used)
        })
    }

    /// Opens the file at the path given in the arguments.
    fn path_open(&self, a: &[u64]) -> Result<(), u32> {
        let arg = |index: usize| a.get(index).copied().unwrap_or(0);
        let (dirfd, path_at, path_len, oflags, rights, fdflags, result) =
            (num_traits::AsPrimitive::<u32>::as_(arg(0)), num_traits::AsPrimitive::<u32>::as_(arg(2)), num_traits::AsPrimitive::<u32>::as_(arg(3)), num_traits::AsPrimitive::<u32>::as_(arg(4)), arg(5), num_traits::AsPrimitive::<u32>::as_(arg(7)), num_traits::AsPrimitive::<u32>::as_(arg(8)));
        let root = self.directory(dirfd)?;
        let guest = self.with_mem(|memory| self.guest_path(memory, path_at, path_len))?;
        let host = resolve(&root, &guest)?;
        let is_directory = host.is_dir();
        let descriptor = if is_directory || oflags & 2 != 0 {
            if !is_directory {
                return Err(if host.exists() { ENOTDIR } else { ENOENT });
            }
            Descriptor::Directory { host, guest: None }
        } else {
            let create = oflags & 1 != 0;
            let exclusive = oflags & 4 != 0;
            let truncate = oflags & 8 != 0;
            let write = rights & WRITE_RIGHTS != 0 || create || truncate || fdflags & 1 != 0;
            let mut options = OpenOptions::new();
            options.read(true).write(write).create(create && !exclusive).create_new(create && exclusive).truncate(truncate);
            if write && !create && !truncate {
                options.create(false);
            }
            let file = match options.open(&host) {
                Ok(file) => file,
                Err(_) if write => {
                    let mut retry = OpenOptions::new();
                    retry.write(true).create(create).truncate(truncate);
                    io(retry.open(&host))?
                }
                Err(error) => return Err(errno_of(&error)),
            };
            Descriptor::File { file, append: fdflags & 1 != 0 }
        };
        let number = self.add(descriptor);
        self.with_mem(|memory| put_u32(memory, result, number))
    }

    /// Stores the file status of the given path in the memory.
    fn path_filestat_get(&self, fd: u32, flags: u32, path_at: u32, path_len: u32, result: u32) -> Result<(), u32> {
        let root = self.directory(fd)?;
        let guest = self.with_mem(|memory| self.guest_path(memory, path_at, path_len))?;
        let host = resolve(&root, &guest)?;
        let metadata = if flags & 1 != 0 { std::fs::metadata(&host) } else { std::fs::symlink_metadata(&host) };
        let metadata = io(metadata)?;
        self.with_mem(|memory| put(memory, result, &filestat(&metadata)))
    }

    /// Runs the simple path operation with the given name on the given path.
    fn path_simple(&self, name: &str, fd: u32, path_at: u32, path_len: u32) -> Result<(), u32> {
        let root = self.directory(fd)?;
        let guest = self.with_mem(|memory| self.guest_path(memory, path_at, path_len))?;
        let host = resolve(&root, &guest)?;
        io(match name {
            "path_create_directory" => std::fs::create_dir(&host),
            "path_remove_directory" => std::fs::remove_dir(&host),
            _ => std::fs::remove_file(&host),
        })
    }

    /// Renames the path given in the arguments.
    fn path_rename(&self, a: &[u64]) -> Result<(), u32> {
        let arg = |index: usize| num_traits::AsPrimitive::<u32>::as_(a.get(index).copied().unwrap_or(0));
        let from_root = self.directory(arg(0))?;
        let to_root = self.directory(arg(3))?;
        let (from, to) = self.with_mem(|memory| {
            Ok((self.guest_path(memory, arg(1), arg(2))?, self.guest_path(memory, arg(4), arg(5))?))
        })?;
        io(std::fs::rename(resolve(&from_root, &from)?, resolve(&to_root, &to)?))
    }

    /// Waits for the events given in the arguments and stores the ready events.
    fn poll_oneoff(&self, a: &[u64]) -> Result<(), u32> {
        let arg = |index: usize| num_traits::AsPrimitive::<u32>::as_(a.get(index).copied().unwrap_or(0));
        let (input, output, count, result) = (arg(0), arg(1), arg(2), arg(3));
        let mut events: Vec<[u8; 32]> = Vec::new();
        let mut sleep_ns = 0_u64;
        self.with_mem(|memory| {
            for index in 0..count {
                let base = (input + index * 48) as usize;
                let record = memory.get(base..base + 48).ok_or(EFAULT)?;
                let mut event = [0_u8; 32];
                let Some((header, rest)) = record.split_first_chunk::<8>() else {
                    return Err(EFAULT);
                };
                let kind = rest.first().copied().ok_or(EFAULT)?;
                event[0..8].copy_from_slice(header);
                event[10] = kind;
                if kind == 0 {
                    let timeout = record
                        .get(24..32)
                        .and_then(<[u8]>::first_chunk::<8>)
                        .map_or(0, |bytes| u64::from_le_bytes(*bytes));
                    let flags = record
                        .get(40..42)
                        .and_then(<[u8]>::first_chunk::<2>)
                        .map_or(0, |bytes| u16::from_le_bytes(*bytes));
                    let absolute = flags & 1 != 0;
                    let wait = if absolute { timeout.saturating_sub(nanoseconds(SystemTime::now())) } else { timeout };
                    sleep_ns = sleep_ns.max(wait);
                }
                events.push(event);
            }
            Ok(())
        })?;
        if sleep_ns > 0 {
            std::thread::sleep(std::time::Duration::from_nanos(sleep_ns));
        }
        self.with_mem(|memory| {
            for (index, event) in events.iter().enumerate() {
                put(memory, output + num_traits::AsPrimitive::<u32>::as_(index) * 32, event)?;
            }
            put_u32(memory, result, num_traits::AsPrimitive::<u32>::as_(events.len()))
        })
    }
}

/// Returns the monotonic time in nanoseconds.
fn nanoseconds_monotonic() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// The names of the system calls and the number of their parameters.
const SYSCALLS: [(&str, u32); 46] = [
    ("args_get", 2),
    ("args_sizes_get", 2),
    ("clock_res_get", 2),
    ("clock_time_get", 3),
    ("environ_get", 2),
    ("environ_sizes_get", 2),
    ("fd_advise", 4),
    ("fd_allocate", 3),
    ("fd_close", 1),
    ("fd_datasync", 1),
    ("fd_fdstat_get", 2),
    ("fd_fdstat_set_flags", 2),
    ("fd_fdstat_set_rights", 3),
    ("fd_filestat_get", 2),
    ("fd_filestat_set_size", 2),
    ("fd_filestat_set_times", 4),
    ("fd_pread", 5),
    ("fd_prestat_get", 2),
    ("fd_prestat_dir_name", 3),
    ("fd_pwrite", 5),
    ("fd_read", 4),
    ("fd_readdir", 5),
    ("fd_renumber", 2),
    ("fd_seek", 4),
    ("fd_sync", 1),
    ("fd_tell", 2),
    ("fd_write", 4),
    ("path_create_directory", 3),
    ("path_filestat_get", 5),
    ("path_filestat_set_times", 7),
    ("path_link", 7),
    ("path_open", 9),
    ("path_readlink", 6),
    ("path_remove_directory", 3),
    ("path_rename", 6),
    ("path_symlink", 5),
    ("path_unlink_file", 3),
    ("poll_oneoff", 4),
    ("proc_exit", 1),
    ("proc_raise", 1),
    ("random_get", 2),
    ("sched_yield", 0),
    ("sock_accept", 3),
    ("sock_recv", 6),
    ("sock_send", 5),
    ("sock_shutdown", 2),
];

/// Converts the given array value into a vector of strings.
fn strings_of(scope: &mut dyn Scope, list: Value) -> JsResult<Vec<String>> {
    let count = scope.array_length(list)?;
    let mut out = Vec::new();
    for index in 0..count {
        let item = scope.get(list, PropertyKey::Index(index))?;
        out.push(scope.to_rust_string(item)?);
    }
    Ok(out)
}

/// Converts the given value into an unsigned 64-bit number.
fn argument_number(scope: &mut dyn Scope, value: Value) -> u64 {
    if let Some((number, _)) = scope.as_bigint_i64(value) {
        return num_traits::AsPrimitive::<u64>::as_(number);
    }
    scope.as_number(value).map_or(0, |number| if number < 0.0 { num_traits::AsPrimitive::<u64>::as_(num_traits::AsPrimitive::<i64>::as_(number)) } else { num_traits::AsPrimitive::<u64>::as_(number) })
}

/// Constructs the WASI instance from the options given in the arguments.
fn construct(scope: &mut dyn Scope, call: &nurt_js::CallInfo<'_>) -> JsResult<Value> {
    let args_list = call.arg(scope, 0);
    let env_list = call.arg(scope, 1);
    let preopen_list = call.arg(scope, 2);
    let stdio_list = call.arg(scope, 3);
    let args = strings_of(scope, args_list)?;
    let environment = strings_of(scope, env_list)?;
    let preopens = strings_of(scope, preopen_list)?;
    let mut stdio = [0, 1, 2];
    for (index, slot) in stdio.iter_mut().enumerate() {
        let item = scope.get(stdio_list, PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(index)))?;
        if let Some(number) = scope.as_number(item) {
            *slot = num_traits::AsPrimitive::<i32>::as_(number);
        }
    }
    let wasi = Rc::new(Wasi {
        args,
        environment,
        stdio,
        memory: Cell::new(None),
        descriptors: RefCell::new(BTreeMap::new()),
        next: Cell::new(3),
    });
    {
        let mut table = wasi.descriptors.borrow_mut();
        for (index, host) in wasi.stdio.iter().enumerate() {
            table.insert(num_traits::AsPrimitive::<u32>::as_(index), Descriptor::Standard(*host));
        }
    }
    for pair in preopens.chunks(2) {
        if let [guest, host] = pair {
            wasi.add(Descriptor::Directory { host: PathBuf::from(host), guest: Some(guest.clone()) });
        }
    }
    let object = call.this;
    for (name, length) in SYSCALLS {
        let state = wasi.clone();
        let function = scope.function_from(name, length, move |scope, call| {
            let mut numbers = Vec::new();
            for index in 0..call.len() {
                let value = call.arg(scope, index);
                numbers.push(argument_number(scope, value));
            }
            let code = state.call(scope, name, &numbers)?;
            Ok(scope.number(f64::from(code)))
        })?;
        scope.set_named(object, name, function)?;
    }
    let state = wasi;
    let set_memory = scope.function_from("_setMemory", 1, move |scope, call| {
        let memory = call.arg(scope, 0);
        let key = scope.symbol_for("nurt.wasm.handle")?;
        let handle = scope.get(memory, PropertyKey::Value(key))?;
        match scope.as_number(handle) {
            Some(id) => state.memory.set(Some(num_traits::AsPrimitive::<usize>::as_(id))),
            None => {
                return Err(errors::node_error(
                    nurt_js::ErrorKind::TypeError,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"memory\" argument must be an instance of WebAssembly.Memory",
                ));
            }
        }
        Ok(scope.undefined())
    })?;
    scope.set_named(object, "_setMemory", set_memory)?;
    Ok(object)
}

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let class = scope.new_class(nurt_js::ClassSpec::new("WASI", 4, nurt_js::native_fn(construct)))?;
    scope.set_named(exports, "WASI", class)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
