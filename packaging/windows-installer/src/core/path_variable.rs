// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/path_variable.rs
// Responsibility:   The variable `Path` of a scope in the registry: read, write, add and remove a directory; the text form of string values.
// Dependencies:     winreg
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The variable `Path` of a scope in the registry.
//!
//! The value is read and written unexpanded, as raw UTF-16 bytes, so that the
//! variables in it stay as the user wrote them. The functions that change it
//! return what they replaced.

use std::borrow::Cow;
use std::io;

use winreg::enums::{KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_SZ, RegType};
use winreg::{RegKey, RegValue};

use crate::model::Scope;
use crate::registry::root;
use crate::sys;
use crate::textedit::{path_add, path_add_front, path_remove};

/// Key of the environment variables of the user, below `HKCU`.
const USER_ENVIRONMENT: &str = "Environment";

/// Key of the environment variables of the machine, below `HKLM`.
const MACHINE_ENVIRONMENT: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

/// Path of the key of the environment variables of a scope, below the hive.
pub(crate) fn environment_path(scope: Scope) -> &'static str {
    if scope == Scope::Machine {
        MACHINE_ENVIRONMENT
    } else {
        USER_ENVIRONMENT
    }
}

/// Opens the key of the environment variables of `scope` for reading and
/// writing; in tests the key of the test registry is created on first use.
fn environment_key(scope: Scope) -> io::Result<RegKey> {
    let path = environment_path(scope);
    #[cfg(test)]
    {
        // The test registry starts empty, so the `Environment` key is made on first use.
        root(scope)
            .create_subkey_with_flags(path, KEY_READ | KEY_WRITE)
            .map(|(key, _)| key)
    }
    #[cfg(not(test))]
    {
        root(scope).open_subkey_with_flags(path, KEY_READ | KEY_WRITE)
    }
}

/// The text of a string value of the registry: UTF-16 little endian without
/// the terminating zeros.
pub(crate) fn decode(value: &RegValue<'_>) -> String {
    let units: Vec<u16> = value
        .bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_string()
}

/// The bytes of a string value of the registry for `text`: UTF-16 little
/// endian with a terminating zero.
pub(crate) fn encode(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Reads the unexpanded `Path` of a scope; `None` when the value does not exist.
pub(crate) fn read_path(scope: Scope) -> io::Result<Option<String>> {
    let key = environment_key(scope)?;
    match key.get_raw_value("Path") {
        Ok(value) => Ok(Some(decode(&value))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes the unexpanded `Path` of a scope and announces the change. A value that exists as
/// `REG_SZ` keeps that type, so that a `%` in it stays a literal character; every other value is
/// written as `REG_EXPAND_SZ`, the type that Windows gives to `Path`.
pub(crate) fn write_path(scope: Scope, text: Option<&str>) -> io::Result<()> {
    let key = environment_key(scope)?;
    match text {
        Some(text) => {
            let vtype = match key.get_raw_value("Path") {
                Ok(current) if matches!(current.vtype, RegType::REG_SZ) => REG_SZ,
                _ => REG_EXPAND_SZ,
            };
            key.set_raw_value(
                "Path",
                &RegValue {
                    bytes: Cow::Owned(encode(text)),
                    vtype,
                },
            )?;
        }
        None => match key.delete_value("Path") {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        },
    }
    sys::broadcast_environment_change();
    Ok(())
}

/// Adds a directory to `Path`; returns the previous value when `Path` changed.
pub(crate) fn path_insert(scope: Scope, entry: &str) -> io::Result<Option<Option<String>>> {
    let current = read_path(scope)?;
    match path_add(current.as_deref().unwrap_or(""), entry) {
        Some(updated) => {
            write_path(scope, Some(&updated))?;
            Ok(Some(current))
        }
        None => Ok(None),
    }
}

/// Puts a directory at the start of `Path`; returns the previous value when `Path` changed.
pub(crate) fn path_insert_front(scope: Scope, entry: &str) -> io::Result<Option<Option<String>>> {
    let current = read_path(scope)?;
    match path_add_front(current.as_deref().unwrap_or(""), entry) {
        Some(updated) => {
            write_path(scope, Some(&updated))?;
            Ok(Some(current))
        }
        None => Ok(None),
    }
}

/// Removes a directory from `Path`; returns whether `Path` changed.
pub(crate) fn path_delete(scope: Scope, entry: &str) -> io::Result<bool> {
    let Some(current) = read_path(scope)? else {
        return Ok(false);
    };
    match path_remove(&current, entry) {
        Some(updated) => {
            write_path(scope, Some(&updated))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
