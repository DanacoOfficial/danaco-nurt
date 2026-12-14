// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::stage::context
// Responsibility:   Execution context of the stages: services, limits, demand, events and the builder of the context.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Result of an applied effect.
#[derive(Debug)]
pub struct EffectOutcome<'a> {
    /// Records of the effect, read by the stages after the effect.
    pub output: StageOutput<'a>,
    /// Changes as applied, one per target, in target order.
    pub changes: Vec<Change>,
    /// Unusual effects observed during execution.
    pub notable: Vec<NotableEntry>,
    /// Irreversible effects observed during execution.
    pub irreversible: Vec<IrreversibleEntry>,
    /// The effect continues in the background (a launched program passed its
    /// `wait`); the output holds a `job` record and the stages after the
    /// effect are not run.
    pub detached: bool,
}

impl<'a> EffectOutcome<'a> {
    /// An outcome with the given output and nothing else to report.
    #[must_use]
    pub fn new(output: StageOutput<'a>) -> Self {
        Self {
            output,
            changes: Vec::new(),
            notable: Vec::new(),
            irreversible: Vec::new(),
            detached: false,
        }
    }
}

/// Evaluates per-record expressions of bound arguments.
pub trait ExprEvaluator: Send + Sync {
    /// Value of `expr` for `record`; `record` is `None` outside a record
    /// stream.
    ///
    /// # Errors
    ///
    /// Fails with the error of the evaluation, for example `E_TYPE` for an
    /// operand of another type.
    fn eval(&self, expr: &BoundExpr, record: Option<&Record>, ctx: &ExecCtx) -> Result<Value>;
}

/// Runs pipeline arguments.
pub trait PipelineRunner: Send + Sync {
    /// Runs `pipeline` on `input` and returns its output.
    ///
    /// # Errors
    ///
    /// Fails with the first error of a stage of the pipeline.
    fn run<'a>(
        &'a self,
        pipeline: &'a BoundPipeline,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>>;
}

/// Marks a run that has the rights of the administrator, given through the
/// extensions of the context: the log entry of such a run names the
/// backend in its `action` (`elevated:<backend>`), so that `undo` and `redo`
/// of the entry know that they need the same rights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElevatedRun {
    /// Backend that started the elevated process (`self`, `sudo`, `doas`,
    /// `run0`).
    pub backend: String,
}

/// Shared objects registered by type, for facilities without a dedicated
/// accessor on [`ExecCtx`] (for example a shared thread pool or a read
/// cache).
///
/// ```
/// use std::sync::Arc;
/// use nurt_contracts::stage::Extensions;
///
/// trait Greeter: Send + Sync {
///     fn greet(&self) -> String;
/// }
/// struct English;
/// impl Greeter for English {
///     fn greet(&self) -> String {
///         "hello".to_owned()
///     }
/// }
///
/// let mut extensions = Extensions::new();
/// extensions.insert::<dyn Greeter>(Arc::new(English));
/// let greeter = extensions.get::<dyn Greeter>().map(|g| g.greet());
/// assert_eq!(greeter.as_deref(), Some("hello"));
/// ```
#[derive(Default)]
pub struct Extensions {
    entries: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
}

impl Extensions {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `object` under its type `T`, which may be a trait object
    /// type; replaces an earlier object of the same type.
    pub fn insert<T: ?Sized + Send + Sync + 'static>(&mut self, object: Arc<T>) {
        self.entries.insert(TypeId::of::<T>(), Box::new(object));
    }

    /// The object registered under type `T`.
    #[must_use]
    pub fn get<T: ?Sized + Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        let entry: &(dyn Any + Send + Sync) = self.entries.get(&TypeId::of::<T>())?.as_ref();
        entry.downcast_ref::<Arc<T>>().cloned()
    }

    /// Returns `true` when an object is registered under type `T`.
    #[must_use]
    pub fn contains<T: ?Sized + Send + Sync + 'static>(&self) -> bool {
        self.entries.contains_key(&TypeId::of::<T>())
    }

    /// Number of registered objects.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when nothing is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl fmt::Debug for Extensions {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Extensions")
            .field("len", &self.entries.len())
            .finish()
    }
}

/// Fields of the output records used by the rest of the pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "fields", rename_all = "snake_case")]
pub enum FieldDemand {
    /// All fields may be used.
    #[default]
    All,
    /// Only the listed fields are used; fields that are expensive to compute
    /// and not listed may be left out.
    Only(BTreeSet<String>),
}

impl FieldDemand {
    /// Returns `true` when `field` is used later.
    #[must_use]
    pub fn wants(&self, field: &str) -> bool {
        match self {
            Self::All => true,
            Self::Only(fields) => fields.contains(field),
        }
    }
}

/// What the rest of the pipeline needs from the output of a stage.
///
/// A stage may use it to avoid work; the output must be correct for any
/// demand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Demand {
    /// Fields used later.
    pub fields: FieldDemand,
    /// An effect stage or an entity-tag check follows: records of files must
    /// carry `etag`.
    pub etag: bool,
    /// No more than this many records are used later (`first`, page limit);
    /// the stage may stop early.
    pub limit: Option<u64>,
}

impl Default for Demand {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            fields: FieldDemand::All,
            etag: true,
            limit: None,
        }
    }
}

/// Resource limits of one execution.
///
/// The default allows 5 000 000 records in memory, text files of up to 1 GiB
/// and one thread per stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Limits {
    /// Largest number of records a stage may hold in memory (`E_LIMIT` when
    /// exceeded; records are never dropped silently).
    pub max_records: u64,
    /// Largest file read as text, in bytes.
    pub max_file_bytes_text: u64,
    /// Threads a stage may use for parallel work; results stay in a
    /// deterministic order.
    pub threads: u32,
}

pub(super) const DEFAULT_MAX_RECORDS: u64 = 5_000_000;
pub(super) const DEFAULT_MAX_FILE_BYTES_TEXT: u64 = 1 << 30;
pub(super) const DEFAULT_THREADS: u32 = 1;

impl Default for Limits {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            max_records: DEFAULT_MAX_RECORDS,
            max_file_bytes_text: DEFAULT_MAX_FILE_BYTES_TEXT,
            threads: DEFAULT_THREADS,
        }
    }
}

/// Position of the running stage in its pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StageFrame {
    /// Index of the stage in the pipeline, from 0 for the head.
    pub index: u32,
    /// Full command name.
    pub command: String,
    /// Execution step.
    pub step: ExecStep,
    /// What the rest of the pipeline needs.
    pub demand: Demand,
}

impl Default for StageFrame {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            index: 0,
            command: String::new(),
            step: ExecStep::Read,
            demand: Demand::default(),
        }
    }
}

/// Output stream of a launched program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OutputStream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// Final state of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum JobEnd {
    /// The program exited by itself.
    Exited,
    /// The program could not run or ended abnormally.
    Failed,
    /// The program was stopped.
    Stopped,
    /// The program exceeded its time limit.
    TimedOut,
}

/// Severity of a log event.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// An error that does not end the execution.
    Error,
    /// A warning.
    Warn,
    /// Information.
    Info,
    /// Diagnostic detail.
    Debug,
    /// Fine diagnostic detail.
    Trace,
}

/// Progress of a long stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Progress {
    /// Command reporting progress.
    pub command: String,
    /// Phase of the work, for example `"scan"`, `"receive"` or `"checkout"`.
    pub phase: String,
    /// Units done.
    pub done: u64,
    /// Total units, when known.
    pub total: Option<u64>,
    /// Bytes transferred or processed, when meaningful.
    pub bytes: Option<u64>,
    /// Short human-readable description.
    pub message: Option<String>,
}

/// A launched program started.
///
/// Every launched program has a job identifier from the start, so the same
/// events describe programs that finish in the foreground and programs that
/// continue in the background.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobStarted {
    /// Job identifier, for example `"j7"`.
    pub id: String,
    /// Label given by the program.
    pub label: Option<String>,
    /// Command line, program first.
    pub command: Vec<String>,
    /// Working directory.
    pub cwd: String,
    /// Process identifier.
    pub pid: u32,
    /// Start time.
    pub started: value::Instant,
}

/// New output lines of a launched program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct JobOutput {
    /// Job identifier.
    pub id: String,
    /// Stream the lines come from.
    pub stream: OutputStream,
    /// Cursor after these lines, accepted by `jobs … since:`.
    pub cursor: String,
    /// Decoded lines without line endings.
    pub lines: Vec<String>,
    /// Bytes of output these lines represent.
    pub bytes: u64,
}

/// Progress of a launched program, from its `progress:` pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobProgress {
    /// Job identifier.
    pub id: String,
    /// Percentage, when the line gives one.
    pub percent: Option<f64>,
    /// Matching output line.
    pub line: Option<String>,
}

/// A launched program ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobFinished {
    /// Job identifier.
    pub id: String,
    /// Final state.
    pub state: JobEnd,
    /// Exit code, when the program exited.
    pub exit_code: Option<i32>,
    /// Signal that ended the program, when any.
    pub signal: Option<String>,
    /// Running time.
    pub elapsed: value::Duration,
    /// File holding the full output.
    pub output_file: Option<String>,
    /// Number of detected file changes.
    pub changes: u64,
    /// One line with the verdict: state, exit code, the recognised tool and
    /// its numbers of errors and warnings.
    #[serde(default)]
    pub summary: Option<String>,
    /// Last lines of standard output, so that a client learns the result
    /// without reading the job; empty when the program wrote none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stdout_tail: Vec<String>,
    /// Last lines of standard error; empty when the program wrote none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stderr_tail: Vec<String>,
    /// Number of the operation of the log that holds the detected changes;
    /// `undo` takes it. `None` when the run recorded no change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<u64>,
}

/// Diagnostic message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LogEvent {
    /// Severity.
    pub level: LogLevel,
    /// Message.
    pub message: String,
    /// Component that wrote the message.
    pub source: Option<String>,
}

/// Start of the execution of a request; the first event of an execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExecStarted {
    /// Hash of the executed program, when it was parsed.
    pub ast_hash: Option<String>,
    /// Strongest effect class of the program.
    pub effect: EffectKind,
}

/// End of the execution of a request; the last event of an execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExecFinished {
    /// Status of the report.
    pub status: ReportStatus,
    /// Code of the error that ended the execution.
    pub error: Option<ErrorCode>,
}

/// Event emitted while a program executes.
///
/// The JSON form carries the event type in the member `"t"`. The engine adds
/// the sequence number, the time and the request identifier when it delivers
/// the event to the embedding application ([`DeliveredEvent`]).
///
/// ```
/// use nurt_contracts::stage::{Event, LogEvent, LogLevel};
///
/// let event = Event::Log(LogEvent {
///     level: LogLevel::Warn,
///     message: "slow volume".to_owned(),
///     source: None,
/// });
/// let json = serde_json::to_value(&event).unwrap_or_default();
/// assert_eq!(json["t"], "log");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "t")]
#[non_exhaustive]
pub enum Event {
    /// Progress of a long stage.
    #[serde(rename = "progress")]
    Progress(Progress),
    /// A launched program started.
    #[serde(rename = "job.started")]
    JobStarted(JobStarted),
    /// New output of a launched program.
    #[serde(rename = "job.output")]
    JobOutput(JobOutput),
    /// Progress of a launched program.
    #[serde(rename = "job.progress")]
    JobProgress(JobProgress),
    /// A launched program ended.
    #[serde(rename = "job.finished")]
    JobFinished(JobFinished),
    /// Diagnostic message.
    #[serde(rename = "log")]
    Log(LogEvent),
    /// The execution of a request started.
    #[serde(rename = "exec.started")]
    ExecStarted(ExecStarted),
    /// The execution of a request ended.
    #[serde(rename = "exec.finished")]
    ExecFinished(ExecFinished),
}

/// Event as delivered to the embedding application.
///
/// Events of one execution are delivered in the order of `seq`, from
/// [`Event::ExecStarted`] to [`Event::ExecFinished`]. The JSON form is the
/// form of the event with the members `seq`, `time` and `request` added.
///
/// ```
/// use nurt_contracts::kinds::EffectKind;
/// use nurt_contracts::stage::{DeliveredEvent, Event, ExecStarted};
/// use nurt_contracts::value::Instant;
///
/// let delivered = DeliveredEvent {
///     seq: 1,
///     time: Instant::UNIX_EPOCH,
///     request: Some("r1".to_owned()),
///     event: Event::ExecStarted(ExecStarted {
///         ast_hash: None,
///         effect: EffectKind::Read,
///     }),
/// };
/// let json = serde_json::to_value(&delivered).unwrap();
/// assert_eq!(json["t"], "exec.started");
/// assert_eq!(json["seq"], 1);
/// assert_eq!(json["time"], "1970-01-01T00:00:00Z");
/// let back: DeliveredEvent = serde_json::from_value(json).unwrap();
/// assert_eq!(back, delivered);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DeliveredEvent {
    /// Sequence number, increasing within one execution, starting at 1.
    pub seq: u64,
    /// Time of emission.
    pub time: value::Instant,
    /// Identifier of the request, when the request has one.
    pub request: Option<String>,
    /// The event.
    #[serde(flatten)]
    pub event: Event,
}

/// Receiver of events.
///
/// Emitting never blocks the execution for long: implementations buffer
/// events and deliver them in order from their own thread.
pub trait EventSink: Send + Sync {
    /// Accepts one event.
    fn emit(&self, event: Event);
}

/// Event sink that drops all events.
#[derive(Debug, Clone, Copy, Default)]
pub struct DiscardEvents;

impl EventSink for DiscardEvents {
    fn emit(&self, _event: Event) {}
}

/// Execution context of a stage.
///
/// The context gives a stage everything it may use: the read-only file
/// system, the log store, clock, host, configuration, request options,
/// cancellation and deadline, limits, events and the registry of services of
/// other command groups ([`Services`]). A stage never reaches the world any
/// other way. Cloning is cheap; the executor derives one context per stage
/// with [`for_stage`](ExecCtx::for_stage).
#[derive(Clone)]
pub struct ExecCtx {
    clock: Arc<dyn Clock>,
    host: Arc<dyn Host>,
    fs: Option<Arc<dyn Fs>>,
    log: Option<Arc<dyn LogStore>>,
    config: Arc<Config>,
    options: Arc<RequestOptions>,
    events: Arc<dyn EventSink>,
    cancel: CancelToken,
    deadline: Option<Duration>,
    limits: Limits,
    state_dir: Option<PathBuf>,
    evaluator: Option<Arc<dyn ExprEvaluator>>,
    pipelines: Option<Arc<dyn PipelineRunner>>,
    services: Arc<Services>,
    extensions: Arc<Extensions>,
    frame: StageFrame,
    notes: Arc<Mutex<Vec<NotableEntry>>>,
    end: Arc<AtomicBool>,
    foreground: bool,
}

impl ExecCtx {
    /// Starts building a context from the two facilities every context has.
    #[must_use]
    pub fn builder(clock: Arc<dyn Clock>, host: Arc<dyn Host>) -> ExecCtxBuilder {
        ExecCtxBuilder {
            clock,
            host,
            fs: None,
            log: None,
            config: None,
            options: None,
            events: None,
            cancel: None,
            timeout: None,
            limits: Limits::default(),
            state_dir: None,
            evaluator: None,
            pipelines: None,
            services: Arc::default(),
            extensions: Extensions::new(),
            frame: StageFrame::default(),
        }
    }

    /// The same context for another stage.
    #[must_use]
    pub fn for_stage(&self, frame: StageFrame) -> Self {
        Self {
            frame,
            ..self.clone()
        }
    }

    /// The same context for a stage that other stages of the program depend
    /// on, such as a stage inside `steps` or one followed by a stage that
    /// reads its result. A program started by such a stage is waited for until
    /// it ends or the time limit passes; it does not move to the background
    /// after the default `wait`.
    #[must_use]
    pub fn with_foreground(&self, foreground: bool) -> Self {
        Self {
            foreground,
            ..self.clone()
        }
    }

    /// The same context without a log store, for a program whose changes
    /// the caller records in a transaction of its own: the program keeps no
    /// log entry of its own.
    #[must_use]
    pub fn without_log(&self) -> Self {
        Self {
            log: None,
            ..self.clone()
        }
    }

    /// Returns `true` when the running stage must be waited for until it ends,
    /// see [`with_foreground`](ExecCtx::with_foreground).
    #[must_use]
    pub fn foreground(&self) -> bool {
        self.foreground
    }

    /// The same context with another cancellation token, for work that must
    /// be cancellable on its own, such as a run started for a remote caller.
    #[must_use]
    pub fn with_cancel(&self, cancel: CancelToken) -> Self {
        Self {
            cancel,
            ..self.clone()
        }
    }

    /// Clock.
    #[must_use]
    pub fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    /// Host facts and the process environment.
    #[must_use]
    pub fn host(&self) -> &dyn Host {
        self.host.as_ref()
    }

    /// Read-only file system; present in every context built for execution.
    #[must_use]
    pub fn fs(&self) -> Option<&dyn Fs> {
        self.fs.as_deref()
    }

    /// Read-only file system that must be present.
    ///
    /// # Errors
    ///
    /// Fails with `E_STAGE_FAILED` when the context has no file system.
    pub fn require_fs(&self) -> Result<&dyn Fs> {
        self.fs().ok_or_else(|| self.missing("file system"))
    }

    /// Log store, for the log commands.
    #[must_use]
    pub fn log(&self) -> Option<&dyn LogStore> {
        self.log.as_deref()
    }

    /// Effective configuration.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Options of the request.
    #[must_use]
    pub fn options(&self) -> &RequestOptions {
        &self.options
    }

    /// Cancellation token of the execution.
    #[must_use]
    pub fn cancel(&self) -> &CancelToken {
        &self.cancel
    }

    /// Deadline of the program on the monotonic clock.
    #[must_use]
    pub fn deadline(&self) -> Option<Duration> {
        self.deadline
    }

    /// Time left until the deadline.
    #[must_use]
    pub fn remaining(&self) -> Option<Duration> {
        self.deadline
            .map(|deadline| deadline.saturating_sub(self.clock.monotonic()))
    }

    /// Checks cancellation and the deadline.
    ///
    /// Stages call it in long loops and before blocking work. A passed
    /// deadline cancels the token with [`CancelReason::Timeout`].
    ///
    /// # Errors
    ///
    /// Fails with `E_CANCELLED`, `E_TIMEOUT` or `E_LIMIT` when the execution
    /// was cancelled or the deadline passed.
    pub fn checkpoint(&self) -> Result<()> {
        self.cancel.check()?;
        if self
            .deadline
            .is_some_and(|deadline| self.clock.monotonic() >= deadline)
        {
            self.cancel.cancel(CancelReason::Timeout);
            return self.cancel.check();
        }
        Ok(())
    }

    /// Waits for `duration` on the context clock, never past the deadline
    /// and only while the execution is not cancelled.
    ///
    /// # Errors
    ///
    /// Fails as [`ExecCtx::checkpoint`] when the execution is cancelled
    /// before or during the wait, and with `E_TIMEOUT` when the wait reaches
    /// the deadline.
    pub fn sleep(&self, duration: Duration) -> Result<()> {
        self.checkpoint()?;
        let (bounded, cut) = match self.remaining() {
            Some(remaining) if remaining < duration => (remaining, true),
            _ => (duration, false),
        };
        self.clock
            .sleep(bounded, &self.cancel)
            .map_err(CancelReason::to_error)?;
        if cut {
            self.cancel.cancel(CancelReason::Timeout);
            return self.cancel.check();
        }
        Ok(())
    }

    /// Resource limits.
    #[must_use]
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// State directory of the engine (spool, jobs, caches), when configured.
    #[must_use]
    pub fn state_dir(&self) -> Option<&Path> {
        self.state_dir.as_deref()
    }

    /// Evaluator of per-record expressions.
    ///
    /// # Errors
    ///
    /// Fails with `E_STAGE_FAILED` when the context has no evaluator.
    pub fn evaluator(&self) -> Result<&dyn ExprEvaluator> {
        self.evaluator
            .as_deref()
            .ok_or_else(|| self.missing("expression evaluator"))
    }

    /// Runner of pipeline arguments.
    ///
    /// # Errors
    ///
    /// Fails with `E_STAGE_FAILED` when the context has no pipeline runner.
    pub fn pipelines(&self) -> Result<&dyn PipelineRunner> {
        self.pipelines
            .as_deref()
            .ok_or_else(|| self.missing("pipeline runner"))
    }

    /// Registry of the services of other command groups.
    #[must_use]
    pub fn services(&self) -> &Services {
        &self.services
    }

    /// Structured document service, when its command group is loaded; the
    /// same as [`Services::doc`].
    #[must_use]
    pub fn doc(&self) -> Option<&dyn DocService> {
        self.services.doc()
    }

    /// Source code service, when its command group is loaded; the same as
    /// [`Services::code`].
    #[must_use]
    pub fn code(&self) -> Option<&dyn CodeService> {
        self.services.code()
    }

    /// Program launching service, when available; the same as
    /// [`Services::process_host`].
    #[must_use]
    pub fn process(&self) -> Option<&dyn ProcessHost> {
        self.services.process_host()
    }

    /// File listing service, when available; the same as
    /// [`Services::file_list`].
    #[must_use]
    pub fn files(&self) -> Option<&dyn FileListService> {
        self.services.file_list()
    }

    /// Shared objects registered by type.
    #[must_use]
    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// Position of the running stage.
    #[must_use]
    pub fn frame(&self) -> &StageFrame {
        &self.frame
    }

    /// Execution step of the running stage.
    #[must_use]
    pub fn step(&self) -> ExecStep {
        self.frame.step
    }

    /// What the rest of the pipeline needs from the output.
    #[must_use]
    pub fn demand(&self) -> &Demand {
        &self.frame.demand
    }

    /// Emits an event.
    pub fn emit(&self, event: Event) {
        self.events.emit(event);
    }

    /// Emits a progress event of the running stage.
    pub fn progress(&self, phase: &str, done: u64, total: Option<u64>) {
        self.emit(Event::Progress(Progress {
            command: self.frame.command.clone(),
            phase: phase.to_owned(),
            done,
            total,
            bytes: None,
            message: None,
        }));
    }

    /// Records an unusual effect or a skipped item for the report, without
    /// ending the program.
    pub fn note(&self, notable: NotableEntry) {
        lock(&self.notes).push(notable);
    }

    /// Asks the executor to end the program once the running statement is
    /// done, as an `exit` with the code 0 does. A stage calls it when nothing
    /// may run after it, as `exec` does: the console process is replaced.
    pub fn end_program(&self) {
        self.end.store(true, Ordering::Release);
    }

    /// Whether a stage asked to end the program with
    /// [`end_program`](ExecCtx::end_program).
    #[must_use]
    pub fn program_ended(&self) -> bool {
        self.end.load(Ordering::Acquire)
    }

    /// Takes all notes recorded so far, in recording order.
    #[must_use]
    pub fn take_notes(&self) -> Vec<NotableEntry> {
        std::mem::take(&mut *lock(&self.notes))
    }

    /// Builds the error of a missing part of the context.
    pub(super) fn missing(&self, what: &str) -> Error {
        contract_error(
            ErrorCode::StageFailed,
            format!(
                "the execution context of `{}` has no {what}",
                self.frame.command
            ),
        )
    }
}

impl fmt::Debug for ExecCtx {
    /// Formats the context for debugging: the frame, the cancellation token, the deadline, the limits and which facilities are present.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExecCtx")
            .field("frame", &self.frame)
            .field("cancel", &self.cancel)
            .field("deadline", &self.deadline)
            .field("limits", &self.limits)
            .field("fs", &self.fs.is_some())
            .field("log", &self.log.is_some())
            .field("services", &self.services)
            .finish_non_exhaustive()
    }
}

/// Builder of an [`ExecCtx`].
///
/// Facilities that are not set are absent ([`ExecCtx::fs`],
/// [`ExecCtx::log`], evaluator, pipeline runner), use their defaults
/// (configuration, request options, limits, frame, a registry without
/// services) or are fresh (a new cancellation token, an event sink that drops
/// events).
pub struct ExecCtxBuilder {
    clock: Arc<dyn Clock>,
    host: Arc<dyn Host>,
    fs: Option<Arc<dyn Fs>>,
    log: Option<Arc<dyn LogStore>>,
    config: Option<Arc<Config>>,
    options: Option<Arc<RequestOptions>>,
    events: Option<Arc<dyn EventSink>>,
    cancel: Option<CancelToken>,
    timeout: Option<Duration>,
    limits: Limits,
    state_dir: Option<PathBuf>,
    evaluator: Option<Arc<dyn ExprEvaluator>>,
    pipelines: Option<Arc<dyn PipelineRunner>>,
    services: Arc<Services>,
    extensions: Extensions,
    frame: StageFrame,
}

impl ExecCtxBuilder {
    /// Sets the read-only file system.
    #[must_use]
    pub fn fs(mut self, fs: Arc<dyn Fs>) -> Self {
        self.fs = Some(fs);
        self
    }

    /// Sets the log store.
    #[must_use]
    pub fn log(mut self, log: Arc<dyn LogStore>) -> Self {
        self.log = Some(log);
        self
    }

    /// Sets the configuration; the default configuration otherwise.
    #[must_use]
    pub fn config(mut self, config: Arc<Config>) -> Self {
        self.config = Some(config);
        self
    }

    /// Sets the request options; the default options otherwise.
    #[must_use]
    pub fn options(mut self, options: Arc<RequestOptions>) -> Self {
        self.options = Some(options);
        self
    }

    /// Sets the event sink.
    #[must_use]
    pub fn events(mut self, events: Arc<dyn EventSink>) -> Self {
        self.events = Some(events);
        self
    }

    /// Sets the cancellation token.
    #[must_use]
    pub fn cancel(mut self, cancel: CancelToken) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// Sets the time limit of the program, measured from
    /// [`build`](ExecCtxBuilder::build) on the context clock.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Sets the resource limits.
    #[must_use]
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Sets the state directory.
    #[must_use]
    pub fn state_dir(mut self, dir: PathBuf) -> Self {
        self.state_dir = Some(dir);
        self
    }

    /// Sets the evaluator of per-record expressions.
    #[must_use]
    pub fn evaluator(mut self, evaluator: Arc<dyn ExprEvaluator>) -> Self {
        self.evaluator = Some(evaluator);
        self
    }

    /// Sets the runner of pipeline arguments.
    #[must_use]
    pub fn pipelines(mut self, pipelines: Arc<dyn PipelineRunner>) -> Self {
        self.pipelines = Some(pipelines);
        self
    }

    /// Sets the registry of services; a registry without services otherwise.
    #[must_use]
    pub fn services(mut self, services: Arc<Services>) -> Self {
        self.services = services;
        self
    }

    /// Sets the registry of shared objects.
    #[must_use]
    pub fn extensions(mut self, extensions: Extensions) -> Self {
        self.extensions = extensions;
        self
    }

    /// Sets the stage frame.
    #[must_use]
    pub fn frame(mut self, frame: StageFrame) -> Self {
        self.frame = frame;
        self
    }

    /// Builds the context.
    #[must_use]
    pub fn build(self) -> ExecCtx {
        let deadline = self
            .timeout
            .map(|timeout| self.clock.monotonic().saturating_add(timeout));
        ExecCtx {
            clock: self.clock,
            host: self.host,
            fs: self.fs,
            log: self.log,
            config: self.config.unwrap_or_default(),
            options: self.options.unwrap_or_default(),
            events: self.events.unwrap_or_else(|| Arc::new(DiscardEvents)),
            cancel: self.cancel.unwrap_or_default(),
            deadline,
            limits: self.limits,
            state_dir: self.state_dir,
            evaluator: self.evaluator,
            pipelines: self.pipelines,
            services: self.services,
            extensions: Arc::new(self.extensions),
            frame: self.frame,
            notes: Arc::new(Mutex::new(Vec::new())),
            end: Arc::new(AtomicBool::new(false)),
            foreground: false,
        }
    }
}

impl fmt::Debug for ExecCtxBuilder {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExecCtxBuilder")
            .field("frame", &self.frame)
            .field("limits", &self.limits)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
