// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::objects
// Responsibility:   Conversion of the records of the Nurt engine to PowerShell objects with the properties of the .NET types.
// Dependencies:     nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Conversion of the records of the Nurt engine to PowerShell objects with
//! the properties of the .NET types: `FileInfo`, `DirectoryInfo`, `Process`,
//! `ServiceController`, `MatchInfo`, `FileHashInfo`, `GenericMeasureInfo` and
//! `GroupInfo`.
//!
//! The objects are custom objects (`PSObject` without a base) whose type
//! names start with the .NET type, so that the formatting views of the
//! facade select the same views as PowerShell does.

use nurt_ps_runtime::value::DateTimeKind;
use nurt_ps_runtime::{Platform, PsDateTime, PsTimeSpan, Value};

use crate::clock::{parse_iso, to_local};
use crate::support::{jbool, ji64, jstr};
use crate::values::{custom_typed, items_of};

const FILE_SYSTEM_PROVIDER: &str = "Microsoft.PowerShell.Core\\FileSystem";

/// The path as the platform writes it: separators of Windows are `\`.
#[must_use]
pub fn native_path(platform: Platform, path: &str) -> String {
    if platform == Platform::Windows {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}

/// The root of an absolute path: `/` or `C:\`.
#[must_use]
pub fn path_root(path: &str) -> String {
    let bytes = path.as_bytes();
    if matches!(bytes, [letter, b':', ..] if letter.is_ascii_alphabetic()) {
        return format!("{}:\\", path[..1].to_owned());
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return "/".to_owned();
    }
    String::new()
}

/// The parent of an absolute path, or `None` for a root.
#[must_use]
pub fn parent_of(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let cut = trimmed.rfind(['/', '\\'])?;
    if cut == 0 {
        return Some("/".to_owned());
    }
    let parent = &trimmed[..cut];
    if parent.len() == 2 && parent.ends_with(':') {
        return Some(format!("{parent}\\"));
    }
    Some(parent.to_owned())
}

/// The last component of a path.
#[must_use]
pub fn leaf_of(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(cut) => trimmed[cut + 1..].to_owned(),
        None => trimmed.to_owned(),
    }
}

/// A file system path in the form of a provider path:
/// `Microsoft.PowerShell.Core\FileSystem::/tmp/a`.
#[must_use]
pub fn ps_path(platform: Platform, path: &str) -> String {
    format!("{FILE_SYSTEM_PROVIDER}::{}", native_path(platform, path))
}

/// Parses the optional ISO text as a date.
fn when(text: Option<String>) -> Option<PsDateTime> {
    text.as_deref().and_then(parse_iso)
}

/// Returns the local and the UTC value of the date.
fn local_and_utc(utc: Option<PsDateTime>) -> (Value, Value) {
    match utc {
        Some(date) => {
            let utc_value = PsDateTime::new(date.ticks, DateTimeKind::Utc);
            (
                Value::DateTime(to_local(utc_value)),
                Value::DateTime(utc_value),
            )
        }
        None => (Value::Null, Value::Null),
    }
}

/// Parses the octal text as a file mode.
fn octal_mode(text: &str) -> Option<u32> {
    u32::from_str_radix(text.trim_start_matches('0'), 8)
        .ok()
        .or_else(|| {
            if text.chars().all(|c| c == '0') {
                Some(0)
            } else {
                None
            }
        })
}

/// `-rw-r--r--` for the octal permission text `0644`.
#[must_use]
pub fn unix_mode_text(kind: &str, octal: &str) -> String {
    let bits = octal_mode(octal).unwrap_or(0);
    let mut text = String::new();
    text.push(match kind {
        "directory" => 'd',
        "link" => 'l',
        "fifo" => 'p',
        "device" => 'c',
        _ => '-',
    });
    let classes = [(6u32, 0o4000u32, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')];
    for (shift, special, letter) in classes {
        let triple = (bits >> shift) & 0o7;
        text.push(if triple & 4 != 0 { 'r' } else { '-' });
        text.push(if triple & 2 != 0 { 'w' } else { '-' });
        let executable = triple & 1 != 0;
        let marked = bits & special != 0;
        text.push(match (executable, marked) {
            (true, true) => letter,
            (false, true) => letter.to_ascii_uppercase(),
            (true, false) => 'x',
            (false, false) => '-',
        });
    }
    text
}

/// The `Mode` text of a file system item: `d----` for a directory, `-a---`
/// for a file, `l` for a link, then `r` read-only, `h` hidden, `s` system.
#[must_use]
pub fn mode_text(kind: &str, readonly: bool, hidden: bool) -> String {
    let mut text = String::new();
    text.push(match kind {
        "directory" => 'd',
        "link" => 'l',
        _ => '-',
    });
    text.push(if kind == "directory" { '-' } else { 'a' });
    text.push(if readonly { 'r' } else { '-' });
    text.push(if hidden { 'h' } else { '-' });
    text.push('-');
    text
}

/// The `Attributes` text (`FileAttributes`): `ReadOnly, Archive`.
#[must_use]
pub fn attributes_text(kind: &str, readonly: bool, hidden: bool) -> String {
    let mut names: Vec<&str> = Vec::new();
    if readonly {
        names.push("ReadOnly");
    }
    if hidden {
        names.push("Hidden");
    }
    if kind == "directory" {
        names.push("Directory");
    } else {
        names.push("Archive");
    }
    if kind == "link" {
        names.push("ReparsePoint");
    }
    names.join(", ")
}

/// Builds the stub object of the directory.
fn directory_stub(platform: Platform, path: &str) -> Value {
    let native = native_path(platform, path);
    let name = if parent_of(path).is_none() {
        native.clone()
    } else {
        leaf_of(path)
    };
    custom_typed(
        &[
            "System.IO.DirectoryInfo",
            "System.IO.FileSystemInfo",
            "System.MarshalByRefObject",
            "System.Object",
        ],
        vec![
            ("Name", Value::from(name)),
            ("FullName", Value::from(native)),
            ("Exists", Value::Bool(true)),
        ],
    )
}

/// Builds the stub object of the drive.
fn drive_stub(platform: Platform, path: &str) -> Value {
    let root = path_root(path);
    let name = if platform == Platform::Windows {
        root.trim_end_matches(['\\', '/'])
            .trim_end_matches(':')
            .to_owned()
    } else {
        "/".to_owned()
    };
    custom_typed(
        &["System.Management.Automation.PSDriveInfo", "System.Object"],
        vec![
            ("Name", Value::from(name)),
            ("Provider", Value::from(FILE_SYSTEM_PROVIDER)),
            ("Root", Value::from(native_path(platform, &root))),
            ("Description", Value::from("")),
        ],
    )
}

/// A `FileInfo` or `DirectoryInfo` from an `entry` record.
#[must_use]
pub fn entry_object(platform: Platform, record: &serde_json::Value) -> Value {
    let path = jstr(record, "path").unwrap_or_default();
    let name = jstr(record, "name").unwrap_or_else(|| leaf_of(&path));
    let kind = jstr(record, "type").unwrap_or_else(|| "file".to_owned());
    let is_directory = kind == "directory";
    let readonly = jbool(record, "readonly").unwrap_or(false);
    let hidden = jbool(record, "hidden").unwrap_or(false);
    let exists = jbool(record, "exists").unwrap_or(true);
    let stem = jstr(record, "stem").unwrap_or_else(|| name.clone());
    let extension = match jstr(record, "extension") {
        Some(ext) if !ext.is_empty() => format!(".{ext}"),
        _ => String::new(),
    };
    let parent = jstr(record, "parent").or_else(|| parent_of(&path));
    let full = native_path(platform, &path);
    let (modified_local, modified_utc) = local_and_utc(when(jstr(record, "modified")));
    let (created_local, created_utc) = local_and_utc(when(jstr(record, "created")));
    let (accessed_local, accessed_utc) = local_and_utc(when(jstr(record, "accessed")));
    let created_local = if created_local.is_null() {
        modified_local.clone()
    } else {
        created_local
    };
    let created_utc = if created_utc.is_null() {
        modified_utc.clone()
    } else {
        created_utc
    };
    let accessed_local = if accessed_local.is_null() {
        modified_local.clone()
    } else {
        accessed_local
    };
    let accessed_utc = if accessed_utc.is_null() {
        modified_utc.clone()
    } else {
        accessed_utc
    };

    let mut properties: Vec<(&str, Value)> = Vec::new();
    properties.push(("Name", Value::from(name.clone())));
    if is_directory {
        properties.push((
            "Parent",
            match &parent {
                Some(parent) => directory_stub(platform, parent),
                None => Value::Null,
            },
        ));
        properties.push(("Exists", Value::Bool(exists)));
        properties.push(("Root", directory_stub(platform, &path_root(&path))));
    } else {
        properties.push(("Length", Value::Int64(ji64(record, "size").unwrap_or(0))));
        properties.push((
            "DirectoryName",
            match &parent {
                Some(parent) => Value::from(native_path(platform, parent)),
                None => Value::Null,
            },
        ));
        properties.push((
            "Directory",
            match &parent {
                Some(parent) => directory_stub(platform, parent),
                None => Value::Null,
            },
        ));
        properties.push(("IsReadOnly", Value::Bool(readonly)));
        properties.push(("Exists", Value::Bool(exists)));
    }
    properties.push(("FullName", Value::from(full.clone())));
    properties.push(("Extension", Value::from(extension)));
    properties.push(("CreationTime", created_local));
    properties.push(("CreationTimeUtc", created_utc));
    properties.push(("LastAccessTime", accessed_local));
    properties.push(("LastAccessTimeUtc", accessed_utc));
    properties.push(("LastWriteTime", modified_local));
    properties.push(("LastWriteTimeUtc", modified_utc));
    properties.push((
        "LinkTarget",
        match jstr(record, "link_target") {
            Some(target) => Value::from(native_path(platform, &target)),
            None => Value::Null,
        },
    ));
    properties.push((
        "LinkType",
        match jstr(record, "link_type").as_deref() {
            Some("symbolic") => Value::from("SymbolicLink"),
            Some("junction") => Value::from("Junction"),
            Some("hard") => Value::from("HardLink"),
            _ => Value::Null,
        },
    ));
    properties.push((
        "Attributes",
        Value::from(attributes_text(&kind, readonly, hidden)),
    ));
    properties.push(("Mode", Value::from(mode_text(&kind, readonly, hidden))));
    properties.push(("BaseName", Value::from(stem)));
    properties.push(("PSPath", Value::from(ps_path(platform, &path))));
    properties.push((
        "PSParentPath",
        match &parent {
            Some(parent) => Value::from(ps_path(platform, parent)),
            None => Value::Null,
        },
    ));
    properties.push(("PSChildName", Value::from(name)));
    properties.push(("PSDrive", drive_stub(platform, &path)));
    properties.push(("PSProvider", Value::from(FILE_SYSTEM_PROVIDER)));
    properties.push(("PSIsContainer", Value::Bool(is_directory)));
    if let Some(octal) = jstr(record, "mode") {
        properties.push(("UnixMode", Value::from(unix_mode_text(&kind, &octal))));
    }
    if let Some(owner) = jstr(record, "owner") {
        properties.push(("User", Value::from(owner)));
    }
    if let Some(group) = jstr(record, "group") {
        properties.push(("Group", Value::from(group)));
    }
    let names: &[&str] = if is_directory {
        &[
            "System.IO.DirectoryInfo",
            "System.IO.FileSystemInfo",
            "System.MarshalByRefObject",
            "System.Object",
        ]
    } else {
        &[
            "System.IO.FileInfo",
            "System.IO.FileSystemInfo",
            "System.MarshalByRefObject",
            "System.Object",
        ]
    };
    custom_typed(names, properties)
}

/// A `Process` from a `process` record.
#[must_use]
pub fn process_object(record: &serde_json::Value) -> Value {
    let name = jstr(record, "name").unwrap_or_default();
    let pid = ji64(record, "pid").unwrap_or(0);
    let memory = ji64(record, "memory").unwrap_or(0);
    let started = match when(jstr(record, "started")) {
        Some(date) => Value::DateTime(to_local(PsDateTime::new(date.ticks, DateTimeKind::Utc))),
        None => Value::Null,
    };
    let command = match record.get("command").and_then(|v| v.as_array()) {
        Some(parts) => {
            let words: Vec<String> = parts
                .iter()
                .filter_map(|part| part.as_str().map(str::to_owned))
                .collect();
            Value::from(words.join(" "))
        }
        None => Value::Null,
    };
    let state = jstr(record, "state").unwrap_or_default();
    custom_typed(
        &[
            "System.Diagnostics.Process",
            "System.ComponentModel.Component",
            "System.MarshalByRefObject",
            "System.Object",
        ],
        vec![
            ("Id", Value::Int32(i32::try_from(pid).unwrap_or(0))),
            ("ProcessName", Value::from(name.clone())),
            ("Name", Value::from(name)),
            ("Handles", Value::Int32(0)),
            ("CPU", Value::Null),
            ("PM", Value::Int64(memory)),
            ("NPM", Value::Int64(0)),
            ("VM", Value::Int64(0)),
            ("WS", Value::Int64(memory)),
            ("WorkingSet64", Value::Int64(memory)),
            ("SessionId", Value::Int32(0)),
            ("StartTime", started),
            (
                "Path",
                match jstr(record, "executable") {
                    Some(path) => Value::from(path),
                    None => Value::Null,
                },
            ),
            ("CommandLine", command),
            (
                "UserName",
                match jstr(record, "user") {
                    Some(user) => Value::from(user),
                    None => Value::Null,
                },
            ),
            (
                "ParentProcessId",
                Value::Int32(i32::try_from(ji64(record, "parent_pid").unwrap_or(0)).unwrap_or(0)),
            ),
            (
                "Threads",
                Value::Int32(i32::try_from(ji64(record, "threads").unwrap_or(0)).unwrap_or(0)),
            ),
            (
                "Responding",
                Value::Bool(state != "stopped" && state != "zombie"),
            ),
            ("MainWindowTitle", Value::from("")),
            ("HasExited", Value::Bool(state == "zombie")),
        ],
    )
}

/// The `ServiceControllerStatus` name of a Nurt service state.
#[must_use]
pub fn service_status(state: &str) -> &'static str {
    match state {
        "running" => "Running",
        "starting" => "StartPending",
        "stopping" => "StopPending",
        "paused" => "Paused",
        _ => "Stopped",
    }
}

/// The `ServiceStartMode` name of a Nurt start type.
#[must_use]
pub fn service_start_type(start: &str) -> &'static str {
    match start {
        "automatic" => "Automatic",
        "disabled" => "Disabled",
        _ => "Manual",
    }
}

/// A `ServiceController` from a `service` record.
#[must_use]
pub fn service_object(record: &serde_json::Value) -> Value {
    let name = jstr(record, "name").unwrap_or_default();
    let display = jstr(record, "display_name").unwrap_or_else(|| name.clone());
    let state = jstr(record, "state").unwrap_or_default();
    let start = jstr(record, "start_type").unwrap_or_default();
    let running = state == "running";
    custom_typed(
        &[
            "System.ServiceProcess.ServiceController",
            "System.ComponentModel.Component",
            "System.MarshalByRefObject",
            "System.Object",
        ],
        vec![
            ("Name", Value::from(name.clone())),
            ("RequiredServices", Value::array(Vec::new())),
            ("CanPauseAndContinue", Value::Bool(false)),
            ("CanShutdown", Value::Bool(false)),
            ("CanStop", Value::Bool(running)),
            ("DisplayName", Value::from(display)),
            ("DependentServices", Value::array(Vec::new())),
            ("MachineName", Value::from(".")),
            ("ServiceName", Value::from(name)),
            ("ServicesDependedOn", Value::array(Vec::new())),
            ("ServiceHandle", Value::Null),
            ("Status", Value::from(service_status(&state))),
            ("ServiceType", Value::from("Win32OwnProcess")),
            ("StartType", Value::from(service_start_type(&start))),
            (
                "Description",
                match jstr(record, "description") {
                    Some(text) => Value::from(text),
                    None => Value::Null,
                },
            ),
            (
                "ProcessId",
                match ji64(record, "pid") {
                    Some(pid) => Value::Int32(i32::try_from(pid).unwrap_or(0)),
                    None => Value::Null,
                },
            ),
            (
                "Manager",
                match jstr(record, "manager") {
                    Some(manager) => Value::from(manager),
                    None => Value::Null,
                },
            ),
        ],
    )
}

/// A `FileHashInfo` from the `hash` field (`sha256:ab12…`) of an `entry`
/// record.
#[must_use]
pub fn file_hash_object(platform: Platform, record: &serde_json::Value) -> Value {
    let hash = jstr(record, "hash").unwrap_or_default();
    let (algorithm, digest) = match hash.split_once(':') {
        Some((algorithm, digest)) => (algorithm.to_owned(), digest.to_owned()),
        None => (String::new(), hash.clone()),
    };
    let path = jstr(record, "path").unwrap_or_default();
    custom_typed(
        &[
            "Microsoft.PowerShell.Commands.FileHashInfo",
            "System.Object",
        ],
        vec![
            ("Algorithm", Value::from(algorithm.to_uppercase())),
            ("Hash", Value::from(digest.to_uppercase())),
            ("Path", Value::from(native_path(platform, &path))),
        ],
    )
}

/// One match of a regular expression in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchSpan {
    /// Offset of the match in the line, in characters.
    pub index: usize,
    /// Length of the match in characters.
    pub length: usize,
    /// The matched text.
    pub value: String,
    /// The capture groups from number 1; `None` for a group that did not
    /// take part in the match.
    pub groups: Vec<Option<String>>,
}

/// Builds the value of the match.
fn match_value(span: &MatchSpan) -> Value {
    let mut groups: Vec<Value> = Vec::new();
    groups.push(custom_typed(
        &[
            "System.Text.RegularExpressions.Group",
            "System.Text.RegularExpressions.Capture",
            "System.Object",
        ],
        vec![
            (
                "Index",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(span.index)),
            ),
            (
                "Length",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(span.length)),
            ),
            ("Value", Value::from(span.value.clone())),
            ("Success", Value::Bool(true)),
            ("Name", Value::from("0")),
        ],
    ));
    for (number, group) in span.groups.iter().enumerate() {
        let (text, success) = match group {
            Some(text) => (Value::from(text.clone()), true),
            None => (Value::from(""), false),
        };
        groups.push(custom_typed(
            &[
                "System.Text.RegularExpressions.Group",
                "System.Text.RegularExpressions.Capture",
                "System.Object",
            ],
            vec![
                ("Value", text),
                ("Success", Value::Bool(success)),
                ("Name", Value::from((number + 1).to_string())),
            ],
        ));
    }
    custom_typed(
        &[
            "System.Text.RegularExpressions.Match",
            "System.Text.RegularExpressions.Group",
            "System.Text.RegularExpressions.Capture",
            "System.Object",
        ],
        vec![
            ("Groups", Value::array(groups)),
            ("Success", Value::Bool(true)),
            ("Name", Value::from("0")),
            (
                "Index",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(span.index)),
            ),
            (
                "Length",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(span.length)),
            ),
            ("Value", Value::from(span.value.clone())),
        ],
    )
}

/// A `MatchInfo`. `path` is `None` for a line of the pipeline
/// (`Filename` is then `InputStream`).
#[must_use]
#[allow(
    clippy::too_many_arguments,
    reason = "the call passes every part of the request as its own argument"
)]
/// Builds the object of the match information.
pub fn match_info_object(
    path: Option<&str>,
    line_number: i64,
    line: &str,
    pattern: &str,
    ignore_case: bool,
    matches: &[MatchSpan],
    pre_context: &[String],
    post_context: &[String],
) -> Value {
    let (filename, path_value) = match path {
        Some(path) => (leaf_of(path), Value::from(path)),
        None => ("InputStream".to_owned(), Value::from("InputStream")),
    };
    let context = if pre_context.is_empty() && post_context.is_empty() {
        Value::Null
    } else {
        custom_typed(
            &[
                "Microsoft.PowerShell.Commands.MatchInfoContext",
                "System.Object",
            ],
            vec![
                (
                    "PreContext",
                    Value::array(pre_context.iter().map(|l| Value::from(l.clone())).collect()),
                ),
                (
                    "PostContext",
                    Value::array(
                        post_context
                            .iter()
                            .map(|l| Value::from(l.clone()))
                            .collect(),
                    ),
                ),
                ("DisplayPreContext", Value::array(Vec::new())),
                ("DisplayPostContext", Value::array(Vec::new())),
            ],
        )
    };
    custom_typed(
        &["Microsoft.PowerShell.Commands.MatchInfo", "System.Object"],
        vec![
            ("IgnoreCase", Value::Bool(ignore_case)),
            (
                "LineNumber",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(line_number)),
            ),
            ("Line", Value::from(line)),
            ("Filename", Value::from(filename)),
            ("Path", path_value),
            ("Pattern", Value::from(pattern)),
            ("Context", context),
            (
                "Matches",
                Value::array(matches.iter().map(match_value).collect()),
            ),
        ],
    )
}

/// A `GenericMeasureInfo` of `Measure-Object`.
#[must_use]
pub fn measure_info_object(
    count: i32,
    average: Option<f64>,
    sum: Option<f64>,
    maximum: Option<f64>,
    minimum: Option<f64>,
    standard_deviation: Option<f64>,
    property: Option<&str>,
) -> Value {
    let number = |value: Option<f64>| match value {
        Some(v) => Value::Double(v),
        None => Value::Null,
    };
    custom_typed(
        &[
            "Microsoft.PowerShell.Commands.GenericMeasureInfo",
            "Microsoft.PowerShell.Commands.MeasureInfo",
            "System.Object",
        ],
        vec![
            ("Count", Value::Int32(count)),
            ("Average", number(average)),
            ("Sum", number(sum)),
            ("Maximum", number(maximum)),
            ("Minimum", number(minimum)),
            ("StandardDeviation", number(standard_deviation)),
            (
                "Property",
                match property {
                    Some(name) => Value::from(name),
                    None => Value::Null,
                },
            ),
        ],
    )
}

/// A `TextMeasureInfo` of `Measure-Object -Line -Word -Character`.
#[must_use]
pub fn text_measure_object(
    lines: Option<i32>,
    words: Option<i32>,
    characters: Option<i32>,
    property: Option<&str>,
) -> Value {
    let number = |value: Option<i32>| match value {
        Some(v) => Value::Int32(v),
        None => Value::Null,
    };
    custom_typed(
        &[
            "Microsoft.PowerShell.Commands.TextMeasureInfo",
            "Microsoft.PowerShell.Commands.MeasureInfo",
            "System.Object",
        ],
        vec![
            ("Lines", number(lines)),
            ("Words", number(words)),
            ("Characters", number(characters)),
            (
                "Property",
                match property {
                    Some(name) => Value::from(name),
                    None => Value::Null,
                },
            ),
        ],
    )
}

/// A `GroupInfo` of `Group-Object`.
#[must_use]
pub fn group_info_object(name: &str, group: Vec<Value>, values: Vec<Value>) -> Value {
    custom_typed(
        &["Microsoft.PowerShell.Commands.GroupInfo", "System.Object"],
        vec![
            (
                "Count",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(group.len())),
            ),
            ("Name", Value::from(name)),
            ("Group", Value::array(group)),
            ("Values", Value::array(values)),
        ],
    )
}

/// A `GroupInfoNoElement` of `Group-Object -NoElement`.
#[must_use]
pub fn group_info_no_element(name: &str, count: usize, values: Vec<Value>) -> Value {
    custom_typed(
        &[
            "Microsoft.PowerShell.Commands.GroupInfoNoElement",
            "Microsoft.PowerShell.Commands.GroupInfo",
            "System.Object",
        ],
        vec![
            (
                "Count",
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(count)),
            ),
            ("Name", Value::from(name)),
            ("Values", Value::array(values)),
        ],
    )
}

/// A `TimeSpan` of whole seconds, for uptimes.
#[must_use]
pub fn seconds_span(seconds: f64) -> Value {
    Value::TimeSpan(PsTimeSpan::from_ticks(num_traits::AsPrimitive::<i64>::as_(
        seconds * 10_000_000.0,
    )))
}

/// The values of a JSON array as texts.
#[must_use]
pub fn json_texts(value: Option<&serde_json::Value>) -> Vec<String> {
    match value.and_then(|v| v.as_array()) {
        Some(items) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        None => Vec::new(),
    }
}

/// The elements of a value as a list; kept for conversions of arrays that
/// the cmdlets build.
#[must_use]
pub fn elements(value: &Value) -> Vec<Value> {
    items_of(value)
}

#[cfg(test)]
mod tests {
    use nurt_ps_runtime::Platform;

    use super::{
        attributes_text, leaf_of, mode_text, native_path, parent_of, path_root, service_start_type,
        service_status, unix_mode_text,
    };

    /// Covers the case: modes of items.
    #[test]
    fn modes_of_items() {
        assert_eq!(mode_text("file", false, false), "-a---");
        assert_eq!(mode_text("directory", false, false), "d----");
        assert_eq!(mode_text("file", true, true), "-arh-");
        assert_eq!(
            attributes_text("directory", false, true),
            "Hidden, Directory"
        );
        assert_eq!(
            attributes_text("link", false, false),
            "Archive, ReparsePoint"
        );
    }

    /// Covers the case: unix modes.
    #[test]
    fn unix_modes() {
        assert_eq!(unix_mode_text("file", "0644"), "-rw-r--r--");
        assert_eq!(unix_mode_text("directory", "0755"), "drwxr-xr-x");
        assert_eq!(unix_mode_text("file", "4755"), "-rwsr-xr-x");
        assert_eq!(unix_mode_text("directory", "1777"), "drwxrwxrwt");
        assert_eq!(unix_mode_text("file", "0000"), "----------");
    }

    /// Covers the case: path pieces.
    #[test]
    fn path_pieces() {
        assert_eq!(parent_of("/tmp/a"), Some("/tmp".to_owned()));
        assert_eq!(parent_of("/tmp"), Some("/".to_owned()));
        assert_eq!(parent_of("/"), None);
        assert_eq!(leaf_of("/tmp/a/"), "a");
        assert_eq!(path_root("C:\\x"), "C:\\");
        assert_eq!(path_root("/x"), "/");
        assert_eq!(path_root("x"), "");
        assert_eq!(native_path(Platform::Windows, "C:/a/b"), "C:\\a\\b");
        assert_eq!(native_path(Platform::Linux, "/a/b"), "/a/b");
    }

    /// Covers the case: service names.
    #[test]
    fn service_names() {
        assert_eq!(service_status("running"), "Running");
        assert_eq!(service_status("failed"), "Stopped");
        assert_eq!(service_start_type("automatic"), "Automatic");
        assert_eq!(service_start_type("static"), "Manual");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
