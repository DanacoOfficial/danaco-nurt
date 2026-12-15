// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::firewall::lock
// Responsibility:   The lock of the host that the changes of the firewall hold.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The lock of the host that the changes of the firewall hold.
//!
//! `firewall.allow`, `firewall.deny`, `firewall.remove` and their undo read
//! the rules, change them and read them again. A backend that keeps its own
//! table (nftables) deletes the table when its last rule goes; between the
//! read that shows the table empty and the deletion another session of Nurt
//! could add a rule. Every change therefore runs under one exclusive lock of
//! the operating system on a file of the host, so two changes never overlap,
//! whatever account and session they come from.
//!
//! | System | Lock |
//! |---|---|
//! | Linux, macOS | the file `nurt-firewall.lock` in the first of `/run`, `/var/run` that is a directory |
//! | Windows | the mutex `Global\NurtFirewallChanges` |
//!
//! Only the administrator may write to `/run` and `/var/run`, so another
//! account can neither make the lock file nor replace it by a link. On
//! Windows any account may write to `%ProgramData%`, so the lock is a named
//! mutex of the global namespace instead of a file: only the administrator
//! and services may make an object there, and the mutex lets only `SYSTEM`
//! and the administrators open it, so an account without rights cannot hold
//! the lock. The system releases the mutex of a process that ended without
//! releasing it, as it releases the lock of a file.
//!
//! An account that may not make the lock, and a system without any of the
//! directories, runs without the lock; the report then carries the note
//! `lock_skipped` with the place and the reason, since such a change is not
//! excluded from a concurrent one.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::ExecCtx;

/// Name of the lock file.
const LOCK_FILE: &str = "nurt-firewall.lock";
/// Directories of the lock file on Unix, in order of preference.
const UNIX_DIRS: [&str; 2] = ["/run", "/var/run"];
/// Name of the mutex of the host on Windows, in the global namespace.
const WINDOWS_MUTEX: &str = r"Global\NurtFirewallChanges";
/// Pause between two attempts to take a held lock.
const LOCK_RETRY: Duration = Duration::from_millis(50);
/// Longest wait for a held lock.
const LOCK_WAIT: Duration = Duration::from_secs(60);

/// Directory of the lock file given to the context instead of the directories
/// of the system; `None` runs without the lock. The contexts of tests carry
/// it, so that a test never writes outside its own directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LockDir(pub Option<PathBuf>);

/// The held lock; the operating system releases it when the file or the
/// mutex closes. On Windows the lock is released by the thread that took it,
/// so the lock is not sent to another thread.
#[derive(Debug)]
pub(crate) struct HostLock {
    _held: Held,
}

/// What a [`HostLock`] holds.
#[derive(Debug)]
#[allow(
    dead_code,
    reason = "the file and the mutex are held for their drop, which ends the lock"
)]
enum Held {
    /// No lock: the context asked for none or the change runs without it.
    Nothing,
    /// The locked file.
    File(File),
    /// The owned mutex of Windows.
    #[cfg(windows)]
    Mutex(named::OwnedMutex),
}

impl HostLock {
    /// The lock that holds nothing.
    const fn none() -> Self {
        Self {
            _held: Held::Nothing,
        }
    }

    /// Whether a lock of the operating system is held.
    #[cfg(test)]
    pub(crate) fn held(&self) -> bool {
        !matches!(self._held, Held::Nothing)
    }
}

/// Where the lock file of the host lies.
enum Place {
    /// The directory of the lock file.
    Dir(PathBuf),
    /// The mutex [`WINDOWS_MUTEX`].
    #[cfg(windows)]
    Mutex,
    /// The context asks for no lock (contexts of tests).
    NotAsked,
    /// The system offers no directory; the text is the reason.
    Unavailable(String),
}

/// Directory of the lock file of the host of `ctx`.
fn directory(ctx: &ExecCtx) -> Place {
    if let Some(given) = ctx.extensions().get::<LockDir>() {
        return given.0.clone().map_or(Place::NotAsked, Place::Dir);
    }
    if ctx.host().info().os == Os::Windows {
        #[cfg(windows)]
        return Place::Mutex;
        #[cfg(not(windows))]
        return Place::Unavailable(format!(
            "the mutex {WINDOWS_MUTEX} exists only on a host of Windows"
        ));
    }
    UNIX_DIRS
        .iter()
        .map(Path::new)
        .find(|dir| dir.is_dir())
        .map_or_else(
            || Place::Unavailable(format!("none of {} is a directory", UNIX_DIRS.join(", "))),
            |dir| Place::Dir(dir.to_path_buf()),
        )
}

/// Notes in `ctx` that the change runs without the lock `place`, for
/// `reason`.
fn skipped(ctx: &ExecCtx, place: Option<String>, reason: String) -> HostLock {
    ctx.note(NotableEntry {
        path: place,
        detail: Some(format!(
            "the firewall change runs without the host lock and is not excluded from a concurrent one: {reason}"
        )),
        ..NotableEntry::new(Notable::LockSkipped)
    });
    HostLock::none()
}

/// Builds the error of the lock `place` that could not be taken: `code` is
/// `E_IN_USE` for a lock that another change holds longer than the wait and
/// `E_IO` for a lock that cannot be opened or taken.
fn lock_error(code: ErrorCode, place: &str, what: &str, error: &io::Error) -> Error {
    Error::new(
        code,
        format!("the lock of the firewall changes `{place}` cannot be taken: {what}: {error}"),
    )
}

/// Repeats `attempt` until it takes the lock `place`, up to [`LOCK_WAIT`]
/// and within the deadline of `ctx`; `attempt` answers `None` while another
/// change holds the lock.
fn wait_for(
    ctx: &ExecCtx,
    place: &str,
    mut attempt: impl FnMut() -> io::Result<Option<Held>>,
) -> Result<HostLock> {
    let started = Instant::now();
    loop {
        match attempt() {
            Ok(Some(held)) => return Ok(HostLock { _held: held }),
            Ok(None) => {
                if started.elapsed() > LOCK_WAIT {
                    let held = io::Error::new(io::ErrorKind::TimedOut, "held by another change");
                    return Err(lock_error(ErrorCode::InUse, place, "wait", &held));
                }
                ctx.sleep(LOCK_RETRY)?;
            }
            Err(error) => return Err(lock_error(ErrorCode::Io, place, "lock", &error)),
        }
    }
}

/// Takes the lock of the firewall changes of the host and waits for a holder
/// up to [`LOCK_WAIT`], within the deadline of `ctx`.
///
/// # Errors
///
/// Fails with `E_IN_USE` when another change holds the lock longer than the
/// wait, with `E_IO` when the lock cannot be opened or taken for a reason
/// other than missing rights (as a missing directory of the lock file), and
/// as [`ExecCtx::sleep`] when the execution is cancelled while waiting.
/// Missing rights and a system without a place of the lock leave the change
/// without the lock and with the note `lock_skipped`.
pub(crate) fn take(ctx: &ExecCtx) -> Result<HostLock> {
    let dir = match directory(ctx) {
        Place::Dir(dir) => dir,
        #[cfg(windows)]
        Place::Mutex => return take_mutex(ctx),
        Place::NotAsked => return Ok(HostLock::none()),
        Place::Unavailable(reason) => return Ok(skipped(ctx, None, reason)),
    };
    let path = dir.join(LOCK_FILE);
    let place = path.display().to_string();
    let opened = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path);
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            return Ok(skipped(ctx, Some(place), error.to_string()));
        }
        Err(error) => return Err(lock_error(ErrorCode::Io, &place, "open", &error)),
    };
    let mut file = Some(file);
    wait_for(ctx, &place, || {
        let locked = match file.as_ref().map(File::try_lock) {
            None => return Ok(None),
            Some(Ok(())) => true,
            Some(Err(TryLockError::WouldBlock)) => false,
            Some(Err(TryLockError::Error(error))) => return Err(error),
        };
        Ok(if locked { file.take().map(Held::File) } else { None })
    })
}

/// Takes the mutex [`WINDOWS_MUTEX`] as [`take`] takes the lock file; an
/// account that may not make or open the mutex runs without the lock.
#[cfg(windows)]
fn take_mutex(ctx: &ExecCtx) -> Result<HostLock> {
    let mutex = match named::open(WINDOWS_MUTEX, named::DESCRIPTOR) {
        Ok(mutex) => mutex,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            return Ok(skipped(ctx, Some(WINDOWS_MUTEX.to_owned()), error.to_string()));
        }
        Err(error) => return Err(lock_error(ErrorCode::Io, WINDOWS_MUTEX, "open", &error)),
    };
    let mut mutex = Some(mutex);
    wait_for(ctx, WINDOWS_MUTEX, || {
        let owned = match mutex.as_ref() {
            None => return Ok(None),
            Some(open) => open.try_own()?,
        };
        Ok(if owned {
            mutex.take().map(|open| Held::Mutex(named::OwnedMutex(open)))
        } else {
            None
        })
    })
}

/// The named mutex of Windows that holds the lock of the host.
#[cfg(windows)]
mod named {
    use std::io;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        CloseHandle, HANDLE, LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

    /// Access to the mutex: `SYSTEM` and the administrators only, with no
    /// entry inherited.
    pub(super) const DESCRIPTOR: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)";

    /// An open handle of the mutex.
    #[derive(Debug)]
    pub(super) struct Mutex(HANDLE);

    impl Drop for Mutex {
        /// Closes the handle.
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful `CreateMutexW` and is
            // closed exactly once.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// The mutex owned by the thread that took it.
    #[derive(Debug)]
    pub(super) struct OwnedMutex(pub(super) Mutex);

    impl Drop for OwnedMutex {
        /// Releases the mutex before its handle closes.
        fn drop(&mut self) {
            // SAFETY: the handle is open; the mutex is owned by this thread,
            // since a `HostLock` is not sent to another thread.
            unsafe { ReleaseMutex(self.0.0) };
        }
    }

    impl Mutex {
        /// Takes the mutex without waiting: `true` when the thread owns it
        /// now, also when the process that held it ended without releasing
        /// it, `false` while another change holds it.
        pub(super) fn try_own(&self) -> io::Result<bool> {
            // SAFETY: the handle is open for the life of `self`.
            match unsafe { WaitForSingleObject(self.0, 0) } {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(true),
                WAIT_TIMEOUT => Ok(false),
                _ => Err(io::Error::last_os_error()),
            }
        }
    }

    /// Text with a closing zero, as Windows reads it.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Makes or opens the mutex `name` with the access `access`, a security
    /// descriptor in the text form of Windows ([`DESCRIPTOR`] for the lock).
    ///
    /// # Errors
    ///
    /// The error of Windows; an account without the right to make an object
    /// of the global namespace or to open the mutex gets `PermissionDenied`.
    pub(super) fn open(name: &str, access: &str) -> io::Result<Mutex> {
        let descriptor_text = wide(access);
        let name = wide(name);
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the text ends with a zero; `descriptor` receives a buffer
        // that is freed below.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                descriptor_text.as_ptr(),
                SDDL_REVISION_1,
                &raw mut descriptor,
                ptr::null_mut(),
            )
        };
        if converted == 0 {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // SAFETY: the name ends with a zero and the attributes, with the
        // descriptor they point to, outlive the call.
        let handle = unsafe { CreateMutexW(&raw const attributes, 0, name.as_ptr()) };
        let error = io::Error::last_os_error();
        // SAFETY: the descriptor came from
        // `ConvertStringSecurityDescriptorToSecurityDescriptorW` and is freed
        // once.
        unsafe { LocalFree(descriptor) };
        if handle.is_null() {
            return Err(error);
        }
        Ok(Mutex(handle))
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "tests report failures by panicking"
    )]

    use std::fs;

    use super::*;
    use crate::admin::System;
    use crate::admin::testing::{FakeProcess, ctx, ctx_with_lock_dir};

    /// Covers the case: the lock excludes a second holder until it is dropped.
    #[test]
    fn the_lock_excludes_a_second_holder_until_it_is_released() {
        let dir = tempfile::tempdir().unwrap();
        let process = FakeProcess::new();
        let ctx = ctx_with_lock_dir(&process, dir.path());
        let held = take(&ctx).unwrap();
        assert!(held.held());
        let other = OpenOptions::new()
            .read(true)
            .write(true)
            .open(dir.path().join(LOCK_FILE))
            .unwrap();
        assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
        drop(held);
        other.try_lock().unwrap();
    }

    /// Covers the case: a context that asks for no lock takes none.
    #[test]
    fn a_context_without_a_lock_directory_takes_no_lock() {
        let process = FakeProcess::new();
        let held = take(&ctx(System::Linux, &process)).unwrap();
        assert!(!held.held());
    }

    /// Covers the case: a directory that does not exist is an error of the
    /// file system, not a lock held by another change and not a change
    /// without the lock.
    #[test]
    fn a_lock_file_that_cannot_be_opened_is_an_error_of_input_and_output() {
        let dir = tempfile::tempdir().unwrap();
        let process = FakeProcess::new();
        let ctx = ctx_with_lock_dir(&process, &dir.path().join("missing"));
        let error = take(&ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Io, "{error}");
    }

    /// Covers the case: the mutex of Windows is taken, excludes a second
    /// holder, and is free again once released.
    #[cfg(windows)]
    #[test]
    fn the_mutex_of_windows_excludes_a_second_holder() {
        // A mutex of the session that the account of the test may open.
        const OPEN: &str = "D:P(A;;GA;;;WD)";
        let name = format!(r"Local\NurtFirewallTest{}", std::process::id());
        let first = named::open(&name, OPEN).unwrap();
        assert!(first.try_own().unwrap());
        let owned = named::OwnedMutex(first);
        let other = std::thread::spawn({
            let name = name.clone();
            move || named::open(&name, OPEN).unwrap().try_own().unwrap()
        });
        assert!(!other.join().unwrap());
        drop(owned);
        let again =
            std::thread::spawn(move || named::open(&name, OPEN).unwrap().try_own().unwrap());
        assert!(again.join().unwrap());
    }

    /// Covers the case: a directory where the account may not create the
    /// lock file leaves the change without the lock and says so.
    #[cfg(unix)]
    #[test]
    fn a_directory_without_the_right_to_write_runs_without_the_lock_and_says_so() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let closed = dir.path().join("closed");
        fs::create_dir(&closed).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o555)).unwrap();
        // The administrator writes anyway: the case does not arise.
        let writable = File::create(closed.join("probe")).is_ok();
        if !writable {
            let process = FakeProcess::new();
            let ctx = ctx_with_lock_dir(&process, &closed);
            let held = take(&ctx).unwrap();
            assert!(!held.held());
            let notes = ctx.take_notes();
            assert_eq!(notes.len(), 1, "{notes:?}");
            let note = notes.first().unwrap();
            assert_eq!(note.code, Notable::LockSkipped);
            assert!(
                note.path
                    .as_deref()
                    .is_some_and(|path| path.ends_with(LOCK_FILE)),
                "{note:?}"
            );
        }
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
