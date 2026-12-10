// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/registry.rs
// Responsibility:   Registry access of the installation: the entry of the list of installed applications, App Paths, PATH and shell folders.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Registry access of the installation.
//!
//! The functions that change the registry return what they replaced, so that the
//! rollback of a failed run can put it back and the setup log can record it.

use std::borrow::Cow;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use winreg::enums::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ,
    REG_QWORD, REG_SZ, RegType,
};
use winreg::{RegKey, RegValue};

use crate::model::{Layout, Scope};
use crate::paths::expand_env;
use crate::path_variable::{decode, encode};
pub(crate) use crate::path_variable::{
    environment_path, path_delete, path_insert, path_insert_front, write_path,
};

/// Key of the entry in "Installed apps".
pub(crate) const UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DanacoNurt";

/// Key of the registration of `nurt.exe` for the "Run" dialog.
pub(crate) const APP_PATHS_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\App Paths\nurt.exe";

/// A value of a key, kept as bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredValue {
    /// Name of the value.
    pub(crate) name: String,
    /// Type of the value, the number of the registry.
    pub(crate) kind: u32,
    /// The bytes as hexadecimal text.
    pub(crate) data: String,
}

/// The state of a key before the setup changed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub(crate) struct Snapshot {
    /// The key existed.
    pub(crate) existed: bool,
    /// Its values.
    pub(crate) values: Vec<StoredValue>,
}

/// A key that the setup wrote with its state before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct KeyRecord {
    /// Path of the key below the hive.
    pub(crate) key: String,
    /// The state before.
    pub(crate) previous: Snapshot,
}

/// Values of the entry in "Installed apps".
#[derive(Debug, Clone)]
pub(crate) struct UninstallEntry {
    /// Installed version.
    pub(crate) version: String,
    /// Places of the installation.
    pub(crate) layout: Layout,
    /// Size of the installation in kibibytes.
    pub(crate) size_kib: u32,
    /// Installation date, `YYYYMMDD`.
    pub(crate) date: String,
}

/// The hive of `scope`: `HKCU` for the user, `HKLM` for the machine.
#[cfg(not(test))]
pub(crate) fn root(scope: Scope) -> RegKey {
    RegKey::predef(match scope {
        Scope::User => HKEY_CURRENT_USER,
        Scope::Machine => winreg::enums::HKEY_LOCAL_MACHINE,
    })
}

/// Key below `HKCU` that holds the test registry of the running test process.
#[cfg(test)]
fn test_hive_path() -> String {
    format!(r"Software\DanacoNurtInstallerTests\{}", std::process::id())
}

/// The tests never touch the registry of the account: both scopes are keys of a private tree
/// below `HKCU` that belongs to the test process and is removed by [`discard_test_hive`].
#[cfg(test)]
#[allow(
    clippy::expect_used,
    reason = "a test registry that cannot be created has to stop the test with a message"
)]
pub(crate) fn root(scope: Scope) -> RegKey {
    let name = match scope {
        Scope::User => "user",
        Scope::Machine => "machine",
    };
    let path = format!(r"{}\{name}", test_hive_path());
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(path)
        .expect("the test registry is created below HKCU");
    key
}

/// Removes the test registry of the running test process.
#[cfg(test)]
pub(crate) fn discard_test_hive() {
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(test_hive_path());
}

/// The type of the registry with the number `number`; any number that the
/// setup does not store by name is `REG_BINARY`.
fn kind_of(number: u32) -> RegType {
    match number {
        0 => RegType::REG_NONE,
        1 => REG_SZ,
        2 => REG_EXPAND_SZ,
        4 => REG_DWORD,
        7 => REG_MULTI_SZ,
        11 => REG_QWORD,
        _ => REG_BINARY,
    }
}

/// The number of the registry type `kind`, as the setup log keeps it; a type
/// that the setup does not name is stored as 3, `REG_BINARY`.
fn number_of(kind: &RegType) -> u32 {
    match kind {
        RegType::REG_NONE => 0,
        RegType::REG_SZ => 1,
        RegType::REG_EXPAND_SZ => 2,
        RegType::REG_DWORD => 4,
        RegType::REG_MULTI_SZ => 7,
        RegType::REG_QWORD => 11,
        _ => 3,
    }
}

/// Returns `bytes` as lowercase hexadecimal digits, two per byte.
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Returns the bytes written as hexadecimal digits in `text`; a pair that is
/// not hexadecimal is skipped.
fn from_hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .filter_map(|index| u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok())
        .collect()
}

/// Takes the state of a key.
pub(crate) fn capture(scope: Scope, path: &str) -> io::Result<Snapshot> {
    let Ok(key) = root(scope).open_subkey_with_flags(path, KEY_READ) else {
        return Ok(Snapshot::default());
    };
    let mut values = Vec::new();
    for item in key.enum_values() {
        let (name, value) = item?;
        values.push(StoredValue {
            name,
            kind: number_of(&value.vtype),
            data: to_hex(&value.bytes),
        });
    }
    Ok(Snapshot {
        existed: true,
        values,
    })
}

/// Puts a key back to a state taken earlier.
pub(crate) fn restore(scope: Scope, path: &str, snapshot: &Snapshot) -> io::Result<()> {
    delete_tree(scope, path)?;
    if !snapshot.existed {
        return Ok(());
    }
    let (key, _) = root(scope).create_subkey(path)?;
    for value in &snapshot.values {
        let bytes = from_hex(&value.data);
        key.set_raw_value(
            &value.name,
            &RegValue {
                bytes: Cow::Borrowed(&bytes),
                vtype: kind_of(value.kind),
            },
        )?;
    }
    Ok(())
}

/// Deletes a key with its subkeys; a key that does not exist is not an error.
pub(crate) fn delete_tree(scope: Scope, path: &str) -> io::Result<()> {
    match root(scope).delete_subkey_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A value that the setup wrote, with what it replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ValueRecord {
    /// Path of the key below the hive.
    pub(crate) key: String,
    /// Name of the value; empty for the default value of the key.
    pub(crate) name: String,
    /// The text that the setup wrote.
    pub(crate) written: String,
    /// The value before; `None` when the key had none.
    pub(crate) previous: Option<StoredValue>,
    /// The topmost key that the setup created for the value; `None` when the key existed.
    pub(crate) created: Option<String>,
}

/// Takes the state of a value before it is written.
pub(crate) fn value_state(scope: Scope, key: &str, name: &str, written: &str) -> ValueRecord {
    let hive = root(scope);
    let previous = hive
        .open_subkey_with_flags(key, KEY_READ)
        .ok()
        .and_then(|opened| opened.get_raw_value(name).ok())
        .map(|value| StoredValue {
            name: name.to_string(),
            kind: number_of(&value.vtype),
            data: to_hex(&value.bytes),
        });
    let parts: Vec<&str> = key.split('\\').collect();
    let created = (1..=parts.len())
        .map(|count| parts[..count].join("\\"))
        .find(|prefix| hive.open_subkey_with_flags(prefix, KEY_READ).is_err());
    ValueRecord {
        key: key.to_string(),
        name: name.to_string(),
        written: written.to_string(),
        previous,
        created,
    }
}

/// Reads a text value of the test registry; `None` when the key or the value does not exist.
#[cfg(test)]
pub(crate) fn read_text(scope: Scope, key: &str, name: &str) -> Option<String> {
    let opened = root(scope).open_subkey_with_flags(key, KEY_READ).ok()?;
    opened.get_raw_value(name).ok().map(|value| decode(&value))
}

/// A run that finds the value its own earlier run wrote keeps what that earlier run replaced, so
/// that Undo puts back the state before the first installation.
pub(crate) fn inherit_previous(record: &mut ValueRecord, earlier: &ValueRecord) {
    let ours = record
        .previous
        .as_ref()
        .is_some_and(|stored| stored.data == to_hex(&encode(&earlier.written)));
    if ours {
        record.previous.clone_from(&earlier.previous);
        record.created.clone_from(&earlier.created);
    }
}

/// Writes a text value and creates the key when it does not exist.
pub(crate) fn write_text(
    scope: Scope,
    key: &str,
    name: &str,
    text: &str,
    expand: bool,
) -> io::Result<()> {
    let (opened, _) = root(scope).create_subkey_with_flags(key, KEY_READ | KEY_WRITE)?;
    opened.set_raw_value(
        name,
        &RegValue {
            bytes: Cow::Owned(encode(text)),
            vtype: if expand { REG_EXPAND_SZ } else { REG_SZ },
        },
    )
}

/// Puts a value back to the state taken before the setup wrote it. A value that has another text
/// than the setup wrote stays as it is: somebody changed it since.
pub(crate) fn restore_value(scope: Scope, record: &ValueRecord) -> io::Result<()> {
    let Ok(opened) = root(scope).open_subkey_with_flags(&record.key, KEY_READ | KEY_WRITE) else {
        return Ok(());
    };
    let current = opened
        .get_raw_value(&record.name)
        .ok()
        .map(|value| decode(&value));
    if current.is_some_and(|text| text != record.written) {
        return Ok(());
    }
    match &record.previous {
        Some(stored) => {
            let bytes = from_hex(&stored.data);
            opened.set_raw_value(
                &record.name,
                &RegValue {
                    bytes: Cow::Borrowed(&bytes),
                    vtype: kind_of(stored.kind),
                },
            )?;
        }
        None => match opened.delete_value(&record.name) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        },
    }
    drop(opened);
    if record.previous.is_none()
        && let Some(top) = &record.created
    {
        delete_tree(scope, top)?;
    }
    Ok(())
}

/// An installation found in the registry, the machine one first.
pub(crate) fn find_installation() -> Option<(Scope, PathBuf, String)> {
    [Scope::Machine, Scope::User].into_iter().find_map(|scope| {
        let key = root(scope)
            .open_subkey_with_flags(UNINSTALL_KEY, KEY_READ)
            .ok()?;
        let dir: String = key.get_value("InstallLocation").ok()?;
        let version: String = key.get_value("DisplayVersion").unwrap_or_default();
        Some((scope, PathBuf::from(dir), version))
    })
}

/// Writes the entry in "Installed apps".
pub(crate) fn write_uninstall(scope: Scope, entry: &UninstallEntry) -> io::Result<()> {
    let (key, _) = root(scope).create_subkey(UNINSTALL_KEY)?;
    let uninstaller = entry.layout.uninstaller().display().to_string();
    let parts: Vec<u32> = entry
        .version
        .split(['.', '-'])
        .take(3)
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    key.set_value("DisplayName", &"Danaco Nurt")?;
    key.set_value("DisplayVersion", &entry.version.as_str())?;
    key.set_value("Publisher", &"Danaco Holding Group Sp. z o.o.")?;
    key.set_value("InstallLocation", &entry.layout.root.display().to_string())?;
    key.set_value("InstallDate", &entry.date.as_str())?;
    key.set_value("DisplayIcon", &entry.layout.icon().display().to_string())?;
    key.set_value("UninstallString", &format!("\"{uninstaller}\" --undo"))?;
    key.set_value(
        "QuietUninstallString",
        &format!("\"{uninstaller}\" --undo /S"),
    )?;
    key.set_value(
        "URLInfoAbout",
        &"https://github.com/DanacoOfficial/danaco-nurt",
    )?;
    key.set_value("HelpLink", &"https://github.com/DanacoOfficial/danaco-nurt")?;
    key.set_value(
        "Comments",
        &"Danaco Nurt: a command shell and language where every change can be undone",
    )?;
    key.set_value("EstimatedSize", &entry.size_kib)?;
    key.set_value("VersionMajor", &parts.first().copied().unwrap_or(0))?;
    key.set_value("VersionMinor", &parts.get(1).copied().unwrap_or(0))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    Ok(())
}

/// Registers `nurt.exe` for the "Run" dialog.
pub(crate) fn write_app_paths(scope: Scope, layout: &Layout) -> io::Result<()> {
    let (key, _) = root(scope).create_subkey(APP_PATHS_KEY)?;
    key.set_value("", &layout.exe().display().to_string())?;
    key.set_value("Path", &layout.bin.display().to_string())?;
    Ok(())
}

/// Reads a folder of the user from the shell folders of the registry and expands the variables.
pub(crate) fn shell_folder(name: &str) -> Option<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
            KEY_READ,
        )
        .ok()?;
    let value: String = key.get_value(name).ok()?;
    Some(PathBuf::from(expand_env(&value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes written as hexadecimal text are read back unchanged.
    #[test]
    fn hex_round_trips() {
        let bytes = vec![0u8, 1, 0xab, 0xff, 0x10];
        assert_eq!(from_hex(&to_hex(&bytes)), bytes);
    }

    /// The registry types that the setup stores survive the conversion to a number and back.
    #[test]
    fn types_round_trip_through_numbers() {
        for number in [0u32, 1, 2, 4, 7, 11] {
            assert_eq!(number_of(&kind_of(number)), number);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
