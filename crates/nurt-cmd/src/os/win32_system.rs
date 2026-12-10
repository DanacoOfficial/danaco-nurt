// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os::win32_system
// Responsibility:   Console, volume, version and registry calls of the system commands behind safe functions.
// Dependencies:     windows_sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Console, volume, version and registry calls of the system commands.
//!
//! The functions serve `title`, `color`, `cls`, `chcp`, `vol`, `ver`, `assoc`
//! and `ftype`. Every function takes and returns Rust types; the `unsafe`
//! blocks hold the raw buffers of the Win32 API.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::OnceLock;

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, COORD, FillConsoleOutputAttribute, FillConsoleOutputCharacterW,
    GetConsoleScreenBufferInfo, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleCP,
    SetConsoleCursorPosition, SetConsoleOutputCP, SetConsoleTextAttribute, SetConsoleTitleW,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CLASSES_ROOT, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegEnumKeyExW,
    RegGetValueW,
};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

use super::VolumeInfo;

/// Size of the buffer of a volume label in UTF-16 code units (`MAX_PATH + 1`).
const LABEL_CAPACITY: usize = 261;

/// Longest name of a registry key in UTF-16 code units, plus the terminator.
const KEY_NAME_CAPACITY: usize = 256;

/// The attributes of the screen buffer when the first colour change happened;
/// `color` without an argument restores them.
static INITIAL_ATTRIBUTES: OnceLock<u16> = OnceLock::new();

/// `text` as a NUL-terminated UTF-16 string.
fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// `buffer` up to its first NUL as text.
fn text_of(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(buffer.get(..length).unwrap_or_default())
}

/// Sets the title of the console window.
pub(super) fn set_console_title(title: &str) -> bool {
    let text = wide(title);
    // SAFETY: `text` is NUL-terminated and outlives the call.
    unsafe { SetConsoleTitleW(text.as_ptr()) != 0 }
}

/// The handle of the screen buffer of the console and its description, or
/// `None` without a console.
fn screen_buffer() -> Option<(*mut std::ffi::c_void, CONSOLE_SCREEN_BUFFER_INFO)> {
    // SAFETY: the call has no precondition; the result is checked below.
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: `CONSOLE_SCREEN_BUFFER_INFO` is a plain structure for which
    // all-zero bytes are a valid value.
    let mut information: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: `handle` is a handle of the process and `information` is
    // writable.
    if unsafe { GetConsoleScreenBufferInfo(handle, &raw mut information) } == 0 {
        return None;
    }
    Some((handle, information))
}

/// Sets the colours of the console to `attributes`: the low four bits are the
/// foreground and the next four the background, as in `color`.
pub(super) fn set_console_colors(attributes: u8) -> bool {
    let Some((handle, information)) = screen_buffer() else {
        return false;
    };
    let _ = INITIAL_ATTRIBUTES.set(information.wAttributes);
    apply_colors(handle, &information, u16::from(attributes))
}

/// Restores the colours that the console had before the first change.
pub(super) fn reset_console_colors() -> bool {
    let Some((handle, information)) = screen_buffer() else {
        return false;
    };
    let initial = INITIAL_ATTRIBUTES
        .get()
        .copied()
        .unwrap_or(information.wAttributes);
    apply_colors(handle, &information, initial)
}

/// Sets the attribute of future output and repaints the whole buffer.
fn apply_colors(
    handle: *mut std::ffi::c_void,
    information: &CONSOLE_SCREEN_BUFFER_INFO,
    attributes: u16,
) -> bool {
    let cells = u32::try_from(i32::from(information.dwSize.X) * i32::from(information.dwSize.Y))
        .unwrap_or(0);
    let origin = COORD { X: 0, Y: 0 };
    let mut written = 0_u32;
    // SAFETY: `handle` is the screen buffer of the console and `written` is
    // writable.
    let filled =
        unsafe { FillConsoleOutputAttribute(handle, attributes, cells, origin, &raw mut written) };
    // SAFETY: `handle` is the screen buffer of the console.
    let set = unsafe { SetConsoleTextAttribute(handle, attributes) };
    filled != 0 && set != 0
}

/// Clears the screen buffer and puts the cursor in the upper left corner.
pub(super) fn clear_console() -> bool {
    let Some((handle, information)) = screen_buffer() else {
        return false;
    };
    let cells = u32::try_from(i32::from(information.dwSize.X) * i32::from(information.dwSize.Y))
        .unwrap_or(0);
    let origin = COORD { X: 0, Y: 0 };
    let mut written = 0_u32;
    // SAFETY: `handle` is the screen buffer of the console and `written` is
    // writable.
    let cleared = unsafe {
        FillConsoleOutputCharacterW(handle, u16::from(b' '), cells, origin, &raw mut written)
    };
    // SAFETY: as above.
    let painted = unsafe {
        FillConsoleOutputAttribute(
            handle,
            information.wAttributes,
            cells,
            origin,
            &raw mut written,
        )
    };
    // SAFETY: `handle` is the screen buffer of the console.
    let moved = unsafe { SetConsoleCursorPosition(handle, origin) };
    cleared != 0 && painted != 0 && moved != 0
}

/// Sets the input and the output code page of the console.
pub(super) fn set_console_code_page(code_page: u16) -> bool {
    let value = u32::from(code_page);
    // SAFETY: the calls take a number and have no other precondition.
    unsafe { SetConsoleCP(value) != 0 && SetConsoleOutputCP(value) != 0 }
}

/// The label and the serial number of the volume with root `root` (for
/// example `C:\`), or `None` when the system has no answer.
pub(super) fn volume_info(root: &str) -> Option<VolumeInfo> {
    let path = wide(root);
    let mut label = vec![0_u16; LABEL_CAPACITY];
    let mut serial = 0_u32;
    // SAFETY: `path` is NUL-terminated; `label` is writable for
    // `LABEL_CAPACITY` code units; `serial` is writable; the other pointers
    // are allowed to be null with a size of zero.
    let succeeded = unsafe {
        GetVolumeInformationW(
            path.as_ptr(),
            label.as_mut_ptr(),
            u32::try_from(label.len()).ok()?,
            &raw mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    if succeeded == 0 {
        return None;
    }
    Some(VolumeInfo {
        label: text_of(&label),
        serial,
    })
}

/// The version of the system from `RtlGetVersion`: major, minor and build.
pub(super) fn windows_version() -> (u32, u32, u32) {
    // SAFETY: `OSVERSIONINFOW` is a plain structure for which all-zero bytes
    // are a valid value.
    let mut information: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    information.dwOSVersionInfoSize =
        u32::try_from(std::mem::size_of::<OSVERSIONINFOW>()).unwrap_or(0);
    // SAFETY: `information` is writable and its size field is set.
    let status = unsafe { RtlGetVersion(&raw mut information) };
    if status < 0 {
        return (10, 0, 0);
    }
    (
        information.dwMajorVersion,
        information.dwMinorVersion,
        information.dwBuildNumber,
    )
}

/// The default value (a string) of `HKEY_CLASSES_ROOT\<subkey>`, or `None`
/// when the key or the value does not exist.
pub(super) fn registry_default(subkey: &str) -> Option<String> {
    let name = wide(subkey);
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut bytes = 0_u32;
    // SAFETY: `name` is NUL-terminated; a null data pointer asks for the
    // size, which is written to `bytes`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            name.as_ptr(),
            std::ptr::null(),
            flags,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let units = usize::try_from(bytes).ok()? / 2 + 1;
    let mut buffer = vec![0_u16; units];
    let mut capacity = u32::try_from(buffer.len() * 2).ok()?;
    // SAFETY: `buffer` is writable for `capacity` bytes and `name` is
    // NUL-terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            name.as_ptr(),
            std::ptr::null(),
            flags,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &raw mut capacity,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    Some(text_of(&buffer))
}

/// The names of the keys directly under `HKEY_CLASSES_ROOT`, sorted without
/// regard to case.
pub(super) fn registry_class_names() -> Vec<String> {
    let mut names = Vec::new();
    let mut index = 0_u32;
    loop {
        let mut buffer = vec![0_u16; KEY_NAME_CAPACITY];
        let mut length = u32::try_from(buffer.len()).unwrap_or(0);
        // SAFETY: `buffer` is writable for `length` code units; the unused
        // pointers are allowed to be null.
        let status = unsafe {
            RegEnumKeyExW(
                HKEY_CLASSES_ROOT,
                index,
                buffer.as_mut_ptr(),
                &raw mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status == ERROR_SUCCESS {
            names.push(text_of(&buffer));
        }
        index += 1;
        if index > 1_000_000 {
            break;
        }
    }
    names.sort_by_key(|name| name.to_lowercase());
    names
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
