// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch::process
// Responsibility:   Starting a program with the handles of the interpreter, pumping its output and waiting for its exit code.
// Dependencies:     interp, os, launch::words
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Starting a program.
//!
//! A program is started with the handles 0, 1 and 2 of the interpreter:
//!
//! * a handle that is still the standard stream of the process
//!   ([`Io::is_native`]) is inherited, so the program talks to the console
//!   directly and keeps its interactive behaviour;
//! * any other open handle (a file, a pipe, a captured buffer) is connected to
//!   the program through an operating-system pipe and a pump thread that
//!   copies the bytes; `2>&1` on such a handle uses one pipe for both streams
//!   so that their order is kept;
//! * a closed handle is connected to the null device.
//!
//! The handles 3 to 9 are not passed on: neither Windows nor Unix lets a
//! program inherit them by number.
//!
//! The environment of the program is the environment of the interpreter and
//! not that of the process. On Windows the arguments are passed as written
//! (`CommandExt::raw_arg`), which is the text that `CreateProcessW` receives.

use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::interp::{Frame, Interpreter, Io, LEVEL_FAILURE, LaunchOutcome, LaunchRequest};
use crate::launch::{resolve, words};
use crate::os::{self, ChildKind};

/// Size of the buffer of a pump, in bytes.
const PUMP_BUFFER_BYTES: usize = 16 * 1024;

/// Held while a pipe is created and a program is started.
///
/// macOS has no atomic `pipe2`: the standard library creates a pipe and then
/// marks its ends close-on-exec. A program started on another thread between
/// the two steps inherits an end of the pipe and keeps it open, so the reader
/// of that pipe never sees the end of the stream. Both sides of `a | b` start
/// programs at the same time, so every creation of a pipe and every start of a
/// program takes this lock.
static SPAWN_LOCK: Mutex<()> = Mutex::new(());

/// Takes [`SPAWN_LOCK`]; a lock poisoned by a panic is still usable.
pub(crate) fn lock_spawn() -> MutexGuard<'static, ()> {
    SPAWN_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long the wait for a program in a group of its own sleeps between two
/// checks, in milliseconds.
const WAIT_POLL_MILLIS: u64 = 20;

/// The arguments of a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Arguments {
    /// The text that follows the program name, as written.
    Raw(String),
    /// Separate arguments.
    List(Vec<String>),
}

/// What to start and how.
pub(crate) struct ProgramSpec<'a> {
    /// The program, a path.
    pub(crate) path: &'a Path,
    /// Its arguments.
    pub(crate) arguments: &'a Arguments,
    /// Its relation to the console and to Ctrl+C.
    pub(crate) kind: ChildKind,
    /// The directory it starts in; the current one when `None`.
    pub(crate) directory: Option<&'a Path>,
    /// Whether the handles of the interpreter are connected to the program
    /// through pumps (otherwise a handle is inherited or null).
    pub(crate) connect: bool,
    /// Process creation flags of Windows (the priority class); other systems
    /// ignore them.
    pub(crate) flags: u32,
}

/// A program that runs.
pub(crate) struct Running {
    child: Child,
    pumps: Vec<JoinHandle<()>>,
    kind: ChildKind,
}

impl Running {
    /// Waits for the program and for its pumps, and returns the exit code. A
    /// program that Ctrl+C ended leaves a record that the interpreter reads.
    pub(crate) fn wait(mut self) -> i32 {
        let status = if self.kind == ChildKind::Foreground {
            self.child.wait()
        } else {
            wait_forwarding(&mut self.child)
        };
        for pump in self.pumps.drain(..) {
            pump.join().ok();
        }
        let code = status.map_or(LEVEL_FAILURE, os::exit_code);
        if code == os::STATUS_CONTROL_C_EXIT {
            os::note_interrupt();
        }
        code
    }

    /// Lets the program run on without waiting: a thread reaps it and ends
    /// the pumps.
    pub(crate) fn detach(self) {
        let Self {
            mut child, pumps, ..
        } = self;
        thread::Builder::new()
            .spawn(move || {
                child.wait().ok();
                for pump in pumps {
                    pump.join().ok();
                }
            })
            .ok();
    }
}

/// Waits for `child`, which leads a process group of its own and so does not
/// receive the Ctrl+C of the console: when Ctrl+C is recorded, the interrupt
/// event is sent to the group once.
fn wait_forwarding(child: &mut Child) -> io::Result<ExitStatus> {
    let mut forwarded = false;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if !forwarded && os::interrupt_pending() {
            os::interrupt_group(child.id());
            forwarded = true;
        }
        thread::sleep(Duration::from_millis(WAIT_POLL_MILLIS));
    }
}

/// Copies everything from `source` to the handle `handle` of `io` and ends at
/// the end of `source`, or when the handle cannot be written, which drops
/// `source` and so tells the program that nobody reads its output.
fn pump_output<R: Read>(mut source: R, io: &Io, handle: u8) {
    let mut buffer = vec![0_u8; PUMP_BUFFER_BYTES];
    loop {
        match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                if io
                    .write_bytes(handle, buffer.get(..count).unwrap_or_default())
                    .is_err()
                {
                    break;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// Copies the handle 0 of `io` to `sink` until the input ends or the program
/// stops reading.
fn pump_input<W: Write>(mut sink: W, io: &Io) {
    let mut buffer = vec![0_u8; PUMP_BUFFER_BYTES];
    loop {
        match io.read_some(0, &mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                if sink
                    .write_all(buffer.get(..count).unwrap_or_default())
                    .is_err()
                {
                    break;
                }
            }
        }
    }
}

/// The way one handle reaches the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Inherit,
    Pipe,
    Null,
}

/// The route of the output handle `handle`.
fn output_route(io: &Io, handle: u8, connect: bool) -> Route {
    if io.is_native(handle) {
        Route::Inherit
    } else if connect && io.is_output(handle) {
        Route::Pipe
    } else {
        Route::Null
    }
}

/// The route of the input handle 0.
fn input_route(io: &Io, connect: bool) -> Route {
    if io.is_native(0) {
        Route::Inherit
    } else if connect && io.is_input(0) {
        Route::Pipe
    } else {
        Route::Null
    }
}

/// The standard stream of `route` for the program: inherited, piped or null.
fn stdio_of(route: Route) -> Stdio {
    match route {
        Route::Inherit => Stdio::inherit(),
        Route::Pipe => Stdio::piped(),
        Route::Null => Stdio::null(),
    }
}

/// Adds `arguments` to `command`.
fn add_arguments(command: &mut Command, arguments: &Arguments) {
    match arguments {
        #[cfg(windows)]
        Arguments::Raw(text) => {
            use std::os::windows::process::CommandExt;
            command.raw_arg(text);
        }
        #[cfg(not(windows))]
        Arguments::Raw(text) => {
            command.args(words::split_words(text));
        }
        Arguments::List(list) => {
            command.args(list);
        }
    }
}

/// Starts the program of `spec` with the handles of `io` and the environment
/// of `interpreter`.
///
/// # Errors
///
/// Returns the error of the system when the program cannot be started.
pub(crate) fn spawn(
    interpreter: &Interpreter,
    spec: &ProgramSpec<'_>,
    io: &Io,
) -> io::Result<Running> {
    let mut command = Command::new(spec.path);
    add_arguments(&mut command, spec.arguments);
    command.env_clear();
    for (name, value) in interpreter.environment().visible() {
        command.env(name, value);
    }
    if let Some(directory) = spec.directory {
        command.current_dir(directory);
    }
    os::prepare_child(&mut command, spec.kind, spec.flags);

    let input = input_route(io, spec.connect);
    let merged = spec.connect
        && !io.is_native(1)
        && io.is_output(1)
        && io.is_output(2)
        && io.same_target(1, 2);
    let out = output_route(io, 1, spec.connect);
    let err = output_route(io, 2, spec.connect);
    let spawn_guard = lock_spawn();
    command.stdin(stdio_of(input));
    let mut merged_reader = None;
    if merged {
        let (reader, writer) = io::pipe()?;
        command.stdout(writer.try_clone()?);
        command.stderr(writer);
        merged_reader = Some(reader);
    } else {
        command.stdout(stdio_of(out));
        command.stderr(stdio_of(err));
    }

    let _ = os::take_interrupt();
    let mut child = command.spawn()?;
    drop(command);
    drop(spawn_guard);

    let mut pumps = Vec::new();
    if input == Route::Pipe
        && let Some(stdin) = child.stdin.take()
    {
        let source = io.clone();
        thread::Builder::new()
            .spawn(move || pump_input(stdin, &source))
            .ok();
    }
    if let Some(reader) = merged_reader {
        let target = io.clone();
        if let Ok(pump) = thread::Builder::new().spawn(move || pump_output(reader, &target, 1)) {
            pumps.push(pump);
        }
    } else {
        if out == Route::Pipe
            && let Some(stdout) = child.stdout.take()
        {
            let target = io.clone();
            if let Ok(pump) = thread::Builder::new().spawn(move || pump_output(stdout, &target, 1))
            {
                pumps.push(pump);
            }
        }
        if err == Route::Pipe
            && let Some(stderr) = child.stderr.take()
        {
            let target = io.clone();
            if let Ok(pump) = thread::Builder::new().spawn(move || pump_output(stderr, &target, 2))
            {
                pumps.push(pump);
            }
        }
    }
    Ok(Running {
        child,
        pumps,
        kind: spec.kind,
    })
}

/// Writes the message for a program that could not be started and returns the
/// outcome of the launch.
pub(crate) fn report_failure(interpreter: &Interpreter, error: &io::Error) -> LaunchOutcome {
    let message = match error.kind() {
        io::ErrorKind::NotFound => return LaunchOutcome::NotFound,
        io::ErrorKind::PermissionDenied => "Access is denied.",
        _ => "The system cannot execute the specified program.",
    };
    interpreter.write_error(message);
    LaunchOutcome::Finished(LEVEL_FAILURE)
}

/// Runs the program `path` as the command of `request` and waits for it. A
/// program of the GUI subsystem that is started from a command line and not
/// from a batch file is not waited for, as in `cmd.exe`.
pub(crate) fn run_program(
    interpreter: &mut Interpreter,
    request: &LaunchRequest<'_>,
    path: &Path,
) -> LaunchOutcome {
    let arguments = Arguments::Raw(words::trim_arguments(request.arguments).to_owned());
    let from_line = interpreter.frames.last().is_some_and(Frame::is_line);
    let detached = cfg!(windows) && from_line && resolve::is_gui_program(path);
    let spec = ProgramSpec {
        path,
        arguments: &arguments,
        kind: ChildKind::Foreground,
        directory: None,
        connect: !detached,
        flags: 0,
    };
    match spawn(interpreter, &spec, &request.io) {
        Ok(running) if detached => {
            running.detach();
            LaunchOutcome::Finished(0)
        }
        Ok(running) => LaunchOutcome::Finished(running.wait()),
        Err(error) => report_failure(interpreter, &error),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
