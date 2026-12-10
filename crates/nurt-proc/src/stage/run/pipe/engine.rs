// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::pipe::engine
// Responsibility:   Execution of a byte pipe: the programs run at the same time and pass bytes through bounded channels.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of a byte pipe: the programs run at the same time and pass bytes
//! through bounded channels.
//!
//! All programs start before the first one is waited for. The output of a
//! program is read by its own thread and handed to the next program through a
//! channel that holds a few chunks; when the next program reads slowly the
//! channel fills and the reading thread waits, so the previous program waits
//! in its own write: memory use does not depend on the size of the stream and
//! no file holds the stream. A program that stops reading ends its channel:
//! the reading thread of the previous program then closes its end of the
//! stream and that program is cut off from its output, like a program whose
//! pipe has no reader.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nurt_contracts::env::WallTime;
use nurt_contracts::error::Result;
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::Signal;
use nurt_contracts::stage::{CancelToken, ExecCtx};

use super::route::{
    Activity, CHANNEL_CHUNKS, Capture, Output, RedirectPlan, Redirects, StageSink, StageStats,
};
use crate::iface::{
    Components, Feed, OutputView, ProcessEnd, RenderedOutput, RunningProcess, SpawnRequest,
    StdinSource, TrackOutcome, TrackSpec,
};

/// Interval at which the programs are polled for their end.
const POLL: Duration = Duration::from_millis(20);

/// Counter that makes the names of the spools of one process distinct.
static SPOOLS: AtomicU64 = AtomicU64::new(0);

/// What the pipe needs to run.
pub(super) struct Job<'a> {
    /// Start request of every program, in order.
    pub(super) requests: &'a [SpawnRequest],
    /// The standard error of every program joins the standard output in the
    /// captured output.
    pub(super) merged: bool,
    /// Shape of the captured output in the result.
    pub(super) view: &'a OutputView,
    /// Change detection.
    pub(super) track: &'a TrackSpec,
    /// The verdict is the last program that failed, not the last program.
    pub(super) pipefail: bool,
    /// Files that receive the output.
    pub(super) redirect: &'a RedirectPlan,
}

/// How one program of the pipe ended.
pub(super) struct StageRun {
    /// Process identifier.
    pub(super) pid: u32,
    /// Start time.
    pub(super) started: WallTime,
    /// End of the program.
    pub(super) end: ProcessEnd,
    /// Bytes written to standard output.
    pub(super) stdout_bytes: u64,
    /// Bytes written to standard error.
    pub(super) stderr_bytes: u64,
}

/// A pipe that ended.
pub(super) struct Finished {
    /// Programs in order.
    pub(super) stages: Vec<StageRun>,
    /// Captured output as rendered for the response.
    pub(super) output: RenderedOutput,
    /// Changes of files.
    pub(super) track: TrackOutcome,
    /// Index of the program whose end is the end of the pipe.
    pub(super) deciding: usize,
}

/// Status of a program as a shell reports it in `PIPESTATUS`: the exit code,
/// or 128 plus the number of the signal that ended it.
pub(super) fn status(end: &ProcessEnd) -> i64 {
    match (end.exit_code, end.signal_number) {
        (Some(code), _) => i64::from(code),
        (None, Some(number)) => 128 + i64::from(number),
        (None, None) => 128 + i64::from(SIGKILL),
    }
}

/// Number of the signal that ends a program the console stopped.
const SIGKILL: i32 = 9;

/// Index of the program whose end is the end of the pipe: the last one, or
/// with `pipefail` the last one that failed.
pub(super) fn deciding(ends: &[ProcessEnd], pipefail: bool) -> usize {
    let last = ends.len().saturating_sub(1);
    if !pipefail {
        return last;
    }
    ends.iter()
        .rposition(|end| status(end) != 0)
        .unwrap_or(last)
}

/// Runs the pipe to its end.
///
/// # Errors
///
/// Fails when a program cannot be started, when waiting fails, and with the
/// errors of the change detection and of the spool. The programs that ran are
/// stopped on failure.
pub(super) fn run(
    ctx: &ExecCtx,
    components: &Components,
    job: &Job<'_>,
    tx: &mut dyn MutationTx,
) -> Result<Finished> {
    let scan = components.tracker.prepare(ctx, job.track, tx)?;
    let redirects = Arc::new(job.redirect.open()?);
    let name = spool_name();
    let store = components.spool.create(ctx, &name, job.merged)?;
    let ended = match start_and_wait(ctx, components, job, &redirects, &store) {
        Ok(ended) => ended,
        Err(error) => {
            components.spool.remove(ctx, &name).ok();
            return Err(error);
        }
    };
    let ends: Vec<ProcessEnd> = ended.iter().map(|stage| stage.end.clone()).collect();
    let deciding = deciding(&ends, job.pipefail);
    let output = store.render(job.view, ends.get(deciding).and_then(|end| end.exit_code))?;
    let track = scan.finish(ctx, tx)?;
    Ok(Finished {
        stages: ended,
        output,
        track,
        deciding,
    })
}

/// Returns a unique name of the spool.
fn spool_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    format!(
        "pipe-{}-{}-{nanos}",
        std::process::id(),
        SPOOLS.fetch_add(1, Ordering::Relaxed)
    )
}

/// Starts every program and waits until all of them ended.
fn start_and_wait(
    ctx: &ExecCtx,
    components: &Components,
    job: &Job<'_>,
    redirects: &Arc<Redirects>,
    store: &Arc<dyn crate::iface::OutputStore>,
) -> Result<Vec<StageRun>> {
    let count = job.requests.len();
    let separate = if redirects.stderr.is_some() {
        0
    } else {
        job.requests
            .iter()
            .filter(|request| !request.merge_stderr)
            .count()
    };
    let last = usize::from(redirects.stdout.is_none());
    let capture = Arc::new(Capture::new(Arc::clone(store), job.merged, last, separate));
    let activity = Arc::new(Activity::new());
    let cancel = CancelToken::new();
    let mut senders: Vec<Option<SyncSender<Vec<u8>>>> = Vec::with_capacity(count);
    let mut feeds: Vec<Option<Feed>> = vec![None];
    for _ in 1..count {
        let (sender, receiver) = sync_channel(CHANNEL_CHUNKS);
        senders.push(Some(sender));
        feeds.push(Some(Feed::new(receiver)));
    }
    senders.push(None);
    let mut processes: Vec<Box<dyn RunningProcess>> = Vec::with_capacity(count);
    let mut stats: Vec<Arc<StageStats>> = Vec::with_capacity(count);
    for (index, request) in job.requests.iter().enumerate() {
        let stage_stats = Arc::new(StageStats::default());
        let output = match senders.get_mut(index).and_then(Option::take) {
            Some(sender) => Output::Next(Mutex::new(Some(sender))),
            None => Output::Capture,
        };
        let sink = Arc::new(StageSink::new(
            output,
            Arc::clone(&capture),
            Arc::clone(redirects),
            Arc::clone(&activity),
            Arc::clone(&stage_stats),
        ));
        let mut request = request.clone();
        if let Some(feed) = feeds.get_mut(index).and_then(Option::take) {
            request.stdin = StdinSource::Feed(feed);
        }
        match components.control.spawn(request, sink, cancel.clone()) {
            Ok(process) => {
                processes.push(process);
                stats.push(stage_stats);
            }
            Err(error) => {
                stop_all(&mut processes, &[]);
                capture.finish_all();
                return Err(error);
            }
        }
    }
    let mut ends: Vec<Option<ProcessEnd>> = vec![None; count];
    loop {
        if let Some(reason) = ctx.cancel().reason() {
            cancel.cancel(reason);
        }
        let mut running = 0;
        let mut failure = None;
        for (slot, process) in ends.iter_mut().zip(processes.iter_mut()) {
            if slot.is_some() {
                continue;
            }
            match process.wait(Some(POLL)) {
                Ok(Some(end)) => *slot = Some(end),
                Ok(None) => running += 1,
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        if let Some(error) = failure {
            let ended: Vec<bool> = ends.iter().map(Option::is_some).collect();
            stop_all(&mut processes, &ended);
            capture.finish_all();
            return Err(error);
        }
        if running == 0 {
            break;
        }
    }
    Ok(processes
        .iter()
        .zip(ends)
        .zip(stats)
        .filter_map(|((process, end), stage_stats)| {
            end.map(|end| StageRun {
                pid: process.pid(),
                started: process.started(),
                end,
                stdout_bytes: stage_stats.stdout_bytes(),
                stderr_bytes: stage_stats.stderr_bytes(),
            })
        })
        .collect())
}

/// Stops the programs that did not end; `ended` marks the ones that did.
fn stop_all(processes: &mut [Box<dyn RunningProcess>], ended: &[bool]) {
    for (index, process) in processes.iter_mut().enumerate() {
        if !ended.get(index).copied().unwrap_or(false) {
            process.stop(Signal::Kill, Duration::ZERO).ok();
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
