// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::com::paths
// Responsibility:   Text functions on paths in the manner of Scripting.FileSystemObject and helpers of the COM objects.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text functions on paths in the manner of `Scripting.FileSystemObject`
//! (both `\` and `/` separate the parts of a path) and the helpers that the
//! COM objects share: reading arguments of a method call and building the
//! errors of a COM member.

use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use nurt_ps_runtime::error::E_COM_UNSUPPORTED;
use nurt_ps_runtime::{CallContext, ErrorCategory, PsDateTime, RuntimeError, Value};

use crate::admin::support::as_i64;

/// Whether `character` separates the parts of a path.
pub(crate) fn is_separator(character: char) -> bool {
    character == '\\' || character == '/'
}

/// `GetFileName`: the part after the last separator.
pub(crate) fn file_name(path: &str) -> String {
    match path.rfind(is_separator) {
        Some(position) => path[position + 1..].to_owned(),
        None => path.to_owned(),
    }
}

/// `GetParentFolderName`: the path without its last part; `C:\a` gives
/// `C:\`, a root and a bare name give an empty text.
pub(crate) fn parent_folder_name(path: &str) -> String {
    let trimmed = if path.len() > 3 {
        path.trim_end_matches(is_separator)
    } else {
        path
    };
    let Some(position) = trimmed.rfind(is_separator) else {
        return String::new();
    };
    let parent = &trimmed[..position];
    if parent.ends_with(':') {
        format!("{parent}\\")
    } else if parent.is_empty() {
        String::new()
    } else {
        parent.to_owned()
    }
}

/// `GetBaseName`: the file name without its last extension.
pub(crate) fn base_name(path: &str) -> String {
    let name = file_name(path.trim_end_matches(is_separator));
    match name.rfind('.') {
        Some(position) => name[..position].to_owned(),
        None => name,
    }
}

/// `GetExtensionName`: the extension of the file name without the dot.
pub(crate) fn extension_name(path: &str) -> String {
    let name = file_name(path);
    match name.rfind('.') {
        Some(position) => name[position + 1..].to_owned(),
        None => String::new(),
    }
}

/// `BuildPath`: joins two parts with one backslash.
pub(crate) fn build_path(left: &str, right: &str) -> String {
    if left.is_empty() {
        return right.to_owned();
    }
    if right.is_empty() {
        return left.to_owned();
    }
    format!(
        "{}\\{}",
        left.trim_end_matches(is_separator),
        right.trim_start_matches(is_separator)
    )
}

/// The path without `.` and `..` parts, written with backslashes when it was
/// written with them.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

/// The text of a path.
pub(crate) fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A date of the file system as a `[datetime]` in UTC.
pub(crate) fn date_of(time: std::io::Result<std::time::SystemTime>) -> Value {
    match time
        .ok()
        .and_then(|stamp| stamp.duration_since(UNIX_EPOCH).ok())
    {
        Some(elapsed) => Value::DateTime(PsDateTime::from_unix(
            i64::try_from(elapsed.as_secs()).unwrap_or(0),
            elapsed.subsec_nanos(),
        )),
        None => Value::Null,
    }
}

/// The text of argument `index`, `None` when it is missing or `$null`.
pub(crate) fn text_arg(cx: &mut dyn CallContext, args: &[Value], index: usize) -> Option<String> {
    let value = args.get(index)?;
    if value.is_null() {
        return None;
    }
    Some(match value {
        Value::String(text) => text.to_string(),
        other => cx.to_text(other),
    })
}

/// The error of a call without a required argument.
pub(crate) fn missing_argument(member: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodException",
        format!("Cannot find an overload for \"{member}\" and the argument count."),
    )
    .with_id("MethodCountCouldNotFindBest")
    .with_category(ErrorCategory::InvalidArgument)
}

/// The text of a required argument.
pub(crate) fn required_text(
    cx: &mut dyn CallContext,
    args: &[Value],
    index: usize,
    member: &str,
) -> Result<String, RuntimeError> {
    text_arg(cx, args, index).ok_or_else(|| missing_argument(member))
}

/// The integer of argument `index`.
pub(crate) fn int_arg(args: &[Value], index: usize) -> Option<i64> {
    args.get(index).and_then(as_i64)
}

/// The boolean of argument `index`; a number is true when it is not zero
/// (`True` of VBScript is -1).
pub(crate) fn bool_arg(args: &[Value], index: usize, default: bool) -> bool {
    match args.get(index) {
        Some(Value::Bool(flag) | Value::Switch(flag)) => *flag,
        Some(Value::Null | Value::AutomationNull) | None => default,
        Some(Value::String(text)) => match text.to_ascii_lowercase().as_str() {
            "true" | "-1" | "1" => true,
            "false" | "0" => false,
            _ => default,
        },
        Some(other) => as_i64(other).map_or(default, |number| number != 0),
    }
}

/// The error of a COM class that is not emulated.
pub(crate) fn unsupported_prog_id(prog_id: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.RuntimeException",
        format!(
            "The COM class '{prog_id}' is not available in Danaco Nurt; the supported classes are WScript.Shell, Scripting.FileSystemObject and Shell.Application."
        ),
    )
    .with_id("ComClassUnsupported")
    .with_category(ErrorCategory::NotImplemented)
    .with_nurt_code(E_COM_UNSUPPORTED)
}

/// The error of a member of a COM object that is not emulated.
pub(crate) fn unsupported_member(prog_id: &str, member: &str, reason: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.RuntimeException",
        format!("The member '{member}' of the COM class '{prog_id}' is not available in Danaco Nurt: {reason}."),
    )
    .with_id("ComMemberUnsupported")
    .with_category(ErrorCategory::NotImplemented)
    .with_nurt_code(E_COM_UNSUPPORTED)
}

/// The error of a file that does not exist (VBScript error 53).
pub(crate) fn file_not_found(path: &str) -> RuntimeError {
    RuntimeError::new("System.IO.FileNotFoundException", "File not found")
        .with_id("FileNotFound")
        .with_category(ErrorCategory::ObjectNotFound)
        .with_target(Value::from(path))
}

/// The error of a folder that does not exist (VBScript error 76).
pub(crate) fn folder_not_found(path: &str) -> RuntimeError {
    RuntimeError::new("System.IO.DirectoryNotFoundException", "Path not found")
        .with_id("PathNotFound")
        .with_category(ErrorCategory::ObjectNotFound)
        .with_target(Value::from(path))
}

/// The error of a target that exists (VBScript error 58).
pub(crate) fn already_exists(path: &str) -> RuntimeError {
    RuntimeError::new("System.IO.IOException", "File already exists")
        .with_id("AlreadyExists")
        .with_category(ErrorCategory::ResourceExists)
        .with_target(Value::from(path))
}

/// The text of bytes read from a file: a byte order mark selects UTF-8 or
/// UTF-16, otherwise the bytes are UTF-8 with replacement characters.
pub(crate) fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    let utf16 = |rest: &[u8], little: bool| -> String {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, false);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
