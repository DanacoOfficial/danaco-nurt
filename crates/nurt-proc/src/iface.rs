// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::iface
// Responsibility:   Interfaces between process control, output capture, change detection and job management.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interfaces between process control, output capture, change detection and
//! job management.
//!
//! A run passes through four parts: the change tracker prepares the watched
//! scope, process control starts the program and feeds its output to the
//! output store, the run host waits for the end or moves the run to the
//! background, and the change tracker records what the program changed.
//! Each part depends on the others only through the types in this module.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{
    Change, ExecDiagnostics, ExecShown, Job, KilledBy, Launcher, LimitHit, Preimage, Progress,
    Signal, Tracking,
};
use nurt_contracts::report::NotableEntry;
use nurt_contracts::stage::{CancelToken, ExecCtx, OutputStream};
use serde::{Deserialize, Serialize};

use crate::signals::SignalSpec;

/// Standard input of a started program.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum StdinSource {
    /// Empty input (`/dev/null`, `NUL`).
    #[default]
    Null,
    /// The given bytes, then end of input.
    Bytes(Vec<u8>),
    /// The content of a file, opened as the input handle.
    File(PathBuf),
    /// Chunks that another thread sends while the program runs; the end of
    /// the channel is the end of the input.
    Feed(Feed),
}

/// Receiving end of the input of a program that is written while it runs.
///
/// The chunks come from a bounded channel, so a program that does not read
/// its input stops the sender: the backpressure of a pipe.
#[derive(Clone)]
pub(crate) struct Feed(Arc<Mutex<Option<Receiver<Vec<u8>>>>>);

impl Feed {
    /// Feed that delivers the chunks of `receiver`.
    pub(crate) fn new(receiver: Receiver<Vec<u8>>) -> Self {
        Self(Arc::new(Mutex::new(Some(receiver))))
    }

    /// Takes the receiving end; the first caller gets it, later callers get
    /// `None`.
    pub(crate) fn take(&self) -> Option<Receiver<Vec<u8>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl PartialEq for Feed {
    /// Compares two feeds by identity.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Feed {}

impl fmt::Debug for Feed {
    /// Writes the name of the feed to the formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Feed")
    }
}

/// Answer to a prompt of a program on a captured terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answer {
    /// Regular expression, with its flags as an inline group, that selects
    /// the output the answer belongs to.
    pub(crate) prompt: String,
    /// Text written to the program, without the line end.
    pub(crate) text: String,
}

/// Terminal given to a started program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TerminalUse {
    /// No terminal: pipes, or an empty input.
    #[default]
    None,
    /// A pseudoterminal whose output the console captures and whose input is
    /// the text of `stdin`.
    Capture,
    /// A pseudoterminal connected to the terminal of the user.
    Attach,
}

/// Scheduling priority of a started program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Priority {
    /// Below normal.
    Low,
    /// Unchanged.
    #[default]
    Normal,
    /// Above normal; falls back to normal without the privilege.
    High,
    /// Unix niceness from -20 to 19; a negative value needs the privilege
    /// and falls back to normal without it. On Windows the value selects the
    /// nearest priority class.
    Nice(i8),
}

impl Priority {
    /// Priority named `low`, `normal` or `high`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "low" => Some(Self::Low),
            "normal" => Some(Self::Normal),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    /// Priority of a niceness from -20 to 19.
    pub(crate) fn from_niceness(niceness: i64) -> Option<Self> {
        i8::try_from(niceness)
            .ok()
            .filter(|value| (-20..=19).contains(value))
            .map(Self::Nice)
    }
}

impl IoPriority {
    /// Priority named `idle`, `low`, `normal` or `high`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "idle" => Some(Self::Idle),
            "low" => Some(Self::Low),
            "normal" => Some(Self::Normal),
            "high" => Some(Self::High),
            _ => None,
        }
    }
}

/// Limits that the system applies to the program itself, in the way of
/// `ulimit` and `umask`. A value of `None` keeps what the program inherits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ResourceLimits {
    /// File mode creation mask.
    pub(crate) umask: Option<u32>,
    /// Number of open files (`RLIMIT_NOFILE`).
    pub(crate) max_open_files: Option<u64>,
    /// Number of processes: of the account on Unix systems
    /// (`RLIMIT_NPROC`), of the job object on Windows.
    pub(crate) max_processes: Option<u64>,
    /// Size of a file the program writes, in bytes (`RLIMIT_FSIZE`).
    pub(crate) max_file_size: Option<u64>,
    /// Size of the stack, in bytes (`RLIMIT_STACK`).
    pub(crate) max_stack: Option<u64>,
    /// No core file is written (`RLIMIT_CORE` of 0).
    pub(crate) no_core_dump: bool,
    /// Priority of the input and output of the program; Linux only.
    pub(crate) io_priority: Option<IoPriority>,
}

/// Priority of the disk input and output of a program, as `ionice` gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IoPriority {
    /// Only when no other program uses the disk (`ionice -c 3`).
    Idle,
    /// Best effort, lowest level (`ionice -c 2 -n 7`).
    Low,
    /// Best effort, middle level (`ionice -c 2 -n 4`).
    Normal,
    /// Best effort, highest level (`ionice -c 2 -n 0`).
    High,
}

/// Limits applied to the whole process tree of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcessLimits {
    /// Wall-clock limit; `None` waits without limit.
    pub(crate) timeout: Option<Duration>,
    /// Limit of time without output and without processor use.
    pub(crate) idle_timeout: Option<Duration>,
    /// Time between the termination request and the forced stop.
    pub(crate) kill_grace: Duration,
    /// Processor time of the whole tree.
    pub(crate) max_cpu: Option<Duration>,
    /// Memory of the whole tree, in bytes.
    pub(crate) max_memory: Option<u64>,
    /// Scheduling priority.
    pub(crate) priority: Priority,
    /// Limits of the system on the program.
    pub(crate) rlimits: ResourceLimits,
}

/// How a file is opened as a descriptor of a started program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DescriptorAccess {
    /// Read only, as `3<file`.
    Read,
    /// Write; the file is created and emptied, as `3>file`.
    Write,
    /// Write at the end; the file is created, as `3>>file`.
    Append,
    /// Read and write; the file is created and keeps its content, as
    /// `3<>file`.
    ReadWrite,
}

/// A file that the started program receives as a descriptor above 2.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ExtraDescriptor {
    /// Number of the descriptor in the program, at least 3.
    pub(crate) number: u32,
    /// Absolute path of the file.
    pub(crate) path: PathBuf,
    /// How the file is opened.
    pub(crate) access: DescriptorAccess,
}

/// Fully resolved request to start one program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpawnRequest {
    /// Resolved program file.
    pub(crate) program: PathBuf,
    /// Arguments, without the program name.
    pub(crate) args: Vec<OsString>,
    /// How the program is started.
    pub(crate) launcher: Launcher,
    /// Exact command line for `CreateProcessW` when the arguments were quoted
    /// for the command interpreter; `None` lets process control quote `args`.
    pub(crate) raw_command_line: Option<OsString>,
    /// Working directory.
    pub(crate) cwd: PathBuf,
    /// Complete environment of the child; shared by the requests of the
    /// batches of one run, so that memory does not grow with their number.
    pub(crate) env: Arc<[(OsString, OsString)]>,
    /// Standard input.
    pub(crate) stdin: StdinSource,
    /// Standard error is written to the standard output stream.
    pub(crate) merge_stderr: bool,
    /// Limits of the process tree.
    pub(crate) limits: ProcessLimits,
    /// Terminal of the program.
    pub(crate) terminal: TerminalUse,
    /// Answers to the prompts of a program on a captured terminal.
    pub(crate) answers: Vec<Answer>,
    /// Files the program receives as descriptors above 2.
    pub(crate) descriptors: Vec<ExtraDescriptor>,
}

impl SpawnRequest {
    /// Command line of the program as the table of terminal jobs shows it.
    pub(crate) fn title(&self) -> String {
        std::iter::once(self.program.as_os_str())
            .chain(self.args.iter().map(OsString::as_os_str))
            .map(|part| part.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Processor and memory use of a process tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ResourceUsage {
    /// User and system processor time.
    pub(crate) cpu_time: Duration,
    /// Peak resident memory, in bytes.
    pub(crate) max_rss: u64,
}

/// How a started program ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcessEnd {
    /// Exit code; `None` when ended by a signal or stopped.
    pub(crate) exit_code: Option<i32>,
    /// Signal that ended the program.
    pub(crate) signal: Option<Signal>,
    /// Number of that signal.
    pub(crate) signal_number: Option<i32>,
    /// Reason the console ended the program, when it did.
    pub(crate) killed_by: Option<KilledBy>,
    /// Resource limit that ended the program.
    pub(crate) limit_hit: Option<LimitHit>,
    /// Time the program ended.
    pub(crate) finished: WallTime,
    /// Resource use of the whole tree.
    pub(crate) usage: ResourceUsage,
    /// Time spent suspended.
    pub(crate) suspended_total: Duration,
    /// The program closed its standard input before all given input was
    /// written.
    pub(crate) stdin_closed_early: bool,
    /// Prompt of a program on a captured terminal that no answer matched; the
    /// console ended the program when it waited for the input.
    pub(crate) prompt: Option<String>,
}

/// Receiver of the output of a started program.
pub(crate) trait OutputSink: Send + Sync {
    /// Appends bytes read from one stream.
    fn write(&self, stream: OutputStream, bytes: &[u8]) -> Result<()>;

    /// Marks the end of one stream.
    fn finish(&self, stream: OutputStream) -> Result<()>;

    /// Monotonic time of the last byte received; `None` before any output.
    /// Process control compares the value only with the previous one, so
    /// the clock of the sink does not have to be the clock of the caller.
    fn last_activity(&self) -> Option<Duration>;

    /// Whether the receiver of the output ended before the program did, so
    /// that a failed [`OutputSink::write`] is the end of a pipe and not an
    /// error: process control then stops reading and closes the stream, and
    /// the program is cut off from its output like a program whose pipe has
    /// no reader.
    fn consumer_gone(&self) -> bool {
        false
    }
}

/// Started program and its process tree.
pub(crate) trait RunningProcess: Send {
    /// Process identifier of the program.
    fn pid(&self) -> u32;

    /// Time the program was started.
    fn started(&self) -> WallTime;

    /// Waits up to `timeout` (`None`: until the end) while enforcing the
    /// limits; returns `None` when the program still runs.
    fn wait(&mut self, timeout: Option<Duration>) -> Result<Option<ProcessEnd>>;

    /// Requests termination, then stops the whole tree after `grace`.
    fn stop(&mut self, signal: Signal, grace: Duration) -> Result<ProcessEnd>;

    /// Sends `signal` to the whole tree and leaves the program running. The
    /// default fails: only the trees of the operating system can be signalled.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNSUPPORTED` by default, with `E_PERMISSION` or `E_IO`
    /// when the system refuses the signal.
    fn send_signal(&mut self, signal: SignalSpec) -> Result<()> {
        Err(Error::new(
            ErrorCode::Unsupported,
            format!("this process cannot be sent the signal {}", signal.name()),
        ))
    }

    /// Changes the scheduling priority and the input and output priority of
    /// the whole tree; `None` keeps the current one. The default fails: only
    /// the trees of the operating system have a priority.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNSUPPORTED` by default, with `E_PERMISSION` when the
    /// account may not give the priority and with `E_OS_ONLY` for an input and
    /// output priority outside Linux.
    fn set_priority(
        &mut self,
        _priority: Option<Priority>,
        _io_priority: Option<IoPriority>,
    ) -> Result<()> {
        Err(Error::new(
            ErrorCode::Unsupported,
            "the priority of this process cannot be changed",
        ))
    }

    /// Suspends the whole tree.
    fn suspend(&mut self) -> Result<()>;

    /// Resumes the whole tree.
    fn resume(&mut self) -> Result<()>;

    /// A change of the stop state of a program on a terminal that no command
    /// of the console caused: `Some(true)` when the program stopped itself
    /// (Ctrl-Z), `Some(false)` when it continues. `None` when nothing changed
    /// or the program has no terminal of the user.
    fn terminal_stop(&mut self) -> Option<bool> {
        None
    }
}

/// Starts programs.
pub(crate) trait ProcessControl: Send + Sync {
    /// Starts the program in its own process group or job object and feeds
    /// its output to `sink` until both streams end.
    fn spawn(
        &self,
        request: SpawnRequest,
        sink: Arc<dyn OutputSink>,
        cancel: CancelToken,
    ) -> Result<Box<dyn RunningProcess>>;
}

/// Output streams selected for a response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ShowMode {
    /// Standard output, with standard error after a failure.
    #[default]
    Auto,
    /// Both streams.
    Both,
    /// Standard output only.
    Stdout,
    /// Standard error only.
    Stderr,
    /// Error lines with their context.
    Errors,
    /// Summary lines and the end of the output.
    Summary,
    /// Nothing.
    None,
}

/// Collapsing of consecutive output lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DedupeMode {
    /// Lines pass unchanged.
    #[default]
    Off,
    /// Consecutive lines that are identical character for character are
    /// collapsed.
    Identical,
    /// Consecutive lines that differ only in numbers are collapsed too; the
    /// first and the last line of a group are kept.
    Numbers,
}

impl DedupeMode {
    /// The mode a word of the parameter `dedupe` names.
    pub(crate) fn from_word(word: &str) -> Option<Self> {
        match word {
            "off" => Some(Self::Off),
            "identical" => Some(Self::Identical),
            "numbers" => Some(Self::Numbers),
            _ => None,
        }
    }

    /// The mode a boolean value of the parameter `dedupe` stands for: `true`
    /// is `identical`, `false` is `off`.
    pub(crate) fn from_flag(flag: bool) -> Self {
        if flag { Self::Identical } else { Self::Off }
    }

    /// The word of the mode.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Identical => "identical",
            Self::Numbers => "numbers",
        }
    }
}

/// Number of first or last lines that stands for "every line": the record of
/// a run keeps the whole output, and only the budget of the response limits
/// its text.
pub(crate) const UNLIMITED_LINES: u32 = u32::MAX;

/// The number of lines that a key `output.head` or `output.tail` stands for:
/// `0` in the configuration is no limit of lines.
pub(crate) const fn line_limit(configured: u32) -> u32 {
    if configured == 0 {
        UNLIMITED_LINES
    } else {
        configured
    }
}

/// What part of the captured output a response contains.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct OutputView {
    /// Selected streams.
    pub(crate) show: ShowMode,
    /// First lines kept.
    pub(crate) head: Option<u32>,
    /// Last lines kept.
    pub(crate) tail: Option<u32>,
    /// Regular expression selecting lines.
    pub(crate) filter: Option<String>,
    /// Lines of context around selected lines.
    pub(crate) context: u32,
    /// Collapsing of repeated consecutive lines.
    pub(crate) dedupe: DedupeMode,
    /// Bytes of text one response may hold in all streams together; `0` is
    /// no limit.
    pub(crate) max_bytes: u32,
    /// `show: auto` returns the last lines only after a success; set when
    /// the call gave neither `head`, `tail` nor `filter`.
    pub(crate) compact: bool,
    /// No output after exit code 0.
    pub(crate) quiet_on_success: bool,
    /// Patterns whose last matches form the summary lines.
    pub(crate) summary: Vec<String>,
    /// Pattern of progress lines.
    pub(crate) progress: Option<String>,
    /// Requested encoding; `None` detects it.
    pub(crate) encoding: Option<String>,
}

/// Output prepared for a response.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RenderedOutput {
    /// Shown standard output.
    pub(crate) stdout: String,
    /// Shown standard error.
    pub(crate) stderr: String,
    /// Bytes written to standard output.
    pub(crate) stdout_bytes: u64,
    /// Bytes written to standard error.
    pub(crate) stderr_bytes: u64,
    /// Raw bytes of standard output (or of the merged output) that an
    /// incremental read covered, from its start cursor to its output cursor.
    pub(crate) stdout_read: u64,
    /// Raw bytes of standard error that an incremental read covered.
    pub(crate) stderr_read: u64,
    /// Lines written to standard output.
    pub(crate) stdout_lines: u64,
    /// Lines written to standard error.
    pub(crate) stderr_lines: u64,
    /// Encoding used to decode the output.
    pub(crate) decoded_as: String,
    /// What part of each stream is shown.
    pub(crate) shown: ExecShown,
    /// Last matches of the summary patterns.
    pub(crate) summary_lines: Vec<String>,
    /// Last progress line.
    pub(crate) progress: Option<Progress>,
    /// Combined output file, when the streams are merged.
    pub(crate) output_file: Option<PathBuf>,
    /// Standard output file.
    pub(crate) stdout_file: Option<PathBuf>,
    /// Standard error file.
    pub(crate) stderr_file: Option<PathBuf>,
    /// Cursor after the last complete line.
    pub(crate) output_cursor: Option<String>,
    /// SHA-256 of the whole output, hexadecimal.
    pub(crate) output_sha256: Option<String>,
    /// Notes about the output.
    pub(crate) notes: Vec<NotableEntry>,
    /// Errors and warnings of a recognised tool.
    pub(crate) diagnostics: Option<ExecDiagnostics>,
    /// Lines of the output file that the response leaves out or cuts.
    pub(crate) continuation: Option<LinesContinuation>,
}

/// Lines of an output file that a response leaves out or cuts; the source of
/// the continuation of a run.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LinesContinuation {
    /// Output file.
    pub(crate) path: PathBuf,
    /// First line of the file left out, from 1; with `last_line` the range
    /// between the head and the tail of the response.
    pub(crate) first_line: u64,
    /// Last line of the file left out; one less than `first_line` when no
    /// line is left out.
    pub(crate) last_line: u64,
    /// Lines of the file the response shows.
    pub(crate) shown: u64,
    /// Lines of the file that the response cut, by line number.
    pub(crate) cut: Vec<u64>,
    /// The same for the other streams of the run, read after this one.
    #[serde(default)]
    pub(crate) more: Vec<LinesContinuation>,
}

/// Captured output of one run, kept in spool files.
pub(crate) trait OutputStore: OutputSink {
    /// Output of the finished or running program for a response.
    fn render(&self, view: &OutputView, exit_code: Option<i32>) -> Result<RenderedOutput>;

    /// Complete lines written after `cursor` (`None`: from the start).
    fn read_since(&self, cursor: Option<&str>, view: &OutputView) -> Result<RenderedOutput>;
}

/// Creates and reopens spool files.
pub(crate) trait SpoolFactory: Send + Sync {
    /// Creates the spool of a new run named `id`.
    fn create(&self, ctx: &ExecCtx, id: &str, merge_stderr: bool) -> Result<Arc<dyn OutputStore>>;

    /// Opens the spool of an earlier run.
    fn open(&self, ctx: &ExecCtx, id: &str) -> Result<Arc<dyn OutputStore>>;

    /// Removes the spool of a run.
    fn remove(&self, ctx: &ExecCtx, id: &str) -> Result<()>;
}

/// Requested change detection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TrackMode {
    /// Scan, accelerated by file system events where available.
    #[default]
    Auto,
    /// Scan before and after.
    Scan,
    /// File system events, verified by scanning the touched paths.
    Events,
    /// No detection.
    None,
}

/// Scope of change detection for one run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct TrackSpec {
    /// Detection mode.
    pub(crate) mode: TrackMode,
    /// Watched directories.
    pub(crate) watch: Vec<PathBuf>,
    /// Ignored names within the watched directories.
    pub(crate) ignore: Vec<String>,
    /// Paths whose previous content is kept regardless of the limits.
    pub(crate) preserve: Vec<PathBuf>,
    /// The program changes exactly these files; their previous content is
    /// kept before the start.
    pub(crate) exact: Option<Vec<PathBuf>>,
    /// Keep previous content within the configured limits.
    pub(crate) preimage: bool,
    /// Compare content hashes, not only size and modification time.
    pub(crate) scan_hash: bool,
    /// Time limit of the whole run; the scans before and after the program
    /// end with it. `None` does not limit them.
    pub(crate) timeout: Option<Duration>,
}

/// What the change tracker found after a run.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct TrackOutcome {
    /// Changed files.
    pub(crate) changes: Vec<Change>,
    /// Mechanism used.
    pub(crate) tracking: Tracking,
    /// Watched directories.
    pub(crate) watch: Vec<PathBuf>,
    /// Previous content kept before the run.
    pub(crate) preimage: Preimage,
    /// Files with kept previous content.
    pub(crate) preimage_entries: u64,
    /// Bytes of kept previous content.
    pub(crate) preimage_bytes: u64,
    /// Notes about the detection.
    pub(crate) notes: Vec<NotableEntry>,
    /// The watched directory is shared with other processes, or other
    /// sessions changed files in it while the program ran.
    pub(crate) shared: bool,
    /// Changes left out because the log holds them as operations of
    /// other sessions made while the program ran.
    pub(crate) other_sessions: u64,
}

/// State captured before a run.
pub(crate) trait PreparedScan: Send {
    /// The watched directories whose changes the run records with their
    /// previous content, passed to the program in `NURT_RUN_WATCH`; empty by
    /// default.
    fn kept_watch(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Compares with the state after the run and records the changes in the
    /// transaction.
    fn finish(self: Box<Self>, ctx: &ExecCtx, tx: &mut dyn MutationTx) -> Result<TrackOutcome>;
}

/// Detects file changes made by programs.
pub(crate) trait ChangeTracker: Send + Sync {
    /// Captures the watched scope and keeps previous content before a run.
    fn prepare(
        &self,
        ctx: &ExecCtx,
        spec: &TrackSpec,
        tx: &mut dyn MutationTx,
    ) -> Result<Box<dyn PreparedScan>>;
}

/// Kind of the command that started a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RunKind {
    /// `run`.
    #[default]
    Run,
    /// `retry`.
    Retry,
    /// `test.run`, `test.failed`.
    Test,
    /// `analyze.check`, `analyze.format`.
    Analyze,
}

/// One run as requested by a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunRequest {
    /// Command as written, program first.
    pub(crate) command: Vec<String>,
    /// Program found in the search path, as reported; for a batch file the
    /// script, while `spawn.program` is the command interpreter.
    pub(crate) program: PathBuf,
    /// Names of the variables set by the command.
    pub(crate) env_keys: Vec<String>,
    /// Start request.
    pub(crate) spawn: SpawnRequest,
    /// Change detection.
    pub(crate) track: TrackSpec,
    /// Response view of the output.
    pub(crate) view: OutputView,
    /// Kind of the command.
    pub(crate) kind: RunKind,
    /// Label of the job.
    pub(crate) label: Option<String>,
    /// Description of the job.
    pub(crate) description: Option<String>,
    /// Session that started the run.
    pub(crate) session: Option<String>,
    /// Job repeated by this run.
    pub(crate) retry_of: Option<String>,
    /// Matches of the external effect classifier.
    pub(crate) external_effect: Vec<String>,
    /// Data passed to the job finisher of a tool run.
    pub(crate) finish_data: Option<serde_json::Value>,
}

/// Finished run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunResult {
    /// Process identifier.
    pub(crate) pid: u32,
    /// Start time.
    pub(crate) started: WallTime,
    /// How the program ended.
    pub(crate) end: ProcessEnd,
    /// Output for the response.
    pub(crate) output: RenderedOutput,
    /// Detected changes.
    pub(crate) track: TrackOutcome,
    /// Log entry of the changes.
    pub(crate) op: Option<u64>,
    /// Job identifier, when the run was a job.
    pub(crate) job: Option<String>,
}

/// Outcome of waiting for a run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RunWait {
    /// The run ended within the waiting time.
    Finished(Box<RunResult>),
    /// The run continues in the background.
    Background(Box<Job>),
}

/// Executes runs in this process or through the job supervisor.
pub(crate) trait RunHost: Send + Sync {
    /// Starts the run and waits up to `wait` (`None`: until the end).
    fn run(&self, ctx: &ExecCtx, request: RunRequest, wait: Option<Duration>) -> Result<RunWait>;
}

/// Parts used by the run host.
#[derive(Clone)]
pub(crate) struct Components {
    /// Process control.
    pub(crate) control: Arc<dyn ProcessControl>,
    /// Spool files.
    pub(crate) spool: Arc<dyn SpoolFactory>,
    /// Change detection.
    pub(crate) tracker: Arc<dyn ChangeTracker>,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
