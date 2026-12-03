// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os
// Responsibility:   Calls of the Windows API behind safe functions, with std replacements on other systems.
// Dependencies:     windows_sys
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Calls of the Windows API behind safe functions.
//!
//! This is the only module of the crate that contains `unsafe` code. On
//! systems other than Windows the functions that need the Windows API
//! report that the system has no answer, and the callers use the textual
//! implementation of the same rule.

#![allow(
    unsafe_code,
    reason = "Win32 path functions take raw buffers; every block documents its conditions"
)]
#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(windows)]
mod win32;

#[cfg(windows)]
pub(crate) use win32::{full_path, short_path};

/// Fully qualified form of `path` from the system, `None` without an answer.
#[cfg(not(windows))]
pub(crate) fn full_path(_path: &str) -> Option<String> {
    None
}

/// Short (8.3) form of `path` from the system, `None` without an answer.
#[cfg(not(windows))]
pub(crate) fn short_path(_path: &str) -> Option<String> {
    None
}

/// Attribute bits of the file described by `metadata`, in the encoding of
/// `GetFileAttributesW`.
#[cfg(windows)]
pub(crate) fn attributes_of(metadata: &std::fs::Metadata) -> u32 {
    std::os::windows::fs::MetadataExt::file_attributes(metadata)
}

/// Attribute bits of the file described by `metadata`, derived from its
/// type and permissions.
#[cfg(not(windows))]
pub(crate) fn attributes_of(metadata: &std::fs::Metadata) -> u32 {
    let mut attributes = if metadata.is_dir() { 0x10 } else { 0x20 };
    if metadata.permissions().readonly() {
        attributes |= 0x01;
    }
    attributes
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
