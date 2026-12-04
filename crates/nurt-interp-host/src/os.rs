// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-interp-host::os
// Responsibility:   Raw command line of the process on Windows.
// Dependencies:     command_line
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Raw command line of the process on Windows (`GetCommandLineW`); `None` on
//! other systems.

// The module reads the string that `GetCommandLineW` returns and removes the
// override variable from the environment; every unsafe block states its
// invariant.
#![allow(unsafe_code)]

use std::ffi::OsString;

use crate::personality::PERSONALITY_VARIABLE;

/// Reads [`PERSONALITY_VARIABLE`] and removes it from the environment of the
/// process, so that programs started by an interpreter do not inherit the
/// selection.
///
/// Must be called at the start of the process, before another thread exists.
pub(crate) fn take_personality_variable() -> Option<OsString> {
    let value = std::env::var_os(PERSONALITY_VARIABLE);
    if value.is_some() {
        // SAFETY: the function is called from `Invocation::from_process`, the
        // first action of `main`, while the process has a single thread, so no
        // other thread reads or writes the environment at the same time.
        unsafe { std::env::remove_var(PERSONALITY_VARIABLE) };
    }
    value
}

/// The command line of the process without `argv[0]`, or `None` outside Windows.
#[cfg(windows)]
pub(crate) fn raw_command_line() -> Option<OsString> {
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::System::Environment::GetCommandLineW;

    // SAFETY: `GetCommandLineW` has no arguments and returns a pointer to a
    // null-terminated UTF-16 string owned by the process that stays valid for
    // the whole life of the process; the loop stops at the terminator and the
    // slice is built from exactly the units before it.
    let units = unsafe {
        let start = GetCommandLineW();
        if start.is_null() {
            return None;
        }
        let mut length = 0usize;
        while *start.add(length) != 0 {
            length += 1;
        }
        std::slice::from_raw_parts(start, length)
    };
    Some(OsString::from_wide(
        crate::command_line::strip_program_path(units, &crate::command_line::names_a_file),
    ))
}

/// The command line of the process without `argv[0]`, or `None` outside Windows.
#[cfg(not(windows))]
pub(crate) fn raw_command_line() -> Option<OsString> {
    None
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
