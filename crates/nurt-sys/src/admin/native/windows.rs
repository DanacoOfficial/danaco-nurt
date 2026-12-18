// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::windows
// Responsibility:   The native interfaces of Windows used by the administration commands: the system clock.
// Dependencies:     nurt_contracts, windows-sys
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The native interfaces of Windows used by the administration commands: the
//! system clock.
//!
//! `clock.set` calls `SetSystemTime` after it has enabled the privilege
//! `SeSystemtimePrivilege` in the token of the process, as the interface
//! requires. A local account is read with `NetUserGetInfo` and
//! `NetUserGetLocalGroups`, and its password is set with `NetUserSetInfo`, so
//! that the password is not on a command line and the answer is the same in
//! every display language. Everything else on Windows runs through the
//! programs of the system, so the other operations answer that they have no
//! native interface.

use std::ptr;

use nurt_contracts::error::{Error, ErrorCode};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_NOT_ALL_ASSIGNED, ERROR_SUCCESS, GetLastError, HANDLE,
    LUID, LocalFree, SYSTEMTIME,
};
use windows_sys::Win32::NetworkManagement::NetManagement::{
    NetApiBufferFree, NetUserGetInfo, NetUserSetInfo, UF_ACCOUNTDISABLE, USER_INFO_3,
    USER_INFO_1003,
};
use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::Security::{LookupAccountSidW, PSID, SID_NAME_USE};
use windows_sys::Win32::System::SystemInformation::SetSystemTime;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::{NativeAdmin, NativeError, NativeOp, NativeResult};
use crate::accounts::windows::{from_wide_ptr, user_local_groups, wide};
use crate::admin::accounts::AccountState;

/// Information level of `NetUserGetInfo` with the full name, the home
/// directory and the flags.
const USER_LEVEL: u32 = 3;
/// Information level of `NetUserSetInfo` that sets the password.
const PASSWORD_LEVEL: u32 = 1003;
/// The status of the network management interface for an account that does
/// not exist (`NERR_UserNotFound`).
const USER_NOT_FOUND: u32 = 2221;
/// Security identifier of the built-in group of the users.
const USERS_GROUP_SID: &str = "S-1-5-32-545";
/// Length in UTF-16 units of the name buffers of account lookups.
const NAME_CAPACITY: u32 = 256;

/// Name of the privilege that `SetSystemTime` needs.
const SYSTEMTIME_PRIVILEGE: &str = "SeSystemtimePrivilege";

#[allow(
    clippy::cast_possible_truncation,
    reason = "the structure has a fixed size of 16 bytes"
)]
const TOKEN_PRIVILEGES_LEN: u32 = size_of::<TOKEN_PRIVILEGES>() as u32;

/// The native interfaces of the Windows host that runs the engine.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SystemNative;

impl NativeAdmin for SystemNative {
    /// Returns the state of the account.
    fn account(&self, name: &str) -> NativeResult<Option<AccountState>> {
        read_account(name)
    }

    /// Performs the native operation.
    fn perform(&self, op: &NativeOp) -> NativeResult<()> {
        match op {
            NativeOp::ClockSet(instant) => set_clock(instant),
            NativeOp::PasswordSet { account, secret } => set_password(account, &secret.0),
            _ => Err(NativeError::unavailable(
                "the operation has no native interface on Windows",
            )),
        }
    }
}

/// The time of `instant` (`YYYY-MM-DDTHH:MM:SS` with an optional fraction and
/// a `Z`) as the structure of the interface.
pub(crate) fn system_time(instant: &str) -> Option<SYSTEMTIME> {
    let (date, time) = instant.split_once('T')?;
    let time = time.trim_end_matches('Z');
    let time = time.split('.').next()?;
    let mut date = date.split('-');
    let mut clock = time.split(':');
    let year = date.next()?.parse::<u16>().ok()?;
    let month = date.next()?.parse::<u16>().ok()?;
    let day = date.next()?.parse::<u16>().ok()?;
    let hour = clock.next()?.parse::<u16>().ok()?;
    let minute = clock.next()?.parse::<u16>().ok()?;
    let second = clock.next()?.parse::<u16>().ok()?;
    let valid = (1601..=30_827).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60
        && date.next().is_none()
        && clock.next().is_none();
    valid.then_some(SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDayOfWeek: 0,
        wDay: day,
        wHour: hour,
        wMinute: minute,
        wSecond: second,
        wMilliseconds: 0,
    })
}

struct Token(HANDLE);

impl Drop for Token {
    /// Closes the handle of the token when the value is dropped.
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `OpenProcessToken` and is closed
        // once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Returns the empty locally unique identifier.
const fn no_luid() -> LUID {
    LUID {
        LowPart: 0,
        HighPart: 0,
    }
}

/// Enables the privilege `name` in the token of the process; the Win32 error
/// code when the account does not hold it.
fn enable_privilege(name: &str) -> Result<(), u32> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut luid = no_luid();
    // SAFETY: `wide` is terminated by zero and `luid` is writable.
    if unsafe { LookupPrivilegeValueW(ptr::null(), wide.as_ptr(), &mut luid) } == 0 {
        // SAFETY: reads the error of the failed call on this thread.
        return Err(unsafe { GetLastError() });
    }
    let mut handle: HANDLE = ptr::null_mut();
    // SAFETY: the pseudo handle of the current process is always valid and
    // `handle` is writable.
    let opened = unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut handle,
        )
    };
    if opened == 0 {
        // SAFETY: reads the error of the failed call on this thread.
        return Err(unsafe { GetLastError() });
    }
    let token = Token(handle);
    let requested = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    let mut previous = TOKEN_PRIVILEGES {
        PrivilegeCount: 0,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: no_luid(),
            Attributes: 0,
        }],
    };
    let mut returned = 0_u32;
    // SAFETY: the token is open with `TOKEN_ADJUST_PRIVILEGES`, `requested`
    // holds one entry and `previous` is writable for `TOKEN_PRIVILEGES_LEN`
    // bytes, enough for one entry.
    let adjusted = unsafe {
        AdjustTokenPrivileges(
            token.0,
            0,
            &requested,
            TOKEN_PRIVILEGES_LEN,
            &mut previous,
            &mut returned,
        )
    };
    // SAFETY: reads the error of the call above on this thread; it is
    // `ERROR_NOT_ALL_ASSIGNED` when the account lacks the privilege.
    let code = unsafe { GetLastError() };
    if adjusted == 0 || code == ERROR_NOT_ALL_ASSIGNED {
        return Err(code);
    }
    Ok(())
}

/// Sets the system clock to the instant.
fn set_clock(instant: &str) -> NativeResult<()> {
    let time = system_time(instant).ok_or_else(|| {
        NativeError::Failed(Error::new(
            ErrorCode::InvalidValue,
            format!("`{instant}` is not an instant"),
        ))
    })?;
    if let Err(code) = enable_privilege(SYSTEMTIME_PRIVILEGE) {
        return Err(
            if code == ERROR_ACCESS_DENIED || code == ERROR_NOT_ALL_ASSIGNED {
                NativeError::denied("setting the clock needs the privilege SeSystemtimePrivilege")
            } else {
                NativeError::Failed(Error::new(
                    ErrorCode::Io,
                    format!("the privilege of the clock cannot be enabled: error {code}"),
                ))
            },
        );
    }
    // SAFETY: `time` is a valid structure for the call.
    if unsafe { SetSystemTime(&time) } == 0 {
        // SAFETY: reads the error of the failed call on this thread.
        let code = unsafe { GetLastError() };
        return Err(if code == ERROR_ACCESS_DENIED {
            NativeError::denied("setting the clock needs the privilege SeSystemtimePrivilege")
        } else {
            NativeError::Failed(Error::new(
                ErrorCode::Io,
                format!("SetSystemTime failed with error {code}"),
            ))
        });
    }
    Ok(())
}

/// Builds the error of a failed network call.
fn net_failure(status: u32, what: &str) -> NativeError {
    if status == ERROR_ACCESS_DENIED {
        return NativeError::denied(format!("{what} needs the rights of an administrator"));
    }
    NativeError::Failed(Error::new(
        ErrorCode::Io,
        format!("{what} failed with error {status}"),
    ))
}

/// The name of the built-in group of the users in the display language of
/// the system.
fn users_group_name() -> Option<String> {
    let text = wide(USERS_GROUP_SID);
    let mut sid: PSID = ptr::null_mut();
    // SAFETY: `text` is terminated by zero and `sid` is writable; the
    // identifier is released with `LocalFree` below.
    if unsafe { ConvertStringSidToSidW(text.as_ptr(), &mut sid) } == 0 {
        return None;
    }
    let mut name = [0_u16; NAME_CAPACITY as usize];
    let mut domain = [0_u16; NAME_CAPACITY as usize];
    let (mut name_length, mut domain_length) = (NAME_CAPACITY, NAME_CAPACITY);
    let mut kind: SID_NAME_USE = 0;
    // SAFETY: `sid` is a valid identifier and every buffer holds the number
    // of units that its length gives.
    let found = unsafe {
        LookupAccountSidW(
            ptr::null(),
            sid,
            name.as_mut_ptr(),
            &mut name_length,
            domain.as_mut_ptr(),
            &mut domain_length,
            &mut kind,
        )
    };
    // SAFETY: `sid` was allocated by `ConvertStringSidToSidW`.
    unsafe { LocalFree(sid) };
    (found != 0)
        .then(|| String::from_utf16_lossy(name.get(..name_length as usize).unwrap_or_default()))
}

/// Reads the state of the account.
fn read_account(name: &str) -> NativeResult<Option<AccountState>> {
    let wide_name = wide(name);
    let mut buffer: *mut u8 = ptr::null_mut();
    // SAFETY: `wide_name` is terminated by zero and `buffer` is writable; the
    // buffer is released with `NetApiBufferFree` below.
    let status =
        unsafe { NetUserGetInfo(ptr::null(), wide_name.as_ptr(), USER_LEVEL, &mut buffer) };
    if status == USER_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(net_failure(status, "reading the account"));
    }
    // SAFETY: the call succeeded, so `buffer` holds one `USER_INFO_3`.
    let info = unsafe { &*buffer.cast::<USER_INFO_3>() };
    let home = from_wide_ptr(info.usri3_home_dir);
    let mut state = AccountState {
        uid: None,
        shell: None,
        home: (!home.is_empty()).then_some(home),
        groups: Vec::new(),
        comment: from_wide_ptr(info.usri3_full_name),
        locked: info.usri3_flags & UF_ACCOUNTDISABLE != 0,
        home_made: false,
    };
    // SAFETY: `buffer` was allocated by the interface and is not used again.
    unsafe { NetApiBufferFree(buffer.cast::<std::ffi::c_void>()) };
    let users = users_group_name();
    state.groups = user_local_groups(name)
        .into_iter()
        .filter(|group| Some(group) != users.as_ref())
        .collect();
    state.groups.sort();
    Ok(Some(state))
}

/// Sets the password of the account.
fn set_password(account: &str, password: &str) -> NativeResult<()> {
    let wide_name = wide(account);
    let mut secret = wide(password);
    let info = USER_INFO_1003 {
        usri1003_password: secret.as_mut_ptr(),
    };
    let mut bad_field = 0_u32;
    // SAFETY: `wide_name` and `secret` are terminated by zero, `info` holds
    // the pointer to `secret` and `bad_field` is writable.
    let status = unsafe {
        NetUserSetInfo(
            ptr::null(),
            wide_name.as_ptr(),
            PASSWORD_LEVEL,
            ptr::from_ref(&info).cast::<u8>(),
            &mut bad_field,
        )
    };
    secret.fill(0);
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(net_failure(status, "setting the password"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: reads an instant into the structure.
    #[test]
    fn reads_an_instant_into_the_structure() {
        let time = system_time("2026-11-21T09:12:05Z").unwrap();
        assert_eq!(
            (
                time.wYear,
                time.wMonth,
                time.wDay,
                time.wHour,
                time.wMinute,
                time.wSecond
            ),
            (2026, 11, 21, 9, 12, 5)
        );
        assert!(system_time("2026-11-21T09:12:05.250Z").is_some());
    }

    /// Covers the case: refuses text that is not an instant.
    #[test]
    fn refuses_text_that_is_not_an_instant() {
        for bad in [
            "nonsense",
            "2026-13-01T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T00:00Z",
        ] {
            assert!(system_time(bad).is_none(), "{bad}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
