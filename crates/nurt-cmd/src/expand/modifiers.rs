// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::expand::modifiers
// Responsibility:   Modifiers of argument and loop-variable references: %~fdpnxsatz and %~$PATH:.
// Dependencies:     env
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Modifiers of argument and loop-variable references: `%~fdpnxsatz1`
//! and `%~$PATH:1`.
//!
//! Paths are processed as Windows text. The questions that need the file
//! system (full path, attributes, time, size, short name) go through the
//! trait [`PathQuery`], so that the same code serves the interpreter, which
//! asks the system, and tests, which ask an in-memory tree.
//!
//! Rules of `cmd.exe` that this module follows:
//!
//! * A reference without modifier letters (`%~1`) removes the surrounding
//!   double quotes.
//! * `d`, `p`, `n`, `x` and `s` work on the fully qualified path even when
//!   `f` is absent: `%~dp0` is the drive and directory of the batch file
//!   whatever the form of `%0`. `f` selects the whole path and wins over
//!   `d`, `p`, `n` and `x`. `s` replaces the path by its short form when
//!   the system has one.
//! * `a`, `t` and `z` give the attributes (`--a------`), the modification
//!   time (`12/03/2026 10:30 AM`) and the size in bytes of an existing file,
//!   and nothing for a missing file. The facts come first, in this order,
//!   then the path, all separated by one space.
//! * `$VAR:` searches the directories of the variable `VAR` for the file and
//!   yields the fully qualified name of the first match, or nothing.
//! * An empty value gives an empty text whatever the modifiers.

use std::fmt;

use crate::env::{DynamicVariables, Environment};

/// Attribute bit of a read-only file.
pub const ATTRIBUTE_READONLY: u32 = 0x0001;
/// Attribute bit of a hidden file.
pub const ATTRIBUTE_HIDDEN: u32 = 0x0002;
/// Attribute bit of a system file.
pub const ATTRIBUTE_SYSTEM: u32 = 0x0004;
/// Attribute bit of a directory.
pub const ATTRIBUTE_DIRECTORY: u32 = 0x0010;
/// Attribute bit of a file with the archive flag.
pub const ATTRIBUTE_ARCHIVE: u32 = 0x0020;
/// Attribute bit of a temporary file.
pub const ATTRIBUTE_TEMPORARY: u32 = 0x0100;
/// Attribute bit of a reparse point (a link).
pub const ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
/// Attribute bit of a compressed file.
pub const ATTRIBUTE_COMPRESSED: u32 = 0x0800;
/// Attribute bit of an offline file.
pub const ATTRIBUTE_OFFLINE: u32 = 0x1000;

/// Letters of the attribute string `%~a`, in order, with their bits.
const ATTRIBUTE_LETTERS: [(u32, char); 9] = [
    (ATTRIBUTE_DIRECTORY, 'd'),
    (ATTRIBUTE_READONLY, 'r'),
    (ATTRIBUTE_ARCHIVE, 'a'),
    (ATTRIBUTE_HIDDEN, 'h'),
    (ATTRIBUTE_SYSTEM, 's'),
    (ATTRIBUTE_COMPRESSED, 'c'),
    (ATTRIBUTE_OFFLINE, 'o'),
    (ATTRIBUTE_TEMPORARY, 't'),
    (ATTRIBUTE_REPARSE_POINT, 'l'),
];

/// Attribute string of `%~a`: nine positions `drahscotl`, each its letter
/// when the attribute is set and `-` otherwise.
///
/// # Examples
///
/// ```
/// use nurt_cmd::expand::modifiers::{ATTRIBUTE_ARCHIVE, ATTRIBUTE_READONLY, attribute_string};
///
/// assert_eq!(attribute_string(ATTRIBUTE_ARCHIVE), "--a------");
/// assert_eq!(attribute_string(ATTRIBUTE_ARCHIVE | ATTRIBUTE_READONLY), "-ra------");
/// ```
/// The example shows the use of `attribute_string`.
#[must_use]
pub fn attribute_string(attributes: u32) -> String {
    ATTRIBUTE_LETTERS
        .iter()
        .map(|(bit, letter)| if attributes & bit != 0 { *letter } else { '-' })
        .collect()
}

/// Local time of a file to the minute, as `%~t` shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileTime {
    /// Year, for example 2026.
    pub year: u16,
    /// Month, 1 to 12.
    pub month: u8,
    /// Day of the month, 1 to 31.
    pub day: u8,
    /// Hour, 0 to 23.
    pub hour: u8,
    /// Minute, 0 to 59.
    pub minute: u8,
}

impl fmt::Display for FileTime {
    /// Formats the time as `MM/DD/YYYY hh:mm AM` with a 12-hour clock.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hour = match self.hour % 12 {
            0 => 12,
            other => other,
        };
        let suffix = if self.hour < 12 { "AM" } else { "PM" };
        write!(
            formatter,
            "{:02}/{:02}/{:04} {:02}:{:02} {}",
            self.month, self.day, self.year, hour, self.minute, suffix
        )
    }
}

/// Questions about paths that the modifiers ask.
///
/// Paths passed to the methods other than [`PathQuery::full_path`] are fully
/// qualified.
pub trait PathQuery {
    /// Fully qualified form of `path`: relative parts resolved against the
    /// current directory (of the drive, for `X:name`), `.` and `..` removed,
    /// `/` turned into `\`.
    fn full_path(&self, path: &str) -> String;

    /// Attribute bits of the file or directory, or `None` when it does not
    /// exist.
    fn attributes(&self, full_path: &str) -> Option<u32>;

    /// Local modification time of the file, or `None` when it does not exist.
    fn modified(&self, full_path: &str) -> Option<FileTime>;

    /// Size of the file in bytes, or `None` when it does not exist.
    fn size(&self, full_path: &str) -> Option<u64>;

    /// Short (8.3) form of the path, or `None` when the system has none,
    /// for example because the file does not exist.
    fn short_path(&self, full_path: &str) -> Option<String>;

    /// Whether the file or directory exists.
    fn exists(&self, full_path: &str) -> bool {
        self.attributes(full_path).is_some()
    }
}

/// Modifier letters and the directory-list variable of one reference.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// `f`: fully qualified path.
    pub full: bool,
    /// `d`: drive.
    pub drive: bool,
    /// `p`: directory, with the leading and trailing backslash.
    pub path: bool,
    /// `n`: file name without extension.
    pub name: bool,
    /// `x`: extension with the dot.
    pub extension: bool,
    /// `s`: short names.
    pub short: bool,
    /// `a`: attributes.
    pub attributes: bool,
    /// `t`: modification time.
    pub time: bool,
    /// `z`: size.
    pub size: bool,
    /// `$VAR:`: name of the variable whose directories are searched.
    pub search: Option<String>,
}

impl Modifiers {
    /// Whether the reference only removes quotes: no letter and no search.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Builds the modifiers from the letters and the search list.
    fn from_letters(letters: &[char], search: Option<String>) -> Self {
        let mut modifiers = Self {
            search,
            ..Self::default()
        };
        for letter in letters {
            match letter.to_ascii_lowercase() {
                'f' => modifiers.full = true,
                'd' => modifiers.drive = true,
                'p' => modifiers.path = true,
                'n' => modifiers.name = true,
                'x' => modifiers.extension = true,
                's' => modifiers.short = true,
                'a' => modifiers.attributes = true,
                't' => modifiers.time = true,
                _ => modifiers.size = true,
            }
        }
        modifiers
    }

    /// Reports whether the modifiers select a part of the name.
    fn has_name_part(&self) -> bool {
        self.drive || self.path || self.name || self.extension
    }
}

/// A parsed `%~...` reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The modifiers of the reference.
    pub modifiers: Modifiers,
    /// The character that names the argument or loop variable.
    pub target: char,
    /// Number of characters of the reference after `%~`, the target included.
    pub length: usize,
}

/// Reports whether the character is a modifier letter.
fn is_modifier_letter(c: char) -> bool {
    matches!(
        c.to_ascii_lowercase(),
        'f' | 'd' | 'p' | 'n' | 'x' | 's' | 'a' | 't' | 'z'
    )
}

/// Parses the text after `%~`: modifier letters, an optional `$VAR:` and the
/// target character that satisfies `is_target`.
///
/// A modifier letter that is also a valid target is the target when nothing
/// follows the letters, so that `%~fd` with a loop variable `d` means the
/// modifier `f` on the variable `d`. Returns `None` when the text is not a
/// reference.
///
/// # Examples
///
/// ```
/// use nurt_cmd::expand::modifiers::parse_reference;
///
/// let reference = parse_reference("dp0 rest", &|c| c.is_ascii_digit()).unwrap();
/// assert!(reference.modifiers.drive && reference.modifiers.path);
/// assert_eq!((reference.target, reference.length), ('0', 3));
/// assert!(parse_reference("q1", &|c| c.is_ascii_digit()).is_none());
/// ```
/// The example shows the use of `parse_reference`.
#[must_use]
pub fn parse_reference(text: &str, is_target: &dyn Fn(char) -> bool) -> Option<Reference> {
    let chars: Vec<char> = text.chars().collect();
    let prefix = chars.iter().take_while(|c| is_modifier_letter(**c)).count();
    match chars.get(prefix) {
        Some('$') => parse_search_reference(&chars, prefix, is_target),
        Some(&target) if is_target(target) => Some(Reference {
            modifiers: Modifiers::from_letters(chars.get(..prefix)?, None),
            target,
            length: prefix + 1,
        }),
        _ => {
            let last = *chars.get(prefix.checked_sub(1)?)?;
            let letters = chars.get(..prefix - 1)?;
            is_target(last).then(|| Reference {
                modifiers: Modifiers::from_letters(letters, None),
                target: last,
                length: prefix,
            })
        }
    }
}

/// Parses the `$VAR:` form after `prefix` modifier letters of `chars`.
fn parse_search_reference(
    chars: &[char],
    prefix: usize,
    is_target: &dyn Fn(char) -> bool,
) -> Option<Reference> {
    let after = chars.get(prefix + 1..)?;
    let colon = after.iter().position(|c| *c == ':')?;
    if colon == 0 {
        return None;
    }
    let target = *after.get(colon + 1)?;
    if !is_target(target) {
        return None;
    }
    let variable: String = after.get(..colon)?.iter().collect();
    Some(Reference {
        modifiers: Modifiers::from_letters(chars.get(..prefix)?, Some(variable)),
        target,
        length: prefix + colon + 3,
    })
}

/// Applies `modifiers` to `value`, the text of an argument or loop variable.
///
/// `environment` and `dynamic` give the variable named by `$VAR:`;
/// `paths` answers the questions about the file system.
///
/// # Examples
///
/// ```
/// use nurt_cmd::env::{Environment, NoDynamicVariables};
/// use nurt_cmd::expand::modifiers::{Modifiers, apply_modifiers};
/// use nurt_cmd::expand::paths::VirtualPathQuery;
///
/// let paths = VirtualPathQuery::new("C:\\work");
/// let quotes_only = Modifiers::default();
/// let text = apply_modifiers("\"a b\"", &quotes_only, &paths, &Environment::new(), &NoDynamicVariables);
/// assert_eq!(text, "a b");
/// ```
/// The example shows the use of `apply_modifiers`.
#[must_use]
pub fn apply_modifiers(
    value: &str,
    modifiers: &Modifiers,
    paths: &dyn PathQuery,
    environment: &Environment,
    dynamic: &dyn DynamicVariables,
) -> String {
    let unquoted = strip_quotes(value);
    if modifiers.is_empty() {
        return unquoted.to_owned();
    }
    if unquoted.is_empty() {
        return String::new();
    }
    let subject = match &modifiers.search {
        Some(variable) => search_path(variable, unquoted, paths, environment, dynamic),
        None => Some(paths.full_path(unquoted)),
    };
    let Some(subject) = subject else {
        return String::new();
    };
    let subject = if modifiers.short {
        paths.short_path(&subject).unwrap_or(subject)
    } else {
        subject
    };
    render(&subject, modifiers, paths)
}

/// Removes one double quote at the start and one at the end of `value`.
fn strip_quotes(value: &str) -> &str {
    let value = value.strip_prefix('"').unwrap_or(value);
    value.strip_suffix('"').unwrap_or(value)
}

/// Fully qualified name of the first file `name` in the directories listed in
/// the variable `variable`.
fn search_path(
    variable: &str,
    name: &str,
    paths: &dyn PathQuery,
    environment: &Environment,
    dynamic: &dyn DynamicVariables,
) -> Option<String> {
    let list = environment.lookup(variable, dynamic)?;
    list.split(';')
        .map(|directory| directory.trim_matches('"'))
        .filter(|directory| !directory.is_empty())
        .map(|directory| {
            let separator = if directory.ends_with('\\') { "" } else { "\\" };
            paths.full_path(&format!("{directory}{separator}{name}"))
        })
        .find(|candidate| paths.exists(candidate))
}

/// `Some` result of `fact` when `wanted` is set.
fn when(wanted: bool, fact: impl FnOnce() -> Option<String>) -> Option<String> {
    if wanted { fact() } else { None }
}

/// Text of a reference for the fully qualified `subject`.
fn render(subject: &str, modifiers: &Modifiers, paths: &dyn PathQuery) -> String {
    let parts = [
        when(modifiers.attributes, || {
            paths.attributes(subject).map(attribute_string)
        }),
        when(modifiers.time, || {
            paths.modified(subject).map(|time| time.to_string())
        }),
        when(modifiers.size, || {
            paths.size(subject).map(|size| size.to_string())
        }),
        name_part(subject, modifiers),
    ];
    parts
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The path part of a reference: the whole path for `f`, `s` and `$VAR:`
/// alone, otherwise the requested pieces in the order drive, directory,
/// name, extension. `None` when only `a`, `t` or `z` is requested, also
/// together with `$VAR:` (`%~z$PATH:1` is the size of the file found).
fn name_part(subject: &str, modifiers: &Modifiers) -> Option<String> {
    let facts = modifiers.attributes || modifiers.time || modifiers.size;
    let search_alone = modifiers.search.is_some() && !facts;
    let whole = modifiers.full || (!modifiers.has_name_part() && (modifiers.short || search_alone));
    if whole {
        return Some(subject.to_owned());
    }
    if !modifiers.has_name_part() {
        return None;
    }
    let pieces = split_path(subject);
    let mut text = String::new();
    for (wanted, piece) in [
        (modifiers.drive, pieces.drive),
        (modifiers.path, pieces.directory),
        (modifiers.name, pieces.name),
        (modifiers.extension, pieces.extension),
    ] {
        if wanted {
            text.push_str(piece);
        }
    }
    Some(text)
}

/// The pieces of a fully qualified path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathPieces<'a> {
    /// `X:` or `\\server\share`; empty for a path without a drive.
    pub drive: &'a str,
    /// Directory from the first to the last backslash.
    pub directory: &'a str,
    /// File name without the extension.
    pub name: &'a str,
    /// Extension with the dot: the part of the file name from its last dot.
    pub extension: &'a str,
}

/// Splits a fully qualified path into drive, directory, name and extension.
///
/// # Examples
///
/// ```
/// use nurt_cmd::expand::modifiers::split_path;
///
/// let pieces = split_path("C:\\dir\\sub\\file.tar.gz");
/// assert_eq!(pieces.drive, "C:");
/// assert_eq!(pieces.directory, "\\dir\\sub\\");
/// assert_eq!(pieces.name, "file.tar");
/// assert_eq!(pieces.extension, ".gz");
/// ```
/// The example shows the use of `split_path`.
#[must_use]
pub fn split_path(path: &str) -> PathPieces<'_> {
    let (drive, rest) = split_drive(path);
    let (directory, file) = match rest.rfind('\\') {
        Some(index) => rest.split_at(index + 1),
        None => ("", rest),
    };
    let (name, extension) = match file.rfind('.') {
        Some(index) => file.split_at(index),
        None => (file, ""),
    };
    PathPieces {
        drive,
        directory,
        name,
        extension,
    }
}

/// Splits `path` into its drive (`X:` or `\\server\share`) and the rest.
fn split_drive(path: &str) -> (&str, &str) {
    if let Some(body) = path.strip_prefix("\\\\") {
        let second = body.match_indices('\\').nth(1).map(|(index, _)| index);
        return path.split_at(second.map_or(path.len(), |index| index + 2));
    }
    let bytes = path.as_bytes();
    if let [drive, b':', ..] = bytes
        && drive.is_ascii_alphabetic()
    {
        return path.split_at(2);
    }
    ("", path)
}

/// Fully qualified form of `path`, computed on the text as
/// `GetFullPathNameW` does.
///
/// `current_dir` is the current directory; `drive_directory` gives the
/// current directory of another drive for a path such as `D:name`, and the
/// root of the drive is used when it returns `None`. Slashes become
/// backslashes, `.` and `..` are resolved without going above the root,
/// repeated backslashes collapse, and a trailing backslash is kept. A path
/// that starts with `\\?\` or `\\.\` is returned unchanged.
///
/// # Examples
///
/// ```
/// use nurt_cmd::expand::modifiers::qualify_path;
///
/// let none = |_: char| -> Option<String> { None };
/// assert_eq!(qualify_path("sub\\..\\a.txt", "C:\\work", &none), "C:\\work\\a.txt");
/// assert_eq!(qualify_path("\\x", "D:\\work", &none), "D:\\x");
/// assert_eq!(qualify_path("E:y", "C:\\work", &none), "E:\\y");
/// ```
/// The example shows the use of `qualify_path`.
#[must_use]
pub fn qualify_path(
    path: &str,
    current_dir: &str,
    drive_directory: &dyn Fn(char) -> Option<String>,
) -> String {
    let path = path.replace('/', "\\");
    if path.starts_with("\\\\?\\") || path.starts_with("\\\\.\\") {
        return path;
    }
    normalize(&absolute_form(&path, current_dir, drive_directory))
}

/// `path` made absolute, not yet normalized.
fn absolute_form(
    path: &str,
    current_dir: &str,
    drive_directory: &dyn Fn(char) -> Option<String>,
) -> String {
    if path.starts_with("\\\\") {
        return path.to_owned();
    }
    let (drive, rest) = split_drive(path);
    if drive.is_empty() {
        if rest.starts_with('\\') {
            let (current_drive, _) = split_drive(current_dir);
            return format!("{current_drive}{rest}");
        }
        return join(current_dir, rest);
    }
    if rest.starts_with('\\') {
        return path.to_owned();
    }
    let letter = drive.chars().next().unwrap_or('C');
    let (current_drive, _) = split_drive(current_dir);
    let base = if current_drive.eq_ignore_ascii_case(drive) {
        current_dir.to_owned()
    } else {
        drive_directory(letter.to_ascii_uppercase()).unwrap_or_else(|| format!("{drive}\\"))
    };
    join(&base, rest)
}

/// `base` and `rest` joined with one backslash.
fn join(base: &str, rest: &str) -> String {
    if rest.is_empty() {
        base.to_owned()
    } else if base.ends_with('\\') {
        format!("{base}{rest}")
    } else {
        format!("{base}\\{rest}")
    }
}

/// Resolves `.`, `..` and repeated backslashes of an absolute path.
fn normalize(absolute: &str) -> String {
    let (drive, rest) = split_drive(absolute);
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let mut result = format!("{drive}\\{}", parts.join("\\"));
    if absolute.ends_with('\\') && !parts.is_empty() {
        result.push('\\');
    }
    result
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
