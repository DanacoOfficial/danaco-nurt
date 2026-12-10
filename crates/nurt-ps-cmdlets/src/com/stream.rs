// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::com::stream
// Responsibility:   The TextStream object of Scripting.FileSystemObject.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `TextStream` object of `Scripting.FileSystemObject`.
//!
//! A stream for reading holds the text of the file, read when the stream is
//! opened. A stream for writing or appending collects the text and writes it
//! with `write <path> <text> mode: append` when it is closed, released or
//! grows beyond 64 KiB; opening a stream for writing creates or truncates the
//! file at once with `write <path> "" mode: overwrite`, as the real object
//! does. Text is written as UTF-8; a stream opened as Unicode is created as
//! UTF-16 with a byte order mark.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use nurt_ps_runtime::{
    CallContext, GatewayOptions, MemberInfo, RuntimeError, SystemGateway, Value,
};
use parking_lot::Mutex;

use super::paths::{decode_text, file_not_found, text_arg};
use super::{Node, wrap};
use crate::admin::support::{Prog, run_on};

/// Size of the collected text after which it is written.
const FLUSH_LIMIT: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Read,
    Write,
}

struct State {
    mode: Mode,
    path: String,
    text: String,
    position: usize,
    line: i64,
    column: i64,
    buffer: String,
    closed: bool,
    gateway: Option<Arc<dyn SystemGateway>>,
    location: PathBuf,
    environment: Vec<(String, String)>,
}

/// The `TextStream` of a file.
pub(crate) struct TextStream {
    state: Mutex<State>,
}

impl fmt::Debug for TextStream {
    /// Writes the debug form of the stream to the formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.lock();
        f.debug_struct("TextStream")
            .field("path", &state.path)
            .field("mode", &state.mode)
            .field("closed", &state.closed)
            .finish()
    }
}

/// Builds the error for the invalid file mode.
fn bad_file_mode() -> RuntimeError {
    RuntimeError::new("System.IO.IOException", "Bad file mode").with_id("BadFileMode")
}

/// Builds the error for the read past the end of the stream.
fn past_end() -> RuntimeError {
    RuntimeError::new("System.IO.EndOfStreamException", "Input past end of file")
        .with_id("InputPastEndOfFile")
}

/// Builds the error for the closed stream.
fn closed_stream() -> RuntimeError {
    RuntimeError::new("System.ObjectDisposedException", "Bad file name or number")
        .with_id("StreamClosed")
}

/// Writes the collected text; the gateway call of one flush.
fn flush(state: &mut State) -> Result<(), RuntimeError> {
    if state.buffer.is_empty() {
        return Ok(());
    }
    let Some(gateway) = state.gateway.clone() else {
        state.buffer.clear();
        return Ok(());
    };
    let program = Prog::new("write")
        .pos(&state.path)
        .pos(&state.buffer)
        .word("mode", "append")
        .word("line_ending", "keep")
        .build();
    let options = GatewayOptions {
        preview: false,
        base: Some(state.location.clone()),
        environment: state.environment.clone(),
    };
    gateway.run_program(&program, &options)?;
    state.buffer.clear();
    Ok(())
}

impl Drop for TextStream {
    /// Writes the pending data when the stream is dropped.
    fn drop(&mut self) {
        let mut state = self.state.lock();
        if !state.closed && state.mode == Mode::Write {
            flush(&mut state).ok();
        }
    }
}

/// Opens `path` for reading.
///
/// # Errors
///
/// `File not found` when the file does not exist.
pub(crate) fn open_read(cx: &mut dyn CallContext, path: &str) -> Result<Value, RuntimeError> {
    let resolved = cx.resolve_path(path);
    let bytes = std::fs::read(&resolved).map_err(|_| file_not_found(path))?;
    Ok(wrap(TextStream {
        state: Mutex::new(State {
            mode: Mode::Read,
            path: resolved.to_string_lossy().into_owned(),
            text: decode_text(&bytes),
            position: 0,
            line: 1,
            column: 1,
            buffer: String::new(),
            closed: false,
            gateway: None,
            location: PathBuf::new(),
            environment: Vec::new(),
        }),
    }))
}

/// A stream for reading over `text` that is not a file: the standard output
/// and error of `WshScriptExec`.
pub(crate) fn read_text(text: String) -> Value {
    wrap(TextStream {
        state: Mutex::new(State {
            mode: Mode::Read,
            path: String::new(),
            text,
            position: 0,
            line: 1,
            column: 1,
            buffer: String::new(),
            closed: false,
            gateway: None,
            location: PathBuf::new(),
            environment: Vec::new(),
        }),
    })
}

/// Opens `path` for writing, or for appending when `append` is set. A file
/// that must be created or truncated is written at once.
///
/// # Errors
///
/// The error of the engine, and `File not found` for a missing file that
/// `create` does not allow.
pub(crate) fn open_write(
    cx: &mut dyn CallContext,
    path: &str,
    append: bool,
    create: bool,
    unicode: bool,
) -> Result<Value, RuntimeError> {
    let resolved = cx.resolve_path(path);
    let text = resolved.to_string_lossy().into_owned();
    let exists = resolved.exists();
    if !exists && !create {
        return Err(file_not_found(path));
    }
    if !exists || !append {
        let mut program = Prog::new("write")
            .pos(&text)
            .pos("")
            .word("mode", "overwrite");
        if unicode {
            program = program.str("encoding", "utf-16le").bool("bom", true);
        }
        run_on(&*cx, "write", &program.build(), false)?;
    }
    let gateway = crate::admin::support::gateway(&*cx, "write")?;
    Ok(wrap(TextStream {
        state: Mutex::new(State {
            mode: Mode::Write,
            path: text,
            text: String::new(),
            position: 0,
            line: 1,
            column: 1,
            buffer: String::new(),
            closed: false,
            gateway: Some(gateway),
            location: cx.location(),
            environment: cx.environment(),
        }),
    }))
}

/// Advances the position of the stream by the consumed text.
fn advance(state: &mut State, consumed: &str) {
    for character in consumed.chars() {
        if character == '\n' {
            state.line += 1;
            state.column = 1;
        } else {
            state.column += 1;
        }
    }
    state.position += consumed.len();
}

impl TextStream {
    /// Checks that the stream can be read.
    fn reading(state: &State) -> Result<(), RuntimeError> {
        if state.closed {
            return Err(closed_stream());
        }
        if state.mode != Mode::Read {
            return Err(bad_file_mode());
        }
        Ok(())
    }

    /// Checks that the stream can be written.
    fn writing(state: &State) -> Result<(), RuntimeError> {
        if state.closed {
            return Err(closed_stream());
        }
        if state.mode != Mode::Write {
            return Err(bad_file_mode());
        }
        Ok(())
    }

    /// Writes the text to the stream.
    fn write_text(state: &mut State, text: &str) -> Result<(), RuntimeError> {
        Self::writing(state)?;
        state.buffer.push_str(text);
        for character in text.chars() {
            if character == '\n' {
                state.line += 1;
                state.column = 1;
            } else {
                state.column += 1;
            }
        }
        if state.buffer.len() > FLUSH_LIMIT {
            flush(state)?;
        }
        Ok(())
    }
}

impl Node for TextStream {
    /// Returns the class name of the text stream object.
    fn class(&self) -> &'static str {
        "TextStream"
    }

    /// Returns the members of the text stream object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("AtEndOfLine", "bool AtEndOfLine {get;}"),
            MemberInfo::property("AtEndOfStream", "bool AtEndOfStream {get;}"),
            MemberInfo::property("Column", "int Column {get;}"),
            MemberInfo::property("Line", "int Line {get;}"),
            MemberInfo::method("Close", "void Close ()"),
            MemberInfo::method("Read", "string Read (int)"),
            MemberInfo::method("ReadAll", "string ReadAll ()"),
            MemberInfo::method("ReadLine", "string ReadLine ()"),
            MemberInfo::method("Skip", "void Skip (int)"),
            MemberInfo::method("SkipLine", "void SkipLine ()"),
            MemberInfo::method("Write", "void Write (string)"),
            MemberInfo::method("WriteBlankLines", "void WriteBlankLines (int)"),
            MemberInfo::method("WriteLine", "void WriteLine (string)"),
        ]
    }

    /// Returns the value of the property.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = cx;
        let state = self.state.lock();
        match name.to_ascii_lowercase().as_str() {
            "atendofstream" => {
                Self::reading(&state)?;
                Ok(Some(Value::Bool(state.position >= state.text.len())))
            }
            "atendofline" => {
                Self::reading(&state)?;
                let rest = &state.text[state.position..];
                Ok(Some(Value::Bool(
                    rest.is_empty() || rest.starts_with(['\r', '\n']),
                )))
            }
            "line" => Ok(Some(Value::Int32(
                i32::try_from(state.line).unwrap_or(i32::MAX),
            ))),
            "column" => Ok(Some(Value::Int32(
                i32::try_from(state.column).unwrap_or(i32::MAX),
            ))),
            _ => Ok(None),
        }
    }

    /// Calls the method of the text stream object.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let mut state = self.state.lock();
        match name.to_ascii_lowercase().as_str() {
            "readline" => {
                Self::reading(&state)?;
                if state.position >= state.text.len() {
                    return Err(past_end());
                }
                let rest = state.text[state.position..].to_owned();
                let (line, consumed) = match rest.find('\n') {
                    Some(end) => (rest[..end].trim_end_matches('\r').to_owned(), end + 1),
                    None => (rest.clone(), rest.len()),
                };
                advance(&mut state, &rest[..consumed]);
                Ok(Some(Value::from(line)))
            }
            "readall" => {
                Self::reading(&state)?;
                let rest = state.text[state.position..].to_owned();
                advance(&mut state, &rest);
                Ok(Some(Value::from(rest)))
            }
            "read" => {
                Self::reading(&state)?;
                let count = super::paths::int_arg(args, 0)
                    .and_then(|number| usize::try_from(number).ok())
                    .ok_or_else(|| super::paths::missing_argument("Read"))?;
                if state.position >= state.text.len() {
                    return Err(past_end());
                }
                let rest = state.text[state.position..].to_owned();
                let taken: String = rest.chars().take(count).collect();
                advance(&mut state, &taken);
                Ok(Some(Value::from(taken)))
            }
            "skip" => {
                Self::reading(&state)?;
                let count = super::paths::int_arg(args, 0)
                    .and_then(|number| usize::try_from(number).ok())
                    .ok_or_else(|| super::paths::missing_argument("Skip"))?;
                let rest = state.text[state.position..].to_owned();
                let taken: String = rest.chars().take(count).collect();
                advance(&mut state, &taken);
                Ok(Some(Value::AutomationNull))
            }
            "skipline" => {
                Self::reading(&state)?;
                if state.position >= state.text.len() {
                    return Err(past_end());
                }
                let rest = state.text[state.position..].to_owned();
                let consumed = rest.find('\n').map_or(rest.len(), |end| end + 1);
                advance(&mut state, &rest[..consumed]);
                Ok(Some(Value::AutomationNull))
            }
            "write" => {
                let text = text_arg(cx, args, 0).unwrap_or_default();
                Self::write_text(&mut state, &text)?;
                Ok(Some(Value::AutomationNull))
            }
            "writeline" => {
                let mut text = text_arg(cx, args, 0).unwrap_or_default();
                text.push_str("\r\n");
                Self::write_text(&mut state, &text)?;
                Ok(Some(Value::AutomationNull))
            }
            "writeblanklines" => {
                let count = super::paths::int_arg(args, 0)
                    .and_then(|number| usize::try_from(number).ok())
                    .ok_or_else(|| super::paths::missing_argument("WriteBlankLines"))?;
                Self::write_text(&mut state, &"\r\n".repeat(count))?;
                Ok(Some(Value::AutomationNull))
            }
            "close" => {
                if !state.closed {
                    if state.mode == Mode::Write {
                        flush(&mut state)?;
                    }
                    state.closed = true;
                }
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the text form of the object.
    fn text(&self) -> String {
        "System.__ComObject".to_owned()
    }

    /// Closes the stream and writes the pending data.
    fn dispose(&self) {
        let mut state = self.state.lock();
        if !state.closed {
            if state.mode == Mode::Write {
                flush(&mut state).ok();
            }
            state.closed = true;
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
