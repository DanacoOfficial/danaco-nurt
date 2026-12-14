// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-mcp::events
// Responsibility:   Delivery of engine events to the client.
// Dependencies:     nurt_contracts, rmcp, tokio
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Delivery of engine events to the client.
//!
//! The engine emits [`Event`]s from the thread that runs the request. They
//! pass through a bounded channel to the task that serves the request, which
//! sends progress as `notifications/progress` (only when the client gave a
//! progress token) and log messages as `notifications/message` (only at or
//! above the level set with `logging/setLevel`).
//!
//! The events `job.started` and `job.finished` follow a second path when the
//! engine setting `mcp.notify_jobs` is on. A job may outlive the request that
//! started it, so the events do not wait for the request: a [`JobSubscription`]
//! of the connection receives them from any thread and sends them to the
//! client as `notifications/message` of the logger `nurt.job` at the level
//! `notice`, whether or not a request is in progress. A job that ends before
//! its request does is part of the result of the request and is not
//! announced. Only the jobs started through the connection are announced, so
//! a connection never receives the notifications of another one. The `data`
//! of the start and of the end is an object of one shape, built by
//! [`crate::job_result`]; the end carries the result of the job.

// Logging notifications are deprecated in protocol revisions newer than the
// ones this server negotiates; the revisions it serves still define them.
#![allow(deprecated)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use nurt_contracts::stage::{
    Event, EventSink, JobEnd, JobFinished, JobStarted, LogEvent, LogLevel,
};
use rmcp::model::{
    LoggingLevel, LoggingMessageNotificationParam, ProgressNotificationParam, ProgressToken,
};
use rmcp::{Peer, RoleServer};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::job_result::{finished_data, started_data};

/// Number of events buffered between the engine and the client. Progress
/// and log messages are advisory, so events beyond the buffer are dropped
/// instead of slowing down the execution.
pub(crate) const EVENT_BUFFER: usize = 256;

/// Logger name used when an event does not name its source.
const DEFAULT_LOGGER: &str = "nurt";

/// Level below which log messages are not sent until the client sets one.
pub(crate) const DEFAULT_LOG_LEVEL: LoggingLevel = LoggingLevel::Warning;

/// Logger name of the notifications about jobs.
pub(crate) const JOB_LOGGER: &str = "nurt.job";

/// Number of job notifications buffered for one connection; a job that
/// changes state while the buffer is full is not announced.
const NOTICE_BUFFER: usize = 64;

/// Number of started jobs of one connection that are remembered until they
/// finish; later jobs are not announced.
const OWNED_JOBS_LIMIT: usize = 4096;

/// Longest text of a job notification, in characters.
const NOTICE_MAX_CHARS: usize = 200;

/// Event sink that passes events to the serving task and, when the
/// connection announces jobs, to the job notifications of the connection.
pub(crate) struct ChannelSink {
    sender: mpsc::Sender<Event>,
    jobs: Option<RequestJobs>,
}

impl ChannelSink {
    /// Creates a sink and the receiver of its events; `notices` is the tap
    /// of the job notifications of the connection, when they are on.
    pub(crate) fn channel(notices: Option<Arc<JobNotices>>) -> (Arc<Self>, mpsc::Receiver<Event>) {
        let (sender, receiver) = mpsc::channel(EVENT_BUFFER);
        let jobs = notices.map(RequestJobs::new);
        (Arc::new(Self { sender, jobs }), receiver)
    }

    /// Marks the end of the request: the jobs that still run are announced
    /// from now on. The engine calls this when the request returns.
    pub(crate) fn end_request(&self) {
        if let Some(jobs) = &self.jobs {
            jobs.end();
        }
    }
}

impl EventSink for ChannelSink {
    /// Passes the event to the observed jobs and queues it for the sender.
    fn emit(&self, event: Event) {
        if let Some(jobs) = &self.jobs {
            jobs.observe(&event);
        }
        if self.sender.try_send(event).is_err() {
            tracing::debug!("event dropped: the buffer is full or the request has ended");
        }
    }
}

/// Jobs of one request, until the request ends.
struct RequestJobs {
    notices: Arc<JobNotices>,
    state: Mutex<RequestState>,
}

#[derive(Default)]
struct RequestState {
    /// Whether the request has returned.
    ended: bool,
    /// Jobs started by the request that have not finished, with the data of
    /// their start notification, in the order of the start.
    running: Vec<(String, Value)>,
}

impl RequestJobs {
    /// Creates the state of a request that reports to the notices of jobs.
    fn new(notices: Arc<JobNotices>) -> Self {
        Self {
            notices,
            state: Mutex::new(RequestState::default()),
        }
    }

    /// Routes the event of a job: a job that finishes before the request
    /// returns is not announced; a job that runs when the request returns is
    /// announced then, and again when it finishes.
    fn observe(&self, event: &Event) {
        match event {
            Event::JobStarted(started) => {
                let data = started_data(started, started_text(started));
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                if state.ended {
                    self.notices.announce(&started.id, data);
                } else if state.running.len() < OWNED_JOBS_LIMIT {
                    state.running.push((started.id.clone(), data));
                }
            }
            Event::JobFinished(finished) => {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(position) = state.running.iter().position(|(id, _)| *id == finished.id)
                {
                    state.running.remove(position);
                    return;
                }
                drop(state);
                self.notices.finish(&finished.id, |started| {
                    finished_data(finished, finished_text(finished), started)
                });
            }
            _ => {}
        }
    }

    /// Marks the request as ended.
    fn end(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.ended = true;
        for (id, data) in std::mem::take(&mut state.running) {
            self.notices.announce(&id, data);
        }
    }
}

/// Tap of the job notifications of one connection.
///
/// The engine emits the events of a job from the thread of the job, which
/// may run after the request that started it has ended; the tap therefore
/// never waits and never fails: a notification that cannot be queued is
/// dropped.
pub(crate) struct JobNotices {
    sender: mpsc::Sender<Value>,
    announced: Mutex<HashMap<String, Value>>,
}

impl JobNotices {
    /// Queues the start notification of a job and remembers its data, so
    /// that only its finish is announced afterwards.
    fn announce(&self, id: &str, data: Value) {
        let remembered = {
            let mut announced = self
                .announced
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            announced.len() < OWNED_JOBS_LIMIT
                && announced.insert(id.to_owned(), data.clone()).is_none()
        };
        if remembered {
            self.queue(data);
        }
    }

    /// Queues the finish notification of a job that was announced; `build`
    /// makes its data, with the result of the job, from the data of the start.
    fn finish(&self, id: &str, build: impl FnOnce(&Value) -> Value) {
        let started = self
            .announced
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        if let Some(started) = started {
            self.queue(build(&started));
        }
    }

    /// Queues the data of a notification without waiting.
    fn queue(&self, data: Value) {
        if self.sender.try_send(data).is_err() {
            tracing::debug!("job notification dropped: the buffer is full or the client is gone");
        }
    }
}

/// Delivery of the job notifications of one connection to its client.
///
/// The subscription ends with the connection: dropping it stops the
/// delivery task, after which the taps held by jobs that are still running
/// drop their notifications.
pub(crate) struct JobSubscription {
    notices: Arc<JobNotices>,
    task: JoinHandle<()>,
}

impl JobSubscription {
    /// Starts the delivery to `peer`, which sends the notifications that
    /// `threshold` admits; must be called within the runtime.
    pub(crate) fn start(peer: Peer<RoleServer>, threshold: Arc<LogThreshold>) -> Self {
        let (sender, receiver) = mpsc::channel(NOTICE_BUFFER);
        let notices = Arc::new(JobNotices {
            sender,
            announced: Mutex::new(HashMap::new()),
        });
        let task = tokio::spawn(deliver_notices(peer, threshold, receiver));
        Self { notices, task }
    }

    /// Tap that feeds this subscription.
    pub(crate) fn notices(&self) -> Arc<JobNotices> {
        Arc::clone(&self.notices)
    }
}

impl Drop for JobSubscription {
    /// Aborts the task when the value is dropped.
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Sends the queued notifications until the client is gone.
async fn deliver_notices(
    peer: Peer<RoleServer>,
    threshold: Arc<LogThreshold>,
    mut receiver: mpsc::Receiver<Value>,
) {
    while let Some(data) = receiver.recv().await {
        if !threshold.admits_job_notice() {
            continue;
        }
        let param = LoggingMessageNotificationParam::new(LoggingLevel::Notice, data)
            .with_logger(JOB_LOGGER);
        if let Err(error) = peer.notify_logging_message(param).await {
            tracing::debug!(%error, "job notification not sent; the client is gone");
            break;
        }
    }
}

/// Text reduced to one line of at most [`NOTICE_MAX_CHARS`] characters.
fn one_line(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(NOTICE_MAX_CHARS).collect()
}

/// Name of the final state of a job, as the verdict of the engine writes it.
pub(crate) fn end_name(end: JobEnd) -> &'static str {
    match end {
        JobEnd::Exited => "exited",
        JobEnd::Failed => "failed",
        JobEnd::Stopped => "stopped",
        JobEnd::TimedOut => "timed_out",
        _ => "ended",
    }
}

/// Text of the notification about a started job: the job identifier and the
/// label, when the program has one. The command line is not part of it.
fn started_text(started: &JobStarted) -> String {
    let label = started.label.as_deref().map(one_line).unwrap_or_default();
    if label.is_empty() {
        format!("{} started", started.id)
    } else {
        one_line(&format!("{} started · {label}", started.id))
    }
}

/// Text of the notification about a finished job: the verdict of the engine
/// when the event has one, otherwise the identifier, the final state and the
/// exit code or signal. The output of the program is not part of it.
fn finished_text(finished: &JobFinished) -> String {
    let summary = finished
        .summary
        .as_deref()
        .map(one_line)
        .unwrap_or_default();
    if !summary.is_empty() {
        return if summary.contains(finished.id.as_str()) {
            summary
        } else {
            one_line(&format!("{} · {summary}", finished.id))
        };
    }
    let mut parts = vec![format!("{} {}", finished.id, end_name(finished.state))];
    if let Some(code) = finished.exit_code {
        parts.push(format!("exit {code}"));
    } else if let Some(signal) = &finished.signal {
        parts.push(format!("signal {signal}"));
    }
    one_line(&parts.join(" · "))
}

/// Logging threshold of one connection, set with `logging/setLevel`.
#[derive(Debug)]
pub(crate) struct LogThreshold {
    level: AtomicU8,
    chosen: AtomicBool,
}

impl LogThreshold {
    /// Creates a threshold at [`DEFAULT_LOG_LEVEL`].
    pub(crate) fn new() -> Self {
        Self {
            level: AtomicU8::new(rank(DEFAULT_LOG_LEVEL)),
            chosen: AtomicBool::new(false),
        }
    }

    /// Sets the lowest level that is sent.
    pub(crate) fn set(&self, level: LoggingLevel) {
        self.level.store(rank(level), Ordering::Relaxed);
        self.chosen.store(true, Ordering::Relaxed);
    }

    /// Whether a message of the level is sent.
    pub(crate) fn admits(&self, level: LoggingLevel) -> bool {
        rank(level) >= self.level.load(Ordering::Relaxed)
    }

    /// Whether a notification about a job is sent: always until the client
    /// sets a level, because the setting `mcp.notify_jobs` is the request
    /// for them, and afterwards when the level admits `notice`.
    pub(crate) fn admits_job_notice(&self) -> bool {
        !self.chosen.load(Ordering::Relaxed) || self.admits(LoggingLevel::Notice)
    }
}

/// Position of a level in the order of RFC 5424 severities, lowest first.
fn rank(level: LoggingLevel) -> u8 {
    match level {
        LoggingLevel::Debug => 0,
        LoggingLevel::Info => 1,
        LoggingLevel::Notice => 2,
        LoggingLevel::Warning => 3,
        LoggingLevel::Error => 4,
        LoggingLevel::Critical => 5,
        LoggingLevel::Alert => 6,
        LoggingLevel::Emergency => 7,
    }
}

/// Protocol level of a log event of the engine.
fn logging_level(level: LogLevel) -> LoggingLevel {
    match level {
        LogLevel::Error => LoggingLevel::Error,
        LogLevel::Warn => LoggingLevel::Warning,
        LogLevel::Info => LoggingLevel::Info,
        LogLevel::Debug | LogLevel::Trace => LoggingLevel::Debug,
    }
}

/// Text of a progress notification for an event, or `None` for events that
/// are not progress.
fn progress_message(event: &Event) -> Option<String> {
    match event {
        Event::Progress(progress) => {
            Some(
                progress
                    .message
                    .clone()
                    .unwrap_or_else(|| match progress.total {
                        Some(total) => format!(
                            "{} {}: {}/{}",
                            progress.command, progress.phase, progress.done, total
                        ),
                        None => {
                            format!("{} {}: {}", progress.command, progress.phase, progress.done)
                        }
                    }),
            )
        }
        Event::JobProgress(progress) => Some(match (&progress.line, progress.percent) {
            (Some(line), _) => line.clone(),
            (None, Some(percent)) => format!("{}: {percent}%", progress.id),
            (None, None) => progress.id.clone(),
        }),
        Event::JobOutput(output) => Some(output.lines.join("\n")),
        _ => None,
    }
}

/// Sends the events of one request to the client.
pub(crate) struct Forwarder<'a> {
    peer: &'a Peer<RoleServer>,
    progress_token: Option<ProgressToken>,
    threshold: &'a LogThreshold,
    sent: u32,
}

impl<'a> Forwarder<'a> {
    /// Creates a forwarder for a request with an optional progress token.
    pub(crate) fn new(
        peer: &'a Peer<RoleServer>,
        progress_token: Option<ProgressToken>,
        threshold: &'a LogThreshold,
    ) -> Self {
        Self {
            peer,
            progress_token,
            threshold,
            sent: 0,
        }
    }

    /// Sends one event, when the client asked for its kind.
    ///
    /// A notification that cannot be sent means that the connection is
    /// closing; the request ends on its own, so the failure is only traced.
    pub(crate) async fn forward(&mut self, event: Event) {
        match &event {
            Event::Log(log) => self.forward_log(log).await,
            _ => self.forward_progress(&event).await,
        }
    }

    /// Sends the log event to the client when its level passes the threshold.
    async fn forward_log(&self, log: &LogEvent) {
        let level = logging_level(log.level);
        if !self.threshold.admits(level) {
            return;
        }
        let logger = log.source.as_deref().unwrap_or(DEFAULT_LOGGER);
        let param = LoggingMessageNotificationParam::new(level, log.message.clone().into())
            .with_logger(logger);
        if let Err(error) = self.peer.notify_logging_message(param).await {
            tracing::debug!(%error, "log notification not sent");
        }
    }

    /// Sends the progress event to the client when it has a token and a message.
    async fn forward_progress(&mut self, event: &Event) {
        let (Some(token), Some(message)) = (&self.progress_token, progress_message(event)) else {
            return;
        };
        self.sent += 1;
        let param = ProgressNotificationParam::new(token.clone(), f64::from(self.sent))
            .with_message(message);
        if let Err(error) = self.peer.notify_progress(param).await {
            tracing::debug!(%error, "progress notification not sent");
        }
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::{
        Event, EventSink, JobOutput, JobProgress, LogEvent, LogLevel, OutputStream, Progress,
    };
    use rmcp::model::LoggingLevel;

    use super::{ChannelSink, EVENT_BUFFER, LogThreshold, logging_level, progress_message};

    /// Builds the progress event of a stage for the tests.
    fn stage_progress(total: Option<u64>, message: Option<&str>) -> Event {
        Event::Progress(Progress {
            command: "find".to_owned(),
            phase: "scan".to_owned(),
            done: 40,
            total,
            bytes: None,
            message: message.map(str::to_owned),
        })
    }

    /// Builds the progress event of a job for the tests.
    fn job_progress(percent: Option<f64>, line: Option<&str>) -> Event {
        Event::JobProgress(JobProgress {
            id: "j3".to_owned(),
            percent,
            line: line.map(str::to_owned),
        })
    }

    /// Covers the case: stage progress uses its message or counts.
    #[test]
    fn stage_progress_uses_its_message_or_counts() {
        assert_eq!(
            progress_message(&stage_progress(Some(80), None)).as_deref(),
            Some("find scan: 40/80")
        );
        assert_eq!(
            progress_message(&stage_progress(None, None)).as_deref(),
            Some("find scan: 40")
        );
        assert_eq!(
            progress_message(&stage_progress(None, Some("scanning /srv"))).as_deref(),
            Some("scanning /srv")
        );
    }

    /// Covers the case: job progress prefers the matching line.
    #[test]
    fn job_progress_prefers_the_matching_line() {
        assert_eq!(
            progress_message(&job_progress(Some(50.0), Some("[5/10] build"))).as_deref(),
            Some("[5/10] build")
        );
        assert_eq!(
            progress_message(&job_progress(Some(50.0), None)).as_deref(),
            Some("j3: 50%")
        );
        assert_eq!(
            progress_message(&job_progress(None, None)).as_deref(),
            Some("j3")
        );
    }

    /// Covers the case: job output joins lines and logs are not progress.
    #[test]
    fn job_output_joins_lines_and_logs_are_not_progress() {
        let output = Event::JobOutput(JobOutput {
            id: "j3".to_owned(),
            stream: OutputStream::Stdout,
            cursor: "c1".to_owned(),
            lines: vec!["one".to_owned(), "two".to_owned()],
            bytes: 8,
        });
        assert_eq!(progress_message(&output).as_deref(), Some("one\ntwo"));
        let log = Event::Log(LogEvent {
            level: LogLevel::Info,
            message: "slow volume".to_owned(),
            source: None,
        });
        assert_eq!(progress_message(&log), None);
    }

    /// Covers the case: engine levels map to protocol levels.
    #[test]
    fn engine_levels_map_to_protocol_levels() {
        assert_eq!(logging_level(LogLevel::Error), LoggingLevel::Error);
        assert_eq!(logging_level(LogLevel::Warn), LoggingLevel::Warning);
        assert_eq!(logging_level(LogLevel::Info), LoggingLevel::Info);
        assert_eq!(logging_level(LogLevel::Debug), LoggingLevel::Debug);
        assert_eq!(logging_level(LogLevel::Trace), LoggingLevel::Debug);
    }

    /// Covers the case: threshold admits levels at or above it.
    #[test]
    fn threshold_admits_levels_at_or_above_it() {
        let threshold = LogThreshold::new();
        assert!(!threshold.admits(LoggingLevel::Info));
        assert!(threshold.admits(LoggingLevel::Warning));
        assert!(threshold.admits(LoggingLevel::Emergency));
        threshold.set(LoggingLevel::Debug);
        assert!(threshold.admits(LoggingLevel::Debug));
        threshold.set(LoggingLevel::Critical);
        assert!(!threshold.admits(LoggingLevel::Error));
        assert!(threshold.admits(LoggingLevel::Alert));
        threshold.set(LoggingLevel::Notice);
        assert!(!threshold.admits(LoggingLevel::Info));
    }

    /// Covers the case: sink drops events beyond the buffer.
    #[test]
    fn sink_drops_events_beyond_the_buffer() {
        let (sink, mut receiver) = ChannelSink::channel(None);
        for _ in 0..=EVENT_BUFFER {
            sink.emit(stage_progress(None, None));
        }
        let mut received = 0;
        while receiver.try_recv().is_ok() {
            received += 1;
        }
        assert_eq!(received, EVENT_BUFFER);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
