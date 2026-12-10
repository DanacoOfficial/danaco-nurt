// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::files
// Responsibility:   System.IO.File, Directory, FileInfo, DirectoryInfo and DriveInfo.
// Dependencies:     nurt-ps-runtime, sysinfo
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File system types.
//!
//! Reads go directly to `std::fs`. Changes go through
//! [`CallContext::system`] as programs of the Nurt command language, so the
//! operation log can undo them; without a gateway they use `std::fs`.
//! Relative paths are resolved against `[Environment]::CurrentDirectory`
//! ([`CallContext::process_directory`]), as .NET does.
//!
//! Binary content that is not valid UTF-8 is written with `std::fs`,
//! because the `write` command of the engine takes text.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::gateway::{GatewayOptions, nurt_string};
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{
    DateTimeKind, PsDateTime, TICKS_PER_SECOND, UNIX_EPOCH_TICKS, Value, arg,
};

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::datefmt::{MAX_TICKS, utc_to_local};
use crate::enums::{FILE_ACCESS, FILE_MODE, SEARCH_OPTION};
use crate::io::{decode_file, open_file_stream, stream_reader};
use crate::path::{Rules, combine2, directory_name, extension, file_name, full_path};
use crate::sys::newline;
use crate::text::{EncData, encoding_arg};
use crate::util::{
    arg_null, enum_arg, enum_value, io_error, no_overload, string_array, text_arg, to_bool,
    to_bytes, typed_array, value_list,
};

const FILETIME_EPOCH_TICKS: i64 = 504_911_232_000_000_000;

/// Reads a whole file.
pub(crate) fn read_file_bytes(path: &Path) -> Result<Vec<u8>, RuntimeError> {
    let shown = path.to_string_lossy().into_owned();
    if path.is_dir() {
        return Err(RuntimeError::new(
            "System.UnauthorizedAccessException",
            format!("Access to the path '{shown}' is denied."),
        ));
    }
    fs::read(path).map_err(|e| io_error(&e, &shown, false))
}

/// Runs the program through the gateway and returns whether it succeeded.
fn gateway_run(cx: &mut dyn CallContext, program: &str) -> Result<bool, RuntimeError> {
    match cx.system() {
        Some(gateway) => {
            let options = GatewayOptions {
                preview: false,
                base: Some(cx.process_directory()),
                environment: cx.environment(),
            };
            gateway.run_program(program, &options)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Checks that the parent directory of the path exists.
fn require_parent(path: &Path) -> Result<(), RuntimeError> {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() && !parent.is_dir() => {
            Err(RuntimeError::new(
                "System.IO.DirectoryNotFoundException",
                format!(
                    "Could not find a part of the path '{}'.",
                    path.to_string_lossy()
                ),
            ))
        }
        _ => Ok(()),
    }
}

/// Writes `bytes` to `path`: replaces the content, or appends.
pub(crate) fn write_file(
    cx: &mut dyn CallContext,
    path: &Path,
    bytes: &[u8],
    append: bool,
) -> Result<(), RuntimeError> {
    let shown = path.to_string_lossy().into_owned();
    if path.is_dir() {
        return Err(RuntimeError::new(
            "System.UnauthorizedAccessException",
            format!("Access to the path '{shown}' is denied."),
        ));
    }
    require_parent(path)?;
    if let Ok(text) = std::str::from_utf8(bytes) {
        let mode = if append { "append" } else { "overwrite" };
        let program = format!(
            "write {} {} mode: {mode} line_ending: keep encoding: \"utf-8\"",
            nurt_string(&shown),
            nurt_string(text)
        );
        if gateway_run(cx, &program)? {
            return Ok(());
        }
    }
    let result = if append {
        use std::io::Write as _;
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .and_then(|mut f| f.write_all(bytes))
    } else {
        fs::write(path, bytes)
    };
    result.map_err(|e| io_error(&e, &shown, false))
}

/// Copies the entry to the destination.
fn copy_entry(
    cx: &mut dyn CallContext,
    from: &Path,
    to: &Path,
    overwrite: bool,
) -> Result<(), RuntimeError> {
    let (f, t) = (
        from.to_string_lossy().into_owned(),
        to.to_string_lossy().into_owned(),
    );
    let conflict = if overwrite { "overwrite" } else { "error" };
    let program = format!(
        "copy {} {} on_conflict: {conflict}",
        nurt_string(&f),
        nurt_string(&t)
    );
    if gateway_run(cx, &program)? {
        return Ok(());
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| io_error(&e, &t, false))
}

/// Moves the entry to the destination.
fn move_entry(
    cx: &mut dyn CallContext,
    from: &Path,
    to: &Path,
    overwrite: bool,
) -> Result<(), RuntimeError> {
    let (f, t) = (
        from.to_string_lossy().into_owned(),
        to.to_string_lossy().into_owned(),
    );
    let conflict = if overwrite { "overwrite" } else { "error" };
    let program = format!(
        "move {} {} on_conflict: {conflict}",
        nurt_string(&f),
        nurt_string(&t)
    );
    if gateway_run(cx, &program)? {
        return Ok(());
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        return Err(RuntimeError::new(
            "System.IO.IOException",
            format!("Cannot move '{f}' to '{t}'."),
        ));
    }
    fs::copy(from, to).map_err(|e| io_error(&e, &t, false))?;
    fs::remove_file(from).map_err(|e| io_error(&e, &f, false))
}

/// Removes the entry at the path.
fn remove_entry(cx: &mut dyn CallContext, path: &Path) -> Result<(), RuntimeError> {
    let shown = path.to_string_lossy().into_owned();
    let program = format!("remove {} on_missing: skip", nurt_string(&shown));
    if gateway_run(cx, &program)? {
        return Ok(());
    }
    let result = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        match fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    };
    result.map_err(|e| io_error(&e, &shown, false))
}

/// Creates the directory at the path.
fn create_directory(cx: &mut dyn CallContext, path: &Path) -> Result<(), RuntimeError> {
    let shown = path.to_string_lossy().into_owned();
    if path.is_file() {
        return Err(RuntimeError::new(
            "System.IO.IOException",
            format!(
                "Cannot create '{shown}' because a file or directory with the same name already exists."
            ),
        ));
    }
    let program = format!(
        "create {} type: directory parents: true on_exists: skip",
        nurt_string(&shown)
    );
    if gateway_run(cx, &program)? {
        return Ok(());
    }
    fs::create_dir_all(path).map_err(|e| io_error(&e, &shown, true))
}

/// Converts the system time into ticks.
fn ticks_of(time: std::time::SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => {
            UNIX_EPOCH_TICKS
                + num_traits::AsPrimitive::<i64>::as_(d.as_secs()) * TICKS_PER_SECOND
                + i64::from(d.subsec_nanos() / 100)
        }
        Err(e) => {
            let d = e.duration();
            UNIX_EPOCH_TICKS - num_traits::AsPrimitive::<i64>::as_(d.as_secs()) * TICKS_PER_SECOND
        }
    }
}

#[derive(Clone, Copy)]
enum Which {
    Created,
    Written,
    Accessed,
}

/// Returns the time of the path selected by the kind as a value.
fn time_value(path: &Path, which: Which, utc: bool) -> Value {
    let ticks = fs::metadata(path)
        .ok()
        .and_then(|m| match which {
            Which::Created => m.created().or_else(|_| m.modified()).ok(),
            Which::Written => m.modified().ok(),
            Which::Accessed => m.accessed().ok(),
        })
        .map_or(FILETIME_EPOCH_TICKS, ticks_of)
        .clamp(0, MAX_TICKS);
    if utc {
        Value::DateTime(PsDateTime::new(ticks, DateTimeKind::Utc))
    } else {
        Value::DateTime(PsDateTime::new(
            utc_to_local(ticks).clamp(0, MAX_TICKS),
            DateTimeKind::Local,
        ))
    }
}

/// Returns the attributes of the path as a number, or minus one when it is unavailable.
fn attributes_of(path: &Path) -> i128 {
    let Ok(meta) = fs::metadata(path) else {
        return -1;
    };
    let mut flags: i128 = if meta.is_dir() { 16 } else { 128 };
    if meta.permissions().readonly() {
        flags |= 1;
        flags &= !128;
    }
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.') && n != "." && n != "..")
    {
        flags |= 2;
        flags &= !128;
    }
    flags
}

/// Returns whether the name matches the glob pattern.
fn glob_match(pattern: &[char], name: &[char], fold: bool) -> bool {
    let eq = |a: char, b: char| {
        if fold {
            a.to_lowercase().eq(b.to_lowercase())
        } else {
            a == b
        }
    };
    let (mut p, mut n) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    while let Some(&current) = name.get(n) {
        let wanted = pattern.get(p).copied();
        if wanted.is_some_and(|w| w == '?' || (w != '*' && eq(w, current))) {
            p += 1;
            n += 1;
        } else if wanted == Some('*') {
            star = p;
            mark = n;
            p += 1;
        } else if star != usize::MAX {
            p = star + 1;
            mark += 1;
            n = mark;
        } else {
            return false;
        }
    }
    while pattern.get(p) == Some(&'*') {
        p += 1;
    }
    p == pattern.len()
}

/// Whether a file name matches a .NET search pattern.
pub(crate) fn pattern_matches(pattern: &str, name: &str, windows: bool) -> bool {
    if pattern.is_empty() || pattern == "*" || pattern == "*.*" {
        return true;
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    glob_match(&p, &n, windows)
}

struct Entry {
    path: PathBuf,
    relative: String,
    is_dir: bool,
}

/// Collects the entries below the root that match the pattern.
fn collect(
    root: &Path,
    prefix: &str,
    pattern: &str,
    recursive: bool,
    windows: bool,
    out: &mut Vec<Entry>,
) -> Result<(), RuntimeError> {
    let shown = root.to_string_lossy().into_owned();
    let mut names: Vec<(String, PathBuf, bool)> = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| io_error(&e, &shown, true))? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let is_dir = fs::metadata(&path).map(|m| m.is_dir()).unwrap_or(false);
        names.push((name, path, is_dir));
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path, is_dir) in names {
        let relative = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if pattern_matches(pattern, &name, windows) {
            out.push(Entry {
                path: path.clone(),
                relative: relative.clone(),
                is_dir,
            });
        }
        if recursive
            && is_dir
            && !fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink())
        {
            collect(&path, &relative, pattern, recursive, windows, out)?;
        }
    }
    Ok(())
}

/// Lists the entries of the path with the arguments of the call.
fn list_entries(
    cx: &mut dyn CallContext,
    original: &str,
    args: &[Value],
) -> Result<Vec<Entry>, RuntimeError> {
    let root = crate::util::fs_path(cx, original);
    if !root.is_dir() {
        return Err(io_error(
            &std::io::Error::from(std::io::ErrorKind::NotFound),
            &root.to_string_lossy(),
            true,
        ));
    }
    let mut pattern = String::from("*");
    let mut recursive = false;
    for arg in args {
        match arg {
            Value::String(text) if enum_arg(arg, SEARCH_OPTION).is_none() => {
                pattern = text.to_string()
            }
            Value::String(_) | Value::Enum(_) => {
                recursive = enum_arg(arg, SEARCH_OPTION) == Some(1)
            }
            other => {
                if crate::util::plain_i128(other) == Some(1) {
                    recursive = true;
                }
            }
        }
    }
    let rules = Rules::of(cx);
    let mut out = Vec::new();
    collect(&root, "", &pattern, recursive, rules.windows, &mut out)?;
    Ok(out)
}

/// Returns the path to display for the relative path.
fn display_path(rules: Rules, original: &str, relative: &str) -> String {
    let sep = rules.sep().to_string();
    combine2(rules, original, &relative.replace('/', &sep))
}

/// Returns the text of the path value for the parameter.
fn path_text(cx: &mut dyn CallContext, value: &Value, param: &str) -> Result<String, RuntimeError> {
    if value.is_null() {
        return Err(arg_null(param));
    }
    let text = text_arg(cx, value);
    if text.is_empty() {
        return Err(RuntimeError::argument(format!(
            "The value cannot be an empty string. (Parameter '{param}')"
        )));
    }
    Ok(text)
}

/// Returns the encoding given by the value, or the default encoding.
fn encoding_or_default(
    cx: &mut dyn CallContext,
    value: Option<&Value>,
) -> Result<EncData, RuntimeError> {
    match value {
        Some(v) if !v.is_null() => encoding_arg(cx, v),
        _ => Ok(EncData {
            bom: false,
            ..EncData::UTF8
        }),
    }
}

/// Splits the text into lines.
fn split_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut current));
                any = false;
            }
            '\n' => {
                lines.push(std::mem::take(&mut current));
                any = false;
            }
            other => current.push(other),
        }
    }
    if any {
        lines.push(current);
    }
    lines
}

/// Encodes the text into bytes, optionally with the byte order mark.
fn text_bytes(enc: &EncData, text: &str, include_bom: bool) -> Vec<u8> {
    let mut bytes = if include_bom {
        enc.preamble()
    } else {
        Vec::new()
    };
    bytes.extend(enc.encode(text));
    bytes
}

/// Returns the lines of the value joined into text.
fn lines_text(cx: &mut dyn CallContext, value: &Value) -> String {
    let nl = newline(cx);
    let items = value_list(cx, value);
    let mut out = String::new();
    for item in &items {
        out.push_str(&text_arg(cx, item));
        out.push_str(nl);
    }
    out
}

/// Builds the directory information value for the path.
fn dir_info(path_text: &str) -> ValueResult {
    make(
        "System.IO.DirectoryInfo",
        InfoData {
            original: path_text.to_owned(),
            dir: true,
        },
    )
}

/// Builds the file information value for the path.
fn file_info(path_text: &str) -> ValueResult {
    make(
        "System.IO.FileInfo",
        InfoData {
            original: path_text.to_owned(),
            dir: false,
        },
    )
}

/// `System.IO.File`.
pub(crate) struct FileModule;

impl Module for FileModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if args.is_empty() {
            return Ok(None);
        }
        let known = matches!(
            name,
            "exists"
                | "readalltext"
                | "readalllines"
                | "readallbytes"
                | "readlines"
                | "writealltext"
                | "writealllines"
                | "writeallbytes"
                | "appendalltext"
                | "appendalllines"
                | "copy"
                | "move"
                | "delete"
                | "create"
                | "open"
                | "openread"
                | "openwrite"
                | "opentext"
                | "createtext"
                | "appendtext"
                | "getlastwritetime"
                | "getlastwritetimeutc"
                | "getcreationtime"
                | "getcreationtimeutc"
                | "getlastaccesstime"
                | "getlastaccesstimeutc"
                | "getattributes"
                | "setlastwritetime"
                | "setattributes"
                | "getunixfilemode"
                | "readallbytesasync"
                | "readalltextasync"
        );
        if !known {
            return Ok(None);
        }
        let rules = Rules::of(cx);
        if name == "exists" {
            if arg(args, 0).is_null() {
                return Ok(Some(Value::Bool(false)));
            }
            let text = text_arg(cx, &arg(args, 0));
            if text.is_empty() {
                return Ok(Some(Value::Bool(false)));
            }
            let path = crate::util::fs_path(cx, &text);
            return Ok(Some(Value::Bool(path.is_file())));
        }
        let text = path_text(cx, &arg(args, 0), "path")?;
        let path = crate::util::fs_path(cx, &text);
        let full = PathBuf::from(full_path(
            rules,
            &path.to_string_lossy(),
            &cx.process_directory().to_string_lossy(),
        ));
        match (name, args.len()) {
            ("readalltext" | "readalltextasync", 1 | 2) => {
                let enc = encoding_or_default(cx, args.get(1))?;
                let bytes = read_file_bytes(&full)?;
                Ok(Some(Value::string(decode_file(&bytes, enc))))
            }
            ("readalllines" | "readlines", 1 | 2) => {
                let enc = encoding_or_default(cx, args.get(1))?;
                let bytes = read_file_bytes(&full)?;
                Ok(Some(string_array(
                    cx,
                    &split_lines(&decode_file(&bytes, enc)),
                )))
            }
            ("readallbytes" | "readallbytesasync", 1) => {
                let bytes = read_file_bytes(&full)?;
                Ok(Some(crate::util::byte_array(cx, &bytes)))
            }
            ("writealltext", 2 | 3) => {
                let enc = encoding_or_default(cx, args.get(2))?;
                let text = text_arg(cx, &arg(args, 1));
                write_file(cx, &full, &text_bytes(&enc, &text, true), false)?;
                Ok(Some(Value::AutomationNull))
            }
            ("writealllines", 2 | 3) => {
                let enc = encoding_or_default(cx, args.get(2))?;
                let text = lines_text(cx, &arg(args, 1));
                write_file(cx, &full, &text_bytes(&enc, &text, true), false)?;
                Ok(Some(Value::AutomationNull))
            }
            ("writeallbytes", 2) => {
                let bytes = to_bytes(cx, &arg(args, 1))?;
                write_file(cx, &full, &bytes, false)?;
                Ok(Some(Value::AutomationNull))
            }
            ("appendalltext", 2 | 3) => {
                let enc = encoding_or_default(cx, args.get(2))?;
                let text = text_arg(cx, &arg(args, 1));
                let fresh = fs::metadata(&full).map_or(true, |m| m.len() == 0);
                write_file(cx, &full, &text_bytes(&enc, &text, fresh), true)?;
                Ok(Some(Value::AutomationNull))
            }
            ("appendalllines", 2 | 3) => {
                let enc = encoding_or_default(cx, args.get(2))?;
                let text = lines_text(cx, &arg(args, 1));
                let fresh = fs::metadata(&full).map_or(true, |m| m.len() == 0);
                write_file(cx, &full, &text_bytes(&enc, &text, fresh), true)?;
                Ok(Some(Value::AutomationNull))
            }
            ("copy" | "move", 2 | 3) => {
                let target_text = path_text(cx, &arg(args, 1), "destFileName")?;
                let target = crate::util::fs_path(cx, &target_text);
                let overwrite = args.get(2).is_some_and(|v| to_bool(cx, v));
                if !full.is_file() {
                    return Err(io_error(
                        &std::io::Error::from(std::io::ErrorKind::NotFound),
                        &full.to_string_lossy(),
                        false,
                    ));
                }
                require_parent(&target)?;
                if target.is_dir() {
                    return Err(RuntimeError::new(
                        "System.UnauthorizedAccessException",
                        format!(
                            "Access to the path '{}' is denied.",
                            target.to_string_lossy()
                        ),
                    ));
                }
                if target.exists() && !overwrite {
                    return Err(RuntimeError::new(
                        "System.IO.IOException",
                        format!("The file '{}' already exists.", target.to_string_lossy()),
                    ));
                }
                if name == "copy" {
                    copy_entry(cx, &full, &target, overwrite)?;
                } else {
                    move_entry(cx, &full, &target, overwrite)?;
                }
                Ok(Some(Value::AutomationNull))
            }
            ("delete", 1) => {
                require_parent(&full)?;
                if full.is_dir() {
                    return Err(RuntimeError::new(
                        "System.UnauthorizedAccessException",
                        format!("Access to the path '{}' is denied.", full.to_string_lossy()),
                    ));
                }
                if full.exists() {
                    remove_entry(cx, &full)?;
                }
                Ok(Some(Value::AutomationNull))
            }
            ("create", 1..=4) => Ok(Some(open_file_stream(cx, &text, 2, 3)?)),
            ("openread", 1) => Ok(Some(open_file_stream(cx, &text, 3, 1)?)),
            ("openwrite", 1) => Ok(Some(open_file_stream(cx, &text, 4, 2)?)),
            ("open", 2..=4) => {
                let mode = enum_arg(&arg(args, 1), FILE_MODE)
                    .ok_or_else(|| crate::util::arg_range("mode"))?;
                let access = match args.get(2) {
                    Some(a) => {
                        enum_arg(a, FILE_ACCESS).ok_or_else(|| crate::util::arg_range("access"))?
                    }
                    None => {
                        if mode == 6 {
                            2
                        } else {
                            3
                        }
                    }
                };
                Ok(Some(open_file_stream(cx, &text, mode, access)?))
            }
            ("opentext", 1) => Ok(Some(stream_reader(cx, &[arg(args, 0)])?)),
            ("createtext", 1) => {
                let ty = crate::base::resolve_bt("System.IO.StreamWriter", &[])
                    .ok_or_else(|| RuntimeError::dotnet_unavailable("System.IO.StreamWriter"))?;
                ty.entry
                    .module
                    .construct(&ty, &[arg(args, 0)], cx)
                    .map(Some)
            }
            ("appendtext", 1) => {
                let ty = crate::base::resolve_bt("System.IO.StreamWriter", &[])
                    .ok_or_else(|| RuntimeError::dotnet_unavailable("System.IO.StreamWriter"))?;
                ty.entry
                    .module
                    .construct(&ty, &[arg(args, 0), Value::Bool(true)], cx)
                    .map(Some)
            }
            ("getlastwritetime", 1) => Ok(Some(time_value(&full, Which::Written, false))),
            ("getlastwritetimeutc", 1) => Ok(Some(time_value(&full, Which::Written, true))),
            ("getcreationtime", 1) => Ok(Some(time_value(&full, Which::Created, false))),
            ("getcreationtimeutc", 1) => Ok(Some(time_value(&full, Which::Created, true))),
            ("getlastaccesstime", 1) => Ok(Some(time_value(&full, Which::Accessed, false))),
            ("getlastaccesstimeutc", 1) => Ok(Some(time_value(&full, Which::Accessed, true))),
            ("getattributes", 1) => {
                let flags = attributes_of(&full);
                if flags < 0 {
                    return Err(io_error(
                        &std::io::Error::from(std::io::ErrorKind::NotFound),
                        &full.to_string_lossy(),
                        false,
                    ));
                }
                Ok(Some(enum_value("System.IO.FileAttributes", flags)))
            }
            ("setlastwritetime" | "setattributes", 2) => Err(RuntimeError::new(
                "System.NotSupportedException",
                "Changing timestamps and attributes is not supported in Danaco Nurt; use Set-ItemProperty.",
            )),
            _ => Err(no_overload(name, args.len())),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "AppendAllLines",
                    "void AppendAllLines(string path, System.Collections.Generic.IEnumerable[string] contents)",
                ),
                (
                    "AppendAllText",
                    "void AppendAllText(string path, string contents), void AppendAllText(string path, string contents, System.Text.Encoding encoding)",
                ),
                (
                    "AppendText",
                    "System.IO.StreamWriter AppendText(string path)",
                ),
                (
                    "Copy",
                    "void Copy(string sourceFileName, string destFileName), void Copy(string sourceFileName, string destFileName, bool overwrite)",
                ),
                ("Create", "System.IO.FileStream Create(string path)"),
                (
                    "CreateText",
                    "System.IO.StreamWriter CreateText(string path)",
                ),
                ("Delete", "void Delete(string path)"),
                ("Exists", "bool Exists(string path)"),
                (
                    "GetAttributes",
                    "System.IO.FileAttributes GetAttributes(string path)",
                ),
                ("GetCreationTime", "datetime GetCreationTime(string path)"),
                (
                    "GetCreationTimeUtc",
                    "datetime GetCreationTimeUtc(string path)",
                ),
                (
                    "GetLastAccessTime",
                    "datetime GetLastAccessTime(string path)",
                ),
                (
                    "GetLastAccessTimeUtc",
                    "datetime GetLastAccessTimeUtc(string path)",
                ),
                ("GetLastWriteTime", "datetime GetLastWriteTime(string path)"),
                (
                    "GetLastWriteTimeUtc",
                    "datetime GetLastWriteTimeUtc(string path)",
                ),
                (
                    "Move",
                    "void Move(string sourceFileName, string destFileName), void Move(string sourceFileName, string destFileName, bool overwrite)",
                ),
                (
                    "Open",
                    "System.IO.FileStream Open(string path, System.IO.FileMode mode), System.IO.FileStream Open(string path, System.IO.FileMode mode, System.IO.FileAccess access)",
                ),
                ("OpenRead", "System.IO.FileStream OpenRead(string path)"),
                ("OpenText", "System.IO.StreamReader OpenText(string path)"),
                ("OpenWrite", "System.IO.FileStream OpenWrite(string path)"),
                ("ReadAllBytes", "byte[] ReadAllBytes(string path)"),
                (
                    "ReadAllLines",
                    "string[] ReadAllLines(string path), string[] ReadAllLines(string path, System.Text.Encoding encoding)",
                ),
                (
                    "ReadAllText",
                    "string ReadAllText(string path), string ReadAllText(string path, System.Text.Encoding encoding)",
                ),
                (
                    "ReadLines",
                    "System.Collections.Generic.IEnumerable[string] ReadLines(string path)",
                ),
                (
                    "WriteAllBytes",
                    "void WriteAllBytes(string path, byte[] bytes)",
                ),
                (
                    "WriteAllLines",
                    "void WriteAllLines(string path, string[] contents), void WriteAllLines(string path, string[] contents, System.Text.Encoding encoding)",
                ),
                (
                    "WriteAllText",
                    "void WriteAllText(string path, string contents), void WriteAllText(string path, string contents, System.Text.Encoding encoding)",
                ),
            ],
            true,
        )
    }
}

/// `System.IO.Directory`.
pub(crate) struct DirectoryModule;

impl Module for DirectoryModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let rules = Rules::of(cx);
        match (name, args.len()) {
            ("getcurrentdirectory", 0) => Ok(Some(Value::string(
                cx.process_directory().to_string_lossy().into_owned(),
            ))),
            ("setcurrentdirectory", 1) => Err(RuntimeError::new(
                "System.NotSupportedException",
                "Setting the current directory is not supported in Danaco Nurt; use Set-Location.",
            )),
            ("getlogicaldrives", 0) => {
                let drives = crate::sys::logical_drives(cx);
                Ok(Some(string_array(cx, &drives)))
            }
            (
                "exists"
                | "createdirectory"
                | "delete"
                | "getfiles"
                | "getdirectories"
                | "getfilesystementries"
                | "enumeratefiles"
                | "enumeratedirectories"
                | "enumeratefilesystementries"
                | "getparent"
                | "move"
                | "getlastwritetime"
                | "getlastwritetimeutc"
                | "getcreationtime"
                | "getcreationtimeutc"
                | "getlastaccesstime"
                | "getlastaccesstimeutc"
                | "getdirectoryroot",
                n,
            ) if n >= 1 => {
                if name == "exists" {
                    if arg(args, 0).is_null() {
                        return Ok(Some(Value::Bool(false)));
                    }
                    let text = text_arg(cx, &arg(args, 0));
                    if text.is_empty() {
                        return Ok(Some(Value::Bool(false)));
                    }
                    return Ok(Some(Value::Bool(crate::util::fs_path(cx, &text).is_dir())));
                }
                let text = path_text(cx, &arg(args, 0), "path")?;
                let path = crate::util::fs_path(cx, &text);
                let full = PathBuf::from(full_path(
                    rules,
                    &path.to_string_lossy(),
                    &cx.process_directory().to_string_lossy(),
                ));
                match name {
                    "createdirectory" => {
                        create_directory(cx, &full)?;
                        Ok(Some(dir_info(&text)?))
                    }
                    "delete" => {
                        let recursive = args.get(1).is_some_and(|v| to_bool(cx, v));
                        if !full.is_dir() {
                            return Err(io_error(
                                &std::io::Error::from(std::io::ErrorKind::NotFound),
                                &full.to_string_lossy(),
                                true,
                            ));
                        }
                        if !recursive && fs::read_dir(&full).is_ok_and(|mut d| d.next().is_some()) {
                            return Err(RuntimeError::new(
                                "System.IO.IOException",
                                format!("Directory not empty : '{}'", full.to_string_lossy()),
                            ));
                        }
                        remove_entry(cx, &full)?;
                        Ok(Some(Value::AutomationNull))
                    }
                    "getfiles"
                    | "getdirectories"
                    | "getfilesystementries"
                    | "enumeratefiles"
                    | "enumeratedirectories"
                    | "enumeratefilesystementries" => {
                        let entries = list_entries(cx, &text, args.get(1..).unwrap_or_default())?;
                        let want_files = name.ends_with("files") || name.ends_with("entries");
                        let want_dirs = name.ends_with("directories") || name.ends_with("entries");
                        let items: Vec<String> = entries
                            .iter()
                            .filter(|e| if e.is_dir { want_dirs } else { want_files })
                            .map(|e| display_path(rules, &text, &e.relative))
                            .collect();
                        Ok(Some(string_array(cx, &items)))
                    }
                    "getparent" => match directory_name(rules, &full.to_string_lossy()) {
                        Some(parent) => Ok(Some(dir_info(&parent)?)),
                        None => Ok(Some(Value::Null)),
                    },
                    "move" => {
                        let target_text = path_text(cx, &arg(args, 1), "destDirName")?;
                        let target = crate::util::fs_path(cx, &target_text);
                        if !full.is_dir() {
                            return Err(io_error(
                                &std::io::Error::from(std::io::ErrorKind::NotFound),
                                &full.to_string_lossy(),
                                true,
                            ));
                        }
                        if target.exists() {
                            return Err(RuntimeError::new(
                                "System.IO.IOException",
                                format!(
                                    "Cannot create '{}' because a file or directory with the same name already exists.",
                                    target.to_string_lossy()
                                ),
                            ));
                        }
                        move_entry(cx, &full, &target, false)?;
                        Ok(Some(Value::AutomationNull))
                    }
                    "getdirectoryroot" => {
                        let root = crate::util::fs_path(cx, &text);
                        let text = root.to_string_lossy().into_owned();
                        let len = if rules.windows {
                            text.chars().take(3).count()
                        } else {
                            1
                        };
                        Ok(Some(Value::string(
                            text.chars().take(len).collect::<String>(),
                        )))
                    }
                    "getlastwritetime" => Ok(Some(time_value(&full, Which::Written, false))),
                    "getlastwritetimeutc" => Ok(Some(time_value(&full, Which::Written, true))),
                    "getcreationtime" => Ok(Some(time_value(&full, Which::Created, false))),
                    "getcreationtimeutc" => Ok(Some(time_value(&full, Which::Created, true))),
                    "getlastaccesstime" => Ok(Some(time_value(&full, Which::Accessed, false))),
                    _ => Ok(Some(time_value(&full, Which::Accessed, true))),
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "CreateDirectory",
                    "System.IO.DirectoryInfo CreateDirectory(string path)",
                ),
                (
                    "Delete",
                    "void Delete(string path), void Delete(string path, bool recursive)",
                ),
                (
                    "EnumerateDirectories",
                    "System.Collections.Generic.IEnumerable[string] EnumerateDirectories(string path)",
                ),
                (
                    "EnumerateFiles",
                    "System.Collections.Generic.IEnumerable[string] EnumerateFiles(string path), System.Collections.Generic.IEnumerable[string] EnumerateFiles(string path, string searchPattern, System.IO.SearchOption searchOption)",
                ),
                (
                    "EnumerateFileSystemEntries",
                    "System.Collections.Generic.IEnumerable[string] EnumerateFileSystemEntries(string path)",
                ),
                ("Exists", "bool Exists(string path)"),
                ("GetCreationTime", "datetime GetCreationTime(string path)"),
                ("GetCurrentDirectory", "string GetCurrentDirectory()"),
                (
                    "GetDirectories",
                    "string[] GetDirectories(string path), string[] GetDirectories(string path, string searchPattern), string[] GetDirectories(string path, string searchPattern, System.IO.SearchOption searchOption)",
                ),
                ("GetDirectoryRoot", "string GetDirectoryRoot(string path)"),
                (
                    "GetFiles",
                    "string[] GetFiles(string path), string[] GetFiles(string path, string searchPattern), string[] GetFiles(string path, string searchPattern, System.IO.SearchOption searchOption)",
                ),
                (
                    "GetFileSystemEntries",
                    "string[] GetFileSystemEntries(string path)",
                ),
                ("GetLastWriteTime", "datetime GetLastWriteTime(string path)"),
                ("GetLogicalDrives", "string[] GetLogicalDrives()"),
                (
                    "GetParent",
                    "System.IO.DirectoryInfo GetParent(string path)",
                ),
                (
                    "Move",
                    "void Move(string sourceDirName, string destDirName)",
                ),
                (
                    "SetCurrentDirectory",
                    "void SetCurrentDirectory(string path)",
                ),
            ],
            true,
        )
    }
}

/// State of a `FileInfo` or `DirectoryInfo`.
pub(crate) struct InfoData {
    original: String,
    dir: bool,
}

/// Returns the rules and the path of the information object.
fn info_paths(cx: &dyn CallContext, d: &InfoData) -> (Rules, PathBuf) {
    let rules = Rules::of(cx);
    let base = cx.process_directory().to_string_lossy().into_owned();
    let full = full_path(rules, &d.original, &base);
    let trimmed =
        if d.dir && full.len() > 1 && full.ends_with(['/', '\\']) && !full.ends_with(":\\") {
            full[..full.len() - 1].to_owned()
        } else {
            full
        };
    (rules, PathBuf::from(trimmed))
}

/// `FileInfo` and `DirectoryInfo`.
pub(crate) struct InfoModule;

impl Module for InfoModule {
    /// Constructs the information object of the type from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [one] => {
                let text = path_text(
                    cx,
                    one,
                    if ty.entry.name.ends_with("FileInfo") {
                        "fileName"
                    } else {
                        "path"
                    },
                )?;
                if ty.entry.name == "System.IO.DirectoryInfo" {
                    dir_info(&text)
                } else {
                    file_info(&text)
                }
            }
            _ => Err(crate::util::no_ctor(&ty.name)),
        }
    }

    /// Converts the value to the information object of the type.
    fn convert_from(&self, ty: &BclType, value: &Value, _cx: &mut dyn CallContext) -> MemberResult {
        match value {
            Value::String(text) => Ok(Some(if ty.entry.name == "System.IO.DirectoryInfo" {
                dir_info(text)?
            } else {
                file_info(text)?
            })),
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(d) = obj.data::<InfoData>() else {
            return Ok(None);
        };
        let (rules, full) = info_paths(cx, d);
        let full_text = full.to_string_lossy().into_owned();
        let missing = |is_dir: bool| {
            io_error(
                &std::io::Error::from(std::io::ErrorKind::NotFound),
                &full_text,
                is_dir,
            )
        };
        Ok(Some(match name {
            "name" => Value::string(if d.dir {
                file_name(rules, full_text.trim_end_matches(['/', '\\']))
            } else {
                file_name(rules, &full_text)
            }),
            "fullname" => Value::string(full_text.clone()),
            "extension" => Value::string(extension(rules, &full_text)),
            "exists" => Value::Bool(if d.dir { full.is_dir() } else { full.is_file() }),
            "directoryname" if !d.dir => match directory_name(rules, &full_text) {
                Some(p) => Value::string(p),
                None => Value::Null,
            },
            "directory" if !d.dir => match directory_name(rules, &full_text) {
                Some(p) => dir_info(&p)?,
                None => Value::Null,
            },
            "parent" if d.dir => match directory_name(rules, &full_text) {
                Some(p) => dir_info(&p)?,
                None => Value::Null,
            },
            "root" if d.dir => {
                let len = if rules.windows { 3 } else { 1 };
                dir_info(&full_text.chars().take(len).collect::<String>())?
            }
            "length" if !d.dir => match fs::metadata(&full) {
                Ok(m) if m.is_file() => Value::Int64(num_traits::AsPrimitive::<i64>::as_(m.len())),
                _ => return Err(missing(false)),
            },
            "isreadonly" if !d.dir => {
                Value::Bool(fs::metadata(&full).is_ok_and(|m| m.permissions().readonly()))
            }
            "attributes" => {
                let flags = attributes_of(&full);
                if flags < 0 {
                    return Err(missing(d.dir));
                }
                enum_value("System.IO.FileAttributes", flags)
            }
            "creationtime" => time_value(&full, Which::Created, false),
            "creationtimeutc" => time_value(&full, Which::Created, true),
            "lastwritetime" => time_value(&full, Which::Written, false),
            "lastwritetimeutc" => time_value(&full, Which::Written, true),
            "lastaccesstime" => time_value(&full, Which::Accessed, false),
            "lastaccesstimeutc" => time_value(&full, Which::Accessed, true),
            "linktarget" | "unixfilemode" => Value::Null,
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(d) = obj.data::<InfoData>() else {
            return Ok(None);
        };
        let (rules, full) = info_paths(cx, d);
        let full_text = full.to_string_lossy().into_owned();
        match (d.dir, name, args.len()) {
            (_, "refresh", 0) => Ok(Some(Value::AutomationNull)),
            (_, "tostring", 0) => Ok(Some(Value::string(d.original.as_str()))),
            (false, "delete", 0) => {
                remove_entry(cx, &full)?;
                Ok(Some(Value::AutomationNull))
            }
            (true, "delete", 0 | 1) => {
                let recursive = args.first().is_some_and(|v| to_bool(cx, v));
                if !full.is_dir() {
                    return Err(io_error(
                        &std::io::Error::from(std::io::ErrorKind::NotFound),
                        &full_text,
                        true,
                    ));
                }
                if !recursive && fs::read_dir(&full).is_ok_and(|mut e| e.next().is_some()) {
                    return Err(RuntimeError::new(
                        "System.IO.IOException",
                        format!("Directory not empty : '{full_text}'"),
                    ));
                }
                remove_entry(cx, &full)?;
                Ok(Some(Value::AutomationNull))
            }
            (true, "create", 0) => {
                create_directory(cx, &full)?;
                Ok(Some(Value::AutomationNull))
            }
            (true, "createsubdirectory", 1) => {
                let sub = path_text(cx, &arg(args, 0), "path")?;
                let target = combine2(rules, &full_text, &sub);
                create_directory(cx, Path::new(&target))?;
                Ok(Some(dir_info(&target)?))
            }
            (false, "create", 0) => Ok(Some(open_file_stream(cx, &full_text, 2, 3)?)),
            (false, "copyto", 1 | 2) => {
                let target_text = path_text(cx, &arg(args, 0), "destFileName")?;
                let target = crate::util::fs_path(cx, &target_text);
                let overwrite = args.get(1).is_some_and(|v| to_bool(cx, v));
                if !full.is_file() {
                    return Err(io_error(
                        &std::io::Error::from(std::io::ErrorKind::NotFound),
                        &full_text,
                        false,
                    ));
                }
                require_parent(&target)?;
                if target.exists() && !overwrite {
                    return Err(RuntimeError::new(
                        "System.IO.IOException",
                        format!("The file '{}' already exists.", target.to_string_lossy()),
                    ));
                }
                copy_entry(cx, &full, &target, overwrite)?;
                Ok(Some(file_info(&target_text)?))
            }
            (_, "moveto", 1 | 2) => {
                let target_text = path_text(cx, &arg(args, 0), "destFileName")?;
                let target = crate::util::fs_path(cx, &target_text);
                let overwrite = args.get(1).is_some_and(|v| to_bool(cx, v));
                if !full.exists() {
                    return Err(io_error(
                        &std::io::Error::from(std::io::ErrorKind::NotFound),
                        &full_text,
                        d.dir,
                    ));
                }
                require_parent(&target)?;
                if target.exists() && !overwrite {
                    return Err(RuntimeError::new(
                        "System.IO.IOException",
                        format!(
                            "Cannot create '{}' because a file or directory with the same name already exists.",
                            target.to_string_lossy()
                        ),
                    ));
                }
                move_entry(cx, &full, &target, overwrite)?;
                Ok(Some(Value::AutomationNull))
            }
            (false, "openread", 0) => Ok(Some(open_file_stream(cx, &full_text, 3, 1)?)),
            (false, "openwrite", 0) => Ok(Some(open_file_stream(cx, &full_text, 4, 2)?)),
            (false, "open", 1..=3) => {
                let mode = enum_arg(&arg(args, 0), FILE_MODE)
                    .ok_or_else(|| crate::util::arg_range("mode"))?;
                let access = match args.get(1) {
                    Some(a) => {
                        enum_arg(a, FILE_ACCESS).ok_or_else(|| crate::util::arg_range("access"))?
                    }
                    None => 3,
                };
                Ok(Some(open_file_stream(cx, &full_text, mode, access)?))
            }
            (false, "opentext", 0) => Ok(Some(stream_reader(cx, &[Value::string(full_text)])?)),
            (false, "createtext" | "appendtext", 0) => {
                let ty = crate::base::resolve_bt("System.IO.StreamWriter", &[])
                    .ok_or_else(|| RuntimeError::dotnet_unavailable("System.IO.StreamWriter"))?;
                let mut ctor_args = vec![Value::string(full_text)];
                if name == "appendtext" {
                    ctor_args.push(Value::Bool(true));
                }
                ty.entry.module.construct(&ty, &ctor_args, cx).map(Some)
            }
            (
                true,
                "getfiles"
                | "getdirectories"
                | "getfilesysteminfos"
                | "enumeratefiles"
                | "enumeratedirectories"
                | "enumeratefilesysteminfos",
                _,
            ) => {
                let entries = list_entries(cx, &full_text, args)?;
                let want_files = name.ends_with("files") || name.ends_with("infos");
                let want_dirs = name.ends_with("directories") || name.ends_with("infos");
                let mut files = Vec::new();
                let mut dirs = Vec::new();
                let mut both = Vec::new();
                for e in entries
                    .iter()
                    .filter(|e| if e.is_dir { want_dirs } else { want_files })
                {
                    let text = e.path.to_string_lossy().into_owned();
                    if e.is_dir {
                        let v = dir_info(&text)?;
                        dirs.push(v.clone());
                        both.push(v);
                    } else {
                        let v = file_info(&text)?;
                        files.push(v.clone());
                        both.push(v);
                    }
                }
                Ok(Some(if name.ends_with("infos") {
                    Value::array(both)
                } else if name.ends_with("files") {
                    typed_array(cx, "System.IO.FileInfo", files)
                } else {
                    typed_array(cx, "System.IO.DirectoryInfo", dirs)
                }))
            }
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<InfoData>()
            .map(|d| d.original.clone())
            .unwrap_or_default()
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<InfoData>(), state_of::<InfoData>(other)) {
            (Some(a), Some(b)) => a.original == b.original && a.dir == b.dir,
            _ => false,
        }
    }

    /// Returns no static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Attributes",
                    "System.IO.FileAttributes Attributes {get;set;}",
                ),
                ("CreationTime", "datetime CreationTime {get;set;}"),
                ("CreationTimeUtc", "datetime CreationTimeUtc {get;set;}"),
                ("Directory", "System.IO.DirectoryInfo Directory {get;}"),
                ("DirectoryName", "string DirectoryName {get;}"),
                ("Exists", "bool Exists {get;}"),
                ("Extension", "string Extension {get;}"),
                ("FullName", "string FullName {get;}"),
                ("IsReadOnly", "bool IsReadOnly {get;set;}"),
                ("LastAccessTime", "datetime LastAccessTime {get;set;}"),
                ("LastAccessTimeUtc", "datetime LastAccessTimeUtc {get;set;}"),
                ("LastWriteTime", "datetime LastWriteTime {get;set;}"),
                ("LastWriteTimeUtc", "datetime LastWriteTimeUtc {get;set;}"),
                ("Length", "long Length {get;}"),
                ("Name", "string Name {get;}"),
                ("Parent", "System.IO.DirectoryInfo Parent {get;}"),
                ("Root", "System.IO.DirectoryInfo Root {get;}"),
                ("AppendText", "System.IO.StreamWriter AppendText()"),
                (
                    "CopyTo",
                    "System.IO.FileInfo CopyTo(string destFileName), System.IO.FileInfo CopyTo(string destFileName, bool overwrite)",
                ),
                ("Create", "System.IO.FileStream Create()"),
                (
                    "CreateSubdirectory",
                    "System.IO.DirectoryInfo CreateSubdirectory(string path)",
                ),
                ("CreateText", "System.IO.StreamWriter CreateText()"),
                ("Delete", "void Delete(), void Delete(bool recursive)"),
                (
                    "EnumerateDirectories",
                    "System.Collections.Generic.IEnumerable[System.IO.DirectoryInfo] EnumerateDirectories()",
                ),
                (
                    "EnumerateFiles",
                    "System.Collections.Generic.IEnumerable[System.IO.FileInfo] EnumerateFiles()",
                ),
                (
                    "GetDirectories",
                    "System.IO.DirectoryInfo[] GetDirectories(), System.IO.DirectoryInfo[] GetDirectories(string searchPattern)",
                ),
                (
                    "GetFiles",
                    "System.IO.FileInfo[] GetFiles(), System.IO.FileInfo[] GetFiles(string searchPattern), System.IO.FileInfo[] GetFiles(string searchPattern, System.IO.SearchOption searchOption)",
                ),
                (
                    "GetFileSystemInfos",
                    "System.IO.FileSystemInfo[] GetFileSystemInfos()",
                ),
                ("MoveTo", "void MoveTo(string destFileName)"),
                ("Open", "System.IO.FileStream Open(System.IO.FileMode mode)"),
                ("OpenRead", "System.IO.FileStream OpenRead()"),
                ("OpenText", "System.IO.StreamReader OpenText()"),
                ("OpenWrite", "System.IO.FileStream OpenWrite()"),
                ("Refresh", "void Refresh()"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

struct DriveData {
    root: String,
    total: u64,
    free: u64,
    format: String,
    label: String,
    removable: bool,
}

/// Returns the drive type number of the drive.
fn drive_type(d: &DriveData) -> i128 {
    match d.format.to_lowercase().as_str() {
        "tmpfs" | "ramfs" => 6,
        "nfs" | "nfs4" | "cifs" | "smb" | "smbfs" | "smb3" | "afpfs" | "sshfs" | "fuse.sshfs" => 4,
        "iso9660" | "udf" => 5,
        _ if d.removable => 2,
        "" => 0,
        _ => 3,
    }
}

/// Returns the data of all drives.
fn all_drives() -> Vec<DriveData> {
    let mut drives = Vec::new();
    if let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() {
        for disk in &disks {
            drives.push(DriveData {
                root: disk.mount_point().to_string_lossy().into_owned(),
                total: disk.total_space(),
                free: disk.available_space(),
                format: disk.file_system().to_string_lossy().into_owned(),
                label: disk.name().to_string_lossy().into_owned(),
                removable: disk.is_removable(),
            });
        }
    }
    drives
}

/// Builds the drive information value.
fn drive_value(d: DriveData) -> ValueResult {
    make("System.IO.DriveInfo", d)
}

/// `System.IO.DriveInfo`.
pub(crate) struct DriveModule;

impl Module for DriveModule {
    /// Constructs the drive information from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let [name] = args else {
            return Err(crate::util::no_ctor("System.IO.DriveInfo"));
        };
        let text = text_arg(cx, name);
        let wanted = if text.len() == 1 {
            format!("{text}:\\")
        } else {
            text.clone()
        };
        let drives = all_drives();
        let best = drives
            .into_iter()
            .filter(|d| wanted.to_lowercase().starts_with(&d.root.to_lowercase()))
            .max_by_key(|d| d.root.len());
        match best {
            Some(d) => drive_value(d),
            None => Err(RuntimeError::new(
                "System.IO.DriveNotFoundException",
                format!(
                    "Could not find the drive '{text}'. The drive might not be ready or might not be mapped."
                ),
            )),
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("getdrives", 0) => {
                let mut items = Vec::new();
                for d in all_drives() {
                    items.push(drive_value(d)?);
                }
                Ok(Some(typed_array(cx, "System.IO.DriveInfo", items)))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(d) = obj.data::<DriveData>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "name" => Value::string(d.root.as_str()),
            "rootdirectory" => dir_info(&d.root)?,
            "drivetype" => enum_value("System.IO.DriveType", drive_type(d)),
            "isready" => Value::Bool(true),
            "totalsize" => Value::Int64(num_traits::AsPrimitive::<i64>::as_(d.total)),
            "totalfreespace" | "availablefreespace" => {
                Value::Int64(num_traits::AsPrimitive::<i64>::as_(d.free))
            }
            "driveformat" => Value::string(d.format.as_str()),
            "volumelabel" => Value::string(d.label.as_str()),
            _ => return Ok(None),
        }))
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<DriveData>()
            .map(|d| d.root.clone())
            .unwrap_or_default()
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(&[("GetDrives", "System.IO.DriveInfo[] GetDrives()")], true)
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("AvailableFreeSpace", "long AvailableFreeSpace {get;}"),
                ("DriveFormat", "string DriveFormat {get;}"),
                ("DriveType", "System.IO.DriveType DriveType {get;}"),
                ("IsReady", "bool IsReady {get;}"),
                ("Name", "string Name {get;}"),
                (
                    "RootDirectory",
                    "System.IO.DirectoryInfo RootDirectory {get;}",
                ),
                ("TotalFreeSpace", "long TotalFreeSpace {get;}"),
                ("TotalSize", "long TotalSize {get;}"),
                ("VolumeLabel", "string VolumeLabel {get;set;}"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
