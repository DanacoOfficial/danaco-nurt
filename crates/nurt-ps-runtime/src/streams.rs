// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::streams
// Responsibility:   Output streams, redirections, preferences and non-terminating errors.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The output streams.
//!
//! A script writes to seven streams: success, error, warning, verbose, debug,
//! information and progress. A command redirects them with `>`, `2>`, `3>`,
//! `*>`, `2>&1` and the like; the redirections of the commands being run form
//! a stack and a write consults the innermost command that redirects the
//! stream. Without a redirection the text goes to the host. The preference
//! variables (`$ErrorActionPreference`, `$WarningPreference`, …) decide
//! whether a message is shown, silenced or turned into a terminating error.

use std::sync::Arc;

use nurt_ps_syntax::RedirectionStream;
use nurt_ps_syntax::ast::{RedirectionAst, StatementAst};

use crate::context::HostStream;
use crate::error::{ErrorCategory, RuntimeError};
use crate::errors::{concise_view, error_record_value};
use crate::interp::{Flow, Interp, R, RedirectFile, RedirectFrame, Route, Sink};
use crate::psobject::PsObject;
use crate::value::Value;

/// One of the streams of a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stream {
    /// Error records.
    Error,
    /// Warnings.
    Warning,
    /// Verbose messages.
    Verbose,
    /// Debug messages.
    Debug,
    /// Information records and `Write-Host`.
    Information,
    /// Progress records.
    Progress,
}

impl Stream {
    /// Returns the index of the stream.
    fn index(self) -> usize {
        match self {
            Stream::Error => 2,
            Stream::Warning => 3,
            Stream::Verbose => 4,
            Stream::Debug => 5,
            Stream::Information => 6,
            Stream::Progress => 0,
        }
    }

    /// Returns the name of the preference variable of the stream.
    fn preference_variable(self) -> Option<&'static str> {
        match self {
            Stream::Error => Some("ErrorActionPreference"),
            Stream::Warning => Some("WarningPreference"),
            Stream::Verbose => Some("VerbosePreference"),
            Stream::Debug => Some("DebugPreference"),
            Stream::Information => Some("InformationPreference"),
            Stream::Progress => Some("ProgressPreference"),
        }
    }

    /// Returns the type name of the record of the stream.
    fn record_type(self) -> &'static str {
        match self {
            Stream::Error => "System.Management.Automation.ErrorRecord",
            Stream::Warning => "System.Management.Automation.WarningRecord",
            Stream::Verbose => "System.Management.Automation.VerboseRecord",
            Stream::Debug => "System.Management.Automation.DebugRecord",
            Stream::Information => "System.Management.Automation.InformationRecord",
            Stream::Progress => "System.Management.Automation.ProgressRecord",
        }
    }
}

/// An empty set of routes: every stream follows the outer redirection.
fn default_routes() -> [Route; 7] {
    [
        Route::Default,
        Route::Default,
        Route::Default,
        Route::Default,
        Route::Default,
        Route::Default,
        Route::Default,
    ]
}

/// Returns the indices of the streams of the redirection.
fn indices_of(stream: RedirectionStream) -> Vec<usize> {
    match stream {
        RedirectionStream::All => vec![1, 2, 3, 4, 5, 6],
        RedirectionStream::Output => vec![1],
        RedirectionStream::Error => vec![2],
        RedirectionStream::Warning => vec![3],
        RedirectionStream::Verbose => vec![4],
        RedirectionStream::Debug => vec![5],
        RedirectionStream::Information => vec![6],
    }
}

/// A record object that wraps `message` and answers to the type of a
/// stream record.
pub(crate) fn record_object(stream: Stream, message: &str, data: Option<Value>) -> Value {
    let object = PsObject::wrap(
        Value::from(message),
        vec![stream.record_type().to_owned(), "System.Object".to_owned()],
    );
    object.set_note("Message", Value::from(message));
    if let Some(data) = data {
        object.set_note("MessageData", data);
    }
    Value::Object(Arc::new(object))
}

impl Interp {
    /// The value of a preference variable as text, `default` when unset.
    pub(crate) fn preference(&self, name: &str, default: &str) -> String {
        match self.lookup_var(name) {
            Some(Value::String(text)) => text.to_string(),
            Some(Value::Enum(e)) => {
                let names = e.enum_type.enum_values().unwrap_or_default();
                names
                    .into_iter()
                    .find(|(_, number)| *number == e.value)
                    .map_or_else(|| default.to_owned(), |(name, _)| name)
            }
            Some(Value::Int32(n)) => match n {
                0 => "SilentlyContinue",
                1 => "Stop",
                2 => "Continue",
                3 => "Inquire",
                4 => "Ignore",
                _ => default,
            }
            .to_owned(),
            _ => default.to_owned(),
        }
    }

    /// Whether a preference variable holds a true value.
    pub(crate) fn flag_preference(&mut self, name: &str) -> bool {
        match self.lookup_var(name) {
            Some(value) => self.truth(&value),
            None => false,
        }
    }

    /// Builds the redirections of a command and pushes them; returns whether
    /// a frame was pushed.
    pub(crate) fn push_redirections(&mut self, redirections: &[RedirectionAst]) -> R<bool> {
        if redirections.is_empty() {
            return Ok(false);
        }
        let mut frame = RedirectFrame {
            routes: default_routes(),
            files: Vec::new(),
            merged: Vec::new(),
        };
        for redirection in redirections {
            match redirection {
                RedirectionAst::File(file) => {
                    let target = self.eval_expr(&file.location)?;
                    let text = self.text_of(&target);
                    let route = if text.eq_ignore_ascii_case("$null")
                        || text == "/dev/null"
                        || text.eq_ignore_ascii_case("nul")
                    {
                        Route::Null
                    } else {
                        let path = self.resolve_fs_path(&text);
                        let existing = frame
                            .files
                            .iter()
                            .position(|f: &RedirectFile| f.path == path);
                        let index = match existing {
                            Some(index) => index,
                            None => {
                                frame.files.push(RedirectFile {
                                    path,
                                    append: file.append,
                                    data: Vec::new(),
                                });
                                frame.files.len() - 1
                            }
                        };
                        Route::File(index)
                    };
                    for index in indices_of(file.from_stream) {
                        if let Some(slot) = frame.routes.get_mut(index) {
                            *slot = route.clone();
                        }
                    }
                }
                RedirectionAst::Merging(merge) => {
                    for index in indices_of(merge.from_stream) {
                        if index != 1
                            && let Some(slot) = frame.routes.get_mut(index)
                        {
                            *slot = Route::Success;
                        }
                    }
                }
            }
        }
        self.redirects.push(frame);
        Ok(true)
    }

    /// Writes the files of the redirections of a command.
    pub(crate) fn write_redirect_files(&mut self, frame: &RedirectFrame) -> R<()> {
        for file in &frame.files {
            self.write_redirect_file(file)?;
        }
        Ok(())
    }

    /// Writes the redirected output to the file.
    fn write_redirect_file(&mut self, file: &RedirectFile) -> R<()> {
        let text = std::str::from_utf8(&file.data).ok();
        let result = match (&self.shared.gateway, text) {
            (Some(gateway), Some(text)) => {
                let program = format!(
                    "write {} {}{}",
                    crate::gateway::nurt_string(&file.path.to_string_lossy()),
                    crate::gateway::nurt_string(text),
                    if file.append { " mode: append" } else { "" }
                );
                let options = crate::gateway::GatewayOptions {
                    preview: false,
                    base: Some(self.fs_dir.clone()),
                    environment: Vec::new(),
                };
                gateway.run_program(&program, &options).map(|_| ())
            }
            _ => {
                use std::io::Write;
                let opened = std::fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .append(file.append)
                    .truncate(!file.append)
                    .open(&file.path);
                match opened {
                    Ok(mut handle) => handle
                        .write_all(&file.data)
                        .map_err(|error| io_error(&file.path, &error)),
                    Err(error) => Err(io_error(&file.path, &error)),
                }
            }
        };
        result.map_err(Flow::from)
    }

    /// Moves the objects merged into the success stream to `sink`.
    pub(crate) fn flush_merged(&mut self, sink: &mut dyn Sink) -> R<()> {
        loop {
            let pending: Vec<Value> = match self.redirects.last_mut() {
                Some(frame) if !frame.merged.is_empty() => std::mem::take(&mut frame.merged),
                _ => break,
            };
            for value in pending {
                sink.emit(self, value)?;
            }
        }
        self.flush_cmdlet_out(sink)
    }

    /// Where `stream` is routed now.
    fn route_of(&self, stream: Stream) -> (Route, Option<usize>) {
        let index = stream.index();
        if index == 0 {
            return (Route::Default, None);
        }
        for (position, frame) in self.redirects.iter().enumerate().rev() {
            let Some(route) = frame.routes.get(index) else {
                continue;
            };
            if *route != Route::Default {
                return (route.clone(), Some(position));
            }
        }
        (Route::Default, None)
    }

    /// Writes a record to a stream, following the redirections.
    pub(crate) fn write_stream(&mut self, stream: Stream, value: Value) {
        let (route, frame_index) = self.route_of(stream);
        match (route, frame_index) {
            (Route::Success, Some(position)) => {
                if let Some(frame) = self.redirects.get_mut(position) {
                    frame.merged.push(value);
                }
            }
            (Route::File(file), Some(position)) => {
                let text = self.stream_text(stream, &value);
                if let Some(target) = self
                    .redirects
                    .get_mut(position)
                    .and_then(|frame| frame.files.get_mut(file))
                {
                    target.data.extend_from_slice(text.as_bytes());
                    target.data.push(b'\n');
                }
            }
            (Route::Null, _) => {}
            _ => self.write_stream_to_host(stream, &value),
        }
    }

    /// Returns the text of the value written to the stream.
    fn stream_text(&mut self, stream: Stream, value: &Value) -> String {
        match stream {
            Stream::Error => match crate::errors::error_of_value(value) {
                Some(error) => error.message,
                None => self.text_of(value),
            },
            _ => self.text_of(value),
        }
    }

    /// Writes the value of the stream to the host.
    fn write_stream_to_host(&mut self, stream: Stream, value: &Value) {
        self.flush_display();
        let text = self.stream_text(stream, value);
        match stream {
            Stream::Error => {
                let rendered = match crate::errors::error_of_value(value) {
                    Some(error) => {
                        let command = crate::errors::command_of_value(value);
                        let ansi = self.host.supports_ansi();
                        concise_view(&error, command.as_deref(), ansi)
                    }
                    None => format!("{text}\n"),
                };
                self.host.write(HostStream::Error, &rendered);
            }
            Stream::Warning => self
                .host
                .write(HostStream::Warning, &format!("WARNING: {text}\n")),
            Stream::Verbose => self
                .host
                .write(HostStream::Verbose, &format!("VERBOSE: {text}\n")),
            Stream::Debug => self
                .host
                .write(HostStream::Debug, &format!("DEBUG: {text}\n")),
            Stream::Information => {
                let no_newline = matches!(
                    value,
                    Value::Object(object) if matches!(
                        object.member("NoNewLine"),
                        Some(crate::psobject::PsMember::NoteProperty { value: Value::Bool(true), .. })
                    )
                );
                let tail = if no_newline { "" } else { "\n" };
                self.host
                    .write(HostStream::Information, &format!("{text}{tail}"));
            }
            Stream::Progress => self.host.write(HostStream::Progress, &format!("{text}\n")),
        }
    }

    /// Writes a message to a stream when its preference allows it; returns
    /// whether it was shown. A `Stop` preference turns it into an error.
    pub(crate) fn write_message(&mut self, stream: Stream, message: &str) -> R<bool> {
        let variable = stream
            .preference_variable()
            .unwrap_or("InformationPreference");
        let default = match stream {
            Stream::Warning | Stream::Progress => "Continue",
            _ => "SilentlyContinue",
        };
        let preference = self.preference(variable, default);
        match preference.to_ascii_lowercase().as_str() {
            "silentlycontinue" | "ignore" => Ok(false),
            "stop" => Err(Flow::from(
                RuntimeError::new(
                    "System.Management.Automation.ActionPreferenceStopException",
                    message,
                )
                .with_id("ActionPreferenceStop")
                .with_category(ErrorCategory::OperationStopped),
            )),
            _ => {
                let record = record_object(stream, message, None);
                self.write_stream(stream, record);
                Ok(true)
            }
        }
    }

    /// Reports a non-terminating error as the preference dictates.
    pub(crate) fn report_error(&mut self, error: RuntimeError, command: Option<&str>) -> R<()> {
        let preference = self.preference("ErrorActionPreference", "Continue");
        match preference.to_ascii_lowercase().as_str() {
            "stop" => Err(Flow::from(error)),
            "ignore" => {
                self.last_ok = false;
                self.failures += 1;
                Ok(())
            }
            "silentlycontinue" => {
                self.record_error(&error, command);
                self.last_ok = false;
                self.failures += 1;
                Ok(())
            }
            _ => {
                let record = self.record_error(&error, command);
                self.last_ok = false;
                self.failures += 1;
                self.write_stream(Stream::Error, record);
                Ok(())
            }
        }
    }

    /// Builds the error record value for an error without recording it.
    pub(crate) fn error_value(&self, error: &RuntimeError, command: Option<&str>) -> Value {
        error_record_value(error, command)
    }

    /// Whether a statement list is only a trap statement; used by callers
    /// that must not treat a block of traps as output.
    pub(crate) fn is_trap_only(statements: &[StatementAst]) -> bool {
        !statements.is_empty()
            && statements
                .iter()
                .all(|s| matches!(s, StatementAst::Trap(_)))
    }
}

/// Builds the error for the failed access to the path.
fn io_error(path: &std::path::Path, error: &std::io::Error) -> RuntimeError {
    let (kind, id, category) = match error.kind() {
        std::io::ErrorKind::PermissionDenied => (
            "System.UnauthorizedAccessException",
            "FileOpenFailure",
            ErrorCategory::PermissionDenied,
        ),
        std::io::ErrorKind::NotFound => (
            "System.IO.DirectoryNotFoundException",
            "FileOpenFailure",
            ErrorCategory::OpenError,
        ),
        _ => (
            "System.IO.IOException",
            "FileOpenFailure",
            ErrorCategory::OpenError,
        ),
    };
    RuntimeError::new(
        kind,
        format!("Could not open '{}': {error}", path.display()),
    )
    .with_id(id)
    .with_category(category)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
