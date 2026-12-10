// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::jobs::store
// Responsibility:   Operations on jobs used by the commands `jobs`, `stop`, `suspend`, `resume`, `retry` and `remove`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Operations on jobs used by the commands `jobs`, `stop`, `suspend`,
//! `resume`, `retry` and `remove`.

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{Job, JobState, Signal};
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value::Record;

use super::control::{self, ControlAction};
use super::record::{path_value, with_elapsed};
use super::runner::POLL_INTERVAL;
use super::state::{Action, DISOWNED_SESSION, check_action, is_live};
use super::table::{JobFile, JobTable};
use crate::iface::{
    Components, IoPriority, OutputStore, OutputView, Priority, RenderedOutput, RunKind, RunRequest,
    ShowMode,
};
use crate::signals::SignalSpec;

/// Number of last output lines shown by the status of a running job.
pub(crate) const STATUS_TAIL_LINES: u32 = 5;

/// Pause between two looks at the jobs a call of `jobs` waits for.
const WAIT_POLL: Duration = Duration::from_millis(100);

/// Matching lines returned for a job in `jobs … until: output`.
const MATCH_LINES: u32 = 3;

/// What a call of `jobs` without an identifier waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Until {
    /// One of the jobs ends.
    AnyFinished,
    /// Every one of the jobs ends.
    AllFinished,
    /// One of the jobs ends without success, or every one of them ends.
    AnyFailed,
    /// A line of the output of one of the jobs matches a pattern.
    Output,
}

/// End of a wait for several jobs.
#[derive(Debug)]
pub(crate) struct Waited {
    /// Jobs that ended, or for `Until::Output` the jobs whose output matched
    /// with the matching lines.
    pub(crate) jobs: Vec<Job>,
    /// Jobs that still run.
    pub(crate) running: Vec<Job>,
    /// The time limit ended the wait before the condition held.
    pub(crate) timed_out: bool,
    /// Time waited.
    pub(crate) waited: Duration,
}

/// One job watched by [`JobStore::wait_for`].
struct Watch {
    id: String,
    file: Option<JobFile>,
    store: Option<Arc<dyn OutputStore>>,
    cursor: Option<String>,
    /// The output was read to its end after the job ended.
    complete: bool,
    hit: Option<RenderedOutput>,
}

impl Watch {
    /// Returns whether the job is still live.
    fn live(&self) -> bool {
        self.file
            .as_ref()
            .is_some_and(|file| is_live(file.record.state))
    }
}

/// The jobs of the state directory of one execution context.
pub(crate) struct JobStore<'a> {
    ctx: &'a ExecCtx,
    components: &'a Components,
    table: JobTable,
}

impl<'a> JobStore<'a> {
    /// Store over `table`.
    pub(crate) fn new(ctx: &'a ExecCtx, components: &'a Components, table: JobTable) -> Self {
        Self {
            ctx,
            components,
            table,
        }
    }

    /// Store of the state directory of `ctx`.
    ///
    /// # Errors
    ///
    /// Fails with `E_CONFIG` without a state directory and with `E_IO` when
    /// the job table cannot be created.
    pub(crate) fn open(ctx: &'a ExecCtx, components: &'a Components) -> Result<Self> {
        Ok(Self::new(ctx, components, JobTable::open(ctx)?))
    }

    /// Removes finished jobs older than `output.spool_ttl` with their output.
    ///
    /// A job whose files cannot be removed keeps its record and is retried by
    /// the next sweep; it does not stop the removal of the other jobs.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the job table cannot be read.
    pub(crate) fn sweep(&self) -> Result<()> {
        let ttl = self.ctx.config().output.spool_ttl.as_std();
        for id in self.table.expired(self.ctx.clock().now(), ttl)? {
            self.remove_files(&id).ok();
        }
        Ok(())
    }

    /// All jobs: running and suspended jobs first, each group in the order
    /// of their identifiers.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the job table cannot be read.
    pub(crate) fn list(&self) -> Result<Vec<Job>> {
        self.sweep()?;
        let mut jobs = Vec::new();
        for id in self.table.ids()? {
            if let Some(file) = self.table.read(&id)? {
                jobs.push(self.record(&file));
            }
        }
        jobs.sort_by_key(|job| !is_live(job.state));
        Ok(jobs)
    }

    /// The job `id`.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB` for an unknown job.
    pub(crate) fn get(&self, id: &str) -> Result<JobFile> {
        self.table.get(id)
    }

    /// Waits up to `limit` for job `id` to end and returns its file.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB` for an unknown job and with `E_CANCELLED`
    /// or `E_TIMEOUT` when the call ends first.
    pub(crate) fn wait(&self, id: &str, limit: Duration) -> Result<JobFile> {
        let deadline = self.ctx.clock().monotonic().saturating_add(limit);
        loop {
            let file = self.table.get(id)?;
            let now = self.ctx.clock().monotonic();
            if !is_live(file.record.state) || now >= deadline {
                return Ok(file);
            }
            self.ctx
                .sleep(POLL_INTERVAL.min(deadline.saturating_sub(now)))?;
        }
    }

    /// Public record of a job, with the elapsed time of a running job.
    pub(crate) fn record(&self, file: &JobFile) -> Job {
        with_elapsed(&file.record, self.ctx.clock().now())
    }

    /// State of a job with the last lines of its output.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the output cannot be read.
    pub(crate) fn status(
        &self,
        file: &JobFile,
        head: Option<u32>,
        tail: Option<u32>,
    ) -> Result<Job> {
        let max_bytes = self.ctx.config().output.max_bytes;
        let mut view = if is_live(file.record.state) {
            OutputView {
                show: ShowMode::Both,
                head: Some(0),
                tail: Some(STATUS_TAIL_LINES),
                max_bytes,
                ..OutputView::default()
            }
        } else {
            // A finished job shows what the run showed: the end of the
            // output, the errors of a known tool, within the same budget.
            let mut view = file.request.0.view.clone();
            view.quiet_on_success = false;
            if view.show == ShowMode::None {
                view.show = ShowMode::Auto;
            }
            if view.max_bytes == 0 {
                view.max_bytes = max_bytes;
            }
            view
        };
        if head.is_some() || tail.is_some() {
            view.compact = false;
            view.head = head.or(view.head);
            view.tail = tail.or(view.tail);
        }
        let store = self.components.spool.open(self.ctx, file.id())?;
        let output = store.render(&view, exit_code(file))?;
        Ok(with_output(self.record(file), &output))
    }

    /// Waits up to `limit` for the jobs `ids` as `until` says; `pattern` is
    /// the regular expression of `Until::Output`.
    ///
    /// # Errors
    ///
    /// Fails with `E_CANCELLED` or `E_TIMEOUT` when the call ends first, and
    /// with `E_IO` when the job table or an output cannot be read.
    pub(crate) fn wait_for(
        &self,
        ids: &[String],
        until: Until,
        pattern: Option<&str>,
        limit: Duration,
    ) -> Result<Waited> {
        let clock = self.ctx.clock();
        let start = clock.monotonic();
        let deadline = start.saturating_add(limit);
        let view = pattern.map(|pattern| OutputView {
            show: ShowMode::Both,
            head: Some(MATCH_LINES),
            tail: None,
            filter: Some(pattern.to_owned()),
            ..OutputView::default()
        });
        let mut watches: Vec<Watch> = ids
            .iter()
            .map(|id| Watch {
                id: id.clone(),
                file: None,
                store: None,
                cursor: None,
                complete: false,
                hit: None,
            })
            .collect();
        let mut timed_out = false;
        loop {
            for watch in &mut watches {
                watch.file = match self.table.get(&watch.id) {
                    Ok(file) => Some(file),
                    Err(error) if error.code() == ErrorCode::UnknownJob => None,
                    Err(error) => return Err(error),
                };
                if let Some(view) = &view {
                    self.scan(watch, view)?;
                }
            }
            let present = watches.iter().filter(|watch| watch.file.is_some()).count();
            let ended = watches
                .iter()
                .filter(|watch| watch.file.is_some() && !watch.live())
                .count();
            let done = match until {
                Until::AnyFinished => ended > 0 || present == 0,
                Until::AllFinished => ended == present,
                Until::AnyFailed => {
                    ended == present
                        || watches.iter().any(|watch| {
                            watch.file.as_ref().is_some_and(|file| {
                                !is_live(file.record.state) && file.record.state != JobState::Exited
                            })
                        })
                }
                Until::Output => {
                    watches.iter().any(|watch| watch.hit.is_some())
                        || watches
                            .iter()
                            .all(|watch| watch.file.is_none() || (!watch.live() && watch.complete))
                }
            };
            if done {
                break;
            }
            let now = clock.monotonic();
            if now >= deadline {
                timed_out = true;
                break;
            }
            self.ctx
                .sleep(WAIT_POLL.min(deadline.saturating_sub(now)))?;
        }
        let mut jobs = Vec::new();
        let mut running = Vec::new();
        for watch in &watches {
            let Some(file) = &watch.file else { continue };
            match (&watch.hit, watch.live()) {
                (Some(hit), _) => jobs.push(with_output(self.record(file), hit)),
                (None, true) => running.push(self.record(file)),
                (None, false) => jobs.push(self.record(file)),
            }
        }
        if until == Until::Output && jobs.iter().any(|job| job.stdout.is_some()) {
            jobs.retain(|job| job.stdout.is_some());
        }
        Ok(Waited {
            jobs,
            running,
            timed_out,
            waited: clock.monotonic().saturating_sub(start),
        })
    }

    /// Reads the output of a watched job that was not read to its end and
    /// keeps the first matching lines.
    fn scan(&self, watch: &mut Watch, view: &OutputView) -> Result<()> {
        if watch.hit.is_some() || watch.complete {
            return Ok(());
        }
        let Some(file) = &watch.file else {
            return Ok(());
        };
        let ended = !is_live(file.record.state);
        if watch.store.is_none() {
            watch.store = self.components.spool.open(self.ctx, &watch.id).ok();
        }
        let Some(store) = &watch.store else {
            watch.complete = ended;
            return Ok(());
        };
        let output = store.read_since(watch.cursor.as_deref(), view)?;
        if output.output_cursor.is_some() {
            watch.cursor.clone_from(&output.output_cursor);
        }
        if !output.stdout.is_empty() || !output.stderr.is_empty() {
            watch.hit = Some(output);
        } else if ended && output.stdout_read + output.stderr_read == 0 {
            watch.complete = true;
        }
        Ok(())
    }

    /// Output of a job written after `since`.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the output cannot be read.
    pub(crate) fn output(
        &self,
        file: &JobFile,
        since: Option<&str>,
        view: &OutputView,
    ) -> Result<Job> {
        let store = self.components.spool.open(self.ctx, file.id())?;
        let output = store.read_since(since, view)?;
        Ok(with_output(self.record(file), &output))
    }

    /// Final record of a finished job with its output selected by `view`,
    /// and the final record of a tool job.
    ///
    /// # Errors
    ///
    /// Fails with `E_JOB_STATE` while the job runs and with `E_IO` when the
    /// output cannot be read.
    pub(crate) fn result(
        &self,
        file: &JobFile,
        view: &OutputView,
    ) -> Result<(Job, Option<Record>)> {
        if is_live(file.record.state) {
            let id = file.id();
            return Err(Error::new(
                ErrorCode::JobState,
                format!(
                    "job `{id}` is {}; its result exists after the end",
                    file.record.state
                ),
            )
            .with_found(file.record.state.as_str())
            .with_fix(format!("jobs \"{id}\" view: result wait: 60s")));
        }
        let store = self.components.spool.open(self.ctx, file.id())?;
        let output = store.render(view, exit_code(file))?;
        Ok((
            with_output(self.record(file), &output),
            file.final_record.clone(),
        ))
    }

    /// Stops job `id`: sends `signal` to its process tree and kills the tree
    /// after `grace`; returns the final record.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB`, with `E_JOB_STATE` for a job that does not
    /// run, and with the error of the supervising process.
    pub(crate) fn stop(&self, id: &str, signal: Signal, grace: Duration) -> Result<Job> {
        control::send(
            self.ctx,
            &self.table,
            id,
            ControlAction::Stop { signal, grace },
        )
    }

    /// Sends `signal` to the process tree of job `id`; the job keeps running,
    /// except that `STOP` suspends it and `CONT` resumes it.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB`, with `E_JOB_STATE` for a job that does not
    /// run, and with the error of the supervising process.
    pub(crate) fn signal(&self, id: &str, signal: SignalSpec) -> Result<Job> {
        control::send(self.ctx, &self.table, id, ControlAction::Signal { signal })
    }

    /// Changes the scheduling priority and the input and output priority of
    /// the process tree of job `id`.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB`, with `E_JOB_STATE` for a job that does not
    /// run, and with the error of the supervising process.
    pub(crate) fn set_priority(
        &self,
        id: &str,
        priority: Option<Priority>,
        io_priority: Option<IoPriority>,
    ) -> Result<Job> {
        control::send(
            self.ctx,
            &self.table,
            id,
            ControlAction::SetPriority {
                priority,
                io_priority,
            },
        )
    }

    /// Detaches job `id` from its session: it belongs to the session
    /// [`DISOWNED_SESSION`], which every session lists and controls. A running job is changed by its supervising process,
    /// a finished job in its file.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB` for an unknown job, and with the error of the
    /// supervising process or `E_IO` when the file cannot be written.
    pub(crate) fn disown(&self, id: &str) -> Result<Job> {
        let mut file = self.table.get(id)?;
        if is_live(file.record.state) {
            return control::send(self.ctx, &self.table, id, ControlAction::Disown);
        }
        file.record.session = Some(DISOWNED_SESSION.to_owned());
        self.table.write(&file)?;
        Ok(self.record(&file))
    }

    /// Suspends job `id`.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB`, with `E_JOB_STATE` for a job that does not
    /// run, and with the error of the supervising process.
    pub(crate) fn suspend(&self, id: &str) -> Result<Job> {
        control::send(self.ctx, &self.table, id, ControlAction::Suspend)
    }

    /// Resumes job `id`.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB`, with `E_JOB_STATE` for a job that is not
    /// suspended, and with the error of the supervising process.
    pub(crate) fn resume(&self, id: &str) -> Result<Job> {
        control::send(self.ctx, &self.table, id, ControlAction::Resume)
    }

    /// Removes a finished job with its record and output; returns its last
    /// record.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB`, with `E_JOB_STATE` for a running job and
    /// with `E_IO` when the files cannot be removed.
    pub(crate) fn remove(&self, id: &str) -> Result<Job> {
        let file = self.table.get(id)?;
        check_action(id, file.record.state, Action::Remove)?;
        self.remove_files(id)?;
        Ok(file.record)
    }

    /// Request that repeats job `id` with the same command, working
    /// directory, environment and standard input, as the job `retry_of`.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNKNOWN_JOB`, with `E_JOB_STATE` for a running job and
    /// with `E_IO` when the job files cannot be read or the stored environment
    /// and standard input of the job are missing: repeating the command with
    /// an empty environment would not be the same run.
    pub(crate) fn retry_request(&self, id: &str, timeout: Option<Duration>) -> Result<RunRequest> {
        let file = self.table.get(id)?;
        check_action(id, file.record.state, Action::Retry)?;
        let mut request = file.request.0;
        let Some(input) = self.table.read_input(id)? else {
            return Err(Error::new(
                ErrorCode::Io,
                format!(
                    "job `{id}` has no stored environment and standard input; start the command again instead of retrying it"
                ),
            ));
        };
        request.spawn.env = Arc::from(input.env);
        request.spawn.stdin = input.stdin;
        if let Some(timeout) = timeout {
            request.spawn.limits.timeout = Some(timeout);
        }
        if request.kind == RunKind::Run {
            request.kind = RunKind::Retry;
        }
        request.retry_of = Some(id.to_owned());
        // The repetition belongs to the session that asks for it, so that
        // `jobs` of that session lists it, whoever started the first run; a
        // request without a session keeps the session of the first run.
        if let Some(session) = self.ctx.options().session.clone() {
            request.session = Some(session);
        }
        Ok(request)
    }

    /// Removes the files of the job from the spool.
    fn remove_files(&self, id: &str) -> Result<()> {
        if let Err(error) = self.components.spool.remove(self.ctx, id)
            && error.code != ErrorCode::NotFound
        {
            return Err(error);
        }
        self.table.remove(id)
    }
}

/// Returns the exit code recorded in the job file.
fn exit_code(file: &JobFile) -> Option<i32> {
    file.record
        .exit_code
        .and_then(|code| i32::try_from(code).ok())
}

/// Returns the job with the rendered output attached.
pub(super) fn with_output(mut job: Job, output: &RenderedOutput) -> Job {
    job.stdout = Some(output.stdout.clone());
    job.stderr = Some(output.stderr.clone());
    job.stdout_bytes = Some(output.stdout_bytes);
    job.stderr_bytes = Some(output.stderr_bytes);
    job.stdout_lines = Some(output.stdout_lines);
    job.stderr_lines = Some(output.stderr_lines);
    if output.output_cursor.is_some() {
        job.output_cursor.clone_from(&output.output_cursor);
    }
    if output.progress.is_some() {
        job.progress.clone_from(&output.progress);
    }
    job.output_file = output
        .output_file
        .as_deref()
        .map(path_value)
        .or(job.output_file);
    job.stdout_file = output
        .stdout_file
        .as_deref()
        .map(path_value)
        .or(job.stdout_file);
    job.stderr_file = output
        .stderr_file
        .as_deref()
        .map(path_value)
        .or(job.stderr_file);
    job
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
