// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::coproc
// Responsibility:   A program that stays running between calls and exchanges lines with them, `coproc` of a shell.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A program that stays running between calls and exchanges lines with them.
//!
//! `run ["bc", "-l"] coproc: "calc" send: "1/3" receive: 1` starts `bc` the
//! first time the name `calc` is used, writes the line `1/3` to its standard
//! input and reads one line of its standard output. The next call with the
//! same name and the same command talks to the same process:
//! `run ["bc", "-l"] coproc: "calc" send: ["2+2", "3*3"] receive: 2`. A call
//! with `close: true` closes the input, reads what is left and waits for the
//! program to end.
//!
//! * `send` is one line or a list of lines; the line break is added.
//! * `receive: N` reads `N` lines, `until: /pattern/` reads lines up to the
//!   first one that matches (that line included). Both end at `timeout`, 10
//!   seconds when the call gives none, which is not an error: the result says
//!   `timed_out: true` and keeps the lines read so far, so the next call can
//!   read the rest.
//! * The result is one `map` record with `lines`, `sent`, `matched`,
//!   `timed_out`, `exited` and `exit_code`.
//!
//! The program lives in the process that runs the program of Nurt: a script, a
//! session, a long program of several statements. A call of `nurt` that runs
//! one statement ends with it and takes the coprocess with it. The standard
//! error of the program is dropped, and the program is not a job: it has no
//! limits other than `timeout` of a read and is not listed by `jobs`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, ExecCtx, RecordStream, StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::params::{self, Settings};
use super::{LaunchEnv, PlannedLaunch};
use crate::iface::SpawnRequest;
use crate::jobs::external_effect;
use crate::os::spawn_error;
use crate::spawn::ChildEnv;

/// Longest wait between two checks of cancellation.
const POLL_SLICE: Duration = Duration::from_millis(50);
/// Time to wait for lines or for the end of the program when the call gives
/// no limit.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// What a call reads.
#[derive(Debug, Clone)]
enum Receive {
    /// No line.
    Nothing,
    /// This many lines.
    Lines(usize),
    /// Lines up to the first one that matches.
    Until(regex::Regex),
}

/// The parameters of one call.
#[derive(Debug, Clone)]
struct Request {
    name: String,
    command: Vec<String>,
    send: Vec<String>,
    receive: Receive,
    close: bool,
    timeout: Duration,
}

/// The plan of a call: what to do and how to start the program when the name
/// is new.
pub(super) struct Plan {
    request: Request,
    launch: PlannedLaunch,
}

/// A running program and the reading end of its output.
struct Live {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Option<String>>,
    /// The output ended.
    eof: bool,
}

/// A registered program; calls with one name wait for each other.
struct Entry {
    command: Vec<String>,
    live: Mutex<Live>,
}

type Registry = Mutex<HashMap<String, Arc<Entry>>>;

/// Returns the registry of the coprocesses.
fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(Registry::default)
}

/// Whether the call names a coprocess.
pub(super) fn requested(args: &BoundArgs) -> bool {
    matches!(args.value("coproc"), Some(Value::Text(name)) if !name.is_empty())
}

/// Plans a call: reads its parameters and resolves the program, without
/// starting anything.
///
/// # Errors
///
/// Fails with `E_TYPE` for input records and for values of the wrong type,
/// with `E_ARG` for parameters of other forms of `run` (`pipe`, `as_file`,
/// `as_sink`, `input`), with `E_INVALID_VALUE` for a `receive` below 0 and for
/// `receive` together with `until`, and with the errors of resolving the
/// program.
pub(super) fn plan(
    args: &BoundArgs,
    input: &StageInput<'_>,
    ctx: &ExecCtx,
    settings: &Settings,
) -> Result<EffectPlan> {
    if !input.is_none() {
        return Err(Error::new(
            ErrorCode::Type,
            "a `run` with `coproc` takes no input records; give the lines with `send`",
        ));
    }
    for name in ["pipe", "as_file", "as_sink", "input", "batch", "shell"] {
        if args.is_given(name) {
            return Err(Error::new(
                ErrorCode::Arg,
                format!("`coproc` cannot be combined with `{name}`"),
            )
            .with_fix(format!("remove `{name}`")));
        }
    }
    if super::pipe::programs(args)?.is_some() {
        return Err(Error::new(
            ErrorCode::Arg,
            "`coproc` runs one program; a list of commands and redirections describe a pipe",
        ));
    }
    let request = read(args, ctx, settings)?;
    let env = ChildEnv::build(
        settings.platform,
        ctx.host().env_vars(),
        settings.inherit,
        super::env_defaults(ctx),
        &super::env_changes(ctx, settings)?,
    )?;
    let env = LaunchEnv::new(env);
    let classifier = super::effect_classifier(ctx)?;
    let launch = super::plan_launch(
        ctx,
        settings,
        &env,
        &classifier,
        false,
        0,
        request.command.clone(),
        Vec::new(),
    )?;
    let mut plan = EffectPlan::new();
    plan.preview = vec![
        super::preview(&launch, settings, false)
            .with("coproc", Value::Text(request.name.clone()))
            .with("send", Value::from(len(request.send.len()))),
    ];
    Ok(plan.with_state(Plan { request, launch }))
}

/// Reads the coprocess request from the arguments.
fn read(args: &BoundArgs, ctx: &ExecCtx, settings: &Settings) -> Result<Request> {
    let name = match args.eval("coproc", None, ctx)? {
        Some(Value::Text(name)) if !name.is_empty() => name,
        other => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`coproc` is the name of the program, a text, not {}",
                    other.as_ref().map_or("nothing", |value| value.type_name())
                ),
            ));
        }
    };
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!(
                "the name `{name}` of `coproc` has other characters than letters, digits, `_` and `-`"
            ),
        ));
    }
    let send = match args.eval("send", None, ctx)? {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(items)) => items
            .iter()
            .map(params::element_text)
            .collect::<Result<Vec<_>>>()?,
        Some(value) => vec![params::element_text(&value)?],
    };
    let until = match args.eval("until", None, ctx)? {
        None | Some(Value::Null) => None,
        Some(Value::Regex(regex)) if regex.flags.is_empty() => Some(regex.pattern),
        Some(Value::Regex(regex)) => Some(format!("(?{}){}", regex.flags, regex.pattern)),
        Some(Value::Text(text)) => Some(text),
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("`until` is a regular expression, not {}", other.type_name()),
            ));
        }
    };
    let count = match args.eval("receive", None, ctx)? {
        None | Some(Value::Null) => None,
        Some(Value::Int(number)) => Some(usize::try_from(number).map_err(|_| {
            Error::new(
                ErrorCode::InvalidValue,
                "`receive` is the number of lines to read, 0 or more",
            )
        })?),
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("`receive` is a number of lines, not {}", other.type_name()),
            ));
        }
    };
    let receive = match (until, count) {
        (Some(_), Some(_)) => {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`receive` and `until` both say what to read",
            )
            .with_fix("give one of them"));
        }
        (Some(pattern), None) => Receive::Until(regex::Regex::new(&pattern).map_err(|error| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`until` is not a regular expression: {error}"),
            )
        })?),
        (None, Some(count)) => Receive::Lines(count),
        (None, None) => Receive::Nothing,
    };
    let close = matches!(args.eval("close", None, ctx)?, Some(Value::Bool(true)));
    Ok(Request {
        name,
        command: params::command(args, None, ctx)?,
        send,
        receive,
        close,
        timeout: if args.is_given("timeout") {
            settings.limits.timeout.unwrap_or(DEFAULT_TIMEOUT)
        } else {
            DEFAULT_TIMEOUT
        },
    })
}

/// Runs a planned call.
///
/// # Errors
///
/// Fails with `E_ARG` when the name runs another command, with `E_SPAWN` when
/// the program cannot be started, with `E_IO` when a line cannot be written
/// because the program ended, and with the error of a cancellation.
pub(super) fn apply<'a>(
    plan: &Plan,
    ctx: &ExecCtx,
    _tx: &mut dyn MutationTx,
) -> Result<EffectOutcome<'a>> {
    let request = &plan.request;
    let (entry, started) = acquire(request, &plan.launch.request.spawn)?;
    let mut live = entry.live.lock().unwrap_or_else(PoisonError::into_inner);
    let sent = match send_lines(&mut live, request) {
        Ok(sent) => sent,
        Err(error) => {
            drop(live);
            forget(&request.name, &entry);
            return Err(error);
        }
    };
    let mut found = Found::default();
    if request.close {
        close(ctx, &mut live, request, &mut found)?;
    } else {
        receive(ctx, &mut live, request, &mut found)?;
    }
    let pid = live.child.id();
    let status = live
        .child
        .try_wait()
        .map_err(|error| io_error("check the program", &error))?;
    let exited = status.is_some() && live.eof;
    let exit_code = status.and_then(|status| status.code());
    drop(live);
    if exited {
        forget(&request.name, &entry);
    }
    let record = Record::new(RecordKind::Map)
        .with("coproc", Value::Text(request.name.clone()))
        .with("pid", Value::from(u64::from(pid)))
        .with("started", Value::Bool(started))
        .with("sent", Value::from(len(sent)))
        .with("received", Value::from(len(found.lines.len())))
        .with(
            "lines",
            Value::List(found.lines.into_iter().map(Value::Text).collect()),
        )
        .with("matched", Value::Bool(found.matched))
        .with("timed_out", Value::Bool(found.timed_out))
        .with("exited", Value::Bool(exited))
        .with(
            "exit_code",
            exit_code.map_or(Value::Null, |code| Value::Int(i64::from(code))),
        );
    let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(record)));
    outcome.irreversible = external_effect(&plan.launch.request).into_iter().collect();
    Ok(outcome)
}

/// The registered program of the name, started when the name is new.
fn acquire(request: &Request, spawn: &SpawnRequest) -> Result<(Arc<Entry>, bool)> {
    let mut entries = registry().lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = entries.get(&request.name) {
        if entry.command != request.command {
            return Err(Error::new(
                ErrorCode::Arg,
                format!(
                    "the coprocess `{}` runs {:?}, not {:?}",
                    request.name, entry.command, request.command
                ),
            )
            .with_fix("give the command the name was started with, or `close: true` before using the name for another program"));
        }
        return Ok((Arc::clone(entry), false));
    }
    let entry = Arc::new(Entry {
        command: request.command.clone(),
        live: Mutex::new(start(spawn)?),
    });
    entries.insert(request.name.clone(), Arc::clone(&entry));
    Ok((entry, true))
}

/// Takes the name out of the registry when it still names `entry`.
fn forget(name: &str, entry: &Arc<Entry>) {
    let mut entries = registry().lock().unwrap_or_else(PoisonError::into_inner);
    if entries
        .get(name)
        .is_some_and(|known| Arc::ptr_eq(known, entry))
    {
        entries.remove(name);
    }
}

/// Starts the program with a pipe on its standard input and one on its
/// standard output, and the thread that reads the output line by line.
fn start(spawn: &SpawnRequest) -> Result<Live> {
    let mut command = Command::new(&spawn.program);
    command
        .args(&spawn.args)
        .current_dir(&spawn.cwd)
        .env_clear()
        .envs(spawn.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|error| spawn_error(&spawn.program, &error))?;
    let stdin = child.stdin.take();
    let Some(stdout) = child.stdout.take() else {
        return Err(io_error(
            "read the output of the program",
            &std::io::Error::other("the output pipe is missing"),
        ));
    };
    let (sender, lines) = channel::<Option<String>>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    while matches!(line.last(), Some(b'\n' | b'\r')) {
                        line.pop();
                    }
                    let text = String::from_utf8_lossy(&line).into_owned();
                    if sender.send(Some(text)).is_err() {
                        return;
                    }
                }
            }
        }
        sender.send(None).ok();
    });
    Ok(Live {
        child,
        stdin,
        lines,
        eof: false,
    })
}

/// Writes the lines of `send`; returns how many.
fn send_lines(live: &mut Live, request: &Request) -> Result<usize> {
    if request.send.is_empty() {
        return Ok(0);
    }
    let Some(stdin) = live.stdin.as_mut() else {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "the input of the coprocess `{}` is closed; use another name",
                request.name
            ),
        ));
    };
    for line in &request.send {
        stdin
            .write_all(line.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
            .map_err(|error| {
                io_error(
                    &format!(
                        "write to the coprocess `{}`, which may have ended",
                        request.name
                    ),
                    &error,
                )
            })?;
    }
    stdin
        .flush()
        .map_err(|error| io_error("write to the coprocess", &error))?;
    Ok(request.send.len())
}

/// What a call found.
#[derive(Default)]
struct Found {
    lines: Vec<String>,
    matched: bool,
    timed_out: bool,
}

/// Reads what the call asks for, up to the limit of time.
fn receive(ctx: &ExecCtx, live: &mut Live, request: &Request, found: &mut Found) -> Result<()> {
    let deadline = Instant::now() + request.timeout;
    loop {
        if matches!(request.receive, Receive::Nothing) {
            return Ok(());
        }
        if let Receive::Lines(count) = request.receive
            && found.lines.len() >= count
        {
            return Ok(());
        }
        if live.eof {
            return Ok(());
        }
        ctx.checkpoint()?;
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            found.timed_out = true;
            return Ok(());
        }
        match live.lines.recv_timeout(left.min(POLL_SLICE)) {
            Ok(Some(line)) => {
                let hit =
                    matches!(&request.receive, Receive::Until(pattern) if pattern.is_match(&line));
                found.lines.push(line);
                if hit {
                    found.matched = true;
                    return Ok(());
                }
            }
            Ok(None) | Err(RecvTimeoutError::Disconnected) => live.eof = true,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Closes the input, reads the rest of the output and waits for the program
/// to end; a program that does not end within the time is ended.
fn close(ctx: &ExecCtx, live: &mut Live, request: &Request, found: &mut Found) -> Result<()> {
    live.stdin = None;
    let deadline = Instant::now() + request.timeout;
    while !live.eof {
        ctx.checkpoint()?;
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            found.timed_out = true;
            break;
        }
        match live.lines.recv_timeout(left.min(POLL_SLICE)) {
            Ok(Some(line)) => found.lines.push(line),
            Ok(None) | Err(RecvTimeoutError::Disconnected) => live.eof = true,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    loop {
        let finished = live
            .child
            .try_wait()
            .map_err(|error| io_error("wait for the program", &error))?;
        if finished.is_some() {
            live.eof = true;
            return Ok(());
        }
        if Instant::now() >= deadline {
            found.timed_out = true;
            live.child.kill().ok();
            live.child.wait().ok();
            live.eof = true;
            return Ok(());
        }
        ctx.checkpoint()?;
        std::thread::sleep(POLL_SLICE.min(deadline.saturating_duration_since(Instant::now())));
    }
}

/// Builds the input and output error with the description of the operation.
fn io_error(what: &str, error: &std::io::Error) -> Error {
    Error::new(ErrorCode::Io, format!("cannot {what}: {error}"))
}

/// Converts the count to a 64-bit number.
fn len(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
