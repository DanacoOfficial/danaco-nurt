// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::firewall::lock::tests
// Responsibility:   Tests of the lock of the firewall changes on the host.
// Dependencies:     tempfile, windows_sys
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the lock of the firewall changes on the host.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report failures by panicking"
)]

#[cfg(unix)]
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
    // A namespace that the account of the test may make and open.
    const OPEN: named::Namespace = named::Namespace {
        name: "NurtFirewallTest",
        members: windows_sys::Win32::Security::WinWorldSid,
        access: "D:P(A;;GA;;;WD)",
    };
    let name = format!("Changes{}", std::process::id());
    let first = named::open(OPEN, &name).unwrap();
    assert!(first.try_own().unwrap());
    let owned = named::OwnedMutex(first);
    let other = std::thread::spawn({
        let name = name.clone();
        move || named::open(OPEN, &name).unwrap().try_own().unwrap()
    });
    assert!(!other.join().unwrap());
    drop(owned);
    let again = std::thread::spawn(move || named::open(OPEN, &name).unwrap().try_own().unwrap());
    assert!(again.join().unwrap());
}

/// Whether the token of this process holds the group of the administrators
/// enabled, as Windows itself decides it, independent of the namespace.
#[cfg(windows)]
fn token_holds_the_administrators() -> bool {
    use windows_sys::Win32::Security::{
        CheckTokenMembership, CreateWellKnownSid, SECURITY_MAX_SID_SIZE,
        WinBuiltinAdministratorsSid,
    };
    let mut sid = [0_u8; SECURITY_MAX_SID_SIZE as usize];
    let mut size = SECURITY_MAX_SID_SIZE;
    let mut member = 0;
    // SAFETY: `sid` has the largest size of a SID and `size` names it; a null
    // token asks about the token of the calling thread.
    let checked = unsafe {
        CreateWellKnownSid(
            WinBuiltinAdministratorsSid,
            std::ptr::null_mut(),
            sid.as_mut_ptr().cast(),
            &raw mut size,
        ) != 0
            && CheckTokenMembership(
                std::ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &raw mut member,
            ) != 0
    };
    assert!(checked, "{}", std::io::Error::last_os_error());
    member != 0
}

/// Covers the case: the namespace of the lock admits the account when its
/// token holds the group of the administrators, and refuses it with
/// `PermissionDenied` otherwise, so that such an account cannot hold the lock
/// against a change. The expected outcome comes from Windows, not from the
/// namespace under test.
#[cfg(windows)]
#[test]
fn the_namespace_of_the_lock_admits_the_administrators_alone() {
    let name = format!("Probe{}", std::process::id());
    let opened = named::open(named::ADMINISTRATORS, &name);
    if token_holds_the_administrators() {
        let mutex = opened.unwrap();
        assert!(mutex.try_own().unwrap());
        drop(named::OwnedMutex(mutex));
    } else {
        let error = opened.unwrap_err();
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::PermissionDenied,
            "{error}"
        );
    }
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
