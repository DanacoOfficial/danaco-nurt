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
//! | System | Lock file |
//! |---|---|
//! | Linux, macOS | `nurt-firewall.lock` in the first of `/run`, `/var/run` that is a directory |
//! | Windows | `%ProgramData%\Nurt\nurt-firewall.lock` |
//!
//! The directories are writable by the administrator only, so the lock file
//! cannot be replaced by a link of another account. An account that may not
//! create the file there, and a system without any of the directories, runs
//! without the lock; the report then carries the note `lock_skipped` with the
//! path and the reason, since such a change is not excluded from a
//! concurrent one.

use std::fs::{self, File, OpenOptions, TryLockError};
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
/// Variable of the directory of the data of programs on Windows.
const WINDOWS_DATA_VAR: &str = "ProgramData";
/// Directory of Nurt below the directory of the data of programs.
const WINDOWS_PRODUCT_DIR: &str = "Nurt";
/// Pause between two attempts to take a held lock.
const LOCK_RETRY: Duration = Duration::from_millis(50);
/// Longest wait for a held lock.
const LOCK_WAIT: Duration = Duration::from_secs(60);

/// Directory of the lock file given to the context instead of the directories
/// of the system; `None` runs without the lock. The contexts of tests carry
/// it, so that a test never writes outside its own directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LockDir(pub Option<PathBuf>);

/// The held lock; the operating system releases it when the file closes.
#[derive(Debug)]
pub(crate) struct HostLock {
    _file: Option<File>,
}

impl HostLock {
    /// Whether a lock of the operating system is held.
    #[cfg(test)]
    pub(crate) fn held(&self) -> bool {
        self._file.is_some()
    }
}

/// Where the lock file of the host lies.
enum Place {
    /// The directory of the lock file.
    Dir(PathBuf),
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
        let Some(data) = ctx.host().env_var(WINDOWS_DATA_VAR) else {
            return Place::Unavailable(format!("the variable {WINDOWS_DATA_VAR} is not set"));
        };
        let dir = PathBuf::from(data).join(WINDOWS_PRODUCT_DIR);
        return match fs::create_dir_all(&dir) {
            Ok(()) => Place::Dir(dir),
            Err(error) => Place::Unavailable(format!("`{}`: {error}", dir.display())),
        };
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

/// Notes in `ctx` that the change runs without the lock, for `reason`.
fn skipped(ctx: &ExecCtx, path: Option<&Path>, reason: String) -> HostLock {
    ctx.note(NotableEntry {
        path: path.map(|path| path.display().to_string()),
        detail: Some(format!(
            "the firewall change runs without the host lock and is not excluded from a concurrent one: {reason}"
        )),
        ..NotableEntry::new(Notable::LockSkipped)
    });
    HostLock { _file: None }
}

/// Builds the error of a lock that could not be taken.
fn lock_error(path: &Path, what: &str, error: &io::Error) -> Error {
    Error::new(
        ErrorCode::InUse,
        format!(
            "the lock of the firewall changes `{}` cannot be taken: {what}: {error}",
            path.display()
        ),
    )
}

/// Takes the lock of the firewall changes of the host and waits for a holder
/// up to [`LOCK_WAIT`], within the deadline of `ctx`.
///
/// # Errors
///
/// Fails with `E_IN_USE` when the lock is held longer than the wait or the
/// file cannot be opened for a reason other than missing rights, and as
/// [`ExecCtx::sleep`] when the execution is cancelled while waiting. Missing
/// rights and a missing directory leave the change without the lock and
/// with the note `lock_skipped`.
pub(crate) fn take(ctx: &ExecCtx) -> Result<HostLock> {
    let dir = match directory(ctx) {
        Place::Dir(dir) => dir,
        Place::NotAsked => return Ok(HostLock { _file: None }),
        Place::Unavailable(reason) => return Ok(skipped(ctx, None, reason)),
    };
    let path = dir.join(LOCK_FILE);
    let opened = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path);
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            return Ok(skipped(ctx, Some(&path), error.to_string()));
        }
        Err(error) => return Err(lock_error(&path, "open", &error)),
    };
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(HostLock { _file: Some(file) }),
            Err(TryLockError::WouldBlock) => {
                if started.elapsed() > LOCK_WAIT {
                    let held = io::Error::new(io::ErrorKind::TimedOut, "held by another change");
                    return Err(lock_error(&path, "wait", &held));
                }
                ctx.sleep(LOCK_RETRY)?;
            }
            Err(TryLockError::Error(error)) => return Err(lock_error(&path, "lock", &error)),
        }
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

    /// Covers the case: a directory that does not exist is an error, not a
    /// change without the lock.
    #[test]
    fn a_lock_file_that_cannot_be_opened_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let process = FakeProcess::new();
        let ctx = ctx_with_lock_dir(&process, &dir.path().join("missing"));
        let error = take(&ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InUse, "{error}");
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
