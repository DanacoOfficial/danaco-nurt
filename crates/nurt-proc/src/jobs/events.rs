// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::jobs::events
// Responsibility:   Events of launched programs: `job.started`, `job.output`, `job.progress` and `job.finished`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Events of launched programs: `job.started`, `job.output`,
//! `job.progress` and `job.finished`.

use std::time::{Duration, Instant};

use nurt_contracts::error::Result;
use nurt_contracts::record::{Job, Progress};
use nurt_contracts::stage::{
    Event, ExecCtx, JobFinished, JobOutput, JobProgress, JobStarted, LogEvent, LogLevel,
    OutputStream, Progress as StageProgress,
};
use nurt_contracts::value;

use super::record::{duration_value, shown_elapsed, verdict};
use super::state::job_end;
use crate::api::{ToolProgress, ToolProgressReport};
use crate::iface::{OutputStore, OutputView, ShowMode};

/// Shortest time between two batches of output events of one job.
pub(crate) const OUTPUT_EVENT_INTERVAL: Duration = Duration::from_millis(200);

/// Shortest time between two progress events of a tool run.
pub(crate) const TOOL_PROGRESS_INTERVAL: Duration = Duration::from_secs(2);

/// Smallest change of the share done, in percent, that starts another
/// progress event of a tool run.
pub(crate) const TOOL_PROGRESS_STEP: f64 = 5.0;

/// Progress of a tool run: the reader of its output and what was reported.
struct ToolWatch {
    reader: Box<dyn ToolProgress>,
    begun: Instant,
    last_event: Instant,
    last_percent: Option<f64>,
    last_line: Option<String>,
    latest: Option<Progress>,
    unsaved: bool,
}

impl ToolWatch {
    /// Creates the progress tracker over the reader.
    fn new(reader: Box<dyn ToolProgress>) -> Self {
        let now = Instant::now();
        Self {
            reader,
            begun: now,
            last_event: now,
            last_percent: None,
            last_line: None,
            latest: None,
            unsaved: false,
        }
    }

    /// Share of the work done, in percent, from the counts or, without them,
    /// from the estimated time.
    #[allow(
        clippy::cast_precision_loss,
        reason = "counts and times far below 2^52 give a percentage"
    )]
    /// Returns the fraction of the progress that is shown.
    fn share(progress: &Progress, shown: value::Duration) -> Option<f64> {
        let ratio = match (progress.done, progress.total, progress.estimate) {
            (Some(done), Some(total), _) if total > 0 => done as f64 / total as f64,
            (_, _, Some(estimate)) if estimate.as_millis() > 0 => {
                shown.as_millis() as f64 / estimate.as_millis() as f64
            }
            _ => return None,
        };
        Some((ratio * 100.0).clamp(0.0, 100.0))
    }

    /// Report of the reader after the job ran for `elapsed`, with the share
    /// done and the time to show with it.
    fn current(
        &self,
        ctx: &ExecCtx,
        elapsed: Duration,
    ) -> Option<(ToolProgressReport, value::Duration)> {
        let mut report = self.reader.report(elapsed)?;
        let job_elapsed = duration_value(elapsed);
        let shown = shown_elapsed(&report.progress, job_elapsed, ctx.clock().now());
        let percent = Self::share(&report.progress, shown);
        report.progress.percent = percent.map(|share| (share * 10.0).round() / 10.0);
        Some((report, shown))
    }

    /// Emits a progress event when the interval has elapsed and the report
    /// changed by a step, and keeps the report for the job record.
    fn emit(&mut self, ctx: &ExecCtx) {
        let now = Instant::now();
        if now.duration_since(self.last_event) < TOOL_PROGRESS_INTERVAL {
            return;
        }
        let Some((report, shown)) = self.current(ctx, now.duration_since(self.begun)) else {
            return;
        };
        let percent = report.progress.percent;
        let moved = match (percent, self.last_percent) {
            (Some(share), Some(before)) => (share - before).abs() >= TOOL_PROGRESS_STEP,
            _ => self.last_line.as_deref() != Some(report.progress.line.as_str()),
        };
        if !moved {
            return;
        }
        self.last_event = now;
        self.last_percent = percent;
        self.last_line = Some(report.progress.line.clone());
        let progress = report.progress;
        ctx.emit(Event::Progress(StageProgress {
            command: report.command,
            phase: report.phase,
            done: progress
                .done
                .unwrap_or_else(|| millis_to_seconds(shown.as_millis())),
            total: progress.total.or_else(|| {
                progress
                    .estimate
                    .map(|time| millis_to_seconds(time.as_millis()))
            }),
            bytes: None,
            message: Some(progress.describe(shown)),
        }));
        self.latest = Some(progress);
        self.unsaved = true;
    }
}

/// Converts the milliseconds to whole seconds.
fn millis_to_seconds(millis: i64) -> u64 {
    u64::try_from(millis.max(0) / 1000).unwrap_or(0)
}

/// Event of a started job.
pub(crate) fn started(job: &Job) -> Event {
    Event::JobStarted(JobStarted {
        id: job.id.clone(),
        label: job.label.clone(),
        command: job.command.clone(),
        cwd: job.cwd.as_str().to_owned(),
        pid: u32::try_from(job.pid).unwrap_or(u32::MAX),
        started: job.started,
    })
}

/// Number of the last lines of each stream that the event of a finished job
/// carries.
const FINISHED_TAIL_LINES: u32 = 20;

/// Bytes of text that the end of the output in the event of a finished job
/// holds, both streams together.
const FINISHED_TAIL_BYTES: u32 = 8192;

/// Last lines of the standard output and of the standard error of a finished
/// job; both are empty when the output cannot be read.
fn output_tails(job: &Job, store: Option<&dyn OutputStore>) -> (Vec<String>, Vec<String>) {
    let Some(store) = store else {
        return (Vec::new(), Vec::new());
    };
    let view = OutputView {
        show: ShowMode::Both,
        tail: Some(FINISHED_TAIL_LINES),
        max_bytes: FINISHED_TAIL_BYTES,
        ..OutputView::default()
    };
    let exit_code = job.exit_code.and_then(|code| i32::try_from(code).ok());
    match store.render(&view, exit_code) {
        Ok(output) => (
            output.stdout.lines().map(str::to_owned).collect(),
            output.stderr.lines().map(str::to_owned).collect(),
        ),
        Err(_) => (Vec::new(), Vec::new()),
    }
}

/// Event of a finished job; `store` supplies the end of its output.
pub(crate) fn finished(job: &Job, store: Option<&dyn OutputStore>) -> Event {
    let (stdout_tail, stderr_tail) = output_tails(job, store);
    Event::JobFinished(JobFinished {
        id: job.id.clone(),
        state: job_end(job.state),
        exit_code: job.exit_code.and_then(|code| i32::try_from(code).ok()),
        signal: job.signal.map(|signal| signal.as_str().to_owned()),
        elapsed: job.elapsed,
        output_file: job
            .output_file
            .as_ref()
            .or(job.stdout_file.as_ref())
            .map(|path| path.as_str().to_owned()),
        changes: job.changes.as_ref().map_or(0, |changes| {
            u64::try_from(changes.len()).unwrap_or(u64::MAX)
        }),
        summary: Some(verdict(job)),
        stdout_tail,
        stderr_tail,
        op: job.op,
    })
}

/// Emits the output of a running job in batches of complete lines, at most
/// once per [`OUTPUT_EVENT_INTERVAL`].
pub(crate) struct OutputEvents {
    id: String,
    view: OutputView,
    cursor: Option<String>,
    progress: Option<Progress>,
    last: Option<Instant>,
    failed: bool,
    tool: Option<ToolWatch>,
}

impl OutputEvents {
    /// Reports the progress of the tool from the output it writes.
    #[must_use]
    pub(crate) fn with_tool(mut self, reader: Option<Box<dyn ToolProgress>>) -> Self {
        self.tool = reader.map(ToolWatch::new);
        self
    }

    /// Progress report that was not yet kept in the job record.
    pub(crate) fn take_unsaved(&mut self) -> Option<Progress> {
        let watch = self.tool.as_mut()?;
        if !watch.unsaved {
            return None;
        }
        watch.unsaved = false;
        watch.latest.clone()
    }

    /// Progress of the tool now, with the share done.
    pub(crate) fn tool_progress_now(&self, ctx: &ExecCtx) -> Option<Progress> {
        let watch = self.tool.as_ref()?;
        Some(watch.current(ctx, watch.begun.elapsed())?.0.progress)
    }

    /// Events of job `id`; `progress` is the pattern of progress lines.
    pub(crate) fn new(id: &str, progress: Option<String>) -> Self {
        Self {
            id: id.to_owned(),
            view: OutputView {
                show: ShowMode::Both,
                progress,
                ..OutputView::default()
            },
            cursor: None,
            progress: None,
            last: None,
            failed: false,
            tool: None,
        }
    }

    /// Emits the lines written since the previous batch; with `force` also
    /// when the interval has not elapsed. After the first failure to read
    /// the output, one log event is emitted and no further output events.
    pub(crate) fn pump(&mut self, ctx: &ExecCtx, store: &dyn OutputStore, force: bool) {
        if self.failed {
            return;
        }
        let now = Instant::now();
        if !force
            && self
                .last
                .is_some_and(|last| now.duration_since(last) < OUTPUT_EVENT_INTERVAL)
        {
            return;
        }
        self.last = Some(now);
        let read = self.emit_new(ctx, store);
        if !force
            && read.is_ok()
            && let Some(watch) = self.tool.as_mut()
        {
            watch.emit(ctx);
        }
        if let Err(error) = read {
            self.failed = true;
            ctx.emit(Event::Log(LogEvent {
                level: LogLevel::Warn,
                message: format!(
                    "output events of job `{}` stopped: {}",
                    self.id, error.message
                ),
                source: Some("jobs".to_owned()),
            }));
        }
    }

    /// Emits the new output of the job to the output store.
    fn emit_new(&mut self, ctx: &ExecCtx, store: &dyn OutputStore) -> Result<()> {
        let output = store.read_since(self.cursor.as_deref(), &self.view)?;
        let Some(cursor) = output.output_cursor.clone() else {
            return Ok(());
        };
        if self.cursor.as_deref() != Some(cursor.as_str()) {
            for (stream, text, bytes) in [
                (OutputStream::Stdout, &output.stdout, output.stdout_read),
                (OutputStream::Stderr, &output.stderr, output.stderr_read),
            ] {
                if text.is_empty() {
                    continue;
                }
                let lines: Vec<String> = text.lines().map(str::to_owned).collect();
                if let Some(watch) = self.tool.as_mut() {
                    watch.reader.observe(stream, &lines);
                }
                ctx.emit(Event::JobOutput(JobOutput {
                    id: self.id.clone(),
                    stream,
                    cursor: cursor.clone(),
                    lines,
                    bytes,
                }));
            }
            self.cursor = Some(cursor);
        }
        if output.progress.is_some() && output.progress != self.progress {
            self.progress.clone_from(&output.progress);
            if let Some(progress) = &output.progress {
                ctx.emit(Event::JobProgress(JobProgress {
                    id: self.id.clone(),
                    percent: progress.percent,
                    line: Some(progress.line.clone()),
                }));
            }
        }
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
