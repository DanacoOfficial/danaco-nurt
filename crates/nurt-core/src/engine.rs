// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine
// Responsibility:   The engine: one configured instance serving requests.
// Dependencies:     nurt_catalog, nurt_contracts, nurt_exec, nurt_fs, nurt_help, nurt_lspclient, nurt_plan, nurt_proc, nurt_report, nurt_sys, nurt_testkit, schemars, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The engine: one configured instance serving requests.
//!
//! [`Engine::open`] assembles the configuration, the state directory, the
//! stores of sessions, cursors and candidates and the read cache from an
//! [`EngineConfig`]. [`Engine::run`] handles one request envelope and always
//! returns a response: an invalid request or a failed program is reported in
//! the effect report. [`Engine::start`] runs a request on its own thread and
//! delivers its events; the returned [`ExecHandle`] waits for or cancels it.
//!
//! A request passes these steps: envelope rules and defaults, session,
//! language front end (correction and binding, or `accept` of a candidate),
//! planning against the command registry, execution by the executor of
//! `nurt-exec`, report assembly, rendering and paging. A request with
//! `cursor` reads a kept page and runs nothing. The reports of executed
//! programs and of programs that fail before execution are assembled by the
//! report rules, and every response carries the rendered result for the
//! requested format. Executing a program needs a file system in the
//! [`EngineConfig`]; without it the request fails with `E_UNSUPPORTED`. A
//! program with effects also needs a log, and fails at its apply step
//! without one; a program that only reads runs without a log.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nurt_catalog::{CatalogQuery, Registry};
use nurt_contracts::ast::{AST_VERSION, AstDocument};
use nurt_contracts::bound::{
    BOUND_VERSION, BoundDocument, BoundExpr, BoundHead, BoundPipeline, BoundStatement,
};
use nurt_contracts::config::{CONFIG_FORMAT, Config, DurationSetting, Language as ConfigLanguage};
use nurt_contracts::env::{Clock, Host, Os, WallTime};
use nurt_contracts::envelope::{
    DEFAULT_TIMEOUT, ENVELOPE_VERSION, Language, Request, RequestInput, RequestOptions, Response,
    Verbosity,
};
use nurt_contracts::error::{Error, ErrorCode, USAGE_DETAIL};
use nurt_contracts::fs::{AbsPath, Fs, RegistryAccess};
use nurt_contracts::kinds::{EffectKind, SyntaxVariant};
use nurt_contracts::log::{HistoryQuery, LogStore, OperationRecord, VolumeSpace};
use nurt_contracts::report::{
    ChangeAction, Notable, NotableEntry, REPORT_VERSION, RecordsPage, Report, ReportPart,
    ReportStatus, Timing,
};
use nurt_contracts::schema;
use nurt_contracts::services::Services;
use nurt_contracts::stage::{
    CancelReason, CancelToken, EventSink, ExecCtx, ExecStep, Extensions, Limits, StageImpl,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_exec::{ExecEnv, Executor, OperationOutcome, Outcome, ResultData, TraceEntry};
#[cfg(feature = "code")]
use nurt_lspclient::provider::LspProvider;
use nurt_plan::{CheckSummary, Plan, PlanOptions};
use nurt_report::assemble::{ReportBuilder, ReportContext, ScopeDirectory, TargetChange};
use nurt_report::rules::PathContext;
use nurt_report::{RenderOptions, respond};
pub use nurt_space::probe::{SkipReason, SkippedVolume, VolumeProbe};
use nurt_sys::registry::RegistryProvider;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::candidates::CandidateStore;
use crate::config::{ConfigLoader, ConfigSources, LoadedConfig};
use crate::continuation::{
    AskedLimit, ContinuationStore, NotKept, Registration, SessionKey, split_text, whole_limit,
};
use crate::cursor::{CursorStore, ProgramRef};
use crate::elevated::Early;
use crate::elevation::{Mark, Setup};
use crate::error::{EngineError, envelope_error, unavailable};
use crate::events::{EventListener, Sequencer};
#[cfg(feature = "extensions")]
use crate::extensions;
use crate::frontend::{Compiled, Corrected, Frontend, UnavailableFrontend};
use crate::inverse::InverseLog;
use crate::readcache::ReadCache;
use crate::registry::{ProcessComponents, registry_with};
use crate::session::{SessionId, Sessions};
use crate::state::{StateArea, StateDir, write_atomic};
use crate::system::{SystemClock, SystemHost};
use nurt_contracts::continuation::{
    Continuation, ContinuationRequest, ContinuationSink, ContinuationSource, ContinuationUnit,
    CutLine, EvalRunner, MoreRead, ResumeOverride, ResumeRunner, ResumedPart,
};

/// Report kind of a request that fails the envelope rules before any program
/// is known.
const REQUEST_KIND: &str = "request";
/// Report kind of a failed request whose program is not known.
const PROGRAM_KIND: &str = "program";
/// Report kind of a failed page request.
const PAGE_KIND: &str = "page";
/// Report kind of a failed `accept` request.
const ACCEPT_KIND: &str = "accept";
/// File of the correction candidates in the state directory.
const CANDIDATES_FILE: &str = "candidates.json";
/// Name of the threads started by [`Engine::start`].
const EXEC_THREAD_NAME: &str = "nurt-exec";
/// Cargo feature compiled into this build, listed by [`Engine::info`].
const FIXTURES_FEATURE: &str = "testkit";
/// Characters of a line that `output.first_chars` is divided by to give the
/// number of lines in a part of the output of a program.
const LINE_CHARS: u64 = 100;
/// Codes of the errors about the form of the call of one command. An error
/// of such a code that names the command as its help topic is given with the
/// signature of the command.
const CALL_FORM_CODES: [ErrorCode; 7] = [
    ErrorCode::UnknownParam,
    ErrorCode::UnknownValue,
    ErrorCode::MissingParam,
    ErrorCode::ParamConflict,
    ErrorCode::Type,
    ErrorCode::Arity,
    ErrorCode::InvalidValue,
];

/// Everything an engine is built from.
///
/// The clock and the host are always given; the file system, the log,
/// the language front end and the services of other command groups are
/// optional. Without a front end every program fails with `E_UNSUPPORTED`;
/// without a file system a program fails the same way when it is executed.
/// Without a log programs that only read still run, programs with effects
/// fail at their apply step, and `history` and `space` fail with
/// `E_UNSUPPORTED`.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use nurt_core::config::ConfigSources;
/// use nurt_core::{Engine, EngineConfig};
/// use nurt_testkit::clock::VirtualClock;
/// use nurt_testkit::host::TestHost;
///
/// let config = EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
///     .with_sources(ConfigSources::isolated())
///     .without_state_dir();
/// let engine = Engine::open(config).unwrap();
/// assert_eq!(engine.config().nurt_log.max_ops.to_string(), "30");
/// ```
pub struct EngineConfig {
    clock: Arc<dyn Clock>,
    host: Arc<dyn Host>,
    fs: Option<Arc<dyn Fs>>,
    log: Option<Arc<dyn LogStore>>,
    system_log: bool,
    account: Option<crate::elevation::AccountLog>,
    process_components: bool,
    system_services: bool,
    registry: Option<Arc<RegistryProvider>>,
    frontend: Arc<dyn Frontend>,
    services: Services,
    stages: Vec<Arc<dyn StageImpl>>,
    sources: ConfigSources,
    session: Option<String>,
    state_dir: Option<PathBuf>,
    use_state_dir: bool,
    elevation: Setup,
    volumes: Option<Arc<nurt_space::probe::VolumeProbe>>,
    supervision: Option<nurt_proc::Supervision>,
}

impl fmt::Debug for EngineConfig {
    /// Writes the debug description of the configuration.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EngineConfig")
            .field("sources", &self.sources)
            .field("session", &self.session)
            .field("state_dir", &self.state_dir)
            .field("services", &self.services)
            .field("stages", &self.stages.len())
            .finish_non_exhaustive()
    }
}

impl EngineConfig {
    /// Configuration with the given clock and host, the platform
    /// configuration sources and no optional component.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, host: Arc<dyn Host>) -> Self {
        Self {
            clock,
            host,
            fs: None,
            log: None,
            system_log: false,
            account: None,
            process_components: false,
            system_services: false,
            registry: None,
            frontend: Arc::new(UnavailableFrontend),
            services: Services::new(),
            stages: Vec::new(),
            sources: ConfigSources::new(),
            session: None,
            state_dir: None,
            use_state_dir: true,
            elevation: Setup::default(),
            volumes: None,
            supervision: None,
        }
    }

    /// Probe of the volumes recorded for the log, for a log given
    /// with [`with_log`](Self::with_log): a program that changes a
    /// path on a volume the probe skipped fails with `volume_unavailable`
    /// instead of waiting for the volume. The log of the process builds
    /// its own probe.
    #[must_use]
    pub fn with_volume_probe(mut self, probe: Arc<nurt_space::probe::VolumeProbe>) -> Self {
        self.volumes = Some(probe);
        self
    }

    /// How runs that continue in the background are supervised. A process
    /// that ends with its command, such as the command line, registers
    /// [`nurt_proc::Supervision::Detached`]; without a registration the
    /// threads of the process supervise the runs, which suits a process that
    /// outlives its commands.
    #[must_use]
    pub fn with_supervision(mut self, supervision: nurt_proc::Supervision) -> Self {
        self.supervision = Some(supervision);
        self
    }

    /// Configuration for the running process: the system clock and host
    /// ([`SystemClock`], [`SystemHost`]), the platform configuration sources
    /// and no optional component.
    ///
    /// The language front end, the services, the file system and the log
    /// are added with the `with_*` methods; see [`Engine::open_system`].
    #[must_use]
    pub fn system() -> Self {
        Self::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
            .with_fs(nurt_fs::system_fs())
            .with_system_log()
            .with_process_components()
            .with_system_services()
    }

    /// The engine registers the services of the command groups of this build
    /// when it opens: documents, source code, the process host, the file
    /// listing, repository queries, the text codec and the file holders. A
    /// service given with [`with_services`](Self::with_services) is kept.
    #[must_use]
    pub fn with_system_services(mut self) -> Self {
        self.system_services = true;
        self
    }

    /// The log of the process is built in the state directory when the
    /// engine opens, unless a log is given with
    /// [`with_log`](Self::with_log) or the engine has no state
    /// directory.
    #[must_use]
    pub fn with_system_log(mut self) -> Self {
        self.system_log = true;
        self
    }

    /// The commands of the extensions installed for the account are added to
    /// the command registry when the engine opens, and the code commands use
    /// language servers for semantic analysis.
    #[must_use]
    pub fn with_process_components(mut self) -> Self {
        self.process_components = true;
        self
    }

    /// Read-only file system given to stages.
    #[must_use]
    pub fn with_fs(mut self, fs: Arc<dyn Fs>) -> Self {
        self.fs = Some(fs);
        self
    }

    /// Log of changes.
    #[must_use]
    pub fn with_log(mut self, log: Arc<dyn LogStore>) -> Self {
        self.log = Some(log);
        self
    }

    /// Registry that `registry:` paths address and that the log changes
    /// and restores, instead of the registry of the system, which Windows
    /// engines use by default. Outside Windows an engine has no registry
    /// unless one is given here, and `registry:` paths fail with
    /// `E_OS_ONLY`.
    #[must_use]
    pub fn with_registry(mut self, registry: Arc<RegistryProvider>) -> Self {
        self.registry = Some(registry);
        self
    }

    /// Language front end.
    #[must_use]
    pub fn with_frontend(mut self, frontend: Arc<dyn Frontend>) -> Self {
        self.frontend = frontend;
        self
    }

    /// Services of other command groups, given to every stage.
    #[must_use]
    pub fn with_services(mut self, services: Services) -> Self {
        self.services = services;
        self
    }

    /// Stage implementation registered with the command catalog in addition
    /// to the implementations compiled into the build. The command named by
    /// its descriptor must be in the catalog, and no other implementation may
    /// accept the same record kinds; otherwise [`Engine::open`] fails.
    #[must_use]
    pub fn with_stage(mut self, stage: Arc<dyn StageImpl>) -> Self {
        self.stages.push(stage);
        self
    }

    /// Sources of the configuration.
    #[must_use]
    pub fn with_sources(mut self, sources: ConfigSources) -> Self {
        self.sources = sources;
        self
    }

    /// Session of requests that do not name one, for example the session
    /// given to `initialize` of the protocol server.
    #[must_use]
    pub fn with_session(mut self, session: impl Into<String>) -> Self {
        self.session = Some(session.into());
        self
    }

    /// State directory, instead of `state.dir` and the platform default.
    #[must_use]
    pub fn with_state_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.state_dir = Some(dir.into());
        self.use_state_dir = true;
        self
    }

    /// The log of an account that this process, running as the
    /// administrator, writes for it: the entries and the copies are created
    /// with the user and the group of the account below its state directory
    /// (Linux), while the targets are changed with the rights of the
    /// process. The engine uses the state directory of the account for
    /// everything else it keeps (output, background jobs, results, the read
    /// cache), so a request runs with the same state as the call that sent
    /// it.
    #[must_use]
    pub fn with_account_log(mut self, account: crate::elevation::AccountLog) -> Self {
        self.account = Some(account);
        self.system_log = true;
        self.use_state_dir = false;
        self.state_dir = None;
        self
    }

    /// Executable that the elevation backends start with the subcommand
    /// `elevated-exec`, instead of the running executable.
    #[must_use]
    pub fn with_elevation_executable(mut self, executable: impl Into<PathBuf>) -> Self {
        self.elevation.executable = Some(executable.into());
        self
    }

    /// Search path of the programs of the elevation backends (`sudo`,
    /// `doas`, `run0`), instead of the path of the process.
    #[must_use]
    pub fn with_elevation_search_path(mut self, path: impl Into<std::ffi::OsString>) -> Self {
        self.elevation.search_path = Some(path.into());
        self
    }

    /// States whether the process has the identity of the administrator,
    /// instead of asking the operating system.
    #[must_use]
    pub fn with_administrator(mut self, administrator: bool) -> Self {
        self.elevation.administrator = Some(administrator);
        self
    }

    /// No state directory: cursors and candidates are kept in memory only.
    #[must_use]
    pub fn without_state_dir(mut self) -> Self {
        self.state_dir = None;
        self.use_state_dir = false;
        self
    }
}

/// Result of [`Engine::check`]: the bound program and what running it would
/// touch, without running it.
///
/// In JSON the members of the summary (`nurt-check/1`) and the member
/// `bound` form one object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckReport {
    /// The bound program.
    pub bound: BoundDocument,
    /// Hash of the syntax tree the program was bound from, as
    /// `sha256:<hex>`; absent when the tree is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ast_hash: Option<String>,
    /// Class of the effect and reversibility, paths, network endpoints,
    /// external programs, waits, command groups and the corrections applied
    /// to the program text.
    #[serde(flatten)]
    pub summary: CheckSummary,
}

/// Versions of the formats spoken by the engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Formats {
    /// Syntax tree `nurt-ast/1`.
    pub ast: String,
    /// Bound tree `nurt-bound/1`.
    pub bound: String,
    /// Effect report `nurt-report/1`.
    pub report: String,
    /// Request and response envelope.
    pub envelope: String,
    /// Configuration.
    pub config: String,
}

/// Description of an engine for version negotiation and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EngineInfo {
    /// Version of the engine.
    pub version: String,
    /// Versions of the formats.
    pub formats: Formats,
    /// Optional features compiled into this build.
    pub features: Vec<String>,
    /// Operating system of the host.
    pub os: Os,
    /// Processor architecture of the host.
    pub architecture: String,
    /// Services of other command groups that are available.
    pub services: Vec<String>,
    /// State directory, when the engine has one.
    pub state_dir: Option<String>,
}

#[derive(Debug, Default)]
struct Completion {
    response: Mutex<Option<Response>>,
    ready: Condvar,
}

impl Completion {
    /// Stores the response of the request.
    fn complete(&self, response: Response) {
        *self.response.lock().unwrap_or_else(PoisonError::into_inner) = Some(response);
        self.ready.notify_all();
    }
}

/// Handle of a request started with [`Engine::start`].
#[derive(Debug, Clone)]
pub struct ExecHandle {
    request_id: String,
    cancel: CancelToken,
    completion: Arc<Completion>,
}

impl ExecHandle {
    /// Identifier of the request, as carried by its events.
    #[must_use]
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// Requests cancellation; the response then reports `E_CANCELLED`.
    /// Cancelling a finished or already cancelled request has no effect.
    pub fn cancel(&self) {
        self.cancel.cancel(CancelReason::Requested);
    }

    /// Whether the response is available.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.completion
            .response
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Waits for the response, at most `timeout` (`None`: without limit);
    /// returns `None` when the request has not finished in time.
    #[must_use]
    pub fn wait(&self, timeout: Option<Duration>) -> Option<Response> {
        let guard = self
            .completion
            .response
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let guard = match timeout {
            None => self
                .completion
                .ready
                .wait_while(guard, |response| response.is_none())
                .unwrap_or_else(PoisonError::into_inner),
            Some(timeout) => {
                self.completion
                    .ready
                    .wait_timeout_while(guard, timeout, |response| response.is_none())
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
        };
        guard.clone()
    }
}

pub(crate) struct Inner {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) host: Arc<dyn Host>,
    pub(crate) fs: Option<Arc<dyn Fs>>,
    pub(crate) log: Option<Arc<dyn LogStore>>,
    /// Error of the start of the log of the process, when it failed.
    pub(crate) log_problem: Option<Error>,
    /// Probe of the volumes recorded for the log: names the volumes the
    /// session skips because they did not answer.
    pub(crate) volumes: Option<Arc<nurt_space::probe::VolumeProbe>>,
    pub(crate) registry_access: Option<Arc<dyn RegistryAccess>>,
    pub(crate) supervision: Option<Arc<nurt_proc::Supervision>>,
    pub(crate) frontend: Arc<dyn Frontend>,
    pub(crate) services: Arc<Services>,
    pub(crate) registry: Arc<Registry>,
    pub(crate) catalog_rev: String,
    pub(crate) loader: ConfigLoader,
    pub(crate) default_config: Arc<LoadedConfig>,
    pub(crate) projects: Mutex<HashMap<Option<PathBuf>, CachedConfig>>,
    pub(crate) state: Option<StateDir>,
    pub(crate) sessions: Sessions,
    pub(crate) candidates: CandidateStore,
    pub(crate) cursors: CursorStore,
    pub(crate) read_cache: Arc<ReadCache>,
    pub(crate) default_session: Option<SessionId>,
    pub(crate) continuations: Arc<ContinuationStore>,
    pub(crate) console: Mutex<Option<String>>,
    /// Sessions whose report already carried the note `deprecated_shell`; the
    /// note is given once for each session.
    pub(crate) shell_noticed: Mutex<BTreeSet<Option<String>>>,
    /// Notes `detection_scope` of the severity `notice` that a session already
    /// received, by session and detail; a repeated one is given as `info`.
    pub(crate) scope_noticed: Mutex<BTreeSet<(Option<String>, String)>>,
    /// Notes of the configuration (an ignored or unknown key) already given
    /// to a session, by session and detail.
    pub(crate) config_noticed: Mutex<BTreeSet<(Option<String>, String)>>,
    /// Results of the calls and jobs that ended in the background, kept for
    /// the next answer of their session.
    pub(crate) background: background::Background,
    pub(crate) requests: AtomicU64,
    pub(crate) results: AtomicU64,
    pub(crate) elevation: Setup,
    pub(crate) inverses: Option<InverseLog>,
    /// Account whose log and state directory this process writes with the
    /// rights of the administrator.
    pub(crate) account: Option<crate::elevation::AccountLog>,
}

/// The registry of the system on Windows; elsewhere there is none.
#[cfg(windows)]
fn system_registry() -> Option<Arc<RegistryProvider>> {
    Some(Arc::new(RegistryProvider::system()))
}

/// The registry of the system on Windows; elsewhere there is none.
#[cfg(not(windows))]
fn system_registry() -> Option<Arc<RegistryProvider>> {
    None
}

/// Configuration of one project with the state of its file at load time.
pub(crate) struct CachedConfig {
    stamp: Option<FileStamp>,
    loaded: Arc<LoadedConfig>,
}

/// Modification time and size of a project file; a change of either reloads
/// the configuration of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: Option<std::time::SystemTime>,
    len: u64,
}

impl FileStamp {
    /// Reads the state of the file, if it exists.
    fn of(file: Option<&std::path::Path>) -> Option<Self> {
        let metadata = std::fs::metadata(file?).ok()?;
        Some(Self {
            modified: metadata.modified().ok(),
            len: metadata.len(),
        })
    }
}

/// Request after the envelope rules, with every option set.
#[derive(Clone)]
pub(crate) struct Prepared {
    pub(crate) config: Arc<LoadedConfig>,
    pub(crate) options: RequestOptions,
    /// Whether the request itself gave `max_chars`, the length of text that
    /// the caller wants, rather than the default applying.
    pub(crate) asked_max_chars: bool,
    /// Whether the request itself gave `limit`, the largest number of lines
    /// of a text that the caller wants, rather than the default applying.
    pub(crate) asked_limit: bool,
    /// Whether the request itself gave `save_to`: the caller then has the
    /// full result in the file and the text is never cut into parts.
    pub(crate) asked_save_to: bool,
    pub(crate) session: Option<SessionId>,
    /// Text of the program of the request, for the facts of the session.
    pub(crate) asked_program: Option<String>,
    /// The program that a sentence or the facts of the session gave, when the
    /// report cannot name it in `ran` because no correction was applied: the
    /// text of the result names it instead.
    pub(crate) shown_program: Option<String>,
    pub(crate) timeout: Duration,
    pub(crate) elevation: Option<Mark>,
    /// Values given for the parameters of a script.
    pub(crate) params: Option<serde_json::Map<String, serde_json::Value>>,
    /// Recipes that the call ran, outermost first; empty for a program that
    /// is not a call of `recipe` with `action: run`.
    pub(crate) recipes: Vec<crate::recipe::expand::Used>,
}

/// The engine of Danaco Nurt.
///
/// Cloning is cheap and clones share all state. The engine is `Send` and
/// `Sync`; requests may run on many threads at the same time.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use nurt_contracts::envelope::Request;
/// use nurt_contracts::error::ErrorCode;
/// use nurt_core::config::ConfigSources;
/// use nurt_core::{Engine, EngineConfig};
/// use nurt_testkit::clock::VirtualClock;
/// use nurt_testkit::host::TestHost;
///
/// let engine = Engine::open(
///     EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
///         .with_sources(ConfigSources::isolated())
///         .without_state_dir(),
/// )
/// .unwrap();
/// let response = engine.run(&Request::program("find \"/srv\""));
/// let error = response.report.error.as_ref().unwrap();
/// assert_eq!(error.code, ErrorCode::Unsupported);
/// assert!(response.validate().is_ok());
/// ```
#[derive(Clone)]
pub struct Engine {
    pub(crate) inner: Arc<Inner>,
}

impl fmt::Debug for Engine {
    /// Writes the debug description of the engine.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("state", &self.inner.state)
            .field("services", &self.inner.services)
            .finish_non_exhaustive()
    }
}

/// The components that run as processes: the extensions that the configuration
/// locates and the semantic provider; none when the engine does not run them.
fn process_components(
    config: &EngineConfig,
    loaded: &LoadedConfig,
) -> Result<ProcessComponents, EngineError> {
    if !config.process_components {
        return Ok(ProcessComponents::default());
    }
    #[cfg(not(any(feature = "code", feature = "extensions")))]
    let _ = loaded;
    Ok(ProcessComponents {
        #[cfg(feature = "extensions")]
        extensions: extensions::locations(config.host.as_ref(), &loaded.config().ext)
            .map_err(|error| EngineError::registry(&error))?,
        #[cfg(feature = "code")]
        semantic: Some(Arc::new(LspProvider::new(
            nurt_proc::process_host(),
            Arc::clone(&config.clock),
            &loaded.config().code,
        ))),
    })
}

/// Adds the finishers of the background jobs of the test runner to the
/// environment of the executor; the environment is returned unchanged when the
/// build leaves the group `verify` out.
#[cfg(feature = "verify")]
fn with_job_finishers(env: ExecEnv) -> ExecEnv {
    env.with_extension(Arc::new(nurt_verify::job_finishers()))
}

/// Returns the environment unchanged: the build leaves the group `verify` out.
#[cfg(not(feature = "verify"))]
fn with_job_finishers(env: ExecEnv) -> ExecEnv {
    env
}

/// Adds the finishers of the background jobs of the test runner to the
/// extensions of a request; nothing is added when the build leaves the group
/// `verify` out.
fn insert_job_finishers(extensions: &mut Extensions) {
    #[cfg(feature = "verify")]
    extensions.insert(Arc::new(nurt_verify::job_finishers()));
    #[cfg(not(feature = "verify"))]
    let _ = extensions;
}

/// The root of the state directory: the one the caller gave, else the one of the
/// configuration, else the default of the platform; none when the engine keeps
/// no state.
fn state_root(
    config: &EngineConfig,
    loaded: &LoadedConfig,
    loader: &ConfigLoader,
) -> Option<PathBuf> {
    if !config.use_state_dir {
        return None;
    }
    config
        .state_dir
        .clone()
        .or_else(|| loaded.config().state.dir.clone().map(PathBuf::from))
        .or_else(|| loader.default_state_dir().map(PathBuf::from))
}

impl Engine {
    /// Opens an engine of the running process: system clock and host, the
    /// platform configuration sources, the given language front end and the
    /// given services.
    ///
    /// This is the assembly point of an executable; the front end and the
    /// services come from the crates of the language and of the commands.
    ///
    /// # Errors
    ///
    /// Same as [`Engine::open`].
    pub fn open_system(
        frontend: Arc<dyn Frontend>,
        services: Services,
    ) -> Result<Self, EngineError> {
        Self::open(
            EngineConfig::system()
                .with_frontend(frontend)
                .with_services(services),
        )
    }

    /// Opens an engine.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] when the configuration is invalid, the
    /// session identifier is invalid, the state directory cannot be created
    /// or the command registry of the build cannot be assembled.
    pub fn open(config: EngineConfig) -> Result<Self, EngineError> {
        let loader = ConfigLoader::new(&config.sources, config.host.as_ref())?;
        let project = loader.project_for(None);
        let loaded = Arc::new(loader.load(project.as_deref())?);
        let components = process_components(&config, &loaded)?;
        let registry = registry_with(&config.stages, components)
            .map(Arc::new)
            .map_err(|error| EngineError::registry(&error))?;
        let catalog_rev = registry
            .catalog_rev()
            .map_err(|error| EngineError::registry(&error))?;
        let root = state_root(&config, &loaded, &loader);
        let state = match &config.account {
            Some(account) => Some(StateDir::open_for_account(account)?),
            None => root.map(StateDir::open).transpose()?,
        };
        let windows_registry = config.registry.or_else(system_registry);
        let mut log_problem = None;
        let mut volumes = config.volumes;
        let log = match config.log {
            Some(log) => Some(log),
            None if config.system_log => {
                let root = config
                    .account
                    .as_ref()
                    .map(|account| account.state_dir.clone())
                    .or_else(|| state.as_ref().map(|state| state.root().to_path_buf()));
                match root {
                    Some(root) => {
                        let opened = crate::log_setup::open_log(
                            loader.layers(),
                            &loaded,
                            false,
                            Arc::clone(&config.clock),
                            &root,
                            windows_registry.clone(),
                            config.account.as_ref(),
                        )?;
                        log_problem = opened.problem;
                        volumes = Some(opened.volumes);
                        Some(opened.log)
                    }
                    None => None,
                }
            }
            None => None,
        };
        let inverses = state
            .as_ref()
            .map(|state| InverseLog::in_state(state.root()));
        if let (Some(log), Some(inverses)) = (&log, &inverses) {
            // `history` lists an entry undone by inverse programs as undone,
            // before its filter of the state.
            log.set_standing(Arc::new(crate::inverse::InverseStanding::new(
                inverses.clone(),
            )));
        }
        let default_session = config
            .session
            .map(SessionId::new)
            .transpose()
            .map_err(|error| EngineError::argument(error.message.clone()))?;
        let settings = loaded.config();
        let cursors = CursorStore::new(
            state.as_ref().map(|state| state.area(StateArea::Results)),
            settings.output.spool_ttl.as_std(),
        );
        cursors.sweep(config.clock.now());
        let continuations = Arc::new(ContinuationStore::new(
            state.as_ref().map(|state| state.area(StateArea::Results)),
        ));
        let mut read_cache = ReadCache::new(Arc::clone(&config.clock));
        if let Some(state) = &state {
            read_cache = read_cache.with_dir(state.area(StateArea::ReadCache));
        }
        let services = if config.system_services {
            crate::system_services::complete(
                config.services,
                config.fs.as_ref(),
                &config.clock,
                &config.host,
                settings,
            )
        } else {
            config.services
        };
        let inner = Inner {
            sessions: Sessions::new(settings.session.ttl.as_std()),
            candidates: CandidateStore::new(
                settings.correction.candidates_ttl.as_std(),
                state
                    .as_ref()
                    .map(|state| state.root().join(CANDIDATES_FILE)),
            ),
            cursors,
            read_cache: Arc::new(read_cache),
            projects: Mutex::new(HashMap::from([(
                project.clone(),
                CachedConfig {
                    stamp: FileStamp::of(project.as_deref()),
                    loaded: Arc::clone(&loaded),
                },
            )])),
            default_config: loaded,
            clock: config.clock,
            host: config.host,
            fs: config.fs,
            log,
            log_problem,
            volumes,
            registry_access: windows_registry.map(|registry| registry as Arc<dyn RegistryAccess>),
            supervision: config.supervision.map(Arc::new),
            frontend: config.frontend,
            services: Arc::new(services),
            registry,
            catalog_rev,
            loader,
            state,
            default_session,
            continuations,
            console: Mutex::new(None),
            shell_noticed: Mutex::new(BTreeSet::new()),
            scope_noticed: Mutex::new(BTreeSet::new()),
            config_noticed: Mutex::new(BTreeSet::new()),
            background: background::Background::default(),
            requests: AtomicU64::new(0),
            results: AtomicU64::new(0),
            inverses,
            elevation: config.elevation,
            account: config.account,
        };
        Ok(Self {
            inner: Arc::new(inner),
        })
    }

    /// Configuration in effect for requests without their own base
    /// directory.
    #[must_use]
    pub fn config(&self) -> &Config {
        self.inner.default_config.config()
    }

    /// The same configuration with the level of every key, the notes and the
    /// effective log limits.
    #[must_use]
    pub fn loaded_config(&self) -> &LoadedConfig {
        &self.inner.default_config
    }

    /// The state directory, when the engine has one.
    #[must_use]
    pub fn state_dir(&self) -> Option<&StateDir> {
        self.inner.state.as_ref()
    }

    /// The volume that holds the state directory, as the file system of the
    /// engine describes it; `None` when the engine has no file system or no
    /// state directory, or when the volume does not answer.
    #[must_use]
    pub fn state_volume(&self) -> Option<nurt_contracts::fs::VolumeInfo> {
        let fs = self.inner.fs.as_ref()?;
        let root = nurt_contracts::fs::AbsPath::new(self.inner.state.as_ref()?.root()).ok()?;
        fs.volume(&root).ok()
    }

    /// The error of the start of the log of the process, when the start
    /// failed: an entry that could not be recovered or a log directory
    /// that could not be read. The engine is open all the same; a change then
    /// runs without preservation and its report names it irreversible, until
    /// a later start of the program recovers the log.
    #[must_use]
    pub fn log_problem(&self) -> Option<&Error> {
        self.inner.log_problem.as_ref()
    }

    /// One concise note about the volumes recorded for the log that did
    /// not answer in time or failed, and are skipped in this session, or
    /// `None` when every recorded volume answered. It is a warning, not an
    /// error: the other volumes work as usual, and the skipped ones are asked
    /// again at the next start.
    #[must_use]
    pub fn volume_note(&self) -> Option<String> {
        self.inner.volumes.as_ref()?.note()
    }

    /// The error for a program that changes the world when a path it names
    /// lies on a volume skipped in this session; `None` otherwise. Only
    /// the paths written in the program are known before it runs.
    fn unavailable_target(&self, compiled: &Compiled, prepared: &Prepared) -> Option<Error> {
        let probe = self.inner.volumes.as_ref()?;
        if probe.skipped().is_empty() {
            return None;
        }
        let plan = self.plan(compiled, prepared).ok()?;
        let summary = nurt_plan::check(
            &plan,
            &self.inner.registry,
            self.inner.host.as_ref(),
            prepared.config.config(),
        )
        .ok()?;
        summary.paths.iter().find_map(|path| {
            let path = nurt_contracts::fs::AbsPath::new(path.as_str()).ok()?;
            probe.check_target(&path).err()
        })
    }

    /// Services of other command groups.
    #[must_use]
    pub fn services(&self) -> &Services {
        &self.inner.services
    }

    /// The read cache shared by all requests.
    #[must_use]
    pub fn read_cache(&self) -> &Arc<ReadCache> {
        &self.inner.read_cache
    }

    /// Sessions of the callers.
    #[must_use]
    pub fn sessions(&self) -> &Sessions {
        &self.inner.sessions
    }

    /// Handles one request and returns its response.
    ///
    /// Every failure, including a request that breaks the envelope rules, is
    /// reported in the effect report of the response.
    #[must_use]
    pub fn run(&self, request: &Request) -> Response {
        self.execute(request, &CancelToken::new(), None)
    }

    /// Handles one request that the caller can cancel with `cancel`, and
    /// returns its response. The command line uses it so that a signal the
    /// process receives cancels the program with the reason of the signal,
    /// which the handlers `on_signal` of the program match.
    #[must_use]
    pub fn run_cancellable(&self, request: &Request, cancel: &CancelToken) -> Response {
        self.execute(request, cancel, None)
    }

    /// Starts a request on its own thread and delivers its events to
    /// `listener`, from `exec.started` to `exec.finished`.
    #[must_use]
    pub fn start(&self, request: &Request, listener: Arc<dyn EventListener>) -> ExecHandle {
        let request_id = self.next_request_id();
        let cancel = CancelToken::new();
        let completion = Arc::new(Completion::default());
        let handle = ExecHandle {
            request_id: request_id.clone(),
            cancel: cancel.clone(),
            completion: Arc::clone(&completion),
        };
        let kind = input_kind(request);
        let sequencer = Arc::new(Sequencer::new(
            listener,
            Arc::clone(&self.inner.clock),
            request_id,
        ));
        let engine = self.clone();
        let owned = request.clone();
        let finished = Arc::clone(&completion);
        let spawned = std::thread::Builder::new()
            .name(EXEC_THREAD_NAME.to_owned())
            .spawn(move || {
                let events: Arc<dyn EventSink> = sequencer.clone();
                let response = engine.execute(&owned, &cancel, Some(events));
                sequencer.close(
                    response.report.status,
                    response.report.error.as_ref().map(Error::code),
                );
                finished.complete(response);
            });
        if let Err(error) = spawned {
            let report = failed_report(
                kind,
                Error::new(
                    ErrorCode::Internal,
                    format!("cannot start the execution thread: {error}"),
                ),
            );
            completion.complete(respond_with(&report, &request.options));
        }
        handle
    }

    /// Binds and plans a request and computes what running it would touch,
    /// without running it.
    ///
    /// # Errors
    ///
    /// Returns the language error of the envelope, the front end, the planner
    /// (for example `E_ONE_EFFECT` with the split program in `next_steps`) or
    /// the static check of a stage; a request with `cursor` is `E_ARG`. An
    /// error about the form of the call of a command carries the signature
    /// of the command.
    pub fn check(&self, request: &Request) -> Result<CheckReport, Error> {
        self.checked(request).map_err(with_usage)
    }

    /// [`Engine::check`] with the error as the stage that found it built it.
    fn checked(&self, request: &Request) -> Result<CheckReport, Error> {
        let prepared = self.prepare(request)?;
        let compiled = match request
            .input()
            .map_err(|error| envelope_error(&error, request, &self.inner.host.info().temp))?
        {
            RequestInput::Program { text, variant } => self.compile(text, variant, &prepared),
            RequestInput::Ast(document) => self.bind(document, &prepared),
            RequestInput::Accept(reference) => self.accept(reference, &prepared),
            _ => Err(Error::new(
                ErrorCode::Arg,
                "check needs `program`, `ast` or `accept`",
            )),
        }?;
        let plan = self.plan(&compiled, &prepared)?;
        let summary = nurt_plan::check(
            &plan,
            &self.inner.registry,
            self.inner.host.as_ref(),
            prepared.config.config(),
        )?;
        Ok(CheckReport {
            bound: compiled.bound,
            ast_hash: compiled.ast_hash,
            summary,
        })
    }

    /// Parses program text without correcting it.
    ///
    /// # Errors
    ///
    /// Returns the lexical or syntax error of the text.
    pub fn parse(&self, text: &str, variant: Option<SyntaxVariant>) -> Result<AstDocument, Error> {
        self.inner.frontend.parse(text, variant, self.config())
    }

    /// Prints a syntax tree as text; without `variant`, in the configured
    /// notation variant.
    ///
    /// # Errors
    ///
    /// Returns the error of the front end for a tree that cannot be printed.
    pub fn print(
        &self,
        ast: &AstDocument,
        variant: Option<SyntaxVariant>,
    ) -> Result<String, Error> {
        self.inner
            .frontend
            .print(ast, variant.unwrap_or(self.config().syntax.variant))
    }

    /// Formats program text written in `from` as canonical text of `to`,
    /// keeping its comments; a missing variant is the configured one.
    ///
    /// # Errors
    ///
    /// Returns the syntax error of the text, or the error of printing it.
    pub fn format(
        &self,
        text: &str,
        from: Option<SyntaxVariant>,
        to: Option<SyntaxVariant>,
    ) -> Result<String, Error> {
        self.inner.frontend.format(text, from, to, self.config())
    }

    /// Parses and corrects program text without running it.
    ///
    /// # Errors
    ///
    /// Returns the syntax error, or `E_AMBIGUOUS` or `E_UNCORRECTABLE` with
    /// candidates.
    pub fn correct(&self, text: &str, variant: Option<SyntaxVariant>) -> Result<Corrected, Error> {
        self.inner.frontend.correct(text, variant, self.config())
    }

    /// Reads a further page of an earlier result; nothing is run.
    #[must_use]
    pub fn page(&self, cursor: &str, options: &RequestOptions) -> Response {
        self.run(&Request::cursor(cursor).with_options(options.clone()))
    }

    /// Description of a command, a group or the language (`core`) as JSON.
    ///
    /// # Errors
    ///
    /// Returns the error of the front end, for example for an unknown
    /// subject.
    pub fn describe(&self, subject: &str, language: Option<Language>) -> Result<Json, Error> {
        let language = language.unwrap_or_else(|| language_of(self.config()));
        self.inner
            .frontend
            .describe(subject, language)
            .map_err(|error| localized(error, language))
    }

    /// Help text of a topic.
    ///
    /// # Errors
    ///
    /// Returns the error of the front end, for example for an unknown topic.
    pub fn help(&self, topic: &str, language: Option<Language>) -> Result<String, Error> {
        let language = language.unwrap_or_else(|| language_of(self.config()));
        self.inner
            .frontend
            .help(topic, language)
            .map_err(|error| localized(error, language))
    }

    /// Help text of a topic of the stated kind with a number of examples.
    ///
    /// `kind` is the name of a topic kind (`command`, `group`, `error`,
    /// `skill`, `syntax`, `corrections`); a front end that does not
    /// distinguish them answers like [`Engine::help`].
    ///
    /// # Errors
    ///
    /// Returns the error of the front end, for example for an unknown topic
    /// or a topic of another kind.
    pub fn help_query(
        &self,
        topic: &str,
        kind: Option<&str>,
        examples: Option<usize>,
        language: Option<Language>,
    ) -> Result<String, Error> {
        let language = language.unwrap_or_else(|| language_of(self.config()));
        self.inner
            .frontend
            .help_query(topic, kind, examples, language)
            .map_err(|error| localized(error, language))
    }

    /// The command catalog as JSON (`nurt-catalog-result/1`): the revision
    /// `catalog_rev`, the number of commands `total` and the groups with the
    /// number of their commands.
    ///
    /// # Errors
    ///
    /// Returns `E_INTERNAL` when the catalog cannot be serialized.
    pub fn catalog(&self) -> Result<Json, Error> {
        self.catalog_query(&CatalogQuery::Summary)
    }

    /// One query of the command catalog as JSON: the groups, the commands of
    /// one group or the full specification of one command.
    ///
    /// # Errors
    ///
    /// Returns `E_UNKNOWN_NAME` for an unknown group and `E_UNKNOWN_COMMAND`
    /// for an unknown command.
    pub fn catalog_query(&self, query: &CatalogQuery<'_>) -> Result<Json, Error> {
        self.inner.registry.catalog_json(query)
    }

    /// Revision of the command catalog: `sha256:` and the digest of its
    /// canonical form.
    #[must_use]
    pub fn catalog_rev(&self) -> &str {
        &self.inner.catalog_rev
    }

    /// Published JSON Schema `name`: `ast`, `bound`, `report`, `request`,
    /// `config`, `catalog` or `value`.
    ///
    /// # Errors
    ///
    /// Returns `E_UNKNOWN_VALUE` with the known names for another name.
    pub fn schema(&self, name: &str) -> Result<&'static str, Error> {
        schema::by_name(name).ok_or_else(|| {
            let known: Vec<&str> = schema::ALL.iter().map(|(name, _)| *name).collect();
            Error::new(
                ErrorCode::UnknownValue,
                format!("unknown schema `{name}`; known: {}", known.join(", ")),
            )
            .with_found(name)
            .with_detail("accepted", json!(known))
        })
    }

    /// Operations recorded in the log.
    ///
    /// # Errors
    ///
    /// Returns `E_UNSUPPORTED` without a log and the error of the
    /// log otherwise.
    pub fn history(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>, Error> {
        self.log()?.listing(query)
    }

    /// Operations recorded in the log, in the states of the log itself: an
    /// entry that inverse programs undid is still available there, and the
    /// choice of the entry of a bare `undo` follows these states.
    ///
    /// # Errors
    ///
    /// As [`Engine::history`].
    pub(crate) fn log_history(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>, Error> {
        self.log()?.history(query)
    }

    /// Space used by the log on one volume or on every volume.
    ///
    /// # Errors
    ///
    /// Returns `E_UNSUPPORTED` without a log and the error of the
    /// log otherwise.
    pub fn space(&self, volume: Option<&AbsPath>) -> Result<Vec<VolumeSpace>, Error> {
        self.log()?.space(volume)
    }

    /// Description of the engine.
    #[must_use]
    pub fn info(&self) -> EngineInfo {
        let host = self.inner.host.info();
        EngineInfo {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            formats: Formats {
                ast: AST_VERSION.to_owned(),
                bound: BOUND_VERSION.to_owned(),
                report: REPORT_VERSION.to_owned(),
                envelope: ENVELOPE_VERSION.to_owned(),
                config: CONFIG_FORMAT.to_owned(),
            },
            features: if cfg!(feature = "fixtures") {
                vec![FIXTURES_FEATURE.to_owned()]
            } else {
                Vec::new()
            },
            os: host.os,
            architecture: host.architecture.clone(),
            services: self
                .inner
                .services
                .available()
                .iter()
                .map(|kind| kind.as_str().to_owned())
                .collect(),
            state_dir: self
                .inner
                .state
                .as_ref()
                .map(|state| state.root().to_string_lossy().into_owned()),
        }
    }

    /// Execution context that stages of `request` receive: clock, host, file
    /// system, log, configuration, effective options, deadline, limits,
    /// state directory, services and the read cache (in the extensions).
    ///
    /// # Errors
    ///
    /// Returns the language error of the envelope or of the configuration of
    /// the base directory.
    pub fn context(&self, request: &Request) -> Result<ExecCtx, Error> {
        let prepared = self.prepare(request)?;
        Ok(self.build_context(&prepared, CancelToken::new()))
    }

    /// Serves as the detached supervisor of the runs that continue in the
    /// background, in the state directory of the engine, until no job has
    /// run and no run has been requested for a minute. Returns at once when
    /// another supervisor serves the directory.
    ///
    /// # Errors
    ///
    /// Returns the error of the configuration, or `E_CONFIG` without a state
    /// directory.
    pub fn run_job_supervisor(&self) -> Result<(), Error> {
        nurt_proc::run_supervisor(&self.supervisor_context()?)
    }

    /// The context of the supervisor of runs: that of an empty call, without
    /// the time limit of a call, since the supervisor serves until it is idle
    /// and every run keeps the time limit of the call that started it.
    ///
    /// # Errors
    ///
    /// Returns the error of the configuration.
    fn supervisor_context(&self) -> Result<ExecCtx, Error> {
        let prepared = self.prepare(&Request::program(""))?;
        Ok(self
            .untimed_context_builder(&prepared, CancelToken::new())
            .build())
    }

    /// Executes the prepared request.
    fn execute(
        &self,
        request: &Request,
        cancel: &CancelToken,
        events: Option<Arc<dyn EventSink>>,
    ) -> Response {
        self.route(request, cancel, events)
    }

    /// Runs a request in this process with the rights of the account, or
    /// with those of the administrator when `mark` says the process already
    /// has them.
    pub(crate) fn execute_local(
        &self,
        request: &Request,
        cancel: &CancelToken,
        events: Option<Arc<dyn EventSink>>,
        mark: Option<Mark>,
        early: Option<Early>,
    ) -> Response {
        let started = self.inner.clock.monotonic();
        let prepared = match self.prepare(request) {
            Ok(mut prepared) => {
                prepared.elevation = mark;
                prepared
            }
            Err(error) => {
                let report = failed_report(REQUEST_KIND, error);
                return respond_with(&report, &request.options);
            }
        };
        let compiled = match request.input() {
            Ok(RequestInput::Cursor(cursor)) => return self.read_page(cursor, &prepared),
            Ok(RequestInput::Accept(reference)) => {
                early.unwrap_or_else(|| self.accept(reference, &prepared))
            }
            Ok(RequestInput::Program { text, variant }) => {
                early.unwrap_or_else(|| self.compile(text, variant, &prepared))
            }
            Ok(RequestInput::Ast(document)) => {
                early.unwrap_or_else(|| self.bind(document, &prepared))
            }
            Ok(_) => Err(Error::new(ErrorCode::Arg, "unsupported request input")),
            Err(error) => Err(envelope_error(
                &error,
                request,
                &self.inner.host.info().temp,
            )),
        };
        let reports = self.report_context(prepared.config.config());
        let compiled = match compiled {
            Ok(compiled) => compiled,
            Err(error) => {
                let mut report = failure(&reports, &ProgramKind::input(request), None, error);
                crate::refusal::offer_first_step(&mut report);
                return self.finish(report, &prepared, None, started);
            }
        };
        // The text kept for pages and continuations is the program that the
        // caller sent, also when it is a call of a recipe.
        let program_text = compiled.ran.clone().or_else(|| request.program.clone());
        let (compiled, mut prepared) = match self.expand_recipes(compiled, &prepared) {
            Ok(expanded) => (expanded.compiled, expanded.prepared),
            Err(error) => {
                let report = failure(&reports, &ProgramKind::input(request), None, error);
                return self.finish(report, &prepared, None, started);
            }
        };
        prepared.shown_program = compiled
            .ran
            .clone()
            .filter(|_| compiled.corrections.is_empty());
        if let Some(response) =
            self.undo_by_inverse(request, &prepared, &compiled.bound, cancel, events.clone())
        {
            return response;
        }
        if prepared.elevation.is_none() && self.is_elevated_entry(&compiled.bound) {
            return self.undo_elevated(request, &prepared, cancel, events);
        }
        if prepared.elevation.is_none()
            && let Some(target) =
                self.bare_elevated_target(&compiled.bound, prepared.session.as_ref())
        {
            return self.refuse_bare(request, &prepared, target);
        }
        let kind = ProgramKind::of(&compiled.bound);
        if request.options.script != Some(true) && effect_pipelines(&compiled.bound) > 1 {
            let error = Error::new(
                ErrorCode::OneEffect,
                "the program has several pipelines that change the world; run them as separate calls or set `script: true`",
            );
            let mut report = failure(&reports, &kind, Some(&compiled), error);
            self.add_refusal_fix(&mut report, &compiled, request, &prepared);
            return self.finish(report, &prepared, None, started);
        }
        if kind.changing
            && let Some(error) = self.unavailable_target(&compiled, &prepared)
        {
            let report = failure(&reports, &kind, Some(&compiled), error);
            return self.finish(report, &prepared, None, started);
        }
        let trace_source = program_text.clone();
        let program = ProgramRef::of(&compiled.bound.program, program_text);
        let sink = Arc::new(ContinuationSink::new());
        let report = cancel
            .check()
            .and_then(|()| {
                let run = Run {
                    sink: Arc::clone(&sink),
                    resume: None,
                    compiled: &compiled,
                    prepared: &prepared,
                    kind: &kind,
                    reports: &reports,
                    cancel,
                    events,
                    started,
                    text: trace_source.as_deref(),
                };
                self.run_program(run)
            })
            .unwrap_or_else(|error| (failure(&reports, &kind, Some(&compiled), error), Vec::new()));
        let (mut report, pipelines) = report;
        self.add_refusal_fix(&mut report, &compiled, request, &prepared);
        // A default decided an effect that happened: a report of a failure or
        // of a rollback names none.
        if !matches!(
            report.status,
            ReportStatus::Failed | ReportStatus::RolledBack
        ) {
            report.defaulted = self.defaulted_params(&compiled.bound);
        }
        self.finish_with(
            report,
            &prepared,
            Some(&program),
            started,
            Some(&sink),
            &pipelines,
        )
    }

    /// Runs the text given to `eval` as a program that only reads and
    /// returns its records.
    ///
    /// The text goes through the same front end, binder, planner and
    /// executor as a program of a request, so it has the same checks and
    /// limits. A program that changes the world is refused, since `eval`
    /// is a source that reads; so is a program that calls `eval`, which
    /// would let a text build the next text without end.
    fn eval_program(&self, program: &str, base: Option<&str>) -> Result<Vec<Record>, Error> {
        let nested = EVAL_DEPTH.with(Cell::get);
        if nested > 0 {
            return Err(Error::new(
                ErrorCode::Arg,
                "`eval` does not run a program that calls `eval`",
            ));
        }
        let options = RequestOptions {
            base: base.map(str::to_owned),
            ..RequestOptions::default()
        };
        let request = Request::program(program).with_options(options);
        let prepared = self.prepare(&request)?;
        let compiled = self.compile(program, None, &prepared)?;
        let reports = self.report_context(prepared.config.config());
        let kind = ProgramKind::of(&compiled.bound);
        if kind.changing {
            return Err(Error::new(
                ErrorCode::Arg,
                "`eval` runs a program that only reads; a program that changes the world is run by its own call",
            ));
        }
        let sink = Arc::new(ContinuationSink::new());
        let cancel = CancelToken::new();
        EVAL_DEPTH.with(|depth| depth.set(depth.get() + 1));
        let outcome = self.run_program(Run {
            sink: Arc::clone(&sink),
            resume: None,
            compiled: &compiled,
            prepared: &prepared,
            kind: &kind,
            reports: &reports,
            cancel: &cancel,
            events: None,
            started: self.inner.clock.monotonic(),
            text: Some(program),
        });
        EVAL_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
        let (report, _) = outcome?;
        if let Some(error) = report.error {
            return Err(error);
        }
        Ok(report.records.map(|page| page.rows).unwrap_or_default())
    }

    /// Runs `program` of a continuation from the cursor of `resume` and
    /// returns its records with the description of what remains.
    fn resume_part(&self, program: &str, resume: ResumeOverride) -> Result<ResumedPart, Error> {
        let options = resume
            .options
            .clone()
            .and_then(|value| serde_json::from_value::<RequestOptions>(value).ok())
            .unwrap_or_default();
        let request = Request::program(program).with_options(options);
        let prepared = self.prepare(&request)?;
        let compiled = self.compile(program, None, &prepared)?;
        let expanded = self.expand_recipes(compiled, &prepared)?;
        let (compiled, prepared) = (expanded.compiled, expanded.prepared);
        let reports = self.report_context(prepared.config.config());
        let kind = ProgramKind::of(&compiled.bound);
        if kind.changing {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "a program that changes the world is not run again by `next`",
            ));
        }
        let sink = Arc::new(ContinuationSink::new());
        let cancel = CancelToken::new();
        let (report, _) = self.run_program(Run {
            sink: Arc::clone(&sink),
            resume: Some(resume),
            compiled: &compiled,
            prepared: &prepared,
            kind: &kind,
            reports: &reports,
            cancel: &cancel,
            events: None,
            started: self.inner.clock.monotonic(),
            text: None,
        })?;
        if let Some(error) = report.error {
            return Err(error);
        }
        Ok(ResumedPart {
            records: report.records.map(|page| page.rows).unwrap_or_default(),
            next: sink.take().pop(),
        })
    }

    /// Names the console that owns the continuations of the following
    /// requests, apart from the session of the log: results kept for
    /// `next` belong to the console, and requests keep their own session.
    pub fn set_console(&self, console: Option<String>) {
        *self
            .inner
            .console
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = console;
    }

    /// Key under which a request keeps and finds its continuations: the
    /// console when one is named, else the session of the request.
    fn continuation_session(&self, prepared: &Prepared) -> Option<String> {
        self.inner
            .console
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or_else(|| prepared.session.as_ref().map(|id| id.as_str().to_owned()))
    }

    /// Removes the continuations kept for `next`, as at the end of a session
    /// of the console.
    pub fn end_session(&self, session: Option<&str>) {
        self.inner.continuations.end_session(session);
    }

    /// Plans a bound program, executes the plan and assembles its report.
    fn run_program(&self, run: Run<'_>) -> Result<(Report, Vec<Report>), Error> {
        let Run {
            sink,
            resume,
            compiled,
            prepared,
            kind,
            reports,
            cancel,
            events,
            started,
            text,
        } = run;
        let clock = &self.inner.clock;
        let planning = clock.monotonic();
        // A run of a shell that the configuration denies is refused before
        // the plan, so that nothing of the program runs.
        if let Some(error) = crate::shell_notice::denial(
            &compiled.bound,
            &prepared.config.config().run.denied_shells,
        ) {
            return Err(error);
        }
        let plan = self.plan(compiled, prepared)?;
        let planned = clock.monotonic();
        let params = self.script_params(compiled, prepared)?;
        let facts =
            crate::context::references_of(self.inner.state.as_ref(), prepared.session.as_ref());
        let env = self
            .exec_env(prepared, cancel, events)?
            .with_values(facts)
            .with_params(params)
            .with_extension(Arc::new(compiled.bound.clone()))
            .with_extension(sink)
            .with_extension(Arc::clone(&self.inner.continuations))
            .with_extension::<dyn ResumeRunner>(Arc::new(EngineRunner(self.clone())))
            .with_extension::<dyn EvalRunner>(Arc::new(EngineRunner(self.clone())))
            .with_extension(Arc::new(SessionKey(self.continuation_session(prepared))))
            .with_extension(Arc::new(AskedLimit(
                prepared.asked_limit.then(|| prepared.options.limit()),
            )))
            .with_extension(Arc::new(self.recipe_locations(prepared)))
            .with_extension::<dyn Frontend>(Arc::clone(&self.inner.frontend));
        let env = match resume {
            Some(resume) => env.with_extension(Arc::new(resume)),
            None => env,
        };
        let env = match &compiled.ast_hash {
            Some(hash) => env.with_ast_hash(hash.clone()),
            None => env,
        };
        let deadline = deadline::Deadline::start(cancel, prepared.timeout);
        let outcome = Executor::new().run(&plan, &env);
        drop(deadline);
        let timing = (prepared.options.verbosity == Some(Verbosity::Detailed)).then(|| {
            let mut timing = timing_of(&outcome);
            timing.parse_ms = Some(millis(planning.saturating_sub(started)));
            timing.plan_ms =
                Some(millis(planned.saturating_sub(planning)) + timing.plan_ms.unwrap_or(0));
            timing
        });
        let empty_kind = empty_record_kind(&self.inner.registry, &compiled.bound);
        let (mut report, stages) =
            report_of(reports, kind, compiled, outcome, timing, text, empty_kind)?;
        let shell_notes = crate::shell_notice::notices(&compiled.bound);
        if !shell_notes.is_empty() && self.first_shell_notice(prepared) {
            report.notable.extend(shell_notes);
        }
        self.repeated_scope_notes(prepared, &mut report);
        self.config_notes(prepared, &mut report);
        crate::scope_notice::note_removed_base(prepared.options.base.as_deref(), &mut report);
        report.sort_notable();
        Ok((report, stages))
    }

    /// Gives a note `detection_scope` of the severity `notice` that the session
    /// already received with the same detail the severity `info`: the first
    /// report of the session says that the changes of a run are not detected
    /// in the watched directories, and the next runs in the same directories do
    /// not repeat it at the verbosity `normal`; `detailed` still shows it.
    fn repeated_scope_notes(&self, prepared: &Prepared, report: &mut Report) {
        let session = self.continuation_session(prepared);
        let mut noticed = self
            .inner
            .scope_noticed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        crate::scope_notice::demote_repeated(&mut noticed, session.as_ref(), &mut report.notable);
    }

    /// Adds the notes of the configuration of the request (a key ignored at
    /// its level, a key the format does not define) that the session has not
    /// received yet: a typing error in a configuration file is reported once
    /// for each session, not in every report and not nowhere.
    fn config_notes(&self, prepared: &Prepared, report: &mut Report) {
        let notes = prepared.config.notable();
        if notes.is_empty() {
            return;
        }
        let session = self.continuation_session(prepared);
        let mut noticed = self
            .inner
            .config_noticed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for note in notes {
            let key = (session.clone(), note.detail.clone().unwrap_or_default());
            if noticed.insert(key) {
                report.notable.push(note);
            }
        }
    }

    /// Whether this is the first note `deprecated_shell` of the session of the
    /// request; the note is given once for each session, so that a script
    /// that uses a shell many times does not repeat it in every report.
    fn first_shell_notice(&self, prepared: &Prepared) -> bool {
        self.inner
            .shell_noticed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(self.continuation_session(prepared))
    }

    /// Binds the values given for the parameters of the script to its
    /// `params` declaration, before anything runs. A program without
    /// declaration takes no values.
    fn script_params(
        &self,
        compiled: &Compiled,
        prepared: &Prepared,
    ) -> Result<Vec<(String, BoundExpr)>, Error> {
        let declared = compiled
            .bound
            .program
            .statements
            .iter()
            .find_map(|statement| match statement {
                BoundStatement::Params(params) => Some(params.params.as_slice()),
                _ => None,
            })
            .unwrap_or_default();
        self.inner.frontend.bind_params(
            declared,
            prepared.params.as_ref(),
            prepared.config.config(),
        )
    }

    /// Environment of the executor for one request.
    fn exec_env(
        &self,
        prepared: &Prepared,
        cancel: &CancelToken,
        events: Option<Arc<dyn EventSink>>,
    ) -> Result<ExecEnv, Error> {
        let fs = self
            .inner
            .fs
            .clone()
            .ok_or_else(|| unavailable("file system"))?;
        let registry = Arc::clone(&self.inner.registry);
        let clock = Arc::clone(&self.inner.clock);
        let host = Arc::clone(&self.inner.host);
        let base = match self.inner.log.clone() {
            Some(log) => ExecEnv::new(registry, fs, log, clock, host),
            None => ExecEnv::read_only(registry, fs, clock, host),
        };
        let mut env = base
            .with_extension(Arc::clone(&self.inner.read_cache))
            .with_config(Arc::new(prepared.config.config().clone()))
            .with_options(Arc::new(prepared.options.clone()))
            .with_services(Arc::clone(&self.inner.services))
            .with_cancel(cancel.clone())
            .with_timeout(prepared.timeout);
        if let Some(access) = &self.inner.registry_access {
            env = env.with_extension(Arc::clone(access));
        }
        if let Some(supervision) = &self.inner.supervision {
            env = env.with_extension(Arc::clone(supervision));
        }
        env = with_job_finishers(env);
        if let Some(mark) = &prepared.elevation {
            env = env.with_extension(Arc::new(nurt_contracts::stage::ElevatedRun {
                backend: mark.backend.as_str().to_owned(),
            }));
        }
        if let Some(events) = events {
            env = env.with_events(events);
        }
        if let Some(state) = &self.inner.state {
            env = env.with_state_dir(state.root().to_path_buf());
            // The schedule commands of the program reach the service of the
            // account through this link; without it they run every action in
            // the console even when the service is running.
            #[cfg(feature = "schedule")]
            if let Some(link) = crate::service_link::link_for(
                state.root(),
                Duration::from_millis(u64::from(
                    prepared.config.config().space.heartbeat_max_age_ms,
                )),
            ) {
                env = env.with_extension::<dyn nurt_sched::module::ServiceLink>(link);
            }
        }
        Ok(env)
    }

    /// Plans a bound program against the command registry. The fields
    /// requested by the caller reach the planner; the page size does not,
    /// because a kept result serves every later page.
    fn plan(&self, compiled: &Compiled, prepared: &Prepared) -> Result<Plan, Error> {
        let mut options = PlanOptions::new().with_corrections(compiled.corrections.clone());
        if let Some(fields) = &prepared.options.fields {
            options = options.with_fields(fields.iter().cloned());
        }
        nurt_plan::plan_with(&compiled.bound, &self.inner.registry, &options)
    }

    /// Context of the report rules for the configuration of one request.
    fn report_context(&self, config: &Config) -> ReportContext {
        ReportContext::new(
            config.report.clone(),
            PathContext::from_host(self.inner.host.as_ref()),
        )
        .with_scope(&config.scope)
    }

    /// Returns the operation log of the engine.
    ///
    /// # Errors
    ///
    /// Returns an error when the engine was opened without an operation log.
    pub(crate) fn log(&self) -> Result<&dyn LogStore, Error> {
        self.inner.log.as_deref().ok_or_else(|| unavailable("log"))
    }

    /// Locks the cache of the projects.
    fn projects(&self) -> MutexGuard<'_, HashMap<Option<PathBuf>, CachedConfig>> {
        self.inner
            .projects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the current time of the engine.
    pub(crate) fn now(&self) -> WallTime {
        self.inner.clock.now()
    }

    /// Returns the identifier of the next request.
    fn next_request_id(&self) -> String {
        format!(
            "r{}",
            self.inner.requests.fetch_add(1, Ordering::Relaxed) + 1
        )
    }
}
mod background;
mod deadline;
mod finishing;
#[cfg(feature = "schedule")]
mod scheduled;
#[cfg(feature = "schedule")]
pub use self::scheduled::ScheduledRuns;

mod report;
pub(crate) use self::report::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
