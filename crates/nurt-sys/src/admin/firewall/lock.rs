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
//! | Windows | the mutex `NurtFirewall\Changes` in a private namespace of the administrators |
//!
//! Only the administrator may write to `/run` and `/var/run`, so another
//! account can neither make the lock file nor replace it by a link. On
//! Windows any account may write to `%ProgramData%` and may make a mutex in
//! the namespace `Global\`, so neither a file nor a global name is safe from
//! an account without rights. The lock is a mutex in a private namespace
//! whose boundary carries the SID of the administrators: only a process
//! whose token holds that SID enabled makes or opens the namespace, and the
//! mutex lets only `SYSTEM` and the administrators open it. The system
//! releases the mutex of a process that ended without releasing it, as it
//! releases the lock of a file.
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
/// Name of the mutex of the host on Windows in its private namespace.
#[cfg(windows)]
const WINDOWS_MUTEX: &str = "Changes";
/// The mutex of the host on Windows as the messages and the notes name it.
const WINDOWS_PLACE: &str = r"NurtFirewall\Changes";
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
            "the mutex {WINDOWS_PLACE} exists only on a host of Windows"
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
        Ok(if locked {
            file.take().map(Held::File)
        } else {
            None
        })
    })
}

/// Takes the mutex [`WINDOWS_MUTEX`] as [`take`] takes the lock file. An
/// account that is not an administrator cannot enter the namespace of the
/// mutex and runs without the lock; it cannot change the firewall either,
/// and no such account can make the namespace to keep the administrators
/// out.
#[cfg(windows)]
fn take_mutex(ctx: &ExecCtx) -> Result<HostLock> {
    let mutex = match named::open(named::ADMINISTRATORS, WINDOWS_MUTEX) {
        Ok(mutex) => mutex,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            return Ok(skipped(
                ctx,
                Some(WINDOWS_PLACE.to_owned()),
                error.to_string(),
            ));
        }
        Err(error) => return Err(lock_error(ErrorCode::Io, WINDOWS_PLACE, "open", &error)),
    };
    let mut mutex = Some(mutex);
    wait_for(ctx, WINDOWS_PLACE, || {
        let owned = match mutex.as_ref() {
            None => return Ok(None),
            Some(open) => open.try_own()?,
        };
        Ok(if owned {
            mutex
                .take()
                .map(|open| Held::Mutex(named::OwnedMutex(open)))
        } else {
            None
        })
    })
}

/// The named mutex of Windows that holds the lock of the host.
#[cfg(windows)]
mod named;

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
