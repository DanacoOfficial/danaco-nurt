// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::attribution::linux
// Responsibility:   Writers of the files of a watched directory on Linux, found with fanotify.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Writers of the files of a watched directory on Linux, found with
//! fanotify.
//!
//! The listener marks the mounts of the watched directories and receives an
//! event for each write and each close of a written file, with the process
//! that made it. The kernel gives the process only to a listener with
//! `CAP_SYS_ADMIN`; without it the initialization fails and no watcher is
//! created.

use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use super::{Writers, collect, parent_of};

/// Time that the reading thread waits for events before it looks at the stop
/// flag, in milliseconds.
const POLL_MS: libc::c_int = 50;

/// Size of the buffer of events, in bytes.
const BUFFER: usize = 8192;

/// Watcher of the writers of the files under the watched directories.
#[derive(Debug)]
pub(in super::super) struct Watch {
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<Writers>>,
}

impl Watch {
    /// Starts the watcher for the mounts of `roots`; `None` when the kernel
    /// does not allow it (without `CAP_SYS_ADMIN`, or fanotify missing).
    pub(in super::super) fn start(roots: &[PathBuf]) -> Option<Self> {
        let fd = listener(roots)?;
        let kept: Vec<PathBuf> = roots.to_vec();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let reader = std::thread::Builder::new()
            .name("nurt-attribution".to_owned())
            .spawn(move || read_events(&fd, &kept, &flag))
            .ok()?;
        Some(Self {
            stop,
            reader: Some(reader),
        })
    }

    /// Stops the watcher after it has read the events that are queued, and
    /// returns the writers it found.
    pub(in super::super) fn finish(mut self) -> Writers {
        self.stop.store(true, Ordering::SeqCst);
        self.reader
            .take()
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for Watch {
    /// Tells the reading thread to end when the watcher is dropped without
    /// [`Watch::finish`].
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// The fanotify descriptor with the mounts of `roots` marked for writes.
fn listener(roots: &[PathBuf]) -> Option<OwnedFd> {
    let flags = libc::FAN_CLOEXEC | libc::FAN_CLASS_NOTIF | libc::FAN_NONBLOCK;
    let event_flags = (libc::O_RDONLY | libc::O_LARGEFILE | libc::O_CLOEXEC) as libc::c_uint;
    // SAFETY: the call takes only integers and returns a new descriptor or -1.
    let raw = unsafe { libc::fanotify_init(flags, event_flags) };
    if raw < 0 {
        return None;
    }
    // SAFETY: `raw` is a descriptor that the call above has just returned and
    // that nothing else owns.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    for root in roots {
        let path = CString::new(root.as_os_str().as_bytes()).ok()?;
        let mask = libc::FAN_MODIFY | libc::FAN_CLOSE_WRITE;
        // SAFETY: `fd` is open and `path` is a terminated string that lives
        // through the call.
        let marked = unsafe {
            libc::fanotify_mark(
                fd.as_raw_fd(),
                libc::FAN_MARK_ADD | libc::FAN_MARK_MOUNT,
                mask,
                libc::AT_FDCWD,
                path.as_ptr(),
            )
        };
        if marked < 0 {
            return None;
        }
    }
    Some(fd)
}

/// Reads the events until `stop` is set and the queue is empty, and returns
/// the paths under `roots` that the processes of the tree of Nurt and the
/// other processes wrote.
fn read_events(fd: &OwnedFd, roots: &[PathBuf], stop: &AtomicBool) -> Writers {
    let mut events: Vec<(u32, PathBuf)> = Vec::new();
    let mut buffer = [0_u8; BUFFER];
    loop {
        let stopping = stop.load(Ordering::SeqCst);
        match read_chunk(fd, &mut buffer) {
            Chunk::Events(length) => {
                events.extend(events_in(buffer.get(..length).unwrap_or_default()));
            }
            Chunk::Empty if stopping => return classified(&events, roots),
            Chunk::Empty => wait_for_events(fd),
            Chunk::Failed => return classified(&events, roots),
        }
    }
}

/// The writers of the paths below `roots`; a process that is gone counts as
/// one of the tree of Nurt, so that its change is kept.
fn classified(events: &[(u32, PathBuf)], roots: &[PathBuf]) -> Writers {
    let parent = |pid: u32| {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| parent_of(&stat))
    };
    collect(events, roots, std::process::id(), &parent)
}

/// Result of one read of the descriptor.
enum Chunk {
    /// This many bytes of events are in the buffer.
    Events(usize),
    /// No event is queued.
    Empty,
    /// The read failed.
    Failed,
}

/// Reads the queued events into `buffer`.
fn read_chunk(fd: &OwnedFd, buffer: &mut [u8]) -> Chunk {
    // SAFETY: `buffer` is writable for its whole length, which the call gets.
    let read = unsafe { libc::read(fd.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len()) };
    if read > 0 {
        return Chunk::Events(usize::try_from(read).unwrap_or(0));
    }
    let error = std::io::Error::last_os_error().kind();
    let retry = matches!(
        error,
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
    );
    if read < 0 && retry {
        Chunk::Empty
    } else {
        Chunk::Failed
    }
}

/// Waits until events are queued, at most [`POLL_MS`] milliseconds.
fn wait_for_events(fd: &OwnedFd) {
    let mut poll = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `poll` is one valid structure and the count given is 1.
    unsafe {
        libc::poll(&raw mut poll, 1, POLL_MS);
    }
}

/// The process and the path of each event in the bytes that were read; the
/// descriptor of each event is closed.
fn events_in(bytes: &[u8]) -> Vec<(u32, PathBuf)> {
    let header = std::mem::size_of::<libc::fanotify_event_metadata>();
    let mut found = Vec::new();
    let mut offset = 0;
    while let Some(chunk) = bytes.get(offset..).filter(|rest| rest.len() >= header) {
        // SAFETY: the slice holds at least the size of the structure, and the
        // structure is plain data that is read without alignment.
        let event: libc::fanotify_event_metadata =
            unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast()) };
        let length = usize::try_from(event.event_len).unwrap_or(0);
        if length < header {
            break;
        }
        if event.fd >= 0 {
            // SAFETY: the kernel opened the descriptor for this event, and
            // nothing else owns it.
            let file = unsafe { OwnedFd::from_raw_fd(event.fd) };
            let path = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()));
            drop(file);
            if let (Ok(path), Ok(pid)) = (path, u32::try_from(event.pid)) {
                found.push((pid, clean(path)));
            }
        }
        offset += length;
    }
    found
}

/// The path without the suffix that the kernel adds to a deleted file.
fn clean(path: PathBuf) -> PathBuf {
    match path
        .to_str()
        .and_then(|text| text.strip_suffix(" (deleted)"))
    {
        Some(text) => Path::new(text).to_path_buf(),
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The watcher starts only with the capability that the kernel requires;
    /// when it starts, the write of the test is attributed to the process of
    /// the test.
    #[test]
    fn the_writes_of_this_process_are_its_own_when_the_watcher_starts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let Some(watch) = Watch::start(std::slice::from_ref(&root)) else {
            return;
        };
        std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
        let writers = watch.finish();
        assert!(writers.own.iter().any(|path| path.ends_with("a.txt")));
        assert!(writers.foreign.is_empty());
    }

    /// The suffix of a deleted file is removed from its path.
    #[test]
    fn the_suffix_of_a_deleted_file_is_removed() {
        assert_eq!(
            clean(PathBuf::from("/srv/a.txt (deleted)")),
            PathBuf::from("/srv/a.txt")
        );
        assert_eq!(
            clean(PathBuf::from("/srv/b.txt")),
            PathBuf::from("/srv/b.txt")
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
