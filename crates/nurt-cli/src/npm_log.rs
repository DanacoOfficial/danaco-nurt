// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::npm_log
// Responsibility:   The recorded run of the npm commands that change the files of a project.
// Dependencies:     nurt-npm, nurt-core, nurt-contracts, nurt-interp-host
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The recorded run of the npm commands that change a project.
//!
//! `npm install`, `ci`, `uninstall`, `update` and `prune` change
//! `node_modules`, `package.json` and `package-lock.json` of the project. The
//! host runs such a command as one program `run` of the Nurt engine: the same
//! executable as `npm` (the variable `NURT_PERSONALITY`), with the project
//! folder watched (`track_changes: scan`). The change tracker of `run` keeps
//! the previous content of the files and records the changes as one log
//! entry, so one `nurt undo` reverses the whole command. The output of npm is
//! written to the standard output and the standard error after the command
//! ends, and the exit code is the one of npm.
//!
//! The variable `NURT_NPM_TRASH` with the value `off` runs npm without the
//! trash; the inner run sets it, so the command is recorded once. When the
//! engine cannot be opened or the program does not start, npm runs without
//! the trash.
//!
//! npm started by a program `run` of Nurt whose watched directories (the
//! variable `NURT_RUN_WATCH`) hold the project runs without an entry of its
//! own while the run holds the lock of its marker file (the variable
//! `NURT_RUN_MARKER`): the run records the changes in its entry, in the
//! session of the run, so they are neither recorded twice nor shown as
//! changes of another session. npm started by a process that outlived the run
//! finds the marker gone or no longer locked, as after a crash of the run,
//! and records its changes in an entry of its own; a marker left unlocked is
//! removed. npm that leaves its changes to the run holds a shared lock on the
//! file of the users of the marker while it works, and the run waits for it
//! before its last scan, also when the program left npm running; npm that
//! finds the run already finishing (the lock taken) records its own entry.
//! Only when the run stopped waiting (after 10 minutes) does npm write a
//! warning on the standard error: its changes after the last scan of the run
//! are in no entry.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_core::{Engine, EngineConfig, Frontend, LanguageFrontend, UnavailableFrontend};
use nurt_interp_host::{
    Invocation, MARKER_USERS_EXTENSION, MARKER_VARIABLE, PERSONALITY_VARIABLE, WATCH_VARIABLE,
    marker_file,
};

/// The variable that turns the trash of the npm commands off.
pub const LOG_VARIABLE: &str = "NURT_NPM_TRASH";

/// Whether the trash of the npm commands is switched off.
fn switched_off() -> bool {
    std::env::var(LOG_VARIABLE).is_ok_and(|value| value.eq_ignore_ascii_case("off"))
}

/// Whether the directories `watched`, the value of [`WATCH_VARIABLE`] that a
/// run of Nurt gave, hold the project folder `project`, so that the run
/// records the changes of npm.
fn watched_by_a_run(watched: Option<&std::ffi::OsStr>, project: &Path) -> bool {
    watched.is_some_and(|value| {
        std::env::split_paths(value)
            .any(|directory| !directory.as_os_str().is_empty() && project.starts_with(&directory))
    })
}

/// The warning of npm that ended after the run that recorded its changes.
const RUN_ENDED_WARNING: &str = "nurt: the run of Nurt that recorded the changes of this project ended before npm finished; the changes made after the run ended are in no log entry and `nurt undo` does not restore them";

/// Whether the run that gave the watched directories still records the
/// changes: the run holds the lock of its marker file `marker`, the value of
/// [`MARKER_VARIABLE`]. A marker that no process locks is left by a run that
/// ended without removing it (a crash) and is removed.
///
/// Only a value of the shape that `run` gives ([`marker_file`]) that names a
/// regular file, not a link, is a marker: the variable can be set by anyone,
/// and no other file is locked or removed.
fn run_still_records(marker: Option<&std::ffi::OsStr>) -> bool {
    let Some(path) = marker.and_then(marker_file) else {
        return false;
    };
    if !std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_file()) {
        return false;
    }
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
    else {
        return false;
    };
    match file.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => true,
        Ok(()) => {
            std::fs::remove_file(path).ok();
            false
        }
        Err(std::fs::TryLockError::Error(_)) => false,
    }
}

/// The place of npm among the users of the marker `marker` of a run.
enum Users {
    /// npm joined the users: the shared lock, or `None` when the run keeps no
    /// file of users.
    Joined(Option<std::fs::File>),
    /// The run holds the exclusive lock: it is taking its last scan, so npm
    /// records its own entry.
    Closed,
}

/// Joins npm to the users of the marker `marker`.
fn join_users(marker: &std::ffi::OsStr) -> Users {
    let path = Path::new(marker).with_extension(MARKER_USERS_EXTENSION);
    let Ok(file) = std::fs::OpenOptions::new().read(true).open(&path) else {
        return Users::Joined(None);
    };
    match file.try_lock_shared() {
        Ok(()) => Users::Joined(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Users::Closed,
        Err(std::fs::TryLockError::Error(_)) => Users::Joined(None),
    }
}

/// How an npm command of a project is run.
#[derive(Debug)]
pub enum NpmRun {
    /// The command ran as a program `run` of the engine with this exit code.
    Recorded(i32),
    /// A run of Nurt records the changes; npm runs directly while it holds
    /// the shared lock of the users of the marker, and [`NpmRun::finish`]
    /// warns when the run ended before npm.
    LeftToRun {
        /// The marker file of the run.
        marker: std::ffi::OsString,
        /// The shared lock of the users of the marker.
        users: Option<std::fs::File>,
    },
    /// npm runs directly without an entry.
    Direct,
}

impl NpmRun {
    /// Ends the direct run of npm: writes the warning `RUN_ENDED_WARNING` on the
    /// standard error when the run that recorded the changes ended meanwhile,
    /// then leaves the users of the marker.
    pub fn finish(self) {
        if let Self::LeftToRun { marker, users } = self {
            let ended = !run_still_records(Some(marker.as_os_str()));
            drop(users);
            if !ended {
                return;
            }
            let mut stderr = std::io::stderr();
            writeln!(stderr, "{RUN_ENDED_WARNING}").ok();
        }
    }
}

/// A text literal of the Nurt language.
fn text_literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for c in text.chars() {
        match c {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

/// A path as a text literal with `/` as the separator.
fn path_literal(path: &Path) -> String {
    text_literal(&path.to_string_lossy().replace('\\', "/"))
}

/// The program `run` of the npm command: the executable with its arguments,
/// the working folder, the project folder watched and no time limits.
fn program(executable: &Path, arguments: &[String], cwd: &Path, project: &Path) -> String {
    let mut command = vec![path_literal(executable)];
    command.extend(arguments.iter().map(|argument| text_literal(argument)));
    format!(
        "run [{}] cwd: {} env: {{{}: \"npm\", {}: \"off\"}} watch: [{}] track_changes: scan wait: forever timeout: 0s idle_timeout: 0s show: none",
        command.join(", "),
        path_literal(cwd),
        text_literal(PERSONALITY_VARIABLE),
        text_literal(LOG_VARIABLE),
        path_literal(project)
    )
}

/// Copies the content of a spool file to a stream; a missing file is no output.
fn replay(file: Option<&str>, stream: &mut dyn Write) {
    if let Some(path) = file
        && let Ok(content) = std::fs::read(path)
    {
        stream.write_all(&content).ok();
        stream.flush().ok();
    }
}

/// Runs the npm command of the invocation through the engine with the project
/// folder `project` watched and returns the exit code of npm, or `None` when
/// the trash is off, an argument is not valid Unicode, the engine cannot be
/// opened or the program did not start; the caller then runs npm directly.
#[must_use]
pub fn run_logged(invocation: &Invocation, project: &Path) -> NpmRun {
    if switched_off() {
        return NpmRun::Direct;
    }
    let marker = std::env::var_os(MARKER_VARIABLE).filter(|marker| marker_file(marker).is_some());
    if let Some(marker) = marker
        && watched_by_a_run(std::env::var_os(WATCH_VARIABLE).as_deref(), project)
        && let Users::Joined(users) = join_users(&marker)
        && run_still_records(Some(marker.as_os_str()))
    {
        return NpmRun::LeftToRun { marker, users };
    }
    record(invocation, project).map_or(NpmRun::Direct, NpmRun::Recorded)
}

/// Runs the npm command as a program `run` of the engine and returns its
/// exit code; `None` when it could not run so.
fn record(invocation: &Invocation, project: &Path) -> Option<i32> {
    let arguments = invocation
        .args
        .iter()
        .map(|argument| argument.to_str().map(str::to_owned))
        .collect::<Option<Vec<String>>>()?;
    let executable = std::env::current_exe().ok()?;
    let cwd = std::env::current_dir().ok()?;
    let frontend: Arc<dyn Frontend> = match LanguageFrontend::new() {
        Ok(frontend) => Arc::new(frontend),
        Err(_) => Arc::new(UnavailableFrontend),
    };
    let engine = Engine::open(EngineConfig::system().with_frontend(frontend)).ok()?;
    let request = Request::program(program(&executable, &arguments, &cwd, project));
    let response = engine.run(&request);
    let exec = response.report.exec.as_ref()?.to_plain_json();
    let code = exec
        .get("exit_code")
        .and_then(serde_json::Value::as_i64)
        .and_then(|code| i32::try_from(code).ok())?;
    replay(
        exec.get("stdout_file").and_then(serde_json::Value::as_str),
        &mut std::io::stdout(),
    );
    replay(
        exec.get("stderr_file").and_then(serde_json::Value::as_str),
        &mut std::io::stderr(),
    );
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the program runs npm with the project watched.
    #[test]
    fn the_program_runs_npm_with_the_project_watched() {
        let text = program(
            Path::new("/opt/nurt/nurt"),
            &["install".to_owned(), "lodash".to_owned()],
            Path::new("/home/user/app/src"),
            Path::new("/home/user/app"),
        );
        assert_eq!(
            text,
            "run [\"/opt/nurt/nurt\", \"install\", \"lodash\"] cwd: \"/home/user/app/src\" env: {\"NURT_PERSONALITY\": \"npm\", \"NURT_NPM_TRASH\": \"off\"} watch: [\"/home/user/app\"] track_changes: scan wait: forever timeout: 0s idle_timeout: 0s show: none"
        );
    }

    /// Covers the case: a project inside a directory that a run watches is
    /// left to the run, and one outside it is not.
    #[test]
    fn a_project_watched_by_a_run_is_left_to_the_run() {
        let watched = std::env::join_paths(["/srv/one", "/home/user"]).unwrap();
        assert!(watched_by_a_run(
            Some(&watched),
            Path::new("/home/user/app")
        ));
        assert!(watched_by_a_run(Some(&watched), Path::new("/srv/one")));
        assert!(!watched_by_a_run(Some(&watched), Path::new("/srv/other")));
        assert!(!watched_by_a_run(Some(&watched), Path::new("/home")));
        assert!(!watched_by_a_run(None, Path::new("/home/user/app")));
        assert!(!watched_by_a_run(
            Some(std::ffi::OsStr::new("")),
            Path::new("/home/user/app")
        ));
    }

    /// Covers the case: npm leaves its changes to the run only while the
    /// marker file of the run exists, so a process that outlived the run
    /// records its own changes.
    #[test]
    fn the_run_records_only_while_its_marker_exists() {
        let dir = tempfile::tempdir().unwrap();
        let markers = dir.path().join("run-markers");
        std::fs::create_dir(&markers).unwrap();
        let marker = markers.join("1-0.run");
        let held = std::fs::File::create(&marker).unwrap();
        held.try_lock().unwrap();
        assert!(run_still_records(Some(marker.as_os_str())));
        // The run ended without removing its marker (a crash): the marker
        // is not locked any more, so it is removed and npm records itself.
        drop(held);
        assert!(!run_still_records(Some(marker.as_os_str())));
        assert!(!marker.exists());
        assert!(!run_still_records(Some(marker.as_os_str())));
        assert!(!run_still_records(None));
        assert!(!run_still_records(Some(std::ffi::OsStr::new(""))));
        // A directory is not a marker.
        assert!(!run_still_records(Some(dir.path().as_os_str())));
    }

    /// Covers the case: a variable that names a file of another shape than a
    /// marker of `run` does not lock or remove the file.
    #[test]
    fn a_file_that_is_no_marker_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let markers = dir.path().join("run-markers");
        std::fs::create_dir(&markers).unwrap();
        let unlocked = [
            dir.path().join("notes.txt"),
            dir.path().join("1-0.run"),
            markers.join("notes.run"),
            markers.join("1-0.txt"),
            markers.join("1-.run"),
        ];
        for file in &unlocked {
            std::fs::write(file, b"kept").unwrap();
            assert!(
                !run_still_records(Some(file.as_os_str())),
                "{}",
                file.display()
            );
            assert!(file.exists(), "{}", file.display());
        }
        assert!(!run_still_records(Some(std::ffi::OsStr::new(
            "run-markers/1-0.run"
        ))));
        #[cfg(unix)]
        {
            let link = markers.join("2-0.run");
            std::os::unix::fs::symlink(&unlocked[0], &link).unwrap();
            assert!(!run_still_records(Some(link.as_os_str())));
            assert!(link.exists() && unlocked[0].exists());
        }
    }

    /// Covers the case: npm joins the users of a live run, and records its
    /// own entry when the run takes its last scan.
    #[test]
    fn npm_joins_the_users_unless_the_run_is_finishing() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("run-markers").join("1-0.run");
        std::fs::create_dir(dir.path().join("run-markers")).unwrap();
        let users = dir.path().join("run-markers").join("1-0.users");
        std::fs::write(&users, b"").unwrap();
        let joined = join_users(marker.as_os_str());
        assert!(matches!(joined, Users::Joined(Some(_))));
        drop(joined);
        let finishing = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&users)
            .unwrap();
        finishing.try_lock().unwrap();
        assert!(matches!(join_users(marker.as_os_str()), Users::Closed));
        drop(finishing);
        std::fs::remove_file(&users).unwrap();
        // A run without a file of users (an earlier version) is joined as it is.
        assert!(matches!(
            join_users(marker.as_os_str()),
            Users::Joined(None)
        ));
    }

    /// Covers the case: quotes and backslashes are escaped.
    #[test]
    fn quotes_and_backslashes_are_escaped() {
        assert_eq!(text_literal("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(path_literal(Path::new("C:\\x y")), "\"C:/x y\"");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
