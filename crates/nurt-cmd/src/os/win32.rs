// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os::win32
// Responsibility:   GetFullPathNameW and GetShortPathNameW behind safe functions.
// Dependencies:     windows_sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `GetFullPathNameW` and `GetShortPathNameW` behind safe functions.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Storage::FileSystem::{GetFullPathNameW, GetShortPathNameW};

/// Initial size of the result buffer in UTF-16 code units (`MAX_PATH`).
const INITIAL_CAPACITY: usize = 260;

/// `text` as a NUL-terminated UTF-16 string.
fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Fully qualified form of `path` as `GetFullPathNameW` computes it, or
/// `None` when the call fails.
pub(crate) fn full_path(path: &str) -> Option<String> {
    let input = wide(path);
    let mut buffer = vec![0_u16; INITIAL_CAPACITY];
    loop {
        let capacity = u32::try_from(buffer.len()).ok()?;
        // SAFETY: `input` is NUL-terminated and outlives the call; `buffer`
        // is writable for `capacity` UTF-16 code units; the file-part
        // pointer is allowed to be null.
        let written = unsafe {
            GetFullPathNameW(
                input.as_ptr(),
                capacity,
                buffer.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        let written = usize::try_from(written).ok()?;
        if written == 0 {
            return None;
        }
        if written < buffer.len() {
            return Some(String::from_utf16_lossy(
                buffer.get(..written).unwrap_or_default(),
            ));
        }
        buffer.resize(written + 1, 0);
    }
}

/// Short (8.3) form of `path` as `GetShortPathNameW` computes it, or `None`
/// when the call fails, for example because the path does not exist.
pub(crate) fn short_path(path: &str) -> Option<String> {
    let input = wide(path);
    let mut buffer = vec![0_u16; INITIAL_CAPACITY];
    loop {
        let capacity = u32::try_from(buffer.len()).ok()?;
        // SAFETY: `input` is NUL-terminated and outlives the call; `buffer`
        // is writable for `capacity` UTF-16 code units.
        let written = unsafe { GetShortPathNameW(input.as_ptr(), buffer.as_mut_ptr(), capacity) };
        let written = usize::try_from(written).ok()?;
        if written == 0 {
            return None;
        }
        if written < buffer.len() {
            return Some(String::from_utf16_lossy(
                buffer.get(..written).unwrap_or_default(),
            ));
        }
        buffer.resize(written + 1, 0);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
