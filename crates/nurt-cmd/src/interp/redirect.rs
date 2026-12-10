// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp::redirect
// Responsibility:   Phase 6: opening of redirections to files and devices over the handle table.
// Dependencies:     builtins, interp, parse
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 6: the redirections of a command.
//!
//! [`open_all`] applies the redirections of a command from left to right to a
//! copy of the handle table, so that `>file 2>&1` sends both handles to the
//! file and `2>&1 >file` sends only handle 1 to it. A target is a file, or a
//! device: `nul` discards output and gives empty input, `con` is the console
//! of the process (the standard output or input), and `aux`, `prn`,
//! `com1` to `com9` and `lpt1` to `lpt9` are treated like `nul`. A device
//! name counts in every directory and with any extension (`nul.txt`).
//!
//! Opening a file here is creating or extending a file and is not an
//! operation of the log of `nurt-trash`; the log covers the file
//! commands of the interpreter.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};

use crate::builtins::core::{native_path, unquote};
use crate::interp::Io;
use crate::parse::ast::{Redirection, RedirectionKind};

/// Message for a handle that is not open.
const INVALID_HANDLE: &str = "The handle is invalid.";

/// Applies `redirections` to a copy of `base` and returns the new table.
/// `console` is the table that `con` refers to.
///
/// # Errors
///
/// Returns the message of `cmd.exe` for the first redirection that cannot be
/// opened.
pub(crate) fn open_all(
    base: &Io,
    console: &Io,
    redirections: &[Redirection],
) -> Result<Io, String> {
    let mut io = base.clone();
    for redirection in redirections {
        apply(&mut io, console, redirection)?;
    }
    Ok(io)
}

/// Applies the redirection to the handles.
fn apply(io: &mut Io, console: &Io, redirection: &Redirection) -> Result<(), String> {
    let handle = redirection.handle;
    match &redirection.kind {
        RedirectionKind::Read(target) => {
            let name = unquote(target);
            if is_device(&name) {
                if device_stem(&name) == "con" {
                    io.copy_from(handle, console, 0);
                } else {
                    io.set_input(handle, Box::new(io::empty()));
                }
            } else {
                let file = File::open(native_path(&name))
                    .map_err(|error| describe_error(&error, false))?;
                let reader: Box<dyn Read + Send> = Box::new(file);
                io.set_input(handle, reader);
            }
        }
        RedirectionKind::Write(target) => {
            open_output(io, console, handle, &unquote(target), false)?
        }
        RedirectionKind::Append(target) => {
            open_output(io, console, handle, &unquote(target), true)?
        }
        RedirectionKind::DuplicateOutput(source) => {
            if !io.is_output(*source) {
                return Err(INVALID_HANDLE.to_owned());
            }
            io.duplicate(handle, *source);
        }
        RedirectionKind::DuplicateInput(source) => {
            if !io.is_input(*source) {
                return Err(INVALID_HANDLE.to_owned());
            }
            io.duplicate(handle, *source);
        }
        RedirectionKind::Close => io.close(handle),
    }
    Ok(())
}

/// Opens the output file of the redirection for the handle.
fn open_output(
    io: &mut Io,
    console: &Io,
    handle: u8,
    name: &str,
    append: bool,
) -> Result<(), String> {
    if is_device(name) {
        if device_stem(name) == "con" {
            io.copy_from(handle, console, 1);
        } else {
            let sink: Box<dyn Write + Send> = Box::new(io::sink());
            io.set_output(handle, sink);
        }
        return Ok(());
    }
    let path = native_path(name);
    let opened = if append {
        OpenOptions::new().create(true).append(true).open(&path)
    } else {
        File::create(&path)
    };
    match opened {
        Ok(file) => {
            let writer: Box<dyn Write + Send> = Box::new(file);
            io.set_output(handle, writer);
            Ok(())
        }
        Err(error) => Err(describe_error(&error, true)),
    }
}

/// The message of `cmd.exe` for a file that cannot be opened.
fn describe_error(error: &io::Error, writing: bool) -> String {
    let text = match error.kind() {
        io::ErrorKind::NotFound if writing => "The system cannot find the path specified.",
        io::ErrorKind::NotFound => "The system cannot find the file specified.",
        io::ErrorKind::PermissionDenied => "Access is denied.",
        _ => "The process cannot access the file because it is being used by another process.",
    };
    text.to_owned()
}

/// The last part of `name` without its extension, in lower case and without
/// trailing blanks and colons: `C:\x\NUL.txt` gives `nul`.
fn device_stem(name: &str) -> String {
    let last = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let stem = last.split('.').next().unwrap_or(last);
    stem.trim_end_matches([' ', ':']).to_ascii_lowercase()
}

/// Whether `name` is the name of a device.
fn is_device(name: &str) -> bool {
    let stem = device_stem(name);
    if matches!(stem.as_str(), "nul" | "con" | "aux" | "prn") {
        return true;
    }
    let numbered = stem.starts_with("com") || stem.starts_with("lpt");
    numbered
        && stem.len() == 4
        && stem
            .as_bytes()
            .get(3)
            .is_some_and(|digit| (b'1'..=b'9').contains(digit))
}

/// The redirections written back as text, for the display of echo.
pub(crate) fn describe(redirections: &[Redirection]) -> String {
    let parts: Vec<String> = redirections.iter().map(describe_one).collect();
    parts.join(" ")
}

/// Returns the text that describes the redirection.
fn describe_one(redirection: &Redirection) -> String {
    let (default, text) = match &redirection.kind {
        RedirectionKind::Read(target) => (0, format!("<{target}")),
        RedirectionKind::Write(target) => (1, format!(">{target}")),
        RedirectionKind::Append(target) => (1, format!(">>{target}")),
        RedirectionKind::DuplicateOutput(source) => (1, format!(">&{source}")),
        RedirectionKind::DuplicateInput(source) => (0, format!("<&{source}")),
        RedirectionKind::Close => (1, ">&-".to_owned()),
    };
    if redirection.handle == default {
        text
    } else {
        format!("{}{text}", redirection.handle)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
