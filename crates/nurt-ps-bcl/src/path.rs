// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::path
// Responsibility:   System.IO.Path with the separators of the platform.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.IO.Path`.
//!
//! The functions work on text with the separator rules of the platform the
//! session runs on ([`CallContext::platform`]): on Linux only `/` separates
//! directories, on Windows both `\` and `/` do.

use nurt_ps_runtime::context::{CallContext, Platform};
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg};

use crate::base::{BclType, MemberResult, Module, defs};
use crate::util::{arg_null, char_array, no_overload, random_fill, text_arg, value_list};

/// Separator rules of a platform.
#[derive(Clone, Copy)]
pub(crate) struct Rules {
    pub(crate) windows: bool,
}

impl Rules {
    /// The rules of the session platform.
    pub(crate) fn of(cx: &dyn CallContext) -> Rules {
        Rules {
            windows: cx.platform() == Platform::Windows,
        }
    }

    /// Returns whether the character is a path separator.
    pub(crate) fn is_sep(self, c: char) -> bool {
        c == '/' || (self.windows && c == '\\')
    }

    /// Returns the main path separator.
    pub(crate) fn sep(self) -> char {
        if self.windows { '\\' } else { '/' }
    }

    /// Returns the length of the root of the path.
    fn root_len(self, path: &str) -> usize {
        let chars: Vec<char> = path.chars().collect();
        if self.windows {
            if let [drive, ':', after @ ..] = chars.as_slice()
                && drive.is_ascii_alphabetic()
            {
                return if after.first().is_some_and(|c| self.is_sep(*c)) {
                    3
                } else {
                    2
                };
            }
            if let [first, second, ..] = chars.as_slice()
                && self.is_sep(*first)
                && self.is_sep(*second)
            {
                let mut seen = 0;
                for (i, c) in chars.iter().enumerate().skip(2) {
                    if self.is_sep(*c) {
                        seen += 1;
                        if seen == 2 {
                            return i + 1;
                        }
                    }
                }
                return chars.len();
            }
        }
        usize::from(chars.first().is_some_and(|c| self.is_sep(*c)))
    }

    /// Returns whether the path has a root.
    pub(crate) fn is_rooted(self, path: &str) -> bool {
        self.root_len(path) > 0
    }

    /// Returns whether the path is fully qualified.
    pub(crate) fn is_fully_qualified(self, path: &str) -> bool {
        if self.windows {
            let chars: Vec<char> = path.chars().collect();
            matches!(chars.as_slice(), [_, ':', third, ..] if self.is_sep(*third))
                || matches!(
                    chars.as_slice(),
                    [first, second, ..] if self.is_sep(*first) && self.is_sep(*second)
                )
        } else {
            path.starts_with('/')
        }
    }
}

/// `Path.GetFileName`.
pub(crate) fn file_name(rules: Rules, path: &str) -> String {
    match path.rfind(|c| rules.is_sep(c) || (rules.windows && c == ':')) {
        Some(i) => path[i + 1..].to_owned(),
        None => path.to_owned(),
    }
}

/// `Path.GetExtension`.
pub(crate) fn extension(rules: Rules, path: &str) -> String {
    let name = file_name(rules, path);
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => name[i..].to_owned(),
        _ => String::new(),
    }
}

/// `Path.GetFileNameWithoutExtension`.
pub(crate) fn stem(rules: Rules, path: &str) -> String {
    let name = file_name(rules, path);
    match name.rfind('.') {
        Some(i) => name[..i].to_owned(),
        None => name,
    }
}

/// `Path.GetDirectoryName`; `None` for a root or an empty path.
pub(crate) fn directory_name(rules: Rules, path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let root = rules.root_len(path);
    if root >= path.chars().count() {
        return None;
    }
    let chars: Vec<char> = path.chars().collect();
    let mut end = chars.len();
    while end > root && chars.get(end - 1).is_some_and(|c| !rules.is_sep(*c)) {
        end -= 1;
    }
    let mut cut = end;
    while cut > root && chars.get(cut - 1).is_some_and(|c| rules.is_sep(*c)) {
        cut -= 1;
    }
    if cut < root {
        cut = root;
    }
    Some(
        chars
            .get(..cut.max(root))
            .unwrap_or_default()
            .iter()
            .collect(),
    )
}

/// `Path.Combine` of two parts.
pub(crate) fn combine2(rules: Rules, left: &str, right: &str) -> String {
    if right.is_empty() {
        return left.to_owned();
    }
    if left.is_empty() || rules.is_rooted(right) {
        return right.to_owned();
    }
    let ends_sep = left
        .chars()
        .last()
        .is_some_and(|c| rules.is_sep(c) || (rules.windows && c == ':'));
    if ends_sep {
        format!("{left}{right}")
    } else {
        format!("{left}{}{right}", rules.sep())
    }
}

/// Normalizes `.` and `..` segments and separators without touching the
/// file system.
pub(crate) fn normalize(rules: Rules, path: &str) -> String {
    let root_len = rules.root_len(path);
    let chars: Vec<char> = path.chars().collect();
    let mut root: String = chars.get(..root_len).unwrap_or_default().iter().collect();
    if rules.windows {
        root = root.replace('/', "\\");
    }
    let rest: String = chars.get(root_len..).unwrap_or_default().iter().collect();
    let mut parts: Vec<&str> = Vec::new();
    for segment in rest.split(|c| rules.is_sep(c)) {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let sep = rules.sep().to_string();
    let joined = parts.join(&sep);
    let trailing = rest.chars().last().is_some_and(|c| rules.is_sep(c)) && !joined.is_empty();
    format!(
        "{root}{joined}{}",
        if trailing { sep } else { String::new() }
    )
}

/// `Path.GetFullPath` against `base`.
pub(crate) fn full_path(rules: Rules, path: &str, base: &str) -> String {
    if rules.is_fully_qualified(path) {
        return normalize(rules, path);
    }
    if rules.is_rooted(path) && !rules.windows {
        return normalize(rules, path);
    }
    normalize(rules, &combine2(rules, base, path))
}

/// Returns the path of the target relative to the source.
fn relative(rules: Rules, from: &str, to: &str) -> String {
    let split = |p: &str| -> Vec<String> {
        p.split(|c| rules.is_sep(c))
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (a, b) = (split(from), split(to));
    let eq = |x: &String, y: &String| {
        if rules.windows {
            x.eq_ignore_ascii_case(y)
        } else {
            x == y
        }
    };
    let mut common = 0;
    while let (Some(x), Some(y)) = (a.get(common), b.get(common))
        && eq(x, y)
    {
        common += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..a.len() {
        parts.push("..".to_owned());
    }
    parts.extend(b.get(common..).unwrap_or_default().iter().cloned());
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join(&rules.sep().to_string())
    }
}

/// Returns the characters that are invalid in a path or a file name.
fn invalid_chars(windows: bool, file: bool) -> Vec<u16> {
    let mut chars: Vec<u16> = vec![0];
    if file {
        chars.push(u16::from(b'/'));
    }
    if windows {
        chars.extend((1u16..32).collect::<Vec<_>>());
        for c in ['"', '<', '>', '|'] {
            chars.push(c as u16);
        }
        if file {
            for c in ['\\', ':', '*', '?'] {
                chars.push(c as u16);
            }
        }
    }
    chars
}

/// Returns a random file name.
fn random_name() -> String {
    let mut bytes = [0u8; 11];
    random_fill(&mut bytes);
    let alphabet = b"abcdefghijklmnopqrstuvwxyz012345";
    let mut text: String = bytes
        .iter()
        .map(|b| {
            alphabet
                .get(usize::from(b & 31))
                .map_or('a', |c| char::from(*c))
        })
        .collect();
    text.insert(8, '.');
    text
}

/// The temporary directory with a trailing separator.
pub(crate) fn temp_path(cx: &dyn CallContext) -> String {
    let rules = Rules::of(cx);
    let base = if rules.windows {
        cx.env_var("TEMP")
            .or_else(|| cx.env_var("TMP"))
            .unwrap_or_else(|| "C:\\Windows\\Temp".to_owned())
    } else {
        cx.env_var("TMPDIR").unwrap_or_else(|| "/tmp".to_owned())
    };
    if base.chars().last().is_some_and(|c| rules.is_sep(c)) {
        base
    } else {
        format!("{base}{}", rules.sep())
    }
}

/// Returns the text of the path argument for the parameter.
fn path_arg(cx: &mut dyn CallContext, value: &Value, param: &str) -> Result<String, RuntimeError> {
    if value.is_null() {
        return Err(arg_null(param));
    }
    let text = text_arg(cx, value);
    if text.contains('\0') {
        return Err(RuntimeError::argument("Illegal characters in path."));
    }
    Ok(text)
}

/// `System.IO.Path`.
pub(crate) struct PathModule;

impl Module for PathModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let rules = Rules::of(cx);
        Ok(Some(match name {
            "directoryseparatorchar" => Value::Char(u16::from(rules.sep() as u8)),
            "altdirectoryseparatorchar" => Value::Char(u16::from(b'/')),
            "pathseparator" => Value::Char(u16::from(if rules.windows { b';' } else { b':' })),
            "volumeseparatorchar" => {
                Value::Char(u16::from(if rules.windows { b':' } else { b'/' }))
            }
            _ => return Ok(None),
        }))
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let rules = Rules::of(cx);
        let one = |cx: &mut dyn CallContext| -> Result<String, RuntimeError> {
            match args.first() {
                Some(v) => path_arg(cx, v, "path"),
                None => Err(no_overload(name, 0)),
            }
        };
        match name {
            "combine" | "join" => {
                if args.is_empty() {
                    return Err(no_overload(name, 0));
                }
                let parts: Vec<Value> = if args.len() == 1 {
                    value_list(cx, &arg(args, 0))
                } else {
                    args.to_vec()
                };
                let mut acc = String::new();
                for (i, part) in parts.iter().enumerate() {
                    let text = path_arg(cx, part, &format!("path{}", i + 1))?;
                    if name == "join" {
                        if acc.is_empty() {
                            acc = text;
                        } else if !text.is_empty() {
                            let ends = acc.chars().last().is_some_and(|c| rules.is_sep(c));
                            let starts = text.chars().next().is_some_and(|c| rules.is_sep(c));
                            acc = match (ends, starts) {
                                (true, true) => format!("{acc}{}", &text[1..]),
                                (false, false) => format!("{acc}{}{text}", rules.sep()),
                                _ => format!("{acc}{text}"),
                            };
                        }
                    } else {
                        acc = combine2(rules, &acc, &text);
                    }
                }
                Ok(Some(Value::string(acc)))
            }
            "getfilename" => {
                if args.first().is_some_and(Value::is_null) {
                    return Ok(Some(Value::Null));
                }
                Ok(Some(Value::string(file_name(rules, &one(cx)?))))
            }
            "getfilenamewithoutextension" => {
                if args.first().is_some_and(Value::is_null) {
                    return Ok(Some(Value::Null));
                }
                Ok(Some(Value::string(stem(rules, &one(cx)?))))
            }
            "getextension" => {
                if args.first().is_some_and(Value::is_null) {
                    return Ok(Some(Value::Null));
                }
                Ok(Some(Value::string(extension(rules, &one(cx)?))))
            }
            "getdirectoryname" => {
                if args.first().is_some_and(Value::is_null) {
                    return Ok(Some(Value::Null));
                }
                Ok(Some(match directory_name(rules, &one(cx)?) {
                    Some(d) => Value::string(d),
                    None => Value::Null,
                }))
            }
            "getfullpath" => {
                let path = one(cx)?;
                if path.is_empty() {
                    return Err(RuntimeError::argument(
                        "The path is empty. (Parameter 'path')",
                    ));
                }
                let base = match args.get(1) {
                    Some(b) => path_arg(cx, b, "basePath")?,
                    None => cx.process_directory().to_string_lossy().into_owned(),
                };
                Ok(Some(Value::string(full_path(rules, &path, &base))))
            }
            "getpathroot" => {
                if args.first().is_some_and(Value::is_null) {
                    return Ok(Some(Value::Null));
                }
                let path = one(cx)?;
                let len = rules.root_len(&path);
                if len == 0 {
                    return Ok(Some(if path.is_empty() {
                        Value::Null
                    } else {
                        Value::string("")
                    }));
                }
                let root: String = path.chars().take(len).collect();
                Ok(Some(Value::string(if rules.windows {
                    root.replace('/', "\\")
                } else {
                    root
                })))
            }
            "ispathrooted" => Ok(Some(Value::Bool(rules.is_rooted(&one(cx)?)))),
            "ispathfullyqualified" => Ok(Some(Value::Bool(rules.is_fully_qualified(&one(cx)?)))),
            "hasextension" => Ok(Some(Value::Bool(!extension(rules, &one(cx)?).is_empty()))),
            "endsindirectoryseparator" => Ok(Some(Value::Bool(
                one(cx)?.chars().last().is_some_and(|c| rules.is_sep(c)),
            ))),
            "trimendingdirectoryseparator" => {
                let path = one(cx)?;
                let root = rules.root_len(&path);
                let mut chars: Vec<char> = path.chars().collect();
                while chars.len() > root && chars.last().is_some_and(|c| rules.is_sep(*c)) {
                    chars.pop();
                }
                Ok(Some(Value::string(chars.into_iter().collect::<String>())))
            }
            "changeextension" => {
                if args.len() != 2 {
                    return Err(no_overload("ChangeExtension", args.len()));
                }
                let (subject, extension) = (arg(args, 0), arg(args, 1));
                if subject.is_null() {
                    return Ok(Some(Value::Null));
                }
                let path = path_arg(cx, &subject, "path")?;
                let ext = if extension.is_null() {
                    None
                } else {
                    Some(text_arg(cx, &extension))
                };
                let file = file_name(rules, &path);
                let cut = match file.rfind('.') {
                    Some(i) => path.len() - (file.len() - i),
                    None => path.len(),
                };
                let base = &path[..cut];
                Ok(Some(Value::string(match ext {
                    None => base.to_owned(),
                    Some(e) if e.is_empty() => base.to_owned(),
                    Some(e) if e.starts_with('.') => format!("{base}{e}"),
                    Some(e) => format!("{base}.{e}"),
                })))
            }
            "getrelativepath" => {
                if args.len() != 2 {
                    return Err(no_overload("GetRelativePath", args.len()));
                }
                let base = cx.process_directory().to_string_lossy().into_owned();
                let from = full_path(rules, &path_arg(cx, &arg(args, 0), "relativeTo")?, &base);
                let to = full_path(rules, &path_arg(cx, &arg(args, 1), "path")?, &base);
                Ok(Some(Value::string(relative(rules, &from, &to))))
            }
            "getrandomfilename" => Ok(Some(Value::string(random_name()))),
            "gettemppath" => Ok(Some(Value::string(temp_path(cx)))),
            "gettempfilename" => {
                let dir = temp_path(cx);
                let mut tries = 0;
                loop {
                    let candidate = format!("{dir}tmp{}.tmp", random_name().replace('.', ""));
                    match std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&candidate)
                    {
                        Ok(_) => return Ok(Some(Value::string(candidate))),
                        Err(e) if tries < 8 && e.kind() == std::io::ErrorKind::AlreadyExists => {
                            tries += 1
                        }
                        Err(e) => return Err(crate::util::io_error(&e, &candidate, false)),
                    }
                }
            }
            "getinvalidfilenamechars" => {
                Ok(Some(char_array(cx, &invalid_chars(rules.windows, true))))
            }
            "getinvalidpathchars" => Ok(Some(char_array(cx, &invalid_chars(rules.windows, false)))),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "AltDirectorySeparatorChar",
                    "char AltDirectorySeparatorChar {get;}",
                ),
                (
                    "DirectorySeparatorChar",
                    "char DirectorySeparatorChar {get;}",
                ),
                ("PathSeparator", "char PathSeparator {get;}"),
                ("VolumeSeparatorChar", "char VolumeSeparatorChar {get;}"),
                (
                    "ChangeExtension",
                    "string ChangeExtension(string path, string extension)",
                ),
                (
                    "Combine",
                    "string Combine(string path1, string path2), string Combine(string path1, string path2, string path3), string Combine(string[] paths)",
                ),
                (
                    "EndsInDirectorySeparator",
                    "bool EndsInDirectorySeparator(string path)",
                ),
                ("GetDirectoryName", "string GetDirectoryName(string path)"),
                ("GetExtension", "string GetExtension(string path)"),
                ("GetFileName", "string GetFileName(string path)"),
                (
                    "GetFileNameWithoutExtension",
                    "string GetFileNameWithoutExtension(string path)",
                ),
                (
                    "GetFullPath",
                    "string GetFullPath(string path), string GetFullPath(string path, string basePath)",
                ),
                (
                    "GetInvalidFileNameChars",
                    "char[] GetInvalidFileNameChars()",
                ),
                ("GetInvalidPathChars", "char[] GetInvalidPathChars()"),
                ("GetPathRoot", "string GetPathRoot(string path)"),
                ("GetRandomFileName", "string GetRandomFileName()"),
                (
                    "GetRelativePath",
                    "string GetRelativePath(string relativeTo, string path)",
                ),
                ("GetTempFileName", "string GetTempFileName()"),
                ("GetTempPath", "string GetTempPath()"),
                ("HasExtension", "bool HasExtension(string path)"),
                (
                    "IsPathFullyQualified",
                    "bool IsPathFullyQualified(string path)",
                ),
                ("IsPathRooted", "bool IsPathRooted(string path)"),
                (
                    "Join",
                    "string Join(string path1, string path2), string Join(string path1, string path2, string path3)",
                ),
                (
                    "TrimEndingDirectorySeparator",
                    "string TrimEndingDirectorySeparator(string path)",
                ),
            ],
            true,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
