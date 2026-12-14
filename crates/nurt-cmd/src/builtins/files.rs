// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::files
// Responsibility:   The internal file commands dir, type, copy, move, del, ren, md, rd and mklink.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The internal file commands of `cmd.exe`.
//!
//! | Command | Switches | Effect on ERRORLEVEL |
//! |---|---|---|
//! | `dir` | `/A[:attributes]`, `/B`, `/S`, `/O[:order]`, `/W`, `/L` | 0, or 1 with `File Not Found` |
//! | `type` | none | unchanged, 1 when a file is missing |
//! | `copy` | `/Y`, `/-Y`, `/A`, `/B`, `/V`, `/D`, `/N`, `/Z`; `a+b target` joins files | 0, or 1 |
//! | `move` | `/Y`, `/-Y` | 0, or 1 |
//! | `del`, `erase` | `/P`, `/F`, `/S`, `/Q`, `/A[:attributes]` | unchanged; 1 for an access error |
//! | `ren`, `rename` | none; wildcards in the new name | 0, or 1 |
//! | `md`, `mkdir` | none; several levels at once | unchanged, 1 when it exists |
//! | `rd`, `rmdir` | `/S`, `/Q` | unchanged, 1 |
//! | `mklink` | `/D`, `/H`, `/J` | unchanged, 1 |
//!
//! Every change goes through the [`FileChanges`](crate::changes::FileChanges)
//! of the interpreter. A question (`Overwrite ...?`, `Are you sure (Y/N)?`)
//! reads the answer from the standard input of the command. Paths are written
//! in the syntax of Windows; on other systems `\` is a separator like `/`.

use std::path::{Path, PathBuf};

use crate::builtins::Invocation;
use crate::builtins::core::native_path;
use crate::builtins::directory::{PATH_NOT_FOUND, resolve_directory, shown_directory};
use crate::changes::LinkKind;
use crate::interp::{Flow, Interpreter, Io, LEVEL_FAILURE};
use crate::pattern;

/// Message of a file that does not exist.
const FILE_NOT_FOUND: &str = "The system cannot find the file specified.";

/// Message of `dir` when nothing matches.
const DIR_NOT_FOUND: &str = "File Not Found";

/// Message of a syntax error of a command.
const SYNTAX: &str = "The syntax of the command is incorrect.";

/// The words of the arguments: switches (lower case, without `/`) and
/// operands (quotes removed).
#[derive(Debug, Default)]
struct Arguments {
    switches: Vec<String>,
    operands: Vec<String>,
}

impl Arguments {
    /// Whether the switch `name` (lower case) is given.
    fn has(&self, name: &str) -> bool {
        self.switches.iter().any(|switch| switch == name)
    }

    /// The value of a switch that starts with `name` (`/A:HD` gives `HD`
    /// for `a`), when the switch is given.
    fn value(&self, name: &str) -> Option<String> {
        self.switches.iter().find_map(|switch| {
            switch
                .strip_prefix(name)
                .map(|rest| rest.trim_start_matches(':').to_owned())
        })
    }
}

/// Splits the text after a command into switches and operands. Words are
/// separated by blanks, `,` and `;` outside double quotes; `/a/b` holds two
/// switches; `+` joins the operands of `copy` and is kept in its word.
fn parse_arguments(text: &str) -> Arguments {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                current.push(c);
            }
            ' ' | '\t' | ',' | ';' if !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            '/' if !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
                current.push('/');
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    let mut arguments = Arguments::default();
    for word in words {
        if let Some(switch) = word.strip_prefix('/') {
            if !switch.is_empty() {
                arguments.switches.push(switch.to_lowercase());
            }
        } else {
            arguments.operands.push(word.replace('"', ""));
        }
    }
    arguments
}

/// The full path of `text` on the host system.
fn full(text: &str) -> PathBuf {
    resolve_directory(text)
}

/// Reads an answer from standard input: the first letter, upper case, or
/// `None` at the end of the input.
fn read_answer(io: &Io) -> Option<char> {
    let line = io.read_line(0).ok()??;
    line.trim().chars().next().map(|c| c.to_ascii_uppercase())
}

/// The entries of `directory` that `name_pattern` selects, sorted without
/// regard to case: (name, is directory).
fn matching(directory: &Path, name_pattern: &str) -> Vec<(String, bool)> {
    let mut found: Vec<(String, bool)> = std::fs::read_dir(directory)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let is_directory = entry.path().is_dir();
                    pattern::matches(name_pattern, &name, None).then_some((name, is_directory))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found
}

/// The files that a specification selects: the file itself, or with
/// wildcards the matching files of its directory.
fn selected_files(spec: &str) -> Vec<PathBuf> {
    let (directory_part, name_part) = pattern::split_dir_and_pattern(spec);
    if !pattern::has_wildcards(name_part) {
        let path = full(spec);
        return if path.is_file() {
            vec![path]
        } else {
            Vec::new()
        };
    }
    let directory = if directory_part.is_empty() {
        full(".")
    } else {
        full(directory_part)
    };
    matching(&directory, name_part)
        .into_iter()
        .filter(|(_, is_directory)| !is_directory)
        .map(|(name, _)| directory.join(name))
        .collect()
}

/// The text of a path as `cmd.exe` writes it in messages.
fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// The name of the last element of a path.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The message of an error of the file system, as `cmd.exe` writes it.
fn error_message(error: &std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::NotFound => FILE_NOT_FOUND,
        std::io::ErrorKind::PermissionDenied => "Access is denied.",
        std::io::ErrorKind::AlreadyExists => {
            "A duplicate file name exists, or the file\ncannot be found."
        }
        std::io::ErrorKind::DirectoryNotEmpty => "The directory is not empty.",
        _ => "The system cannot find the path specified.",
    }
}

/// A number with the thousands separator of the English locale.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut result = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

/// The date and time of a `dir` line: `MM/DD/YYYY  hh:mm AM`.
fn listing_time(interpreter: &Interpreter, path: &Path) -> String {
    use crate::expand::modifiers::PathQuery;
    let Some(time) = interpreter.paths.modified(&path.to_string_lossy()) else {
        return " ".repeat(20);
    };
    let (hour, suffix) = match time.hour {
        0 => (12, "AM"),
        1..=11 => (time.hour, "AM"),
        12 => (12, "PM"),
        _ => (time.hour - 12, "PM"),
    };
    format!(
        "{:02}/{:02}/{:04}  {:02}:{:02} {suffix}",
        time.month, time.day, time.year, hour, time.minute
    )
}

/// One entry of a `dir` listing.
struct Entry {
    name: String,
    path: PathBuf,
    is_directory: bool,
    size: u64,
    hidden: bool,
}

/// Whether the attribute filter of `/A` admits the entry: letters `D`
/// (directory) and `H` (hidden, a name that starts with `.` on systems
/// without the attribute), each negated by a preceding `-`.
fn admits(filter: Option<&str>, entry: &Entry) -> bool {
    let Some(filter) = filter else {
        return !entry.hidden;
    };
    let mut negate = false;
    for letter in filter.chars() {
        let wanted = match letter.to_ascii_lowercase() {
            '-' => {
                negate = true;
                continue;
            }
            'd' => entry.is_directory,
            'h' => entry.hidden,
            _ => true,
        };
        if wanted == negate {
            return false;
        }
        negate = false;
    }
    true
}

/// Sorts the entries by the order letters of `/O`: `N` name, `E`
/// extension, `S` size, `D` date, `G` directories first; `-` reverses the
/// letter that follows.
fn sort_entries(entries: &mut [Entry], order: &str) {
    let order = if order.is_empty() { "gn" } else { order };
    let keys: Vec<(char, bool)> = {
        let mut keys = Vec::new();
        let mut reverse = false;
        for letter in order.chars() {
            if letter == '-' {
                reverse = true;
                continue;
            }
            keys.push((letter.to_ascii_lowercase(), reverse));
            reverse = false;
        }
        keys
    };
    entries.sort_by(|a, b| {
        for (key, reverse) in &keys {
            let ordering = match key {
                'n' => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                'e' => extension(&a.name).cmp(&extension(&b.name)),
                's' => a.size.cmp(&b.size),
                'd' => modified(&a.path).cmp(&modified(&b.path)),
                'g' => b.is_directory.cmp(&a.is_directory),
                _ => std::cmp::Ordering::Equal,
            };
            let ordering = if *reverse {
                ordering.reverse()
            } else {
                ordering
            };
            if ordering != std::cmp::Ordering::Equal {
                return ordering;
            }
        }
        std::cmp::Ordering::Equal
    });
}

/// Returns the extension of the name.
fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_lowercase())
        .unwrap_or_default()
}

/// Returns the modification time of the path, if it can be read.
fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
}

/// The entries of `directory` that `name_pattern` selects, with their sizes.
fn listing(directory: &Path, name_pattern: &str) -> Vec<Entry> {
    matching(directory, name_pattern)
        .into_iter()
        .map(|(name, is_directory)| {
            let path = directory.join(&name);
            let size = if is_directory {
                0
            } else {
                std::fs::metadata(&path).map_or(0, |metadata| metadata.len())
            };
            Entry {
                hidden: name.starts_with('.'),
                name,
                path,
                is_directory,
                size,
            }
        })
        .collect()
}

/// Options of one `dir` command.
struct DirOptions {
    bare: bool,
    recursive: bool,
    wide: bool,
    lower: bool,
    filter: Option<String>,
    order: Option<String>,
}

/// Totals of a `dir` listing.
#[derive(Default)]
struct Totals {
    files: u64,
    directories: u64,
    bytes: u64,
}

/// Lists one directory; with `/S` also the directories below it. Returns
/// the totals of what was listed.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Lists the directory and writes the entries to the output.
fn list_directory(
    interpreter: &Interpreter,
    io: &Io,
    directory: &Path,
    name_pattern: &str,
    options: &DirOptions,
    totals: &mut Totals,
) {
    list_directory_entries(interpreter, io, directory, name_pattern, options, totals);
    list_directory_step_2(interpreter, io, directory, name_pattern, options, totals);
}

/// Performs the step of `list_directory` that is number 1.
fn list_directory_entries(
    interpreter: &Interpreter,
    io: &Io,
    directory: &Path,
    name_pattern: &str,
    options: &DirOptions,
    totals: &mut Totals,
) {
    let mut entries: Vec<Entry> = listing(directory, name_pattern)
        .into_iter()
        .filter(|entry| admits(options.filter.as_deref(), entry))
        .collect();
    if let Some(order) = &options.order {
        sort_entries(&mut entries, order);
    }
    if !entries.is_empty() {
        if !options.bare {
            io.write_line(1, "").ok();
            io.write_line(1, &format!(" Directory of {}", shown_directory(directory)))
                .ok();
            io.write_line(1, "").ok();
        }
        let mut local = Totals::default();
        let mut wide_line = String::new();
        for entry in &entries {
            let name = if options.lower {
                entry.name.to_lowercase()
            } else {
                entry.name.clone()
            };
            if entry.is_directory {
                local.directories += 1;
            } else {
                local.files += 1;
                local.bytes += entry.size;
            }
            if options.bare {
                let text = if options.recursive {
                    shown(&entry.path)
                } else {
                    name
                };
                io.write_line(1, &text).ok();
            } else if options.wide {
                let cell = if entry.is_directory {
                    format!("[{name}]")
                } else {
                    name
                };
                wide_line.push_str(&format!("{cell:<18}"));
                if wide_line.len() >= 72 {
                    io.write_line(1, wide_line.trim_end()).ok();
                    wide_line.clear();
                }
            } else {
                let size = if entry.is_directory {
                    format!("{:<14}", "<DIR>")
                } else {
                    format!("{:>14}", grouped(entry.size))
                };
                io.write_line(
                    1,
                    &format!(
                        "{}    {size} {name}",
                        listing_time(interpreter, &entry.path)
                    ),
                )
                .ok();
            }
        }
        if options.wide && !wide_line.is_empty() {
            io.write_line(1, wide_line.trim_end()).ok();
        }
        if !options.bare {
            io.write_line(
                1,
                &format!(
                    "{:>16} File(s) {:>14} bytes",
                    local.files,
                    grouped(local.bytes)
                ),
            )
            .ok();
        }
        totals.files += local.files;
        totals.directories += local.directories;
        totals.bytes += local.bytes;
    }
}

/// Performs the step of `list_directory` that is number 2.
fn list_directory_step_2(
    interpreter: &Interpreter,
    io: &Io,
    directory: &Path,
    name_pattern: &str,
    options: &DirOptions,
    totals: &mut Totals,
) {
    if options.recursive {
        for (name, is_directory) in matching(directory, "*") {
            if is_directory {
                list_directory(
                    interpreter,
                    io,
                    &directory.join(name),
                    name_pattern,
                    options,
                    totals,
                );
            }
        }
    }
}

/// `dir`: lists files and directories.
pub(crate) fn dir(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let mut text = invocation.arguments.to_owned();
    if let Some(extra) = interpreter.environment().get("DIRCMD") {
        text = format!(" {extra}{text}");
    }
    let arguments = parse_arguments(&text);
    let options = DirOptions {
        bare: arguments.has("b"),
        recursive: arguments.has("s"),
        wide: arguments.has("w"),
        lower: arguments.has("l"),
        filter: arguments.value("a"),
        order: arguments.value("o"),
    };
    let specs = if arguments.operands.is_empty() {
        vec![String::from("*")]
    } else {
        arguments.operands.clone()
    };
    let mut totals = Totals::default();
    for spec in &specs {
        let path = full(spec);
        let (directory, name_pattern) = if path.is_dir() {
            (path, String::from("*"))
        } else {
            let (directory_part, name_part) = pattern::split_dir_and_pattern(spec);
            let directory = if directory_part.is_empty() {
                full(".")
            } else {
                full(directory_part)
            };
            (directory, name_part.to_owned())
        };
        if !directory.is_dir() {
            interpreter.write_error(PATH_NOT_FOUND);
            return interpreter.finish(LEVEL_FAILURE);
        }
        list_directory(
            interpreter,
            &invocation.io,
            &directory,
            &name_pattern,
            &options,
            &mut totals,
        );
    }
    if totals.files + totals.directories == 0 {
        interpreter.write_error(DIR_NOT_FOUND);
        return interpreter.finish(LEVEL_FAILURE);
    }
    if !options.bare {
        if options.recursive {
            invocation.io.write_line(1, "").ok();
            invocation.io.write_line(1, "     Total Files Listed:").ok();
            invocation
                .io
                .write_line(
                    1,
                    &format!(
                        "{:>16} File(s) {:>14} bytes",
                        totals.files,
                        grouped(totals.bytes)
                    ),
                )
                .ok();
        }
        invocation
            .io
            .write_line(1, &format!("{:>16} Dir(s)", totals.directories))
            .ok();
    }
    interpreter.finish(0)
}

/// `type`: writes the content of files. With several files each one is
/// preceded on standard error by its name.
pub(crate) fn type_command(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    if arguments.operands.is_empty() {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let mut files = Vec::new();
    for spec in &arguments.operands {
        let selected = selected_files(spec);
        if selected.is_empty() {
            interpreter.write_error(FILE_NOT_FOUND);
            let _ = interpreter.finish(LEVEL_FAILURE);
            if !pattern::has_wildcards(spec) {
                interpreter.write_error(&format!("Error occurred while processing: {spec}."));
            }
            continue;
        }
        files.extend(selected);
    }
    let headers = files.len() > 1;
    for file in &files {
        if headers {
            invocation
                .io
                .write_text(2, &format!("\r\n{}\r\n\r\n\r\n", file_name(file)))
                .ok();
        }
        match std::fs::read(file) {
            Ok(bytes) => {
                invocation.io.write_bytes(1, &bytes).ok();
            }
            Err(error) => {
                interpreter.write_error(error_message(&error));
                let _ = interpreter.finish(LEVEL_FAILURE);
            }
        }
    }
    Flow::Next
}

/// The answer to `Overwrite ...? (Yes/No/All)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Overwrite {
    /// Replace this file.
    Yes,
    /// Skip this file.
    No,
    /// Replace this file and every following one without asking.
    All,
}

/// Asks whether `target` may be replaced; anything but `Y` or `A` skips it.
fn ask_overwrite(io: &Io, target: &Path) -> Overwrite {
    io.write_text(1, &format!("Overwrite {}? (Yes/No/All): ", shown(target)))
        .ok();
    match read_answer(io) {
        Some('Y') => Overwrite::Yes,
        Some('A') => Overwrite::All,
        _ => Overwrite::No,
    }
}

/// Whether `copy` and `move` ask before they replace a file: `/Y` and
/// `/-Y` decide, then the variable `COPYCMD`; a command typed at the prompt
/// asks, a batch file does not.
fn confirms(interpreter: &Interpreter, arguments: &Arguments) -> bool {
    if arguments.has("y") {
        return false;
    }
    if arguments.has("-y") {
        return true;
    }
    match interpreter
        .environment()
        .get("COPYCMD")
        .map(str::to_lowercase)
    {
        Some(value) if value.contains("/-y") => true,
        Some(value) if value.contains("/y") => false,
        _ => interpreter
            .frames
            .last()
            .is_some_and(|frame| frame.is_line()),
    }
}

/// The target of one source of `copy` or `move`: the target directory joined
/// with the name of the source, or the target itself.
fn target_for(source: &Path, target: &Path, target_is_directory: bool) -> PathBuf {
    if target_is_directory {
        target.join(source.file_name().unwrap_or_default())
    } else {
        target.to_path_buf()
    }
}

/// `copy`: copies files, or joins them with `+`.
pub(crate) fn copy(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    if arguments.operands.is_empty() {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let mut operands = arguments.operands.clone();
    let joined = operands.iter().any(|operand| operand.contains('+'));
    let target_text = if operands.len() > 1 {
        operands.pop()
    } else {
        None
    };
    let source_text = operands.join("");
    let sources: Vec<PathBuf> = source_text
        .split('+')
        .filter(|part| !part.is_empty())
        .flat_map(selected_files)
        .collect();
    if sources.is_empty() {
        interpreter.write_error(FILE_NOT_FOUND);
        invocation
            .io
            .write_line(1, "        0 file(s) copied.")
            .ok();
        return interpreter.finish(LEVEL_FAILURE);
    }
    let target = target_text.map_or_else(|| full("."), |text| full(&text));
    let changes = std::sync::Arc::clone(&interpreter.changes);
    let mut confirm = confirms(interpreter, &arguments);
    if joined {
        let Some(first_source) = sources.first() else {
            return interpreter.finish(LEVEL_FAILURE);
        };
        let target_file = target_for(first_source, &target, target.is_dir());
        let mut content = Vec::new();
        for source in &sources {
            invocation.io.write_line(1, &file_name(source)).ok();
            match std::fs::read(source) {
                Ok(bytes) => content.extend_from_slice(&bytes),
                Err(error) => {
                    interpreter.write_error(error_message(&error));
                    return interpreter.finish(LEVEL_FAILURE);
                }
            }
        }
        if let Err(error) = changes.write_file(&target_file, &content) {
            interpreter.write_error(error_message(&error));
            return interpreter.finish(LEVEL_FAILURE);
        }
        invocation
            .io
            .write_line(1, "        1 file(s) copied.")
            .ok();
        return interpreter.finish(0);
    }
    let target_is_directory = target.is_dir();
    let several = sources.len() > 1;
    let mut copied = 0_u64;
    let mut failed = false;
    for source in &sources {
        let target_file = target_for(source, &target, target_is_directory);
        if target_file == *source {
            interpreter.write_error("The file cannot be copied onto itself.");
            failed = true;
            continue;
        }
        if several {
            invocation.io.write_line(1, &shown(source)).ok();
        }
        if confirm && target_file.exists() {
            match ask_overwrite(&invocation.io, &target_file) {
                Overwrite::No => continue,
                Overwrite::All => confirm = false,
                Overwrite::Yes => {}
            }
        }
        match changes.copy_file(source, &target_file) {
            Ok(()) => copied += 1,
            Err(error) => {
                interpreter.write_error(error_message(&error));
                failed = true;
            }
        }
    }
    invocation
        .io
        .write_line(1, &format!("{copied:>9} file(s) copied."))
        .ok();
    interpreter.finish(if failed && copied == 0 {
        LEVEL_FAILURE
    } else {
        0
    })
}

/// `move`: moves files and directories, or renames a directory.
pub(crate) fn move_command(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    let mut operands = arguments.operands.clone();
    if operands.is_empty() {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let target = if operands.len() > 1 {
        full(&operands.pop().unwrap_or_default())
    } else {
        full(".")
    };
    let mut sources = Vec::new();
    for spec in &operands {
        let path = full(spec);
        if path.is_dir() {
            sources.push(path);
        } else {
            sources.extend(selected_files(spec));
        }
    }
    if sources.is_empty() {
        interpreter.write_error(FILE_NOT_FOUND);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let changes = std::sync::Arc::clone(&interpreter.changes);
    let mut confirm = confirms(interpreter, &arguments);
    let target_is_directory = target.is_dir();
    let mut moved = 0_u64;
    let mut failed = false;
    for source in &sources {
        let target_path = target_for(source, &target, target_is_directory);
        if target_path.is_file() && source.is_file() {
            if confirm {
                match ask_overwrite(&invocation.io, &target_path) {
                    Overwrite::No => continue,
                    Overwrite::All => confirm = false,
                    Overwrite::Yes => {}
                }
            }
            if let Err(error) = changes.remove_file(&target_path) {
                interpreter.write_error(error_message(&error));
                failed = true;
                continue;
            }
        }
        match changes.rename(source, &target_path) {
            Ok(()) => moved += 1,
            Err(error) => {
                interpreter.write_error(error_message(&error));
                failed = true;
            }
        }
    }
    if sources.iter().all(|source| !source.is_dir()) || moved > 0 {
        let single_directory = match sources.as_slice() {
            [only] => only.is_dir(),
            _ => false,
        };
        let noun = if single_directory && target.is_dir() {
            "dir(s)"
        } else {
            "file(s)"
        };
        invocation
            .io
            .write_line(1, &format!("{moved:>9} {noun} moved."))
            .ok();
    }
    interpreter.finish(if failed { LEVEL_FAILURE } else { 0 })
}

/// `del`, `erase`: removes files.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Runs the DEL command.
pub(crate) fn del(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    if arguments.operands.is_empty() {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let quiet = arguments.has("q");
    let prompt_each = arguments.has("p");
    let recursive = arguments.has("s");
    let filter = arguments.value("a");
    let changes = std::sync::Arc::clone(&interpreter.changes);
    let mut access_error = false;
    for spec in &arguments.operands {
        let path = full(spec);
        let (directory, name_pattern) = if path.is_dir() {
            (path.clone(), String::from("*"))
        } else {
            let (directory_part, name_part) = pattern::split_dir_and_pattern(spec);
            let directory = if directory_part.is_empty() {
                full(".")
            } else {
                full(directory_part)
            };
            (directory, name_part.to_owned())
        };
        let everything = name_pattern == "*" || name_pattern == "*.*";
        if everything && !quiet && !prompt_each {
            invocation
                .io
                .write_text(
                    1,
                    &format!("{}\\*, Are you sure (Y/N)? ", shown_directory(&directory)),
                )
                .ok();
            if read_answer(&invocation.io) != Some('Y') {
                continue;
            }
        }
        let mut directories = vec![directory.clone()];
        if recursive {
            let mut index = 0;
            while let Some(current) = directories.get(index).cloned() {
                for (name, is_directory) in matching(&current, "*") {
                    if is_directory {
                        directories.push(current.join(name));
                    }
                }
                index += 1;
            }
        }
        let mut found = false;
        for current in &directories {
            for entry in listing(current, &name_pattern) {
                if entry.is_directory || !admits(filter.as_deref(), &entry) {
                    continue;
                }
                found = true;
                if prompt_each {
                    invocation
                        .io
                        .write_text(1, &format!("{}, Delete (Y/N)? ", shown(&entry.path)))
                        .ok();
                    if read_answer(&invocation.io) != Some('Y') {
                        continue;
                    }
                }
                match changes.remove_file(&entry.path) {
                    Ok(()) => {
                        if recursive {
                            invocation
                                .io
                                .write_line(1, &format!("Deleted file - {}", shown(&entry.path)))
                                .ok();
                        }
                    }
                    Err(error) => {
                        interpreter.write_error(&format!(
                            "{}\n{}",
                            shown(&entry.path),
                            error_message(&error)
                        ));
                        access_error = true;
                    }
                }
            }
        }
        if !found {
            interpreter.write_error(&format!(
                "Could Not Find {}",
                shown(&directory.join(&name_pattern))
            ));
        }
    }
    if access_error {
        interpreter.finish(LEVEL_FAILURE)
    } else {
        interpreter.finish_keep()
    }
}

/// `ren`, `rename`: renames a file or a directory; `*` and `?` in the new
/// name keep the characters of the old one.
pub(crate) fn ren(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    let [source_spec, new_name] = arguments.operands.as_slice() else {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    };
    if new_name.contains(['\\', '/']) {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let path = full(source_spec);
    let sources = if path.exists() && !pattern::has_wildcards(source_spec) {
        vec![path]
    } else {
        selected_files(source_spec)
    };
    if sources.is_empty() {
        interpreter.write_error(FILE_NOT_FOUND);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let changes = std::sync::Arc::clone(&interpreter.changes);
    let mut failed = false;
    for source in sources {
        let renamed = apply_rename_pattern(&file_name(&source), new_name);
        let target = source.with_file_name(&renamed);
        if target.exists() {
            interpreter.write_error("A duplicate file name exists, or the file\ncannot be found.");
            failed = true;
            continue;
        }
        if let Err(error) = changes.rename(&source, &target) {
            interpreter.write_error(error_message(&error));
            failed = true;
        }
    }
    interpreter.finish(if failed { LEVEL_FAILURE } else { 0 })
}

/// The new name of `name` for the pattern of `ren`: `?` keeps the character
/// at its place, `*` keeps the rest of the old name up to the character
/// that follows the star in the pattern.
pub(crate) fn apply_rename_pattern(name: &str, rename_pattern: &str) -> String {
    let old: Vec<char> = name.chars().collect();
    let new: Vec<char> = rename_pattern.chars().collect();
    let mut result = String::new();
    let mut position = 0;
    let mut index = 0;
    while let Some(&pattern_char) = new.get(index) {
        match pattern_char {
            '?' => {
                if let Some(c) = old.get(position)
                    && *c != '.'
                {
                    result.push(*c);
                    position += 1;
                }
            }
            '*' => {
                let stop = new.get(index + 1).copied();
                while let Some(c) = old.get(position) {
                    if Some(*c) == stop {
                        let later = old.get(position + 1..).is_some_and(|rest| rest.contains(c));
                        if !later {
                            break;
                        }
                    }
                    result.push(*c);
                    position += 1;
                }
            }
            '.' => {
                result.push('.');
                while let Some(c) = old.get(position) {
                    position += 1;
                    if *c == '.' {
                        break;
                    }
                }
            }
            c => {
                result.push(c);
                if old.get(position).is_some_and(|o| *o != '.') {
                    position += 1;
                }
            }
        }
        index += 1;
    }
    result.trim_end_matches('.').to_owned()
}

/// `md`, `mkdir`: creates directories, with every missing level.
pub(crate) fn md(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    if arguments.operands.is_empty() {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let changes = std::sync::Arc::clone(&interpreter.changes);
    let mut failed = false;
    for name in &arguments.operands {
        let path = full(name);
        if path.exists() {
            interpreter.write_error(&format!("A subdirectory or file {name} already exists."));
            failed = true;
            continue;
        }
        if let Err(error) = changes.create_directory(&path) {
            interpreter.write_error(error_message(&error));
            failed = true;
        }
    }
    if failed {
        interpreter.finish(LEVEL_FAILURE)
    } else {
        interpreter.finish_keep()
    }
}

/// `rd`, `rmdir`: removes directories; `/S` with their content, after a
/// question unless `/Q` is given.
pub(crate) fn rd(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    if arguments.operands.is_empty() {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let recursive = arguments.has("s");
    let quiet = arguments.has("q");
    let changes = std::sync::Arc::clone(&interpreter.changes);
    let mut failed = false;
    for name in &arguments.operands {
        let path = full(name);
        if !path.is_dir() {
            let message = if path.exists() {
                "The directory name is invalid."
            } else {
                FILE_NOT_FOUND
            };
            interpreter.write_error(message);
            failed = true;
            continue;
        }
        if recursive && !quiet {
            invocation
                .io
                .write_text(1, &format!("{name}, Are you sure (Y/N)? "))
                .ok();
            if read_answer(&invocation.io) != Some('Y') {
                continue;
            }
        }
        if let Err(error) = changes.remove_directory(&path, recursive) {
            interpreter.write_error(error_message(&error));
            failed = true;
        }
    }
    if failed {
        interpreter.finish(LEVEL_FAILURE)
    } else {
        interpreter.finish_keep()
    }
}

/// `mklink`: creates a symbolic link, a hard link or a junction.
pub(crate) fn mklink(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = parse_arguments(invocation.arguments);
    let [link, target] = arguments.operands.as_slice() else {
        interpreter.write_error(SYNTAX);
        return interpreter.finish(LEVEL_FAILURE);
    };
    let (kind, description) = if arguments.has("h") {
        (LinkKind::Hard, "Hardlink created for")
    } else if arguments.has("j") {
        (LinkKind::Junction, "Junction created for")
    } else if arguments.has("d") {
        (LinkKind::DirectorySymbolic, "symbolic link created for")
    } else {
        (LinkKind::FileSymbolic, "symbolic link created for")
    };
    let link_path = full(link);
    if link_path.exists() {
        interpreter.write_error("Cannot create a file when that file already exists.");
        return interpreter.finish(LEVEL_FAILURE);
    }
    let target_path = native_path(target);
    let changes = std::sync::Arc::clone(&interpreter.changes);
    match changes.create_link(&link_path, &target_path, kind) {
        Ok(()) => {
            invocation
                .io
                .write_line(1, &format!("{description} {link} <<===>> {target}"))
                .ok();
            interpreter.finish_keep()
        }
        Err(error) => {
            interpreter.write_error(error_message(&error));
            interpreter.finish(LEVEL_FAILURE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: arguments split into switches and operands.
    #[test]
    fn arguments_split_into_switches_and_operands() {
        let arguments = parse_arguments(" /s/q \"a b\",c /A:-H");
        assert_eq!(arguments.switches, vec!["s", "q", "a:-h"]);
        assert_eq!(arguments.operands, vec!["a b", "c"]);
        assert_eq!(arguments.value("a").as_deref(), Some("-h"));
    }

    /// Covers the case: numbers are grouped by thousands.
    #[test]
    fn numbers_are_grouped_by_thousands() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }

    /// Covers the case: rename patterns keep the characters of the old name.
    #[test]
    fn rename_patterns_keep_the_characters_of_the_old_name() {
        assert_eq!(apply_rename_pattern("report.txt", "*.bak"), "report.bak");
        assert_eq!(apply_rename_pattern("a1.txt", "b?.txt"), "b1.txt");
        assert_eq!(apply_rename_pattern("note.txt", "new.md"), "new.md");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
