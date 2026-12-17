// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::spawn
// Responsibility:   Resolution of programs, arguments, environment and input of a run.
// Dependencies:     env, internal, nurt_contracts, resolve, windows_cmd
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Resolution of programs, arguments, environment and input of a run.
//!
//! A command is turned into a [`SpawnRequest`] without a shell. The program is
//! looked up in the search path of the child environment, batch files on
//! Windows are started through the command interpreter with every argument
//! quoted, and the environment is built from the inherited variables, the
//! configured defaults and the variables of the call, in this order. A
//! compatibility interpreter that `PATH` does not have (`sh`, `bash`, `cmd`,
//! `pwsh`, `powershell`, `node`, `npm`, `npx`) is started from the Nurt
//! executable itself, see [`internal`].

pub(crate) mod batch;
mod env;
mod internal;
mod resolve;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
mod windows_cmd;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::Launcher;
use nurt_contracts::value;
use nurt_interp_host::MARKER_USERS_EXTENSION;

use crate::iface::{Answer, ProcessLimits, SpawnRequest, StdinSource, TerminalUse};

pub(crate) use env::{ChildEnv, InheritEnv};
pub(crate) use resolve::resolve;
pub(crate) use windows_cmd::metacharacter_arguments;

/// Path notation and program search rules of the host that starts the
/// program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Platform {
    /// Linux and macOS: `PATH` separated by `:`, execute permission required,
    /// variable names compared case-sensitively.
    Unix,
    /// Windows: `PATH` separated by `;`, extensions from `PATHEXT`, batch files
    /// through the command interpreter, variable names compared without case.
    Windows,
}

impl Platform {
    /// Rules of the operating system family `os`.
    pub(crate) fn of(os: Os) -> Self {
        match os {
            Os::Windows => Self::Windows,
            _ => Self::Unix,
        }
    }

    /// Rules of the system this program was built for.
    pub(crate) fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// Program file and arguments ready to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Launch {
    /// File given to the operating system: the program, or the command
    /// interpreter for batch files.
    pub(crate) executable: PathBuf,
    /// Program found in the search path, as reported in the result.
    pub(crate) program: PathBuf,
    /// How the program is started.
    pub(crate) launcher: Launcher,
    /// Arguments without the program name; empty for batch files.
    pub(crate) args: Vec<OsString>,
    /// Complete command line of a batch file.
    pub(crate) command_line: Option<OsString>,
    /// Canonical name of the interpreter of Nurt that the launch starts
    /// through the Nurt executable; `None` for a program of the system.
    pub(crate) personality: Option<&'static str>,
}

impl Launch {
    /// Start request of this launch.
    #[allow(
        clippy::too_many_arguments,
        reason = "a start request is built from its parts at one place"
    )]
    /// Builds the spawn request from the working directory, the environment and the launch settings.
    pub(crate) fn request(
        &self,
        cwd: &Path,
        env: Arc<[(OsString, OsString)]>,
        stdin: StdinSource,
        merge_stderr: bool,
        limits: ProcessLimits,
        terminal: TerminalUse,
        answers: Vec<Answer>,
    ) -> SpawnRequest {
        let env = match self.personality {
            Some(personality) => internal::with_personality(env, personality),
            None => env,
        };
        SpawnRequest {
            program: self.executable.clone(),
            args: self.args.clone(),
            launcher: self.launcher,
            raw_command_line: self.command_line.clone(),
            cwd: cwd.to_path_buf(),
            env,
            stdin,
            merge_stderr,
            limits,
            terminal,
            answers,
            descriptors: Vec::new(),
        }
    }

    /// Arguments as the program receives them, program first, for previews.
    pub(crate) fn argv(&self) -> Vec<String> {
        match &self.command_line {
            Some(line) => vec![line.to_string_lossy().into_owned()],
            None => std::iter::once(self.executable.as_os_str())
                .chain(self.args.iter().map(OsString::as_os_str))
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
        }
    }
}

/// Directory of the marker files of the runs below the state directory.
const MARKER_DIR: &str = nurt_interp_host::MARKER_DIRECTORY;

/// Extension of a marker file of a live run.
const MARKER_EXTENSION: &str = nurt_interp_host::MARKER_EXTENSION;

/// Extension of a marker file that is being made and is not locked yet.
const MARKER_NEW_EXTENSION: &str = "new";

/// Pause between two attempts to take the lock of the users of a marker.
const USERS_RETRY: std::time::Duration = std::time::Duration::from_millis(100);

/// Longest wait of a run for the interpreters that left their changes to it.
const USERS_WAIT: std::time::Duration = std::time::Duration::from_secs(600);

/// Number of the next marker file of this process.
static NEXT_MARKER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The marker file of a run that tracks its changes. The run holds an
/// exclusive lock of the operating system on the file, which ends with the
/// process, so an interpreter tells a live run from a marker that a crashed
/// run left; the file is removed when the marker is dropped, at the end of
/// the run.
///
/// Next to it lies the file of its users (`<pid>-<n>.users`): an interpreter
/// that leaves its changes to the run holds a shared lock on it while it
/// works, and the run takes the exclusive lock before its last scan, so it
/// waits for such an interpreter, also one that the program left running,
/// and holds the lock until the marker file is removed.
#[derive(Debug)]
pub(crate) struct WatchMarker {
    path: PathBuf,
    /// The open file that holds the lock; closing it releases the lock.
    _held: std::fs::File,
    /// The file of the users of the marker.
    users: PathBuf,
    /// The exclusive lock of the users, held from the end of the wait until
    /// the marker is dropped, so that it is released only after the marker
    /// file is gone: an interpreter that starts after the last scan finds
    /// the lock taken or no marker, and records its changes itself.
    closed: Option<std::fs::File>,
}

impl WatchMarker {
    /// Path of the marker file.
    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Path of the file of the users of the marker.
    #[cfg(test)]
    pub(crate) fn users_path(&self) -> &Path {
        &self.users
    }

    /// Waits until no interpreter that left its changes to the run works,
    /// up to [`USERS_WAIT`] and, with `within_deadline`, within the deadline
    /// of `ctx`, and keeps them out until the marker is dropped. When the lock
    /// of the users cannot be taken (the longest wait passed, the wait was
    /// cancelled, the file cannot be locked) the marker file is removed at
    /// once, so that an interpreter that starts from then on records its
    /// changes itself; after the longest wait `ctx` carries the note
    /// `detection_scope`, as the changes that the interpreter still at work
    /// makes later are in no entry.
    ///
    /// # Errors
    ///
    /// As [`ExecCtx::sleep`] when the call is cancelled while waiting.
    pub(crate) fn wait_for_users(
        &mut self,
        ctx: &nurt_contracts::stage::ExecCtx,
        within_deadline: bool,
    ) -> Result<()> {
        self.wait_for_users_up_to(ctx, USERS_WAIT, within_deadline)
    }

    /// Removes the marker file: the run no longer takes the changes of an
    /// interpreter that starts from now on.
    fn retire(&self) {
        std::fs::remove_file(&self.path).ok();
    }

    /// [`WatchMarker::wait_for_users`] with the longest wait `limit`.
    pub(crate) fn wait_for_users_up_to(
        &mut self,
        ctx: &nurt_contracts::stage::ExecCtx,
        limit: std::time::Duration,
        within_deadline: bool,
    ) -> Result<()> {
        if self.closed.is_some() {
            return Ok(());
        }
        let Ok(file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.users)
        else {
            self.retire();
            return Ok(());
        };
        let started = std::time::Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => {
                    self.closed = Some(file);
                    return Ok(());
                }
                Err(std::fs::TryLockError::WouldBlock) if started.elapsed() < limit => {
                    let paused = if within_deadline {
                        ctx.sleep(USERS_RETRY)
                    } else {
                        ctx.clock()
                            .sleep(USERS_RETRY, ctx.cancel())
                            .map_err(nurt_contracts::stage::CancelReason::to_error)
                    };
                    if let Err(error) = paused {
                        self.retire();
                        return Err(error);
                    }
                }
                Err(std::fs::TryLockError::WouldBlock) => {
                    ctx.note(nurt_contracts::report::NotableEntry {
                        detail: Some(format!(
                            "an interpreter of Nurt that left its changes to this run still works after {} s; the changes that it makes later are in no entry",
                            limit.as_secs()
                        )),
                        ..nurt_contracts::report::NotableEntry::new(
                            nurt_contracts::report::Notable::DetectionScope,
                        )
                    });
                    self.retire();
                    return Ok(());
                }
                Err(std::fs::TryLockError::Error(_)) => {
                    self.retire();
                    return Ok(());
                }
            }
        }
    }
}

impl Drop for WatchMarker {
    /// Removes the marker file and the file of its users; the locks are
    /// released after it, when the files close.
    fn drop(&mut self) {
        std::fs::remove_file(&self.path).ok();
        std::fs::remove_file(&self.users).ok();
    }
}

/// Removes the marker files in `dir` that no process locks: runs that ended
/// without removing them (a crash) left them. A file that is still being made
/// has another extension and is left alone.
fn sweep_markers(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_none_or(|extension| extension != MARKER_EXTENSION)
        {
            continue;
        }
        let Ok(file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        else {
            continue;
        };
        if file.try_lock().is_ok() {
            std::fs::remove_file(&path).ok();
            std::fs::remove_file(path.with_extension(MARKER_USERS_EXTENSION)).ok();
        }
    }
}

/// Makes the locked marker file `<pid>-<n>.run` in `dir`: the file is made
/// and locked under a temporary name and then renamed, so that a sweep never
/// takes the file of a live run for a stale one.
fn make_marker(dir: &Path) -> std::io::Result<WatchMarker> {
    std::fs::create_dir_all(dir)?;
    sweep_markers(dir);
    let number = NEXT_MARKER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stem = format!("{}-{number}", std::process::id());
    let fresh = dir.join(format!("{stem}.{MARKER_NEW_EXTENSION}"));
    let path = dir.join(format!("{stem}.{MARKER_EXTENSION}"));
    let users = dir.join(format!("{stem}.{MARKER_USERS_EXTENSION}"));
    std::fs::write(&users, b"")?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&fresh)?;
    let locked = file
        .try_lock()
        .map_err(|error| std::io::Error::other(error.to_string()))
        .and_then(|()| std::fs::rename(&fresh, &path));
    if let Err(error) = locked {
        std::fs::remove_file(&fresh).ok();
        std::fs::remove_file(&users).ok();
        return Err(error);
    }
    Ok(WatchMarker {
        path,
        _held: file,
        users,
        closed: None,
    })
}

/// The environment `env` with the variables that name the directories `watch`
/// whose changes the run records and the marker file of the run, created and
/// locked in `state_dir`, for an interpreter of Nurt that the program starts;
/// the marker lives as long as the returned value. `env` unchanged and no
/// marker when there is no directory to watch, no state directory or the file
/// cannot be made: the interpreter then records its changes itself.
pub(crate) fn mark_watch(
    env: Arc<[(OsString, OsString)]>,
    watch: &[PathBuf],
    state_dir: Option<&Path>,
) -> (Arc<[(OsString, OsString)]>, Option<WatchMarker>) {
    let Some(state_dir) = state_dir.filter(|_| !watch.is_empty()) else {
        return (env, None);
    };
    let Ok(marker) = make_marker(&state_dir.join(MARKER_DIR)) else {
        return (env, None);
    };
    match internal::with_watch_marker(&env, watch, marker.path.as_os_str()) {
        Some(changed) => (changed, Some(marker)),
        None => (env, None),
    }
}

/// Resolves the program of `command` and prepares its arguments.
///
/// # Errors
///
/// Fails with `E_ARG` for an empty command, a NUL character in an argument or
/// an argument a batch file cannot receive, `E_PROGRAM_NOT_FOUND` when the
/// program is not found and `E_SPAWN` when the program file cannot be run.
///
/// A bare compatibility interpreter name that `PATH` lacks, or that
/// `NURT_PREFER_INTERNAL=1` prefers, is launched through the Nurt executable.
pub(crate) fn prepare_launch(command: &[String], cwd: &Path, env: &ChildEnv) -> Result<Launch> {
    prepare_launch_with(command, cwd, env, internal::executable)
}

/// [`prepare_launch`] with the Nurt executable given by `executable`, which is
/// called only when a compatibility interpreter is started from it.
pub(crate) fn prepare_launch_with(
    command: &[String],
    cwd: &Path,
    env: &ChildEnv,
    executable: impl FnOnce() -> Option<PathBuf>,
) -> Result<Launch> {
    let Some((program, args)) = command.split_first() else {
        return Err(Error::new(
            ErrorCode::Arg,
            "the command is empty; give the program as the first element",
        )
        .with_problem("empty_command"));
    };
    if let Some(index) = command.iter().position(|arg| arg.contains('\0')) {
        return Err(unpassable(
            command,
            index,
            "nul_in_argument",
            "contains a NUL character, which no program can receive",
        ));
    }
    let interpreter = internal::interpreter_of(program, env.platform());
    let mut executable = Some(executable);
    if let Some(name) = interpreter
        && internal::prefers_internal(env)
        && let Some(path) = executable.take().and_then(|find| find())
    {
        return Ok(internal_launch(name, path, args));
    }
    let resolved = match resolve(command, cwd, env) {
        Ok(resolved) => resolved,
        Err(error) if error.code() == ErrorCode::ProgramNotFound => {
            return match (interpreter, executable.and_then(|find| find())) {
                (Some(name), Some(path)) => Ok(internal_launch(name, path, args)),
                _ => Err(error),
            };
        }
        Err(error) => return Err(error),
    };
    if resolved.launcher == Launcher::Cmd {
        let script = resolved.path.to_string_lossy();
        let line = windows_cmd::command_line(&script, args).map_err(|problem| {
            unpassable(command, problem.index, problem.problem, problem.reason)
        })?;
        // The batch file runs in the command interpreter of Windows; when the
        // machine has none, or `NURT_PREFER_INTERNAL=1` asks for it, in the
        // interpreter `cmd` of the Nurt executable. The command line starts with
        // `cmd.exe`, so the executable selects the interpreter by that name.
        let system = windows_cmd::interpreter(env.host_system_root());
        let internal = (internal::prefers_internal(env) || !system.is_file())
            .then(|| executable.take().and_then(|find| find()))
            .flatten();
        let personality = internal.is_some().then_some("cmd");
        return Ok(Launch {
            executable: internal.unwrap_or(system),
            program: resolved.path,
            launcher: Launcher::Cmd,
            args: Vec::new(),
            command_line: Some(OsString::from(line)),
            personality,
        });
    }
    Ok(Launch {
        executable: resolved.path.clone(),
        program: resolved.path,
        launcher: Launcher::Direct,
        args: args.iter().map(OsString::from).collect(),
        command_line: None,
        personality: None,
    })
}

/// Launch of the interpreter `personality` through the Nurt executable `path`.
fn internal_launch(personality: &'static str, path: PathBuf, args: &[String]) -> Launch {
    Launch {
        executable: path.clone(),
        program: path,
        launcher: Launcher::Direct,
        args: args.iter().map(OsString::from).collect(),
        command_line: None,
        personality: Some(personality),
    }
}

/// Error for an argument that cannot be passed without changing its meaning.
/// The fix passes the argument on standard input instead.
fn unpassable(command: &[String], index: usize, problem: &str, reason: &str) -> Error {
    let mut error = Error::new(
        ErrorCode::Arg,
        format!(
            "element {index} of the command {reason}; pass the text on standard input or in a file"
        ),
    )
    .with_problem(problem)
    .with_detail("index", serde_json::Value::from(index));
    if index > 0 {
        let rest: Vec<String> = command
            .iter()
            .enumerate()
            .filter(|(position, _)| *position != index)
            .map(|(_, arg)| arg.clone())
            .collect();
        error = error.with_fix(format!(
            "{} stdin: {}",
            program_text(&rest),
            command
                .get(index)
                .map(|arg| text_literal(arg))
                .unwrap_or_default()
        ));
    }
    error
}

/// Checks that the working directory exists and is a directory.
///
/// # Errors
///
/// Fails with `E_SPAWN` whose cause is `E_NOT_FOUND` or `E_IO`.
pub(crate) fn check_cwd(cwd: &Path) -> Result<()> {
    match std::fs::metadata(cwd) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(Error::new(
            ErrorCode::Spawn,
            format!(
                "the working directory of the program (`cwd`) {} is not a directory; give a directory in `cwd`, the console has no current directory",
                cwd.display()
            ),
        )
        .with_problem("cwd_not_directory")
        .with_cause(Error::new(
            ErrorCode::Io,
            format!("{} is not a directory", cwd.display()),
        ))),
        Err(source) => Err(Error::new(
            ErrorCode::Spawn,
            format!(
                "the working directory of the program (`cwd`) {} does not exist; give an existing directory in `cwd`, the console has no current directory",
                cwd.display()
            ),
        )
        .with_problem("cwd_missing")
        .with_cause(Error::new(
            if source.kind() == std::io::ErrorKind::NotFound {
                ErrorCode::NotFound
            } else {
                ErrorCode::Io
            },
            source.to_string(),
        ))),
    }
}

/// Prefix of a network path in the extended-length form of Windows.
const UNC_PREFIX: &str = r"\\?\UNC\";

/// Path in the canonical form of records: `/` as the separator on every
/// system.
pub(crate) fn record_path(path: &Path, platform: Platform) -> value::Path {
    let text = path.to_string_lossy();
    match platform {
        Platform::Unix => value::Path::new(text.into_owned()),
        Platform::Windows => {
            let mut canonical = match text.get(..UNC_PREFIX.len()) {
                Some(prefix) if prefix.eq_ignore_ascii_case(UNC_PREFIX) => {
                    format!("//{}", text[UNC_PREFIX.len()..].replace('\\', "/"))
                }
                _ => text
                    .strip_prefix(r"\\?\")
                    .unwrap_or(&text)
                    .replace('\\', "/"),
            };
            if let Some(drive) = canonical.get(..1)
                && canonical.get(1..2) == Some(":")
            {
                canonical.replace_range(..1, &drive.to_ascii_uppercase());
            }
            value::Path::new(canonical)
        }
    }
}

/// The `run` stage for `command`, as program text.
pub(crate) fn program_text(command: &[String]) -> String {
    let items: Vec<String> = command.iter().map(|arg| text_literal(arg)).collect();
    format!("run [{}]", items.join(", "))
}

/// Text literal of the language with escapes for `\`, `"` and control
/// characters.
pub(crate) fn text_literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for character in text.chars() {
        match character {
            '\\' => literal.push_str(r"\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str(r"\n"),
            '\r' => literal.push_str(r"\r"),
            '\t' => literal.push_str(r"\t"),
            '\0' => literal.push_str(r"\0"),
            other if other.is_control() => {
                literal.push_str(&format!("\\u{{{:X}}}", u32::from(other)));
            }
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
