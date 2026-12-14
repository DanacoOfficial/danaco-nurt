// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::stdin
// Responsibility:   The command stdin: the standard input of the process as records.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `stdin`: the standard input of the process as records.
//!
//! `stdin` reads what a program receives on its standard input, as lines, as
//! one text, as JSON or as bytes, so that `echo data | nurt script.nurt` and
//! `process.stdin` of a Node.js script have a counterpart in the language. The
//! read ends at the end of the input and is bounded by `max_bytes` and by
//! `timeout`; a terminal is refused unless the call asks for it, because a
//! program that waits for a keyboard it did not announce would hang.
//!
//! The command only reads and opens no log operation. The standard input
//! is consumed: a second call finds the end of the input.

use std::io::{IsTerminal, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Bytes, Record, RecordKind, Value};
use serde_json::Value as Json;

use crate::sleep::DETAIL_WAIT;

/// Name of the command in the catalog.
pub const COMMAND: &str = "stdin";

const PARAM_AS: &str = "as";
const PARAM_MAX_BYTES: &str = "max_bytes";
const PARAM_TIMEOUT: &str = "timeout";
const PARAM_TERMINAL: &str = "terminal";

/// Largest input when the call gives no limit.
const DEFAULT_MAX_BYTES: u64 = 16 << 20;
/// Longest wait when the call gives no limit.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Time between two looks at cancellation while the input is read.
const POLL: Duration = Duration::from_millis(25);

/// Whether the standard input of the process carries a protocol.
static RESERVED: AtomicBool = AtomicBool::new(false);

/// Declares that the standard input of the process belongs to a protocol, as
/// in `nurt serve`, `nurt mcp` and `nurt lsp`: from then on `stdin` ends with
/// `E_UNSUPPORTED` instead of reading bytes that are not for the program.
pub fn reserve_for_protocol() {
    RESERVED.store(true, Ordering::Release);
}

/// How the input becomes records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Lines,
    Text,
    Json,
    Bytes,
}

/// The parameters of one call.
#[derive(Debug, Clone, Copy)]
struct Spec {
    form: Form,
    max_bytes: u64,
    timeout: Duration,
    terminal: bool,
}

/// Builds the error of an invalid argument.
fn invalid(name: &str, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{COMMAND}` does not accept this `{name}`: {reason}"),
    )
}

/// Builds the error of an argument of a wrong type.
fn wrong_type(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`{COMMAND}` takes {expected} for `{name}`, found {}",
            found.type_name()
        ),
    )
}

impl Spec {
    /// Builds the request from the arguments.
    fn from_args(args: &BoundArgs) -> Result<Self> {
        let form = match args.value(PARAM_AS) {
            None | Some(Value::Null) => Form::Lines,
            Some(Value::Enum(word) | Value::Text(word)) => match word.as_str() {
                "lines" => Form::Lines,
                "text" => Form::Text,
                "json" => Form::Json,
                "bytes" => Form::Bytes,
                other => {
                    return Err(invalid(
                        PARAM_AS,
                        format!("`{other}` is not a form; use lines, text, json or bytes"),
                    ));
                }
            },
            Some(other) => return Err(wrong_type(PARAM_AS, "a form", other)),
        };
        let max_bytes = match args.value(PARAM_MAX_BYTES) {
            None | Some(Value::Null) => DEFAULT_MAX_BYTES,
            Some(Value::Size(size)) => size.bytes(),
            Some(Value::Int(number)) => u64::try_from(*number)
                .map_err(|_| invalid(PARAM_MAX_BYTES, "it must not be negative"))?,
            Some(other) => return Err(wrong_type(PARAM_MAX_BYTES, "a size", other)),
        };
        let timeout = match args.value(PARAM_TIMEOUT) {
            None | Some(Value::Null) => DEFAULT_TIMEOUT,
            Some(Value::Duration(duration)) => duration
                .to_std()
                .filter(|duration| !duration.is_zero())
                .ok_or_else(|| invalid(PARAM_TIMEOUT, "it must be longer than zero"))?,
            Some(other) => return Err(wrong_type(PARAM_TIMEOUT, "a duration", other)),
        };
        let terminal = match args.value(PARAM_TERMINAL) {
            None | Some(Value::Null) => false,
            Some(Value::Bool(flag)) => *flag,
            Some(other) => return Err(wrong_type(PARAM_TERMINAL, "a bool", other)),
        };
        Ok(Self {
            form,
            max_bytes,
            timeout,
            terminal,
        })
    }
}

/// Reads `reader` to its end, refusing more than `max` bytes.
fn read_limited<R: Read>(reader: R, max: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader
        .take(max.saturating_add(1))
        .read_to_end(&mut data)
        .map_err(|error| {
            Error::new(
                ErrorCode::Io,
                format!("cannot read the standard input: {error}"),
            )
        })?;
    if u64::try_from(data.len()).unwrap_or(u64::MAX) > max {
        return Err(Error::new(
            ErrorCode::Limit,
            format!("the standard input is longer than {max} bytes; raise `{PARAM_MAX_BYTES}`"),
        ));
    }
    Ok(data)
}

/// Builds an integer value of the number.
fn int(number: usize) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

/// Decodes the bytes as UTF-8 text.
fn utf8(data: Vec<u8>, form: &str) -> Result<String> {
    String::from_utf8(data).map_err(|error| {
        Error::new(
            ErrorCode::Binary,
            format!("the standard input is not UTF-8 text and cannot be read as {form}: {error}"),
        )
    })
}

/// Splits the text into line records.
fn lines(text: &str) -> Vec<Record> {
    text.split_inclusive('\n')
        .enumerate()
        .map(|(index, line)| {
            let line = line.strip_suffix('\n').unwrap_or(line);
            let line = line.strip_suffix('\r').unwrap_or(line);
            Record::new(RecordKind::Map)
                .with("no", int(index + 1))
                .with("text", Value::Text(line.to_owned()))
        })
        .collect()
}

/// Parses the text as JSON records.
fn json_records(text: &str) -> Result<Vec<Record>> {
    let document: Json = serde_json::from_str(text).map_err(|error| {
        Error::new(
            ErrorCode::DocParse,
            format!("the standard input is not valid JSON: {error}"),
        )
    })?;
    let item = |value: Json| match Value::from_plain_json(value) {
        Value::Map(fields) => Record {
            kind: RecordKind::Map,
            fields,
        },
        other => Record::new(RecordKind::Map).with("value", other),
    };
    Ok(match document {
        Json::Array(items) => items.into_iter().map(item).collect(),
        other => vec![item(other)],
    })
}

/// The records that `data` stands for in the given form.
fn decode(data: Vec<u8>, form: Form) -> Result<Vec<Record>> {
    match form {
        Form::Bytes => Ok(vec![
            Record::new(RecordKind::Map)
                .with("size", int(data.len()))
                .with("bytes", Value::Bytes(Bytes::new(data))),
        ]),
        Form::Text => {
            let text = utf8(data, "text")?;
            Ok(vec![
                Record::new(RecordKind::Map)
                    .with("size", int(text.len()))
                    .with("text", Value::Text(text)),
            ])
        }
        Form::Lines => Ok(lines(&utf8(data, "lines")?)),
        Form::Json => json_records(&utf8(data, "JSON")?),
    }
}

/// Reads the standard input on a thread, so that cancellation and the time
/// limit end the wait.
fn read_process_input(spec: Spec, ctx: &ExecCtx) -> Result<Vec<u8>> {
    if RESERVED.load(Ordering::Acquire) {
        return Err(Error::new(
            ErrorCode::Unsupported,
            "the standard input of this process carries a protocol and is not available to a program",
        ));
    }
    let stdin = std::io::stdin();
    if stdin.is_terminal() && !spec.terminal {
        return Err(Error::new(
            ErrorCode::Interactive,
            "the standard input is a terminal, and `stdin` would wait for the keyboard",
        )
        .with_fix(format!(
            "pipe data into the program, or give `{COMMAND} terminal: true` to read until Ctrl-D"
        )));
    }
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        sender.send(read_limited(stdin, spec.max_bytes)).ok();
    });
    let started = Instant::now();
    loop {
        ctx.checkpoint()?;
        match receiver.recv_timeout(POLL) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => {
                if started.elapsed() >= spec.timeout {
                    return Err(Error::new(
                        ErrorCode::Timeout,
                        format!(
                            "the standard input did not end within {:?}; raise `{PARAM_TIMEOUT}`",
                            spec.timeout
                        ),
                    ));
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Error::new(
                    ErrorCode::Io,
                    "the read of the standard input ended without a result",
                ));
            }
        }
    }
}

/// Implementation of the `stdin` command.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_sys::stdin::Stdin;
///
/// assert_eq!(Stdin::new().descriptor().command, "stdin");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Stdin;

impl Stdin {
    /// Creates the command implementation.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl StageImpl for Stdin {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let spec = Spec::from_args(args)?;
        let mut info = StaticInfo {
            waits: true,
            ..StaticInfo::default()
        };
        if let Some(timeout) = nurt_contracts::value::Duration::from_std(spec.timeout) {
            info.details
                .insert(DETAIL_WAIT.to_owned(), Value::Duration(timeout));
        }
        Ok(info)
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Stdin {
    /// Runs the command and returns the records of the input.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let spec = Spec::from_args(args)?;
        let data = read_process_input(spec, ctx)?;
        Ok(StageOutput::records(RecordStream::from_records(decode(
            data, spec.form,
        )?)))
    }
}

#[cfg(test)]
#[path = "tests/stdin.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
