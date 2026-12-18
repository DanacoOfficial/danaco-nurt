// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/runner.rs
// Responsibility:   Runs of the setup in the background: a thread of this process or the elevated worker, and the events they report.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Runs of the setup in the background.
//!
//! A run for the current user, or from a process that is already elevated, is a
//! thread of this process. A run for all users goes to a copy of this program
//! that the system starts elevated (`--worker <job>`): it reads the job, runs the
//! engine and appends the events as JSON lines to a file that the wizard follows.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use crate::app::{VERSION, relaunch_elevated};
use crate::engine::{self, Env, RestoreEnv, UndoEnv};
use crate::error::SetupError;
use crate::model::{
    Existing, FinishEvent, Job, JobKind, Options, ProgressEvent, Scope, Summary, UserPaths,
    WorkerEvent,
};
use crate::{jobseal, logfile, paths, sys};

/// A run in the background that the interface follows.
pub(crate) struct Runner {
    /// Events of the run.
    pub(crate) events: Receiver<WorkerEvent>,
    cancel: Arc<AtomicBool>,
    cancel_file: Option<PathBuf>,
}

impl Runner {
    /// Asks the run to stop; the engine undoes what it did.
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(file) = &self.cancel_file {
            let _ = fs::write(file, b"cancel");
        }
    }
}

/// Runs `job` on a thread of this process and returns the runner that receives
/// its events; `repaint` is called after every event.
fn spawn_local(job: Job, user: UserPaths, repaint: impl Fn() + Send + 'static) -> Runner {
    let (sender, receiver) = mpsc::channel::<WorkerEvent>();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    thread::spawn(move || {
        let finish = execute(
            &job,
            &user,
            true,
            &|event| {
                let _ = sender.send(WorkerEvent::Progress(event));
                repaint();
            },
            &|| flag.load(Ordering::SeqCst),
        );
        let _ = sender.send(WorkerEvent::Finish(finish));
        repaint();
    });
    Runner {
        events: receiver,
        cancel,
        cancel_file: None,
    }
}

/// Runs a job in this process; returns the event that ends it.
pub(crate) fn execute(
    job: &Job,
    user: &UserPaths,
    pace: bool,
    emit: &dyn Fn(ProgressEvent),
    cancel: &dyn Fn() -> bool,
) -> FinishEvent {
    match job.kind {
        JobKind::Install => {
            let env = Env {
                options: &job.options,
                user,
                version: VERSION,
                emit,
                cancel,
                pace,
                profile_runs: &crate::terminal::profile_runs,
            };
            match engine::install(&env) {
                Ok(summary) => success(summary, 0),
                Err(failure) => failure.event(),
            }
        }
        JobKind::Undo => {
            let env = UndoEnv {
                root: &job.root,
                user,
                remove_config: job.options.write_config,
                emit,
                pace,
            };
            match engine::undo(&env) {
                Ok(summary) => {
                    let undone = summary.undone.len() as u64;
                    success(summary, undone)
                }
                Err(error) => FinishEvent {
                    stage: "read".to_string(),
                    rolled_back: false,
                    ..failure(error.code, error.detail)
                },
            }
        }
        JobKind::Restore => {
            let env = RestoreEnv {
                root: &job.root,
                scope: job.scope,
                emit,
            };
            match engine::restore_previous(&env) {
                Ok(summary) => success(summary, 0),
                Err(error) => FinishEvent {
                    stage: "swap".to_string(),
                    ..failure(error.code, error.detail)
                },
            }
        }
    }
}

/// The event of a run that succeeded with `summary`, which undid `undone` entries.
fn success(summary: Summary, undone: u64) -> FinishEvent {
    FinishEvent {
        ok: true,
        cancelled: false,
        code: String::new(),
        detail: String::new(),
        stage: String::new(),
        rolled_back: false,
        undone,
        summary: Some(summary),
    }
}

/// Returns the paths of the job file, of the event file and of the cancel file
/// of a run of the elevated worker, in a new directory of the temporary
/// directory named after this process.
fn job_files() -> (PathBuf, PathBuf, PathBuf) {
    let directory = paths::temp().join(format!("nurt-setup-run-{}", std::process::id()));
    let _ = fs::create_dir_all(&directory);
    (
        directory.join("job.json"),
        directory.join("events.jsonl"),
        directory.join("cancel"),
    )
}

/// Hands `job` to a copy of this program started with administrator rights and
/// returns the runner that receives the events the copy writes to the event
/// file; a failure to start or a copy that ends without a result is reported
/// as a failed run.
fn spawn_elevated(job: Job, repaint: impl Fn() + Send + 'static) -> Runner {
    let (sender, receiver) = mpsc::channel::<WorkerEvent>();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_file = job.cancel.clone();
    thread::spawn(move || {
        let events_file = job.events.clone();
        let (waiter, exited) = match run_worker(&job) {
            Ok(started) => started,
            Err(error) => {
                let _ = sender.send(WorkerEvent::Finish(failure(error.code, error.detail)));
                repaint();
                return;
            }
        };
        if !follow_events(&events_file, &exited, &sender, &repaint) {
            let reason = match waiter.join() {
                Ok(Err(error)) => error,
                _ => SetupError::new(
                    "worker-exited",
                    "the elevated process ended before it reported a result",
                ),
            };
            let _ = sender.send(WorkerEvent::Finish(failure(reason.code, reason.detail)));
            repaint();
        }
        if let Some(directory) = events_file.parent() {
            let _ = fs::remove_dir_all(directory);
        }
    });
    Runner {
        events: receiver,
        cancel,
        cancel_file: Some(cancel_file),
    }
}

/// The thread that waits for the elevated worker, with the flag it sets when
/// the worker has ended.
type Waiter = (
    thread::JoinHandle<Result<Option<u32>, SetupError>>,
    Arc<AtomicBool>,
);

/// Writes `job` to its job file, empties the event file and starts the elevated
/// worker with the SHA-256 sum of the job; returns the thread that waits for
/// it, or `elevation-failed` when the job file cannot be written.
fn run_worker(job: &Job) -> Result<Waiter, SetupError> {
    let text = serde_json::to_string(job).unwrap_or_default();
    let job_file = job.events.with_file_name("job.json");
    let _ = fs::write(&job.events, b"");
    let job_sha256 = jobseal::digest(text.as_bytes());
    fs::write(&job_file, &text)
        .map_err(|error| SetupError::new("elevation-failed", error.to_string()))?;
    let exited = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&exited);
    let arguments = vec![
        "--worker".to_string(),
        job_file.display().to_string(),
        "--job-sha256".to_string(),
        job_sha256,
    ];
    let waiter = thread::spawn(move || {
        let result = relaunch_elevated(&arguments, true);
        flag.store(true, Ordering::SeqCst);
        result
    });
    Ok((waiter, exited))
}

/// Sends every complete line of `events_file` as an event until the finishing
/// event arrives or the worker has ended and the file stopped growing; returns
/// whether the finishing event arrived.
fn follow_events(
    events_file: &Path,
    exited: &AtomicBool,
    sender: &Sender<WorkerEvent>,
    repaint: &impl Fn(),
) -> bool {
    let mut offset = 0usize;
    let mut finished = false;
    loop {
        let text = fs::read_to_string(events_file).unwrap_or_default();
        let complete = &text[..text.rfind('\n').map_or(0, |index| index + 1)];
        if complete.len() > offset {
            for line in complete[offset..].lines() {
                if let Ok(event) = serde_json::from_str::<WorkerEvent>(line) {
                    finished |= matches!(event, WorkerEvent::Finish(_));
                    let _ = sender.send(event);
                    repaint();
                }
            }
            offset = complete.len();
        }
        if finished {
            return true;
        }
        if exited.load(Ordering::SeqCst) {
            let again = fs::read_to_string(events_file).unwrap_or_default();
            if again.len() == text.len() {
                return false;
            }
        }
        thread::sleep(Duration::from_millis(60));
    }
}

/// The event of a run that failed with `code` and `detail` before any stage,
/// after which nothing is left to undo.
fn failure(code: &str, detail: String) -> FinishEvent {
    FinishEvent {
        ok: false,
        cancelled: false,
        code: code.to_string(),
        detail,
        stage: String::new(),
        rolled_back: true,
        undone: 0,
        summary: None,
    }
}

/// Starts an installation (or a repair) in the background.
pub(crate) fn start_install(
    options: Options,
    user: UserPaths,
    repaint: impl Fn() + Send + 'static,
) -> Runner {
    start(JobKind::Install, options, user, PathBuf::new(), repaint)
}

/// Starts the undo of an installation in the background.
pub(crate) fn start_undo(
    existing: &Existing,
    remove_config: bool,
    user: UserPaths,
    repaint: impl Fn() + Send + 'static,
) -> Runner {
    let options = Options {
        scope: existing.scope,
        write_config: remove_config,
        ..Options::default()
    };
    start(JobKind::Undo, options, user, existing.root.clone(), repaint)
}

/// Starts Restore of the previous version of an installation in the background.
pub(crate) fn start_restore(
    existing: &Existing,
    user: UserPaths,
    repaint: impl Fn() + Send + 'static,
) -> Runner {
    let options = Options {
        scope: existing.scope,
        ..Options::default()
    };
    start(
        JobKind::Restore,
        options,
        user,
        existing.root.clone(),
        repaint,
    )
}

/// Starts a job of `kind` in the background: in the elevated worker for the
/// scope of all users when this process is not elevated (or when
/// `NURT_SETUP_FORCE_WORKER=1`), on a thread of this process otherwise.
fn start(
    kind: JobKind,
    options: Options,
    user: UserPaths,
    root: PathBuf,
    repaint: impl Fn() + Send + 'static,
) -> Runner {
    let (_, events, cancel) = job_files();
    let scope = options.scope;
    let job = Job {
        kind,
        options,
        user: user.clone(),
        root,
        scope,
        events,
        cancel,
    };
    // NURT_SETUP_FORCE_WORKER=1 sends the run to the elevated worker also from an elevated process (used to test that path).
    let force_worker = std::env::var("NURT_SETUP_FORCE_WORKER").is_ok_and(|value| value == "1");
    if scope == Scope::Machine && (force_worker || !sys::is_elevated()) {
        spawn_elevated(job, repaint)
    } else {
        spawn_local(job, user, repaint)
    }
}

/// Runs a job that the wizard handed over and writes its events to the file named in the job.
///
/// The worker has administrator rights and the job file lies in a directory that every process
/// of the user can write to. The file is read once; its SHA-256 sum must equal `expected_sha256`,
/// which the wizard passed on the command line, and the job is parsed from the bytes that were
/// checked. A file without a matching sum is not run.
pub(crate) fn worker(job_file: &Path, expected_sha256: Option<&str>) -> i32 {
    let Ok(bytes) = fs::read(job_file) else {
        return 1;
    };
    if let Err(error) = jobseal::verify(&bytes, expected_sha256) {
        logfile::line(&format!(
            "refused the job file {}: {}",
            job_file.display(),
            error.detail()
        ));
        return 1;
    }
    let Ok(job) = serde_json::from_slice::<Job>(&bytes) else {
        return 1;
    };
    let append = |event: &WorkerEvent| {
        if let Ok(line) = serde_json::to_string(event)
            && let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&job.events)
        {
            let _ = writeln!(file, "{line}");
        }
    };
    let cancel_file = job.cancel.clone();
    let finish = execute(
        &job,
        &job.user,
        true,
        &|event| append(&WorkerEvent::Progress(event)),
        &|| cancel_file.exists(),
    );
    let code = i32::from(!finish.ok);
    append(&WorkerEvent::Finish(finish));
    code
}

/// Logs a failure of the run.
pub(crate) fn log_finish(finish: &FinishEvent) {
    if finish.ok {
        logfile::line("run finished");
    } else {
        logfile::line(&format!(
            "run failed in {}: {} {}",
            finish.stage, finish.code, finish.detail
        ));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
