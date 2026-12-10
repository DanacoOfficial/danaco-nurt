// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/admin/native/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_contracts::error::ErrorCode;

#[test]
fn the_default_interface_is_unavailable_everywhere() {
    let none = NoNative;
    assert!(matches!(
        none.sysctl_read("vm.swappiness"),
        Err(NativeError::Unavailable(_))
    ));
    assert!(matches!(
        none.perform(&NativeOp::PowerCancel),
        Err(NativeError::Unavailable(_))
    ));
    assert!(!none.resolver_available());
}

#[test]
fn an_unavailable_interface_leaves_a_note_and_no_result() {
    let mut notes = Vec::new();
    let settled = settle(
        "sysctl:vm.swappiness",
        Err::<(), _>(NativeError::unavailable("no /proc/sys")),
        |message| Error::new(ErrorCode::Permission, message),
        |entry| notes.push(entry),
    )
    .expect("settled");
    assert_eq!(settled, None);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].code, Notable::NativeFallback);
    assert_eq!(notes[0].path.as_deref(), Some("sysctl:vm.swappiness"));
    assert_eq!(
        notes[0].detail.as_deref(),
        Some("fallback: program (no /proc/sys)")
    );
}

#[test]
fn a_completed_operation_leaves_no_note() {
    let mut notes = Vec::new();
    let settled = settle(
        "mount:/srv",
        Ok(5),
        |message| Error::new(ErrorCode::Permission, message),
        |entry| notes.push(entry),
    )
    .expect("settled");
    assert_eq!(settled, Some(5));
    assert!(notes.is_empty());
}

#[test]
fn a_refusal_is_an_error_and_not_a_fallback() {
    let mut notes = Vec::new();
    let error = settle(
        "mount:/srv",
        Err::<(), _>(NativeError::denied("Operation not permitted")),
        |message| Error::new(ErrorCode::Permission, message),
        |entry| notes.push(entry),
    )
    .expect_err("an error");
    assert_eq!(error.code(), ErrorCode::Permission);
    assert!(notes.is_empty());
}

#[test]
fn a_failure_is_returned_as_it_is() {
    let error = settle(
        "sysctl:x",
        Err::<(), _>(NativeError::Failed(Error::new(ErrorCode::NotFound, "gone"))),
        |message| Error::new(ErrorCode::Permission, message),
        |_| {},
    )
    .expect_err("an error");
    assert_eq!(error.code(), ErrorCode::NotFound);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
