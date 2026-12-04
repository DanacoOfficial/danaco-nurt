// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/process_wrap.rs
// Responsibility:   The internalBinding('process_wrap') binding: child processes of child_process.spawn.
// Dependencies:     nurt_js, crate::bindings::stream_wrap, crate::environment, crate::loop_api, crate::sys, crate::uv
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `process_wrap` binding.
//!
//! `new Process()` is the handle of `ChildProcess`. `process.spawn(file,
//! args, cwd, envPairs, stdio, flags, uid, gid)` starts the program and
//! returns 0 or an error code; it sets `pid`. The entries of `stdio` are
//! `ignore`, `inherit`, `fd` (a descriptor of this process), `pipe` (the
//! `Pipe` handle of the entry gets the end of a new pipe) and `wrap` (the
//! endpoint of another stream handle); only the descriptors 0, 1 and 2 of
//! the child are connected. A thread waits for the child and calls
//! `onexit(exitCode, signalCode)` on the loop. `kill(signal)` sends a signal.
//!
//! The program `node` (and the path of the running executable) starts this
//! executable with the subcommand `node`; `/bin/sh` that does not exist and a
//! `cmd.exe` that does not exist start the subcommands `sh` and `cmd`, the
//! compatibility interpreters of Nurt.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;

use nurt_js::{CallInfo, ClassSpec, JsResult, MemberSpec, Persistent, PropertyKey, Scope, ScopeExt, Value, ValueKind, native_fn};

use crate::bindings::stream_wrap::{Endpoint, endpoint_of_fd, stream_of};
use crate::environment::Environment;
use crate::loop_api::{HandleCallback, HandleId, HandleKind};
use crate::uv;

const FLAG_DETACHED: u32 = 1;
const FLAG_WINDOWS_HIDE: u32 = 2;
const FLAG_WINDOWS_VERBATIM: u32 = 4;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    scope.set_number(constants, "kProcessFlagDetached", f64::from(FLAG_DETACHED))?;
    scope.set_number(constants, "kProcessFlagWindowsHide", f64::from(FLAG_WINDOWS_HIDE))?;
    scope.set_number(constants, "kProcessFlagWindowsVerbatimArguments", f64::from(FLAG_WINDOWS_VERBATIM))?;
    scope.set_named(exports, "constants", constants)?;
    let class = scope.new_class(
        ClassSpec::new("Process", 0, native_fn(construct))
            .with_member(MemberSpec::method("spawn", native_fn(spawn)))
            .with_member(MemberSpec::method("kill", native_fn(kill)))
            .with_member(MemberSpec::method("close", native_fn(close)))
            .with_member(MemberSpec::method("ref", native_fn(|scope, call| set_referenced(scope, call, true))))
            .with_member(MemberSpec::method("unref", native_fn(|scope, call| set_referenced(scope, call, false))))
            .with_member(MemberSpec::method("hasRef", native_fn(|scope, call| {
                let state = process_of(scope, call.this)?;
                Ok(scope.boolean(state.referenced.get()))
            }))),
    )?;
    scope.set_named(exports, "Process", class)?;
    scope.set_method(exports, "getEnvPairs", 1, get_env_pairs)
}

/// The state of a `Process` handle.
struct ProcessState {
    pid: Cell<u32>,
    loop_handle: Cell<Option<HandleId>>,
    referenced: Cell<bool>,
    target: Cell<Option<Persistent>>,
}

fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(
        call.this,
        Rc::new(ProcessState {
            pid: Cell::new(0),
            loop_handle: Cell::new(None),
            referenced: Cell::new(true),
            target: Cell::new(None),
        }),
    )?;
    Ok(call.this)
}

fn process_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<ProcessState>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<ProcessState>().ok())
        .ok_or_else(|| crate::errors::invalid_this("Process"))
}

fn strings_of(scope: &mut dyn Scope, array: Value) -> JsResult<Vec<String>> {
    if !scope.is_array(array) {
        return Ok(Vec::new());
    }
    let count = scope.array_length(array)?;
    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count {
        let item = scope.get(array, PropertyKey::Index(index))?;
        out.push(scope.to_rust_string(item)?);
    }
    Ok(out)
}

/// Whether `name` is found as a program on `PATH`.
fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    let extensions: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_owned())
            .split(';')
            .map(str::to_owned)
            .chain(std::iter::once(String::new()))
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&path).any(|folder| {
        extensions
            .iter()
            .any(|extension| folder.join(format!("{name}{extension}")).is_file())
    })
}

/// The program and arguments to start for `file` with `args` (whose first
/// item is the name of the program): the compatibility interpreters of
/// Nurt stand in for `node` and for shells that do not exist.
pub(crate) fn resolve_program(file: &str, args: &[String]) -> (PathBuf, Vec<String>) {
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let executable = std::env::current_exe().ok();
    let stem = Path::new(file)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let is_self = executable
        .as_deref()
        .is_some_and(|exe| Path::new(file) == exe);
    let personality = if is_self || ((stem == "node" || stem == "nodejs") && !Path::new(file).is_file() && !on_path(file)) {
        Some("node")
    } else if (file == "/bin/sh" || stem == "sh") && !Path::new(file).is_file() && !on_path(file) {
        Some("sh")
    } else if stem == "cmd" && !Path::new(file).is_file() && !on_path(file) {
        Some("cmd")
    } else {
        None
    };
    match (personality, executable) {
        (Some(name), Some(exe)) if !is_self || name == "node" => {
            let mut arguments = vec![name.to_owned()];
            arguments.extend(rest);
            (exe, arguments)
        }
        _ => (PathBuf::from(file), rest),
    }
}

/// One entry of `stdio` of `spawn` and `spawnSync`.
pub(crate) enum StdioEntry {
    Ignore,
    Inherit,
    Pipe(Option<Value>),
    Fd(i32),
    Wrap(Value),
}

/// Reads the entries of `stdio`.
pub(crate) fn stdio_entries(scope: &mut dyn Scope, stdio: Value) -> JsResult<Vec<StdioEntry>> {
    if !scope.is_array(stdio) {
        return Ok(Vec::new());
    }
    let count = scope.array_length(stdio)?;
    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count {
        let entry = scope.get(stdio, PropertyKey::Index(index))?;
        if !matches!(scope.kind(entry), ValueKind::Object) {
            out.push(StdioEntry::Ignore);
            continue;
        }
        let kind = scope.get(entry, PropertyKey::Name("type"))?;
        let kind = scope.to_rust_string(kind)?;
        out.push(match kind.as_str() {
            "pipe" | "overlapped" => {
                let handle = scope.get(entry, PropertyKey::Name("handle"))?;
                StdioEntry::Pipe(matches!(scope.kind(handle), ValueKind::Object).then_some(handle))
            }
            "inherit" => {
                let fd = scope.get(entry, PropertyKey::Name("fd"))?;
                let fd = scope.to_number(fd).unwrap_or(f64::from(index)) as i32;
                if fd == index as i32 { StdioEntry::Inherit } else { StdioEntry::Fd(fd) }
            }
            "fd" => {
                let fd = scope.get(entry, PropertyKey::Name("fd"))?;
                StdioEntry::Fd(scope.to_number(fd)? as i32)
            }
            "wrap" => StdioEntry::Wrap(scope.get(entry, PropertyKey::Name("handle"))?),
            _ => StdioEntry::Ignore,
        });
    }
    Ok(out)
}

/// The `Stdio` of an entry that is not a pipe.
fn plain_stdio(scope: &mut dyn Scope, entry: &StdioEntry, index: usize) -> JsResult<Stdio> {
    Ok(match entry {
        StdioEntry::Ignore => Stdio::null(),
        StdioEntry::Inherit => Stdio::inherit(),
        StdioEntry::Pipe(_) => Stdio::piped(),
        StdioEntry::Fd(fd) if *fd as usize == index => Stdio::inherit(),
        StdioEntry::Fd(fd) => match endpoint_of_fd(*fd) {
            Ok(Endpoint::File(file)) => Stdio::from(file),
            _ => Stdio::inherit(),
        },
        StdioEntry::Wrap(handle) => match stream_of(scope, *handle) {
            Ok(state) => match state.endpoint.borrow().as_ref() {
                Some(Endpoint::File(file)) => file.try_clone().map_or_else(|_| Stdio::null(), Stdio::from),
                Some(Endpoint::Standard(fd)) if *fd as usize == index => Stdio::inherit(),
                _ => Stdio::null(),
            },
            Err(_) => Stdio::null(),
        },
    })
}

/// Builds the command of `spawn` and `spawnSync`.
#[allow(clippy::too_many_arguments, reason = "the call passes every part of the request as its own argument")]
pub(crate) fn build_command(
    scope: &mut dyn Scope,
    file: &str,
    args: &[String],
    cwd: Option<String>,
    env_pairs: Option<Vec<String>>,
    entries: &[StdioEntry],
    flags: u32,
    sync_pipes: bool,
) -> JsResult<Command> {
    let (program, arguments) = resolve_program(file, args);
    let mut command = Command::new(&program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if flags & FLAG_WINDOWS_VERBATIM != 0 {
            for argument in &arguments {
                command.raw_arg(argument);
            }
        } else {
            command.args(&arguments);
        }
        let mut creation = 0_u32;
        if flags & FLAG_WINDOWS_HIDE != 0 {
            creation |= 0x0800_0000;
        }
        if flags & FLAG_DETACHED != 0 {
            creation |= 0x0000_0008;
        }
        command.creation_flags(creation);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.args(&arguments);
        if let Some(first) = args.first()
            && program == Path::new(file)
        {
            command.arg0(first);
        }
        if flags & FLAG_DETACHED != 0 {
            command.process_group(0);
        }
    }
    if let Some(cwd) = cwd.filter(|cwd| !cwd.is_empty()) {
        command.current_dir(cwd);
    }
    if let Some(pairs) = env_pairs {
        command.env_clear();
        for pair in pairs {
            if let Some((key, value)) = pair.split_once('=').filter(|(key, _)| !key.is_empty()) {
                command.env(key, value);
            } else if let Some(rest) = pair.strip_prefix('=')
                && let Some((key, value)) = rest.split_once('=') {
                    command.env(format!("={key}"), value);
                }
        }
    }
    let stdio = |scope: &mut dyn Scope, index: usize| -> JsResult<Stdio> {
        match entries.get(index) {
            None => Ok(Stdio::null()),
            Some(StdioEntry::Pipe(_)) if sync_pipes => Ok(Stdio::piped()),
            Some(entry) => plain_stdio(scope, entry, index),
        }
    };
    command.stdin(stdio(scope, 0)?);
    command.stdout(stdio(scope, 1)?);
    command.stderr(stdio(scope, 2)?);
    Ok(command)
}

/// A file over an end of a pipe of a child process.
#[cfg(unix)]
pub(crate) fn into_file<T>(end: T) -> std::fs::File
where
    std::os::fd::OwnedFd: From<T>,
{
    std::fs::File::from(std::os::fd::OwnedFd::from(end))
}

/// A file over an end of a pipe of a child process.
#[cfg(windows)]
pub(crate) fn into_file<T>(end: T) -> std::fs::File
where
    std::os::windows::io::OwnedHandle: From<T>,
{
    std::fs::File::from(std::os::windows::io::OwnedHandle::from(end))
}

/// The name of a signal number, `SIGTERM` for 15.
#[cfg_attr(
    not(unix),
    allow(dead_code, reason = "only Unix reports the signal that ended a child")
)]
pub(crate) fn signal_name(number: i32) -> String {
    let name = match number {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        4 => "SIGILL",
        6 => "SIGABRT",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        14 => "SIGALRM",
        15 => "SIGTERM",
        _ => return format!("SIG{number}"),
    };
    name.to_owned()
}

/// The exit code and the signal of a finished child.
pub(crate) fn exit_parts(status: std::process::ExitStatus) -> (i32, Option<String>) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return (0, Some(signal_name(signal)));
        }
    }
    (status.code().unwrap_or(1), None)
}

fn spawn(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = process_of(scope, call.this)?;
    let file = call.arg(scope, 0);
    let file = scope.to_rust_string(file)?;
    let args = call.arg(scope, 1);
    let args = strings_of(scope, args)?;
    let cwd = call.arg(scope, 2);
    let cwd = match scope.kind(cwd) {
        ValueKind::String => Some(scope.to_rust_string(cwd)?),
        _ => None,
    };
    let env = call.arg(scope, 3);
    let env_pairs = scope.is_array(env).then(|| strings_of(scope, env)).transpose()?;
    let stdio = call.arg(scope, 4);
    let entries = stdio_entries(scope, stdio)?;
    let flags = call.arg(scope, 5);
    let flags = scope.to_number(flags).unwrap_or(0.0) as u32;
    let mut command = build_command(scope, &file, &args, cwd, env_pairs, &entries, flags, false)?;
    let mut child: Child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok(scope.number(f64::from(uv::from_io_error(&error)))),
    };
    let pid = child.id();
    state.pid.set(pid);
    scope.set_number(call.this, "pid", f64::from(pid))?;
    let ends: [Option<std::fs::File>; 3] = [
        child.stdin.take().map(into_file),
        child.stdout.take().map(into_file),
        child.stderr.take().map(into_file),
    ];
    for (index, end) in ends.into_iter().enumerate() {
        if let (Some(end), Some(StdioEntry::Pipe(Some(handle)))) = (end, entries.get(index))
            && let Ok(pipe) = stream_of(scope, *handle)
        {
            *pipe.endpoint.borrow_mut() = Some(Endpoint::File(end));
        }
    }
    let environment = Environment::from_scope(scope)?;
    let core = environment.loop_core().clone();
    let idle: HandleCallback = Rc::new(|_scope: &mut dyn Scope| Ok(()));
    let id = core.create_handle(HandleKind::Generic, idle);
    core.handle_start(id);
    if !state.referenced.get() {
        core.handle_unref(id);
    }
    state.loop_handle.set(Some(id));
    let target = scope.persist(call.this, 1)?;
    state.target.set(Some(target));
    let target_id = target.id();
    let remote = core.remote();
    let spawned = std::thread::Builder::new()
        .name("nurt-child-wait".to_owned())
        .spawn(move || {
            let (code, signal) = match child.wait() {
                Ok(status) => exit_parts(status),
                Err(error) => (uv::from_io_error(&error), None),
            };
            remote.post(Box::new(move |scope: &mut dyn Scope| deliver_exit(scope, Persistent::from_raw(target_id), code, signal)));
        });
    if let Err(error) = spawned {
        return Ok(scope.number(f64::from(uv::from_io_error(&error))));
    }
    Ok(scope.number(0.0))
}

fn deliver_exit(scope: &mut dyn Scope, target: Persistent, code: i32, signal: Option<String>) -> JsResult<()> {
    let Some(this) = scope.persistent_get(target) else {
        return Ok(());
    };
    if let Ok(state) = process_of(scope, this) {
        if let Some(id) = state.loop_handle.take() {
            let environment = Environment::from_scope(scope)?;
            environment.loop_core().handle_close(id, None);
        }
        if let Some(kept) = state.target.take() {
            scope.persistent_delete(kept);
        }
    }
    let callback = scope.get(this, PropertyKey::Name("onexit"))?;
    if scope.is_callable(callback) {
        let code = scope.number(f64::from(code));
        let signal = match signal {
            Some(name) => scope.string(&name)?,
            None => scope.null(),
        };
        scope.call(callback, this, &[code, signal])?;
    }
    Ok(())
}

fn kill(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = process_of(scope, call.this)?;
    let signal = call.arg(scope, 0);
    let signal = scope.to_number(signal).unwrap_or(15.0) as i32;
    let pid = state.pid.get();
    if pid == 0 {
        return Ok(scope.number(f64::from(uv::code_of_name("ESRCH").unwrap_or(uv::UV_UNKNOWN))));
    }
    let code = crate::sys::kill(pid as i32, signal);
    Ok(scope.number(f64::from(code)))
}

fn close(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = process_of(scope, call.this)?;
    if let Some(id) = state.loop_handle.take() {
        let environment = Environment::from_scope(scope)?;
        environment.loop_core().handle_close(id, None);
    }
    if let Some(kept) = state.target.take() {
        scope.persistent_delete(kept);
    }
    Ok(scope.undefined())
}

fn set_referenced(scope: &mut dyn Scope, call: &CallInfo<'_>, referenced: bool) -> JsResult<Value> {
    let state = process_of(scope, call.this)?;
    state.referenced.set(referenced);
    if let Some(id) = state.loop_handle.get() {
        let environment = Environment::from_scope(scope)?;
        if referenced {
            environment.loop_core().handle_ref(id);
        } else {
            environment.loop_core().handle_unref(id);
        }
    }
    Ok(scope.undefined())
}

fn get_env_pairs(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let env = call.arg(scope, 0);
    if !matches!(scope.kind(env), ValueKind::Object) {
        return scope.new_array();
    }
    let keys = scope.own_keys(env, nurt_js::KeyFilter::OWN_ENUMERABLE_STRINGS)?;
    let mut pairs = Vec::with_capacity(keys.len());
    for key in keys {
        let value = scope.get(env, PropertyKey::Value(key))?;
        if matches!(scope.kind(value), ValueKind::Undefined) {
            continue;
        }
        let key = scope.to_rust_string(key)?;
        let value = scope.to_rust_string(value)?;
        pairs.push(scope.string(&format!("{key}={value}"))?);
    }
    scope.new_array_from(&pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_that_exist_are_kept() {
        let (program, arguments) = resolve_program("git", &["git".to_owned(), "status".to_owned()]);
        assert_eq!(program, PathBuf::from("git"));
        assert_eq!(arguments, ["status"]);
    }

    #[test]
    fn signals_have_names() {
        assert_eq!(signal_name(15), "SIGTERM");
        assert_eq!(signal_name(9), "SIGKILL");
        assert_eq!(signal_name(40), "SIG40");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
