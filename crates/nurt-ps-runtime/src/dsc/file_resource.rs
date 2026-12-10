// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::dsc::file_resource
// Responsibility:   The File resource: a file or a directory that is present with given contents, or absent.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `File` resource. Properties: `DestinationPath` (required), `Ensure`
//! (`Present`, the default, or `Absent`), `Type` (`File`, the default, or
//! `Directory`), `Contents`, `SourcePath` (a file to copy) and `Force`
//! (removes a directory that is not empty).

use super::Resource;
use super::apply::{dsc_error, required};
use crate::interp::{Interp, R};
use crate::value::Value;

/// Whether the resource wants the item to exist.
fn wants_present(resource: &Resource) -> bool {
    !resource
        .text("Ensure")
        .is_some_and(|ensure| ensure.eq_ignore_ascii_case("Absent"))
}

/// Whether the resource describes a directory.
fn is_directory(resource: &Resource) -> bool {
    resource
        .text("Type")
        .is_some_and(|kind| kind.eq_ignore_ascii_case("Directory"))
}

/// The error of a file operation.
fn io_failure(path: &std::path::Path, error: &std::io::Error) -> crate::interp::Flow {
    dsc_error(format!("{}: {error}", path.display()))
}

/// The bytes the file must have: the source file, the contents, or none.
fn desired_bytes(ip: &mut Interp, resource: &Resource) -> R<Option<Vec<u8>>> {
    if let Some(source) = resource.text("SourcePath") {
        let path = ip.resolve_fs_path(&source);
        return std::fs::read(&path)
            .map(Some)
            .map_err(|error| io_failure(&path, &error));
    }
    Ok(resource.text("Contents").map(String::into_bytes))
}

/// Whether the item is as the resource describes it.
pub(super) fn test(ip: &mut Interp, resource: &Resource) -> R<bool> {
    let path = ip.resolve_fs_path(&required(resource, "DestinationPath")?);
    if !wants_present(resource) {
        return Ok(!path.exists());
    }
    if is_directory(resource) {
        return Ok(path.is_dir());
    }
    if !path.is_file() {
        return Ok(false);
    }
    match desired_bytes(ip, resource)? {
        Some(bytes) => {
            Ok(std::fs::read(&path).map_err(|error| io_failure(&path, &error))? == bytes)
        }
        None => Ok(true),
    }
}

/// Makes the item as the resource describes it.
pub(super) fn set(ip: &mut Interp, resource: &Resource) -> R<()> {
    let path = ip.resolve_fs_path(&required(resource, "DestinationPath")?);
    if !wants_present(resource) {
        let force = resource.get("Force").is_some_and(super::MofValue::truth);
        let outcome = if path.is_dir() {
            if force {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_dir(&path)
            }
        } else if path.exists() {
            std::fs::remove_file(&path)
        } else {
            Ok(())
        };
        return outcome.map_err(|error| io_failure(&path, &error));
    }
    if is_directory(resource) {
        return std::fs::create_dir_all(&path).map_err(|error| io_failure(&path, &error));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io_failure(parent, &error))?;
    }
    let bytes = desired_bytes(ip, resource)?.unwrap_or_default();
    std::fs::write(&path, bytes).map_err(|error| io_failure(&path, &error))
}

/// The state of the item as properties.
pub(super) fn get(ip: &mut Interp, resource: &Resource) -> R<Vec<(String, Value)>> {
    let given = required(resource, "DestinationPath")?;
    let path = ip.resolve_fs_path(&given);
    let mut state = vec![("DestinationPath".to_owned(), Value::from(given.as_str()))];
    let ensure = if path.exists() { "Present" } else { "Absent" };
    state.push(("Ensure".to_owned(), Value::from(ensure)));
    if path.exists() {
        let kind = if path.is_dir() { "Directory" } else { "File" };
        state.push(("Type".to_owned(), Value::from(kind)));
    }
    if path.is_file() {
        let text = std::fs::read(&path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|error| io_failure(&path, &error))?;
        state.push(("Contents".to_owned(), Value::from(text.as_str())));
    }
    Ok(state)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
