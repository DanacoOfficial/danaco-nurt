// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/process_wrap.rs
// Responsibility:   The internalBinding('process_wrap') binding: child processes of child_process.spawn.
// Dependencies:     nurt_js, crate::bindings::stream_wrap, crate::environment, crate::loop_api, crate::sys, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `process_wrap` binding.
//!
//! `new Process()` is the handle of `ChildProcess`. `process.spawn(file,
//! args, cwd, envPairs, stdio, flags, uid, gid)` starts the program and
//! returns 0 or an error code; it sets `pid`. The entries of `stdio` are
//! `ignore`, `inherit`, `fd` (a descriptor of this process), `pipe` (the
//! `Pipe` handle of the entry gets the end of a new pipe) and `wrap` (the
//! endpoint of another stream handle). The descriptors 0, 1 and 2 of the
//! child are connected through the standard library; on Unix the entries from
//! index 3 on are connected too: a `pipe` entry (the IPC channel of `fork`,
//! or an extra pipe) is a socket pair whose one end becomes the endpoint of
//! the `Pipe` handle, `fd` and `inherit` entries copy a descriptor of this
//! process, and `ignore` leaves the descriptor closed. Elsewhere a `pipe`
//! entry from index 3 on makes `spawn` return `UV_ENOTSUP`. A thread waits for the child and calls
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

/// Constructs a process handle with a new process state.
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

/// Returns the process state wrapped in the given value.
fn process_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<ProcessState>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<ProcessState>().ok())
        .ok_or_else(|| crate::errors::invalid_this("Process"))
}

/// Converts the given array value into a vector of strings.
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
    // A program named `node` or `nodejs` already chooses the Node personality
    // by its name, so the name of the personality is not passed again.
    let named_node = executable.as_deref().and_then(Path::file_stem).is_some_and(|stem| {
        let stem = stem.to_string_lossy().to_lowercase();
        stem == "node" || stem == "nodejs"
    });
    match (personality, executable) {
        (Some("node"), Some(exe)) if named_node => (exe, rest),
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
                let fd = num_traits::AsPrimitive::<i32>::as_(scope.to_number(fd).unwrap_or(f64::from(index)));
                if fd == num_traits::AsPrimitive::<i32>::as_(index) { StdioEntry::Inherit } else { StdioEntry::Fd(fd) }
            }
            "fd" => {
                let fd = scope.get(entry, PropertyKey::Name("fd"))?;
                StdioEntry::Fd(num_traits::AsPrimitive::<i32>::as_(scope.to_number(fd)?))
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
        StdioEntry::Fd(fd) if num_traits::AsPrimitive::<usize>::as_(*fd) == index => Stdio::inherit(),
        StdioEntry::Fd(fd) => match endpoint_of_fd(*fd) {
            Ok(Endpoint::File(file)) => Stdio::from(file),
            _ => Stdio::inherit(),
        },
        StdioEntry::Wrap(handle) => match stream_of(scope, *handle) {
            Ok(state) => match state.endpoint.borrow().as_ref() {
                Some(Endpoint::File(file)) => file.try_clone().map_or_else(|_| Stdio::null(), Stdio::from),
                Some(Endpoint::Standard(fd)) if num_traits::AsPrimitive::<usize>::as_(*fd) == index => Stdio::inherit(),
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

/// The descriptors of the entries of `stdio` from index 3 on, prepared for
/// the child of a spawn.
#[cfg(unix)]
struct ExtraStdio {
    /// The ends of the socket pairs that the child gets; closed here after
    /// the spawn.
    child_ends: Vec<std::os::fd::OwnedFd>,
    /// The handles of the `pipe` entries with the ends that stay here.
    parent_ends: Vec<(Value, std::os::unix::net::UnixStream)>,
}

/// Prepares the entries of `stdio` from index 3 on and makes the child copy
/// them to their descriptor numbers before it starts the program.
#[cfg(unix)]
#[allow(unsafe_code, reason = "the hook between fork and exec calls fcntl and dup2 on descriptor numbers")]
fn extra_stdio(command: &mut Command, entries: &[StdioEntry]) -> std::io::Result<ExtraStdio> {
    use std::os::fd::{AsRawFd, OwnedFd};
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::CommandExt;
    let mut extra = ExtraStdio { child_ends: Vec::new(), parent_ends: Vec::new() };
    // Pairs of the descriptor in this process and its number in the child.
    let mut mappings: Vec<(i32, i32)> = Vec::new();
    for (index, entry) in entries.iter().enumerate().skip(3) {
        let target = num_traits::AsPrimitive::<i32>::as_(index);
        match entry {
            StdioEntry::Pipe(handle) => {
                let (parent, child) = UnixStream::pair()?;
                mappings.push((child.as_raw_fd(), target));
                extra.child_ends.push(OwnedFd::from(child));
                if let Some(handle) = handle {
                    extra.parent_ends.push((*handle, parent));
                }
            }
            StdioEntry::Fd(fd) => mappings.push((*fd, target)),
            StdioEntry::Inherit => mappings.push((target, target)),
            StdioEntry::Ignore | StdioEntry::Wrap(_) => {}
        }
    }
    let Some(floor) = mappings.iter().map(|&(_, target)| target + 1).max() else {
        return Ok(extra);
    };
    let mut staged = vec![-1_i32; mappings.len()];
    // SAFETY: the hook runs in the child between fork and exec and calls only fcntl, dup2
    // and last_os_error, which neither allocate nor take locks; every source is first copied
    // above all target numbers, so no target overwrites a source still to be copied.
    unsafe {
        command.pre_exec(move || {
            for (slot, &(source, _)) in staged.iter_mut().zip(&mappings) {
                let moved = libc::fcntl(source, libc::F_DUPFD_CLOEXEC, floor);
                if moved < 0 {
                    let error = std::io::Error::last_os_error();
                    // A descriptor that is not open in this process stays closed in the child.
                    if error.raw_os_error() == Some(libc::EBADF) {
                        continue;
                    }
                    return Err(error);
                }
                *slot = moved;
            }
            for (&moved, &(_, target)) in staged.iter().zip(&mappings) {
                if moved >= 0 && libc::dup2(moved, target) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(extra)
}

/// Closes the ends of the child and gives the `Pipe` handles of the `pipe`
/// entries their ends.
#[cfg(unix)]
fn attach_extra_stdio(scope: &mut dyn Scope, extra: ExtraStdio) -> JsResult<()> {
    use std::os::fd::AsRawFd;
    let ExtraStdio { child_ends, parent_ends } = extra;
    drop(child_ends);
    for (handle, end) in parent_ends {
        if let Ok(pipe) = stream_of(scope, handle) {
            pipe.fd.set(end.as_raw_fd());
            *pipe.endpoint.borrow_mut() = Some(Endpoint::Unix(end));
        }
    }
    Ok(())
}

/// The name of a signal number, `SIGTERM` for 15.
#[cfg_attr(
    not(unix),
    allow(dead_code, reason = "only Unix reports the signal that ended a child")
)]
/// Returns the name of the signal with the given number.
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

/// Starts the child process described by the options given as the first argument.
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
    let flags = num_traits::AsPrimitive::<u32>::as_(scope.to_number(flags).unwrap_or(0.0));
    let mut command = build_command(scope, &file, &args, cwd, env_pairs, &entries, flags, false)?;
    #[cfg(unix)]
    let extra = match extra_stdio(&mut command, &entries) {
        Ok(extra) => extra,
        Err(error) => return Ok(scope.number(f64::from(uv::from_io_error(&error)))),
    };
    #[cfg(not(unix))]
    if entries.iter().skip(3).any(|entry| matches!(entry, StdioEntry::Pipe(_))) {
        return Ok(scope.number(f64::from(uv::code_of_name("ENOTSUP").unwrap_or(uv::UV_UNKNOWN))));
    }
    let mut child: Child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok(scope.number(f64::from(uv::from_io_error(&error)))),
    };
    #[cfg(unix)]
    attach_extra_stdio(scope, extra)?;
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

/// Delivers the exit code and the signal name of a finished child process to the target.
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

/// Sends the signal given as the first argument to the child process.
fn kill(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = process_of(scope, call.this)?;
    let signal = call.arg(scope, 0);
    let signal = num_traits::AsPrimitive::<i32>::as_(scope.to_number(signal).unwrap_or(15.0));
    let pid = state.pid.get();
    if pid == 0 {
        return Ok(scope.number(f64::from(uv::code_of_name("ESRCH").unwrap_or(uv::UV_UNKNOWN))));
    }
    let code = crate::sys::kill(num_traits::AsPrimitive::<i32>::as_(pid), signal);
    Ok(scope.number(f64::from(code)))
}

/// Closes the process handle.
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

/// Sets whether the process handle keeps the event loop alive.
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

/// Returns the environment of the child process as an array of key and value pairs.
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

    /// Covers the case: programs that exist are kept.
    #[test]
    fn programs_that_exist_are_kept() {
        let (program, arguments) = resolve_program("git", &["git".to_owned(), "status".to_owned()]);
        assert_eq!(program, PathBuf::from("git"));
        assert_eq!(arguments, ["status"]);
    }

    /// Covers the case: signals have names.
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
