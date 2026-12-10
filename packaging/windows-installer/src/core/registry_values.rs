// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/registry_values.rs
// Responsibility:   Single text values of the registry that the setup writes, with what they replaced, and their restoration.
// Dependencies:     winreg
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Single text values of the registry that the setup writes.
//!
//! The state of a value is taken before it is written, so that Undo puts back
//! what was there, and a value that somebody changed since stays as it is.

use std::borrow::Cow;
use std::io;

use serde::{Deserialize, Serialize};
use winreg::RegValue;
use winreg::enums::{KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_SZ};

use crate::model::Scope;
use crate::path_variable::{decode, encode};
use crate::registry::{StoredValue, delete_tree, from_hex, kind_of, number_of, root, to_hex};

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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
