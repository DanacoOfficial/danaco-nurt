// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine
// Responsibility:   The engine: one configured instance serving requests.
// Dependencies:     nurt_catalog, nurt_contracts, nurt_exec, nurt_fs, nurt_help, nurt_lspclient, nurt_plan, nurt_proc, nurt_report, nurt_sys, nurt_testkit, schemars, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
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
    ContinuationStore, NotKept, Registration, SessionKey, split_text, whole_limit,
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
        let ctx = self.context(&Request::program(""))?;
        nurt_proc::run_supervisor(&ctx)
    }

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
        let (compiled, prepared) = match self.expand_recipes(compiled, &prepared) {
            Ok(expanded) => (expanded.compiled, expanded.prepared),
            Err(error) => {
                let report = failure(&reports, &ProgramKind::input(request), None, error);
                return self.finish(report, &prepared, None, started);
            }
        };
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
        let plan = self.plan(compiled, prepared)?;
        let planned = clock.monotonic();
        let params = self.script_params(compiled, prepared)?;
        let env = self
            .exec_env(prepared, cancel, events)?
            .with_params(params)
            .with_extension(Arc::new(compiled.bound.clone()))
            .with_extension(sink)
            .with_extension(Arc::clone(&self.inner.continuations))
            .with_extension::<dyn ResumeRunner>(Arc::new(EngineRunner(self.clone())))
            .with_extension::<dyn EvalRunner>(Arc::new(EngineRunner(self.clone())))
            .with_extension(Arc::new(SessionKey(self.continuation_session(prepared))))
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
        let outcome = Executor::new().run(&plan, &env);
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
        report.sort_notable();
        Ok((report, stages))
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
        env = with_job_finishers(env).with_extension(Arc::new(project_roots(prepared)));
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

    /// Completes a report: durations, result file, the first page and the
    /// rendered result.
    fn finish(
        &self,
        report: Report,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        started: Duration,
    ) -> Response {
        self.finish_with(report, prepared, program, started, None, &[])
    }

    /// [`Engine::finish`] that also keeps what the stages of the execution
    /// left out, as a continuation of the response, and attaches the reports
    /// of the `pipelines` of a script before the text is given in parts.
    fn finish_with(
        &self,
        mut report: Report,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        started: Duration,
        sink: Option<&ContinuationSink>,
        pipelines: &[Report],
    ) -> Response {
        if let Some(mark) = &prepared.elevation {
            mark.apply(&mut report);
        } else if report
            .error
            .as_ref()
            .is_some_and(|error| error.code() == ErrorCode::Privilege)
            && let Some(error) = report.error.take()
        {
            let config = prepared.config.config();
            let system = crate::elevation::system_of(self.inner.host.info().os);
            let backends =
                crate::elevation::backends_of(&config.privilege, system).unwrap_or_default();
            report.error = Some(crate::elevation::guide_privilege_error(
                error,
                &backends,
                &self.inner.elevation,
                config.privilege.allowed,
            ));
        }
        if report.error.as_ref().is_some_and(|error| {
            error.code() == ErrorCode::ApprovalRequired && error.fix.is_empty()
        }) && let Some(text) = program.and_then(|program| program.text.as_deref())
            && let Some(error) = report.error.take()
        {
            // The program is the same; the approval is the call option
            // `approve: true`, named in `details.approve`.
            report.error = Some(error.with_fix(text));
        }
        if !prepared.options.preview() {
            self.keep_inverse(&mut report);
        }
        if prepared.options.verbosity == Some(Verbosity::Detailed) {
            let elapsed = self.inner.clock.monotonic().saturating_sub(started);
            report.timing.get_or_insert_with(|| Timing {
                parse_ms: Some(millis(elapsed)),
                ..Timing::default()
            });
        }
        // The file receives the report as it is here: whole, before the first
        // page is cut and before the text is given in parts. A `save_to` of
        // the call is written even when the report has no items.
        if (has_items(&report) || prepared.asked_save_to)
            && let Some(path) = self.result_path(prepared)
        {
            match save_result(&path, &report) {
                Ok(()) => {
                    strip_items(&mut report);
                    report.result_file = Some(path);
                }
                Err(error) if report.error.is_none() => {
                    if matches!(
                        report.status,
                        ReportStatus::Ok | ReportStatus::Planned | ReportStatus::Running
                    ) {
                        report.status = ReportStatus::Failed;
                    }
                    report.error = Some(error.with_effect_applied(report.op.is_some()));
                }
                Err(_) => {}
            }
        }
        let read = sink.and_then(ContinuationSink::take_read);
        let limit = first_page_limit(&report, prepared);
        let advanced = sink.is_some_and(|sink| {
            let requests = sink.take();
            let existing = requests
                .iter()
                .any(|request| matches!(request.source, ContinuationSource::Existing));
            let read_only = report.op.is_none() && report.changes.is_empty();
            let resume = requests
                .iter()
                .rev()
                .find_map(|request| match &request.source {
                    ContinuationSource::Resume { cursor } if read_only => Some(cursor.clone()),
                    _ => None,
                });
            let cuts: Vec<CutLine> = requests
                .iter()
                .filter_map(|request| match &request.source {
                    ContinuationSource::Records { cut, .. } => Some(cut.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            let chosen = if existing {
                requests
                    .into_iter()
                    .rev()
                    .find(|request| matches!(request.source, ContinuationSource::Existing))
            } else {
                records_request(&report, limit, resume, &cuts).or_else(|| {
                    // Several stages of one program (for example two `run`):
                    // the first whose output was cut, in program order.
                    requests.into_iter().find(|request| {
                        matches!(request.source, ContinuationSource::Lines { .. })
                            && (request.remaining != 0 || request.cut_lines > 0)
                    })
                })
            };
            if let Some(request) = chosen {
                let registration = Registration {
                    program: program.and_then(|program| program.text.clone()),
                    session: self.continuation_session(prepared),
                    part: default_part(&request, prepared),
                    options: serde_json::to_value(&prepared.options).ok(),
                };
                match self.inner.continuations.register(
                    request,
                    &registration,
                    &prepared.config.config().continuation,
                    self.now(),
                ) {
                    Ok(continuation) => {
                        for entry in &mut report.notable {
                            if matches!(entry.code, Notable::TruncatedLines | Notable::LimitReached)
                            {
                                entry.continuation = Some(continuation.id.clone());
                            }
                        }
                        report.continuation = Some(continuation);
                    }
                    Err(NotKept(reason)) => {
                        let mut entry = NotableEntry::new(Notable::LimitReached);
                        entry.detail = Some(format!("no continuation is kept: {reason}"));
                        report.notable.push(entry);
                    }
                }
            }
            existing
        });
        if let (Some(program), false) = (program, advanced) {
            report = self
                .inner
                .cursors
                .first_page(report, limit, program, self.now());
        }
        let mut response = if advanced {
            let rows = report.records.as_ref().map_or(0, |page| page.rows.len());
            let mut options = prepared.options.clone();
            options.limit = Some(limit.max(u32::try_from(rows).unwrap_or(u32::MAX)));
            options.budget_chars = None;
            respond_with(&report, &options)
        } else {
            let mut options = prepared.options.clone();
            options.limit = Some(limit);
            options.budget_chars = None;
            respond_with(&report, &options)
        };
        let mut pipelines = pipelines.to_vec();
        if !prepared.options.preview() {
            for pipeline in &mut pipelines {
                self.keep_inverse(pipeline);
            }
        }
        attach_pipelines(&mut response, &pipelines, &prepared.options);
        let mut response = self.fit_text(response, read, prepared, program);
        crate::recipe::expand::tag_response(&mut response, &prepared.recipes);
        response
    }

    /// Gives the text of a response in parts. A part of an earlier text that
    /// `next` read is written as it is, with the summary line while more is
    /// left; the response of `next all` is not shortened; a response that
    /// [`gives_whole_text`] is not shortened either; the text of every other
    /// response is shortened to `output.first_chars`.
    fn fit_text(
        &self,
        mut response: Response,
        read: Option<MoreRead>,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
    ) -> Response {
        match read {
            Some(MoreRead {
                text: Some(part), ..
            }) => {
                if let Some(rendered) = response.rendered.as_mut() {
                    let left = response
                        .report
                        .continuation
                        .as_ref()
                        .filter(|continuation| continuation.has_more());
                    rendered.text = match left {
                        Some(continuation) => {
                            format!("{part}\n{}", part_summary(continuation, None))
                        }
                        None => part,
                    };
                }
                response
            }
            Some(MoreRead { all: true, .. }) => response,
            _ if self.cuts_lines(&response, prepared) => {
                self.shorten_lines(response, prepared, program)
            }
            _ if gives_whole_text(prepared.asked_max_chars || prepared.asked_save_to) => response,
            _ => self.shorten(response, prepared, program),
        }
    }

    /// Whether the text of a `read` is longer than the `limit` that the call
    /// gave: the header line and at most `limit` lines below it.
    fn cuts_lines(&self, response: &Response, prepared: &Prepared) -> bool {
        if !prepared.asked_limit
            || response.report.kind != "read"
            || response.report.error.is_some()
        {
            return false;
        }
        let limit = usize::try_from(prepared.options.limit()).unwrap_or(usize::MAX);
        response
            .rendered
            .as_ref()
            .is_some_and(|rendered| rendered.text.lines().count() > limit.saturating_add(1))
    }

    /// Cuts the text of a `read` after the header line and `limit` lines, and
    /// keeps the rest for `next`; the text of the parts that follow is cut by
    /// `output.first_chars`, or not at all when that key is `0`.
    fn shorten_lines(
        &self,
        response: Response,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
    ) -> Response {
        let keep = usize::try_from(prepared.options.limit())
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        let part = match text_budget(prepared) {
            0 => u64::MAX,
            chars => chars,
        };
        self.cut_text(response, prepared, program, part, |text| {
            let end = text
                .match_indices('\n')
                .map(|(index, _)| index)
                .nth(keep.saturating_sub(1))?;
            Some((text[..end].to_owned(), text[end + 1..].to_owned()))
        })
    }

    /// Cuts the text of a response that is longer than `output.first_chars`
    /// and half of it at the end of the last line that fits in
    /// `output.first_chars`, keeps the rest for `next` and ends the text with
    /// the summary line. A text up to that length is given whole. The format
    /// `json` has no text and stays whole, and so does a text whose rest
    /// cannot be kept.
    fn shorten(
        &self,
        response: Response,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
    ) -> Response {
        let first = text_budget(prepared);
        let Some(rendered) = response.rendered.as_ref() else {
            return response;
        };
        let total = u64::try_from(rendered.text.chars().count()).unwrap_or(u64::MAX);
        if first == 0 || total <= first {
            return response;
        }
        self.cut_text(response, prepared, program, first, |text| {
            let mut rest = text.to_owned();
            let (head, _) = split_text(&mut rest, first);
            Some((head, rest))
        })
    }

    /// Cuts the text of a response in two with `split`, which returns the
    /// part to give and the rest, and keeps the rest for `next` in parts of
    /// `part` characters. The text is given whole when `split` finds nothing
    /// to cut or the rest cannot be kept.
    fn cut_text(
        &self,
        mut response: Response,
        prepared: &Prepared,
        program: Option<&ProgramRef>,
        part: u64,
        split: impl FnOnce(&str) -> Option<(String, String)>,
    ) -> Response {
        let config = prepared.config.config();
        let Some(rendered) = response.rendered.as_mut() else {
            return response;
        };
        let total = u64::try_from(rendered.text.chars().count()).unwrap_or(u64::MAX);
        let lines = rendered.text.lines().count();
        let Some((head, rest)) = split(&rendered.text) else {
            return response;
        };
        let consumed = total.saturating_sub(u64::try_from(rest.chars().count()).unwrap_or(0));
        let after = response
            .report
            .continuation
            .as_ref()
            .filter(|continuation| continuation.has_more())
            .map(|continuation| continuation.id.clone());
        let request = ContinuationRequest {
            id: None,
            source: ContinuationSource::Text { rest, after },
            unit: ContinuationUnit::Chars,
            shown: consumed,
            remaining: i64::try_from(total.saturating_sub(consumed)).unwrap_or(i64::MAX),
            cut_lines: 0,
        };
        let registration = Registration {
            program: program.and_then(|program| program.text.clone()),
            session: self.continuation_session(prepared),
            part,
            options: serde_json::to_value(&prepared.options).ok(),
        };
        if let Ok(continuation) = self.inner.continuations.register(
            request,
            &registration,
            &config.continuation,
            self.now(),
        ) {
            let header = usize::from(response.report.kind == "read");
            let summary = part_summary(
                &continuation,
                Some((
                    head.lines().count().saturating_sub(header),
                    lines.saturating_sub(header),
                )),
            );
            rendered.text = format!("{head}\n{summary}");
            response.report.continuation = Some(continuation);
        }
        response
    }

    /// File that receives the full, unshortened result: `save_to`, else a new
    /// file in `output.results_dir` when that key is set.
    fn result_path(&self, prepared: &Prepared) -> Option<String> {
        if let Some(path) = &prepared.options.save_to {
            return Some(path.clone());
        }
        let dir = prepared.config.config().output.results_dir.as_deref()?;
        let millis = self.now().unix_nanos() / 1_000_000;
        let serial = self.inner.results.fetch_add(1, Ordering::Relaxed) + 1;
        Some(format!(
            "{}/result-{millis}-{serial}.json",
            dir.trim_end_matches(['/', '\\'])
        ))
    }

    fn read_page(&self, cursor: &str, prepared: &Prepared) -> Response {
        let report = self
            .inner
            .cursors
            .page(cursor, prepared.options.limit(), self.now())
            .unwrap_or_else(|error| failed_report(PAGE_KIND, error));
        respond_with(&report, &prepared.options)
    }

    /// Corrects and binds the program `text` after its imports are expanded.
    /// A failed compilation keeps the candidates of its error for `accept`
    /// and returns the error, with the programs of a form error attached.
    pub(crate) fn compile(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) -> Result<Compiled, Error> {
        let source = self.resolve_imports(text, variant, prepared)?;
        match self
            .inner
            .frontend
            .compile(&source, variant, &request_config(prepared))
        {
            Ok(compiled) => Ok(compiled),
            Err(mut error) => {
                if let Some(compiled) = self.auto_accept_case(&error, text, variant, prepared) {
                    return Ok(compiled);
                }
                self.add_form_candidates(&mut error, &source, variant, prepared);
                self.offer(&mut error, prepared);
                Err(error)
            }
        }
    }

    /// The text of a program with every `import` statement replaced by the
    /// functions of its file; the text itself when it imports nothing or does
    /// not parse, so that the syntax error is reported by the compilation.
    fn resolve_imports<'t>(
        &self,
        text: &'t str,
        variant: Option<SyntaxVariant>,
        prepared: &Prepared,
    ) -> Result<Cow<'t, str>, Error> {
        if !text.contains("import") {
            return Ok(Cow::Borrowed(text));
        }
        let config = request_config(prepared);
        let Ok(document) = self.inner.frontend.parse(text, variant, &config) else {
            return Ok(Cow::Borrowed(text));
        };
        let imports = document
            .program
            .statements
            .iter()
            .any(|statement| matches!(statement, nurt_contracts::ast::Statement::Import(_)));
        if !imports {
            return Ok(Cow::Borrowed(text));
        }
        let fs = self
            .inner
            .fs
            .as_deref()
            .ok_or_else(|| unavailable("file system"))?;
        let importer = crate::imports::Importer {
            frontend: self.inner.frontend.as_ref(),
            fs,
            home: &self.inner.host.info().home,
            config: &config,
            variant,
        };
        let expanded = importer.expand(
            document,
            config.scope.base.as_deref(),
            &mut crate::imports::Loading::default(),
        )?;
        let printed = self
            .inner
            .frontend
            .print(&expanded, variant.unwrap_or(config.syntax.variant))?;
        Ok(Cow::Owned(printed))
    }

    pub(crate) fn bind(
        &self,
        document: &AstDocument,
        prepared: &Prepared,
    ) -> Result<Compiled, Error> {
        self.inner
            .frontend
            .bind(document, &request_config(prepared))
            .map(|bound| Compiled {
                ast_hash: crate::frontend::bound_hash(&bound),
                bound,
                corrections: Vec::new(),
                ran: None,
            })
    }

    pub(crate) fn accept(&self, reference: &str, prepared: &Prepared) -> Result<Compiled, Error> {
        let candidate =
            self.inner
                .candidates
                .accept(prepared.session.as_ref(), reference, self.now())?;
        let mut compiled = self.compile(&candidate.program, None, prepared)?;
        compiled.ran.get_or_insert(candidate.program);
        Ok(compiled)
    }

    /// Keeps the candidates of an ambiguous program for `accept`.
    fn offer(&self, error: &mut Error, prepared: &Prepared) {
        if let Err(failure) =
            self.inner
                .candidates
                .register(prepared.session.as_ref(), error, self.now())
        {
            error
                .details
                .insert("candidates_kept".to_owned(), json!(failure.message));
        }
    }

    pub(crate) fn prepare(&self, request: &Request) -> Result<Prepared, Error> {
        request
            .validate()
            .map_err(|error| envelope_error(&error, request, &self.inner.host.info().temp))?;
        let mut config = self.config_for(request.options.base.as_deref())?;
        let session = self.session_for(&request.options, config.config())?;
        // A call without `base` takes the base directory of the state of its
        // session, kept by the command `session`.
        let mut asked = request.options.clone();
        if asked.base.is_none()
            && let (Some(id), Some(state)) = (session.as_ref(), self.inner.state.as_ref())
            && let Some(base) = nurt_proc::session_state::load(state.root(), id.as_str()).base
        {
            config = self.config_for(Some(&base))?;
            asked.base = Some(base);
        }
        let options = effective_options(&asked, config.config(), session.as_ref());
        let timeout = options
            .timeout
            .as_deref()
            .unwrap_or(DEFAULT_TIMEOUT)
            .parse::<DurationSetting>()
            .map_err(|error| Error::new(ErrorCode::Arg, error.message))?
            .as_std();
        if let Some(id) = &session {
            self.inner.sessions.touch(id, self.now());
        }
        Ok(Prepared {
            config,
            options,
            asked_max_chars: request.options.max_chars.is_some(),
            asked_limit: request.options.limit.is_some(),
            asked_save_to: request.options.save_to.is_some(),
            session,
            timeout,
            elevation: None,
            params: request.params.clone(),
            recipes: Vec::new(),
        })
    }

    fn config_for(&self, base: Option<&str>) -> Result<Arc<LoadedConfig>, Error> {
        let project = self.inner.loader.project_for(base);
        let stamp = FileStamp::of(project.as_deref());
        if let Some(found) = self.projects().get(&project)
            && found.stamp == stamp
        {
            return Ok(Arc::clone(&found.loaded));
        }
        let loaded = Arc::new(
            self.inner
                .loader
                .load(project.as_deref())
                .map_err(|error| error.to_error())?,
        );
        self.projects().insert(
            project,
            CachedConfig {
                stamp,
                loaded: Arc::clone(&loaded),
            },
        );
        Ok(loaded)
    }

    fn session_for(
        &self,
        options: &RequestOptions,
        config: &Config,
    ) -> Result<Option<SessionId>, Error> {
        if let Some(id) = &options.session {
            return SessionId::new(id.clone()).map(Some);
        }
        if let Some(id) = &self.inner.default_session {
            return Ok(Some(id.clone()));
        }
        config.session.id.clone().map(SessionId::new).transpose()
    }

    /// Builds the execution context of a prepared request from its configuration, options, timeout and limits, adding the services and the optional facilities of the engine.
    fn build_context(&self, prepared: &Prepared, cancel: CancelToken) -> ExecCtx {
        let config = prepared.config.config();
        let mut limits = Limits::default();
        limits.max_records = config.limits.max_records;
        limits.max_file_bytes_text = config.limits.max_file_bytes_text.bytes();
        limits.threads = config.limits.threads.unwrap_or(self.inner.host.info().cpus);
        let mut extensions = Extensions::new();
        extensions.insert::<ReadCache>(Arc::clone(&self.inner.read_cache));
        extensions.insert(Arc::new(self.recipe_locations(prepared)));
        insert_job_finishers(&mut extensions);
        extensions.insert::<dyn Frontend>(Arc::clone(&self.inner.frontend));
        if let Some(registry) = &self.inner.registry_access {
            extensions.insert::<dyn RegistryAccess>(Arc::clone(registry));
        }
        #[cfg(feature = "schedule")]
        if let Some(state) = &self.inner.state
            && let Some(link) = crate::service_link::link_for(
                state.root(),
                Duration::from_millis(u64::from(config.space.heartbeat_max_age_ms)),
            )
        {
            extensions.insert::<dyn nurt_sched::module::ServiceLink>(link);
        }
        if let Some(mark) = &prepared.elevation {
            extensions.insert::<nurt_contracts::stage::ElevatedRun>(Arc::new(
                nurt_contracts::stage::ElevatedRun {
                    backend: mark.backend.as_str().to_owned(),
                },
            ));
        }
        let mut builder =
            ExecCtx::builder(Arc::clone(&self.inner.clock), Arc::clone(&self.inner.host))
                .config(Arc::new(config.clone()))
                .options(Arc::new(prepared.options.clone()))
                .cancel(cancel)
                .timeout(prepared.timeout)
                .limits(limits)
                .services(Arc::clone(&self.inner.services))
                .extensions(extensions);
        if let Some(fs) = &self.inner.fs {
            builder = builder.fs(Arc::clone(fs));
        }
        if let Some(log) = &self.inner.log {
            builder = builder.log(Arc::clone(log));
        }
        if let Some(state) = &self.inner.state {
            builder = builder.state_dir(state.root().to_path_buf());
        }
        builder.build()
    }

    /// Returns the operation log of the engine.
    ///
    /// # Errors
    ///
    /// Returns an error when the engine was opened without an operation log.
    fn log(&self) -> Result<&dyn LogStore, Error> {
        self.inner.log.as_deref().ok_or_else(|| unavailable("log"))
    }

    fn projects(&self) -> MutexGuard<'_, HashMap<Option<PathBuf>, CachedConfig>> {
        self.inner
            .projects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn now(&self) -> WallTime {
        self.inner.clock.now()
    }

    fn next_request_id(&self) -> String {
        format!(
            "r{}",
            self.inner.requests.fetch_add(1, Ordering::Relaxed) + 1
        )
    }
}

/// Directories that the engine trusts as the project of a request: the
/// directory of the project file that applies, and the `scope.base` and the
/// `scope.project_roots` that no project file set. A project file comes from a
/// repository, so what it sets does not widen the free zone of the rule of
/// the zones of risk.
fn project_roots(prepared: &Prepared) -> nurt_exec::ProjectRoots {
    use nurt_contracts::config::ConfigLevel;

    let loaded = &prepared.config;
    let scope = &loaded.config().scope;
    let mut roots: Vec<String> = Vec::new();
    if let Some(project) = loaded.project() {
        roots.push(project.dir.to_string_lossy().into_owned());
    }
    if loaded.source("scope.base") != ConfigLevel::Project {
        roots.extend(scope.base.iter().cloned());
    }
    if loaded.source("scope.project_roots") != ConfigLevel::Project {
        roots.extend(scope.project_roots.iter().cloned());
    }
    nurt_exec::ProjectRoots::new(roots)
}

/// Configuration that binds the program of a request.
///
/// The call parameter `base` of the request replaces `scope.base` of the
/// configuration, so relative paths of the program resolve against it.
pub(crate) fn request_config(prepared: &Prepared) -> Cow<'_, Config> {
    let config = prepared.config.config();
    match prepared.options.base.as_deref() {
        Some(base) if config.scope.base.as_deref() != Some(base) => {
            let mut copy = config.clone();
            copy.scope.base = Some(base.to_owned());
            Cow::Owned(copy)
        }
        _ => Cow::Borrowed(config),
    }
}

/// Options of a request with every default of the envelope and the
/// configuration applied.
fn effective_options(
    options: &RequestOptions,
    config: &Config,
    session: Option<&SessionId>,
) -> RequestOptions {
    RequestOptions {
        preview: Some(options.preview()),
        approve: options.approve,
        base: options.base.clone().or_else(|| config.scope.base.clone()),
        limit: Some(options.limit()),
        fields: options.fields.clone(),
        format: Some(options.format()),
        verbosity: Some(options.verbosity()),
        diff: Some(options.diff()),
        diff_context: Some(options.diff_context()),
        max_chars: Some(options.max_chars()),
        budget_chars: options.budget_chars,
        save_to: options.save_to.clone(),
        timeout: Some(
            options
                .timeout
                .clone()
                .unwrap_or_else(|| DEFAULT_TIMEOUT.to_owned()),
        ),
        session: session.map(|id| id.as_str().to_owned()),
        language: Some(options.language.unwrap_or_else(|| language_of(config))),
        script: Some(options.script()),
        privilege: Some(options.privilege.unwrap_or(config.privilege.default)),
        as_user: options.as_user.clone(),
        trace: Some(options.trace()),
    }
}

fn language_of(config: &Config) -> Language {
    match config.output.language {
        ConfigLanguage::Pl => Language::Pl,
        _ => Language::En,
    }
}

pub(crate) fn input_kind(request: &Request) -> &'static str {
    if request.cursor.is_some() && request.program.is_none() && request.ast.is_none() {
        PAGE_KIND
    } else if request.accept.is_some() && request.program.is_none() && request.ast.is_none() {
        ACCEPT_KIND
    } else {
        PROGRAM_KIND
    }
}

/// Report kind of a program and whether it changes targets.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ProgramKind {
    kind: String,
    changing: bool,
}

impl ProgramKind {
    /// Kind of a request whose program is not bound: `program`, `accept` or
    /// `page`.
    fn input(request: &Request) -> Self {
        Self {
            kind: input_kind(request).to_owned(),
            changing: false,
        }
    }

    /// Kind of a bound program: its last effect command, or the source
    /// command of its first pipeline.
    fn of(bound: &BoundDocument) -> Self {
        let (kind, changing) = kind_of(bound);
        Self { kind, changing }
    }
}

/// Last effect command of a bound program, or the source command of its
/// first pipeline, and whether the program has an effect command.
fn kind_of(bound: &BoundDocument) -> (String, bool) {
    let mut pipelines = Vec::new();
    let mut construct = None;
    collect_pipelines(&bound.program.statements, &mut pipelines, &mut construct);
    let mut source = None;
    let mut effect = None;
    let mut calls = false;
    for pipeline in pipelines {
        let head = match &pipeline.head {
            BoundHead::Stage(stage) => Some(stage),
            BoundHead::Call(call) => {
                calls = true;
                source = source.or_else(|| Some(call.name.clone()));
                None
            }
            _ => None,
        };
        source = source.or_else(|| head.map(|stage| stage.name.clone()));
        if let Some(stage) = head
            .into_iter()
            .chain(&pipeline.stages)
            .rev()
            .find(|stage| stage.phase.is_effect())
        {
            effect = Some(stage.name.clone());
        }
    }
    if let Some((name, changes)) = construct {
        return (name.to_owned(), changes || effect.is_some());
    }
    let changing = effect.is_some() || (calls && statements_change(&bound.program.statements));
    let kind = effect.or(source).unwrap_or_else(|| PROGRAM_KIND.to_owned());
    (kind, changing)
}

/// The pipelines at the top of a program and the first control construct
/// with its name and whether it changes the world.
fn collect_pipelines<'b>(
    statements: &'b [BoundStatement],
    pipelines: &mut Vec<&'b BoundPipeline>,
    construct: &mut Option<(&'static str, bool)>,
) {
    for statement in statements {
        let name = match statement {
            BoundStatement::Pipeline(pipeline) => {
                pipelines.push(pipeline);
                continue;
            }
            BoundStatement::Let(binding) => {
                pipelines.push(&binding.value);
                continue;
            }
            BoundStatement::When(_) => "when",
            BoundStatement::Each(_) => "each",
            BoundStatement::Repeat(_) => "repeat",
            BoundStatement::While(_) => "while",
            BoundStatement::Steps(_) => "steps",
            BoundStatement::Chain(_) => "chain",
            BoundStatement::Try(_) => "try",
            BoundStatement::With(_) => "with",
            BoundStatement::OnExit(_) => "on_exit",
            BoundStatement::OnSignal(_) => "on_signal",
            _ => continue,
        };
        if construct.is_none() {
            *construct = Some((name, statements_change(std::slice::from_ref(statement))));
        }
    }
}

/// Whether a stage of the statements, nested ones included, changes the world
/// or runs a program.
fn statements_change(statements: &[BoundStatement]) -> bool {
    statements.iter().any(|statement| match statement {
        BoundStatement::Pipeline(pipeline) => pipeline_changes(pipeline),
        BoundStatement::Let(binding) => pipeline_changes(&binding.value),
        BoundStatement::When(construct) => {
            construct
                .branches
                .iter()
                .any(|branch| statements_change(&branch.body))
                || construct
                    .otherwise
                    .as_deref()
                    .is_some_and(statements_change)
        }
        BoundStatement::Each(construct) => statements_change(&construct.body),
        BoundStatement::Repeat(construct) => statements_change(&construct.body),
        BoundStatement::While(construct) => statements_change(&construct.body),
        BoundStatement::Steps(construct) => statements_change(&construct.body),
        BoundStatement::Define(construct) => statements_change(&construct.body),
        BoundStatement::Chain(construct) => statements_change(&construct.items),
        BoundStatement::With(construct) => statements_change(&construct.body),
        BoundStatement::OnExit(construct) => statements_change(&construct.body),
        BoundStatement::OnSignal(construct) => statements_change(&construct.body),
        BoundStatement::Try(construct) => {
            statements_change(&construct.body)
                || construct
                    .on_error
                    .as_ref()
                    .is_some_and(|handler| statements_change(&handler.body))
                || construct.finally.as_deref().is_some_and(statements_change)
        }
        _ => false,
    })
}

fn pipeline_changes(pipeline: &BoundPipeline) -> bool {
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    head.into_iter()
        .chain(&pipeline.stages)
        .any(|stage| stage.phase.is_effect())
}

/// Number of pipelines of a bound program that have an effect stage.
fn effect_pipelines(bound: &BoundDocument) -> usize {
    bound
        .program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            BoundStatement::Pipeline(pipeline) => Some(pipeline),
            _ => None,
        })
        .filter(|pipeline| {
            let head = match &pipeline.head {
                BoundHead::Stage(stage) => Some(stage),
                _ => None,
            };
            head.into_iter()
                .chain(&pipeline.stages)
                .any(|stage| stage.phase.is_effect())
        })
        .count()
}

/// Effect kind of the last effect command of a bound program.
fn effect_kind_of(bound: &BoundDocument) -> Option<EffectKind> {
    let mut pipelines = Vec::new();
    nested_pipelines(&bound.program.statements, &mut pipelines);
    pipelines
        .into_iter()
        .filter_map(|pipeline| {
            let head = match &pipeline.head {
                BoundHead::Stage(stage) => Some(stage),
                _ => None,
            };
            head.into_iter()
                .chain(&pipeline.stages)
                .rev()
                .find(|stage| stage.phase.is_effect())
                .map(|stage| stage.effect)
        })
        .next_back()
}

/// Every pipeline of the statements in program order, those inside control
/// constructs and function bodies included.
pub(crate) fn nested_pipelines<'b>(
    statements: &'b [BoundStatement],
    found: &mut Vec<&'b BoundPipeline>,
) {
    for statement in statements {
        match statement {
            BoundStatement::Pipeline(pipeline) => found.push(pipeline),
            BoundStatement::Let(binding) => found.push(&binding.value),
            BoundStatement::When(construct) => {
                for branch in &construct.branches {
                    nested_pipelines(&branch.body, found);
                }
                if let Some(body) = &construct.otherwise {
                    nested_pipelines(body, found);
                }
            }
            BoundStatement::Each(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Repeat(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::While(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Steps(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Define(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Chain(construct) => nested_pipelines(&construct.items, found),
            BoundStatement::With(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::OnExit(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::OnSignal(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Try(construct) => {
                nested_pipelines(&construct.body, found);
                if let Some(handler) = &construct.on_error {
                    nested_pipelines(&handler.body, found);
                }
                if let Some(body) = &construct.finally {
                    nested_pipelines(body, found);
                }
            }
            _ => {}
        }
    }
}

/// Inputs of one program execution.
struct Run<'a> {
    sink: Arc<ContinuationSink>,
    resume: Option<ResumeOverride>,
    compiled: &'a Compiled,
    prepared: &'a Prepared,
    kind: &'a ProgramKind,
    reports: &'a ReportContext,
    cancel: &'a CancelToken,
    events: Option<Arc<dyn EventSink>>,
    started: Duration,
    /// The text the positions of the program refer to, for the trace.
    text: Option<&'a str>,
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Durations of the execution steps: reading, planning and applying the
/// effect. The steps `check` and `after` count as reading and `verify` as
/// applying.
fn timing_of(outcome: &Outcome) -> Timing {
    let mut timing = Timing::default();
    for step in outcome.operations.iter().flat_map(|op| &op.timings) {
        let slot = match step.step {
            ExecStep::Read | ExecStep::Check | ExecStep::After => &mut timing.read_ms,
            ExecStep::Plan => &mut timing.plan_ms,
            ExecStep::Apply | ExecStep::Verify => &mut timing.apply_ms,
            _ => continue,
        };
        *slot = Some(slot.unwrap_or(0) + millis(step.elapsed));
    }
    timing
}

/// Page of records of a result: the records, or a single value as one `row`
/// record with the field `value`.
fn records_page(
    result: &ResultData,
    skip: &[RecordKind],
    empty_kind: Option<RecordKind>,
) -> Option<RecordsPage> {
    let rows: Vec<Record> = match &result.value {
        Some(value) => vec![Record::new(RecordKind::Row).with("value", value.clone())],
        None => result
            .records
            .iter()
            .filter(|record| !skip.contains(&record.kind))
            .cloned()
            .collect(),
    };
    if rows.is_empty() && !skip.is_empty() && result.header.is_none() {
        return None;
    }
    let record_type = result
        .header
        .as_ref()
        .or_else(|| rows.first())
        .map(|record| record.kind)
        .or(empty_kind)
        .unwrap_or(RecordKind::Entry);
    Some(RecordsPage {
        record_type,
        matched: Some(rows.len() as u64),
        header: result.header.clone(),
        rows,
    })
}

/// Kind of the records of an empty result of a program with one pipeline:
/// the first record kind that the catalog gives as the output of the last
/// stage, which is its main output (`search` lists `match` before `entry`).
/// A stage that passes on the records of its input (`filter`, `sort`) takes
/// the kind of the stage before it. A program with several statements, or a
/// stage whose first output is neither a record kind nor its input, gives
/// `None`.
fn empty_record_kind(registry: &Registry, bound: &BoundDocument) -> Option<RecordKind> {
    use nurt_contracts::spec::IoSpec;
    let [BoundStatement::Pipeline(pipeline)] = bound.program.statements.as_slice() else {
        return None;
    };
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    for stage in head.into_iter().chain(&pipeline.stages).rev() {
        match registry.command(&stage.name)?.output.first()? {
            IoSpec::Record(name) => {
                return serde_json::from_value(serde_json::Value::String(name.clone())).ok();
            }
            IoSpec::Same => {}
            _ => return None,
        }
    }
    None
}

/// Kind and effect of every pipeline of a bound program, in program order.
fn pipeline_kinds(bound: &BoundDocument) -> Vec<ProgramKind> {
    bound
        .program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            BoundStatement::Pipeline(pipeline) => {
                let head = match &pipeline.head {
                    BoundHead::Stage(stage) => Some(stage),
                    _ => None,
                };
                let effect = head
                    .into_iter()
                    .chain(&pipeline.stages)
                    .rev()
                    .find(|stage| stage.phase.is_effect())
                    .map(|stage| stage.name.clone());
                let changing = effect.is_some();
                let kind = effect
                    .or_else(|| head.map(|stage| stage.name.clone()))
                    .unwrap_or_else(|| PROGRAM_KIND.to_owned());
                Some(ProgramKind { kind, changing })
            }
            _ => None,
        })
        .collect()
}

/// Attaches the reports of the pipelines of a script to the response and
/// replaces the text of the program by the text of its pipelines, one result
/// each in the order of the source, followed by the lines that concern the
/// program as a whole (see [`program_lines`]).
fn attach_pipelines(response: &mut Response, pipelines: &[Report], options: &RequestOptions) {
    let mut blocks: Vec<String> = Vec::new();
    for report in pipelines {
        let part = respond_with(report, options);
        if let Some(extra) = part.rendered {
            blocks.push(extra.text);
        }
        response.reports.push(part.report);
    }
    if let Some(rendered) = response.rendered.as_mut()
        && !blocks.is_empty()
    {
        let program = program_lines(&rendered.text);
        if !program.is_empty() {
            blocks.push(program);
        }
        rendered.text = blocks.join("\n");
    }
}

/// Lines of the text of a script that belong to the program and to none of
/// its pipelines: the corrections, the program that ran, the defaulted
/// parameters and the timing. The verdict line, the notable and the
/// irreversible effects of the operations are written with their own
/// pipelines, so the program does not give a result of its own.
fn program_lines(text: &str) -> String {
    const OWN: [&str; 4] = ["corrected:", "ran:", "defaulted ", "timing "];
    let mut kept: Vec<&str> = Vec::new();
    let mut listing = false;
    for line in text.lines() {
        let heads = OWN.iter().any(|head| line.starts_with(head));
        let continued = listing && line.starts_with(' ');
        listing = line.starts_with("corrected:") || continued;
        if heads || continued {
            kept.push(line);
        }
    }
    kept.join("\n")
}

/// Report of one pipeline of a script, with its own kind, status, error and
/// records.
fn pipeline_report(
    ctx: &ReportContext,
    program: &ProgramKind,
    operation: OperationOutcome,
) -> Result<Report, Error> {
    let status = operation.status;
    let error = operation.error.clone();
    let index = operation.index;
    let mut builder = if program.changing {
        ReportBuilder::changing(ctx, program.kind.clone(), status)
    } else {
        ReportBuilder::reading(ctx, program.kind.clone(), status)
    };
    builder = add_operation(builder, operation, Some(index), status, None);
    if let Some(error) = error {
        builder = builder.error(error);
    }
    builder.build().map_err(|violation| {
        Error::new(
            ErrorCode::Internal,
            format!("the report of a pipeline breaks a rule of the format: {violation}"),
        )
    })
}

/// Report of an executed program: the changes, notable and irreversible
/// effects of every operation, the error that ended the execution and, for
/// a program with a single operation, its records. A script with several
/// operations yields the report of the program without records and one
/// report per pipeline, in order, each with the records of its own pipeline.
fn report_of(
    ctx: &ReportContext,
    program: &ProgramKind,
    compiled: &Compiled,
    outcome: Outcome,
    timing: Option<Timing>,
    text: Option<&str>,
    empty_kind: Option<RecordKind>,
) -> Result<(Report, Vec<Report>), Error> {
    let Outcome {
        status,
        error,
        operations,
        exit,
        trace,
        ..
    } = outcome;
    let mut pipelines = Vec::new();
    if operations.len() > 1 {
        let kinds = pipeline_kinds(&compiled.bound);
        for operation in &operations {
            let own = kinds.get(operation.index as usize).unwrap_or(program);
            pipelines.push(pipeline_report(ctx, own, operation.clone())?);
        }
    }
    let several = !pipelines.is_empty();
    let mut builder = if program.changing {
        ReportBuilder::changing(ctx, program.kind.clone(), status)
    } else {
        ReportBuilder::reading(ctx, program.kind.clone(), status)
    };
    if let Some(effect) = effect_kind_of(&compiled.bound) {
        builder = builder.effect(effect);
    }
    if !compiled.corrections.is_empty() {
        builder = builder.corrections(compiled.corrections.clone());
        if let Some(ran) = &compiled.ran {
            builder = builder.ran(ran.clone());
        }
    }
    if let Some(hash) = &compiled.ast_hash {
        builder = builder.ast_hash(hash.clone());
    }
    let last = operations
        .last()
        .map(|operation| operation.index)
        .filter(|_| !several);
    let parts: Vec<ReportPart> = operations
        .iter()
        .filter_map(|operation| operation.construct.as_ref())
        .flat_map(|construct| construct.parts.clone())
        .collect();
    for operation in operations {
        builder = if several {
            add_shared_operation(builder, operation)
        } else {
            add_operation(builder, operation, last, status, empty_kind)
        };
    }
    if !parts.is_empty() {
        builder = builder.parts(parts);
    }
    if let Some(error) = error {
        builder = builder.error(error);
    }
    if let Some(code) = exit {
        builder = builder.exit(code);
    }
    if !trace.is_empty() {
        builder = builder.trace(trace_lines(&trace, text));
    }
    if let Some(timing) = timing {
        builder = builder.timing(timing);
    }
    let report = builder.build().map_err(|violation| {
        Error::new(
            ErrorCode::Internal,
            format!("the report of the program breaks a rule of the format: {violation}"),
        )
    })?;
    let mut report = report;
    report.projected = !several && ends_in_select(&compiled.bound);
    Ok((report, pipelines))
}

/// The lines of the trace of an execution: `+` once more for every enclosing
/// block, the line of the statement and, for the start of a statement, its
/// first line as written, for a decision the note of the executor.
fn trace_lines(entries: &[TraceEntry], text: Option<&str>) -> Vec<String> {
    let source: Vec<&str> = text.map(|text| text.lines().collect()).unwrap_or_default();
    entries
        .iter()
        .map(|entry| {
            let marks = "+".repeat(entry.depth as usize + 1);
            let shown = match &entry.note {
                Some(note) => note.clone(),
                None => source
                    .get((entry.line as usize).saturating_sub(1))
                    .map_or_else(String::new, |line| line.trim().to_owned()),
            };
            format!("{marks} L{}  {shown}", entry.line)
                .trim_end()
                .to_owned()
        })
        .collect()
}

/// Whether the last pipeline of a bound program has a `select` stage, so its
/// records hold exactly the fields the program named.
fn ends_in_select(bound: &BoundDocument) -> bool {
    bound
        .program
        .statements
        .iter()
        .rev()
        .find_map(|statement| match statement {
            BoundStatement::Pipeline(pipeline) => Some(pipeline),
            _ => None,
        })
        .is_some_and(|pipeline| pipeline.stages.iter().any(|stage| stage.name == "select"))
}

/// Adds to the report of a script with several pipelines what belongs to the
/// program as a whole: the notable and irreversible effects of the
/// operations. The changes, the operation number and the records belong to
/// the report of their own pipeline and are not repeated here.
fn add_shared_operation<'c>(
    builder: ReportBuilder<'c>,
    operation: OperationOutcome,
) -> ReportBuilder<'c> {
    let OperationOutcome {
        effect, notable, ..
    } = operation;
    let builder = builder.notes(notable);
    match effect {
        Some(effect) => builder
            .notes(effect.notable)
            .irreversible_entries(effect.irreversible),
        None => builder,
    }
}

/// Whether the effect of an operation has a list of targets, so that an
/// empty list is worth a `nothing_matched`.
///
/// A command that selects targets lists them as changes, or states their
/// number in its `effect` record. A command whose `effect` record states no
/// number (`git.fetch`), or states a number above zero without changes
/// (`suspend`, `stop`, `trash.purge`), acts on something that is not a list
/// of paths or records it could have missed, and the report does not say that
/// nothing matched. An operation without an `effect` record keeps the rule of
/// the report: no changes, no targets. An operation whose result opens with an
/// `analysis` header (`analyze.check`) only reads the project: it changes
/// nothing, so it has no targets to miss.
fn lists_targets(operation: &OperationOutcome) -> bool {
    if operation
        .result
        .header
        .as_ref()
        .is_some_and(|header| header.kind == RecordKind::Analysis)
    {
        return false;
    }
    let Some(effect) = &operation.effect else {
        return true;
    };
    // An exchange with the network (`ws.connect`, `net.tcp`, `net.udp`,
    // `http.serve`) returns what it received as records of its own kind and
    // changes no listed target: its records are its outcome, not a selection
    // that came out empty.
    let exchanged = effect.changes.is_empty()
        && !operation.result.records.is_empty()
        && operation
            .result
            .records
            .iter()
            .all(|record| record.kind == RecordKind::Map);
    if exchanged {
        return false;
    }
    targets_listed(
        !effect.changes.is_empty(),
        effect.preview.iter().chain(&operation.result.records),
    )
}

/// The number of targets that the `effect` records of an operation state
/// when the operation lists no changes: the entries that `trash.pin` pinned,
/// the processes that `suspend` stopped. The report counts them as targets.
///
/// The planned records of the preview and the records of the result describe
/// the same targets, so they are not added up: the result counts when it has
/// `effect` records with the field `targets`, the preview otherwise.
fn stated_targets(operation: &OperationOutcome) -> u64 {
    let stated = |records: &mut dyn Iterator<Item = &Record>| -> Option<u64> {
        let mut total: Option<u64> = None;
        for record in records.filter(|record| record.kind == RecordKind::Effect) {
            if let Some(Value::Int(number)) = record.get("targets") {
                let number = u64::try_from(*number).unwrap_or(0);
                total = Some(total.unwrap_or(0).saturating_add(number));
            }
        }
        total
    };
    stated(&mut operation.result.records.iter())
        .or_else(|| {
            stated(
                &mut operation
                    .effect
                    .iter()
                    .flat_map(|effect| effect.preview.iter()),
            )
        })
        .unwrap_or(0)
}

/// [`lists_targets`] for an effect with or without changes and the records
/// that describe it.
fn targets_listed<'r>(has_changes: bool, records: impl Iterator<Item = &'r Record>) -> bool {
    if has_changes {
        return true;
    }
    let mut stated = false;
    let mut count: Option<u64> = None;
    for record in records {
        // `trash.limits` without limits reports the state of the log: it
        // selects nothing, so an empty selection is not its outcome.
        if record.kind == RecordKind::LogState {
            return false;
        }
        if record.kind != RecordKind::Effect {
            continue;
        }
        stated = true;
        if let Some(Value::Int(number)) = record.get("targets") {
            let number = u64::try_from(*number).unwrap_or(0);
            count = Some(count.unwrap_or(0).saturating_add(number));
        }
    }
    !stated || count == Some(0)
}

/// Number of the entry that `undo` or `redo` recorded inside the log
/// store, which is the field `op` of their `effect` record. The other commands
/// record their entry through the transaction of the executor and have a
/// handle with the number.
fn recorded_op(records: &[Record]) -> Option<u64> {
    records
        .iter()
        .filter(|record| record.kind == RecordKind::Effect)
        .find_map(|record| {
            let named = matches!(
                record.get("kind"),
                Some(Value::Text(kind)) if kind == "undo" || kind == "redo"
            );
            match record.get("op") {
                Some(Value::Int(op)) if named => u64::try_from(*op).ok(),
                _ => None,
            }
        })
}

/// Number of the entry that a run recorded on its own, which is the field
/// `op` of its `exec` record. A run that is not joined to the transaction of
/// the executor keeps its changes in an entry of its own, and the handle of
/// the executor then names no entry.
fn run_op(records: &[Record]) -> Option<u64> {
    records
        .iter()
        .filter(|record| record.kind == RecordKind::Exec)
        .find_map(|record| match record.get("op") {
            Some(Value::Int(op)) => u64::try_from(*op).ok(),
            _ => None,
        })
}

/// Counter of an `effect` record that states how many edits an engine made.
fn engine_counter(records: &[Record], name: &str) -> Option<u64> {
    records
        .iter()
        .filter(|record| record.kind == RecordKind::Effect)
        .find_map(|record| match record.get("summary") {
            Some(Value::Map(counters)) => match counters.get(name) {
                Some(Value::Int(count)) => u64::try_from(*count).ok(),
                _ => None,
            },
            _ => None,
        })
}

/// Hands the counters `lsp_edits` and `syntax_edits` of the `effect` record
/// of an operation to the report, which names the engine in its first line.
fn with_engine_edits<'c>(builder: ReportBuilder<'c>, records: &[Record]) -> ReportBuilder<'c> {
    let lsp = engine_counter(records, "lsp_edits");
    let syntax = engine_counter(records, "syntax_edits");
    if lsp.is_none() && syntax.is_none() {
        return builder;
    }
    builder.engine_edits(lsp, syntax)
}

/// Adds an operation to the report. The changes of an effect that was not
/// applied are a plan: a preview lists them, and a failed program does not,
/// because the rollback left none of them behind.
fn add_operation<'c>(
    mut builder: ReportBuilder<'c>,
    operation: OperationOutcome,
    last: Option<u32>,
    status: ReportStatus,
    empty_kind: Option<RecordKind>,
) -> ReportBuilder<'c> {
    if !lists_targets(&operation) {
        builder = builder
            .lists_targets(false)
            .stated_targets(stated_targets(&operation));
    }
    let OperationOutcome {
        index,
        result,
        effect,
        notable,
        ..
    } = operation;
    builder = builder.notes(notable);
    if status != ReportStatus::Failed {
        builder = with_engine_edits(builder, &result.records);
    }
    let is_last = last == Some(index);
    let mut skip: &[RecordKind] = &[];
    if let Some(effect) = effect {
        let undone = status == ReportStatus::Failed && !effect.applied;
        builder = builder
            .notes(effect.notable)
            .irreversible_entries(effect.irreversible);
        if !undone {
            if let Some(scope) = deletion_scope(
                effect
                    .changes
                    .iter()
                    .filter(|facts| {
                        facts.change.action == ChangeAction::Delete
                            && facts.entry == Some(nurt_contracts::fs::FileKind::File)
                    })
                    .map(|facts| facts.change.path.as_str()),
            ) {
                builder = builder.scope_directory(scope);
            }
            builder = builder.changes(effect.changes.into_iter().map(|facts| {
                let target =
                    TargetChange::observed(facts.change, facts.entry, facts.replaced_existing);
                match facts.inside {
                    Some((files, directories)) => target.with_content(files, directories),
                    None => target,
                }
            }));
        }
        if let Some(op) = effect.handle.as_ref().and_then(|handle| handle.op) {
            builder = builder.op(op.0);
        } else if let Some(op) = recorded_op(&result.records) {
            builder = builder.op(op);
        } else if let Some(op) = run_op(&result.records) {
            builder = builder.op(op);
        }
        skip = &[RecordKind::Effect, RecordKind::Exec, RecordKind::Job];
        if is_last {
            for record in &result.records {
                builder = match record.kind {
                    RecordKind::Exec => builder.exec(record.clone()),
                    RecordKind::Job => builder.job(record.clone()),
                    // The effect of a repository operation (the move of the
                    // head, the conflicts left) is the record of the report
                    // that the first line states.
                    RecordKind::Effect => match record.get("git") {
                        Some(Value::Record(git)) => builder.git(git.clone()),
                        _ => match preview_conflicts(record) {
                            Some(entry) => builder.notes(vec![entry]),
                            None => builder,
                        },
                    },
                    _ => builder,
                };
            }
        }
    }
    if is_last && let Some(page) = records_page(&result, skip, empty_kind) {
        builder = builder.records(page);
    }
    builder
}

/// Largest number of entries counted below the directory of a deletion for
/// the deleted share of `mass_delete`; a larger tree is not measured.
const SCOPE_COUNT_LIMIT: u64 = 100_000;

/// The directory that holds every deleted path, with the number of files it
/// held before the operation (the files left in it and the deleted ones), so
/// that `mass_delete` measures the deleted share of that directory
/// (`report.notable.mass_ratio`). `None` without deletions, for a tree larger
/// than [`SCOPE_COUNT_LIMIT`] or when the directory cannot be read.
fn deletion_scope<'a>(deleted: impl Iterator<Item = &'a str>) -> Option<ScopeDirectory> {
    let mut count = 0_u64;
    let mut common: Option<PathBuf> = None;
    for path in deleted {
        count += 1;
        let parent = Path::new(path).parent()?.to_path_buf();
        common = Some(match common {
            None => parent,
            Some(known) => known
                .ancestors()
                .find(|ancestor| parent.starts_with(ancestor))?
                .to_path_buf(),
        });
    }
    let directory = common?;
    let left = count_files(&directory, SCOPE_COUNT_LIMIT)?;
    let text = directory.to_str()?.to_owned();
    Some(ScopeDirectory::new(text, left.saturating_add(count)))
}

/// Number of files below `directory`, without following links; `None` past
/// `limit` entries or when a directory cannot be read.
fn count_files(directory: &Path, limit: u64) -> Option<u64> {
    let mut files = 0_u64;
    let mut seen = 0_u64;
    let mut pending = vec![directory.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).ok()? {
            let entry = entry.ok()?;
            seen += 1;
            if seen > limit {
                return None;
            }
            let kind = entry.file_type().ok()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                files += 1;
            }
        }
    }
    Some(files)
}

/// The notice of the conflicts that the preview of an `undo` or `redo` found:
/// entries that a later operation or an edit outside Nurt changed since, which
/// the undo itself refuses with `E_LOG_CONFLICT`. The preview shows them
/// as the undo would, with their paths, so that it does not promise a success
/// that the call cannot keep.
fn preview_conflicts(record: &Record) -> Option<NotableEntry> {
    let Some(Value::Map(after)) = record.get("after") else {
        return None;
    };
    let Some(Value::List(conflicts)) = after.get("conflicts") else {
        return None;
    };
    if conflicts.is_empty() {
        return None;
    }
    let paths: Vec<String> = conflicts
        .iter()
        .filter_map(|conflict| match conflict {
            Value::Map(fields) => match fields.get("path") {
                Some(Value::Path(path) | Value::Text(path)) => Some(path.clone()),
                _ => None,
            },
            _ => None,
        })
        .take(5)
        .collect();
    let mut entry = NotableEntry::new(Notable::Conflicts);
    entry.count = u64::try_from(conflicts.len()).ok();
    entry.detail = Some(format!(
        "the undo would be refused with E_LOG_CONFLICT: {} item(s) differ from the log{}{}; \
         `on_conflict: include_later`, `force` or `restore` decide what to do",
        conflicts.len(),
        if paths.is_empty() { "" } else { ": " },
        paths.join(", ")
    ));
    Some(entry)
}

/// Report of a program that failed before execution, assembled by the report
/// rules for a reading or a changing program, with the corrections applied
/// to its text.
fn failure(
    ctx: &ReportContext,
    program: &ProgramKind,
    compiled: Option<&Compiled>,
    error: Error,
) -> Report {
    let builder = if program.changing {
        ReportBuilder::changing(ctx, program.kind.clone(), ReportStatus::Failed)
    } else {
        ReportBuilder::reading(ctx, program.kind.clone(), ReportStatus::Failed)
    };
    let mut builder = builder.error(error.clone());
    if let Some(compiled) = compiled.filter(|compiled| !compiled.corrections.is_empty()) {
        builder = builder.corrections(compiled.corrections.clone());
        if let Some(ran) = &compiled.ran {
            builder = builder.ran(ran.clone());
        }
    }
    builder
        .build()
        .unwrap_or_else(|_| failed_report(&program.kind, error))
}

/// Characters of the text of a response: the `budget_chars` that the call
/// gave, else `output.budget_chars` of the configuration; `0` is no limit.
fn text_budget(prepared: &Prepared) -> u64 {
    prepared
        .options
        .budget_chars
        .unwrap_or_else(|| u64::from(prepared.config.config().output.budget()))
}

/// Whether the text of a response is given whole, whatever the budget says.
/// The budget cuts the text of every response, a `run`, a change and an error
/// included; only a length that the call gave with `max_chars` is the call's
/// own decision and leaves the text whole.
fn gives_whole_text(asked_max_chars: bool) -> bool {
    asked_max_chars
}

/// Page size of the first response. A call that gave `limit` gets exactly
/// that many records or changes. A call that gave none gets the default page,
/// and a result of up to a page and half of it is given whole: a result a
/// little longer than a page then costs one call instead of a page and a call
/// of `next` for the few that are left.
fn first_page_limit(report: &Report, prepared: &Prepared) -> u32 {
    let limit = prepared.options.limit();
    if prepared.asked_limit {
        return limit;
    }
    let items = report
        .records
        .as_ref()
        .map_or(0, |records| records.rows.len())
        .max(report.changes.len());
    let items = u64::try_from(items).unwrap_or(u64::MAX);
    if items > u64::from(limit) && items <= whole_limit(u64::from(limit)) {
        u32::try_from(items).unwrap_or(limit)
    } else {
        limit
    }
}

/// Size of a part that `next` gives when the call gives no count, in the unit
/// of the continuation. A part of records or of text is the size of the first
/// response. A part of lines is the `limit` that the call gave, or else as
/// many lines as `output.first_chars` holds at [`LINE_CHARS`] characters a line
/// (1000 with the default; the default of the key when the key is `0`), and
/// never fewer than the first response showed, so that the output of a long
/// `run` is not read a few lines at a time.
fn default_part(request: &ContinuationRequest, prepared: &Prepared) -> u64 {
    if request.unit != ContinuationUnit::Lines {
        return request.shown;
    }
    let lines = if prepared.asked_limit {
        u64::from(prepared.options.limit())
    } else {
        let configured = text_budget(prepared);
        let chars = if configured == 0 {
            u64::from(nurt_contracts::config::OutputConfig::default().budget_chars)
        } else {
            configured
        };
        (chars / LINE_CHARS).max(1)
    };
    lines.max(request.shown)
}

/// The line that ends a part of the text of a response: the characters given
/// so far out of all, the lines of the first part when `lines` gives them, and
/// the calls that read the next part and the whole rest. A part that ends the
/// text while a continuation of another unit is left names only that call.
fn part_summary(continuation: &Continuation, lines: Option<(usize, usize)>) -> String {
    let more = continuation.more_text();
    let call = more.strip_prefix("more: ").unwrap_or(&more);
    if continuation.unit != ContinuationUnit::Chars {
        return format!("[end of this text; {more}]");
    }
    let total = continuation
        .shown
        .saturating_add(u64::try_from(continuation.remaining).unwrap_or(0));
    let counted = match lines {
        Some((shown, all)) => format!(
            "{} of {total} chars, {shown} of {all} lines",
            continuation.shown
        ),
        None => format!("{} of {total} chars", continuation.shown),
    };
    format!("[{counted}; {more}, the rest: {call} all]")
}

/// Response with the result rendered for the options of the request; the
/// messages and notes of the report are put into the requested language
/// first.
pub(crate) fn respond_with(report: &Report, options: &RequestOptions) -> Response {
    let call_error = report.error.as_ref().and_then(usage_of).is_some();
    let polish = options.language == Some(Language::Pl);
    if !call_error && !polish {
        return respond(report, &RenderOptions::from_request(options));
    }
    let mut shaped = report.clone();
    shaped.error = shaped.error.take().map(with_usage);
    if polish {
        nurt_help::translate::localize(&mut shaped, Language::Pl);
    }
    respond(&shaped, &RenderOptions::from_request(options))
}

/// The error as a caller gets it: a call error with the signature of its
/// command, and the message in `language`.
fn localized(error: Error, language: Language) -> Error {
    let mut error = with_usage(error);
    nurt_help::translate::localize_error(&mut error, language);
    error
}

/// The error with the signature of its command in `details`, when it is a
/// call error of a command of the catalog.
fn with_usage(mut error: Error) -> Error {
    if let Some(usage) = usage_of(&error) {
        error
            .details
            .insert(USAGE_DETAIL.to_owned(), Json::from(usage));
    }
    error
}

/// The signature of the command that a call error names as its help topic:
/// the command name, the positional parameters and every named parameter,
/// with the defaults and values while the line stays short. `None` for an
/// error of another code, for a topic that is not a command of
/// the catalog (a function of the program, a script parameter) and for an
/// error that already carries a signature.
fn usage_of(error: &Error) -> Option<String> {
    if !CALL_FORM_CODES.contains(&error.code()) || error.details.contains_key(USAGE_DETAIL) {
        return None;
    }
    let catalog = nurt_help::catalog::Catalog::embedded().ok()?;
    let command = catalog.command(error.help.as_deref()?)?;
    Some(nurt_help::signature::usage(command))
}

pub(crate) fn failed_report(kind: &str, error: Error) -> Report {
    let mut report = Report::new(ReportStatus::Failed, kind);
    report.error = Some(error);
    report
}

/// The remainder of a reading result: the records that the first page
/// leaves out, the lines of the first page that stages cut (`cuts`, as far as
/// the page shows them) and the cursor of a query that continues after the
/// records; `None` when nothing is left and nothing was cut.
fn records_request(
    report: &Report,
    limit: u32,
    resume: Option<String>,
    cuts: &[CutLine],
) -> Option<ContinuationRequest> {
    let rows = &report.records.as_ref()?.rows;
    if !report.changes.is_empty() {
        return None;
    }
    let size = usize::try_from(limit).unwrap_or(usize::MAX).max(1);
    let shown = rows.len().min(size);
    let (shown_rows, rest_rows) = rows.split_at(shown);
    let rest = rest_rows.to_vec();
    let cut: Vec<CutLine> = cuts
        .iter()
        .filter(|line| {
            shown_rows.iter().any(|row| {
                row.get("path").and_then(Value::as_str) == Some(line.path.as_str())
                    && match row.get("no") {
                        Some(Value::Int(no)) => u64::try_from(*no).ok() == Some(line.no),
                        _ => true,
                    }
            })
        })
        .cloned()
        .collect();
    if rest.is_empty() && cut.is_empty() && resume.is_none() {
        return None;
    }
    Some(ContinuationRequest {
        id: None,
        unit: ContinuationUnit::Records,
        shown: u64::try_from(shown).unwrap_or(u64::MAX),
        remaining: if resume.is_some() {
            -1
        } else {
            i64::try_from(rest.len()).unwrap_or(i64::MAX)
        },
        cut_lines: u64::try_from(cut.len()).unwrap_or(u64::MAX),
        source: ContinuationSource::Records {
            rows: rest,
            cut,
            resume,
        },
    })
}

/// Runs the program of a continuation again from its cursor, for `next`.
struct EngineRunner(Engine);

impl ResumeRunner for EngineRunner {
    fn resume(&self, program: &str, resume: ResumeOverride) -> Result<ResumedPart, Error> {
        self.0.resume_part(program, resume)
    }
}

impl EvalRunner for EngineRunner {
    fn eval(&self, program: &str, base: Option<&str>) -> Result<Vec<Record>, Error> {
        self.0.eval_program(program, base)
    }
}

thread_local! {
    /// Number of `eval` calls that run on this thread, one inside the other.
    static EVAL_DEPTH: Cell<u32> = const { Cell::new(0) };
}

fn has_items(report: &Report) -> bool {
    !report.changes.is_empty()
        || report
            .records
            .as_ref()
            .is_some_and(|records| !records.rows.is_empty())
}

fn strip_items(report: &mut Report) {
    if let Some(records) = report.records.as_mut() {
        records.rows.clear();
    }
    report.changes.clear();
    report.diff.clear();
    if let Some(targets) = report.targets.as_mut()
        && targets.listed.is_some()
    {
        targets.listed = Some(0);
    }
}

fn save_result(path: &str, report: &Report) -> Result<(), Error> {
    let mut bytes = serde_json::to_vec_pretty(report)
        .map_err(|error| Error::new(ErrorCode::Internal, error.to_string()))?;
    bytes.push(b'\n');
    write_atomic(std::path::Path::new(path), &bytes).map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!("cannot write the result to `{path}`: {error}"),
        )
        .with_found(path)
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use nurt_contracts::value::Value;
    use nurt_testkit::clock::VirtualClock;
    use nurt_testkit::host::TestHost;

    use super::*;

    fn engine(state: &std::path::Path) -> Engine {
        Engine::open(
            EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
                .with_sources(ConfigSources::isolated())
                .with_state_dir(state),
        )
        .unwrap()
    }

    fn removal(count: usize) -> Report {
        let changes: Vec<_> = (0..count)
            .map(|index| json!({"path": format!("/srv/build/f{index}.tmp"), "action": "delete"}))
            .collect();
        serde_json::from_value(json!({
            "nurt": "1.0", "status": "ok", "kind": "remove", "op": 3,
            "targets": {"count": count, "listed": count},
            "summary": {"files_deleted": count},
            "changes": changes
        }))
        .unwrap()
    }

    fn prepared(engine: &Engine, options: RequestOptions) -> Prepared {
        engine
            .prepare(&Request::program("remove").with_options(options))
            .unwrap()
    }

    #[test]
    fn reading_pages_never_runs_the_program_again() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let runs = AtomicUsize::new(0);
        let run_removal = || {
            runs.fetch_add(1, Ordering::SeqCst);
            removal(120)
        };
        let options = RequestOptions {
            limit: Some(50),
            ..RequestOptions::default()
        };
        let program = ProgramRef::of(&json!(["remove"]), None);
        let first = engine.finish(
            run_removal(),
            &prepared(&engine, options.clone()),
            Some(&program),
            Duration::ZERO,
        );
        assert_eq!(first.report.changes.len(), 50);
        first.validate().unwrap();
        let cursor = first.report.next_cursor.clone().unwrap();
        let second = engine.page(&cursor, &options);
        let again = engine.page(&cursor, &options);
        assert_eq!(second, again);
        assert_eq!(second.report.changes.len(), 50);
        second.validate().unwrap();
        let third = engine.page(second.report.next_cursor.as_deref().unwrap(), &options);
        assert_eq!(third.report.changes.len(), 20);
        assert!(third.report.next_cursor.is_none());
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn saved_results_name_the_result_file() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let file = temp.path().join("result.json");
        let options = RequestOptions {
            save_to: Some(file.to_string_lossy().into_owned()),
            verbosity: Some(Verbosity::Detailed),
            ..RequestOptions::default()
        };
        let response = engine.finish(
            removal(3),
            &prepared(&engine, options),
            Some(&ProgramRef::of(&json!(["remove"]), None)),
            Duration::ZERO,
        );
        let report = &response.report;
        assert_eq!(report.result_file.as_deref(), file.to_str());
        assert!(report.changes.is_empty());
        assert!(report.timing.is_some());
        response.validate().unwrap();
        let saved: Report = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved.changes.len(), 3);
    }

    #[test]
    fn unwritable_result_file_is_reported_in_the_report() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let blocker = temp.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let options = RequestOptions {
            save_to: Some(blocker.join("result.json").to_string_lossy().into_owned()),
            ..RequestOptions::default()
        };
        let response = engine.finish(
            removal(2),
            &prepared(&engine, options),
            None,
            Duration::ZERO,
        );
        assert_eq!(response.report.error.as_ref().unwrap().code, ErrorCode::Io);
        assert_eq!(response.report.changes.len(), 2);
        assert_eq!(response.report.status, ReportStatus::Failed);
        assert!(response.report.error.as_ref().unwrap().effect_applied);
    }

    #[test]
    fn unwritable_result_file_fails_a_preview_that_changed_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let blocker = temp.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let options = RequestOptions {
            save_to: Some(blocker.join("result.json").to_string_lossy().into_owned()),
            ..RequestOptions::default()
        };
        let mut preview = removal(2);
        preview.status = ReportStatus::Planned;
        preview.op = None;
        let response = engine.finish(preview, &prepared(&engine, options), None, Duration::ZERO);
        assert_eq!(response.report.status, ReportStatus::Failed);
        let error = response.report.error.as_ref().unwrap();
        assert_eq!(error.code, ErrorCode::Io);
        assert!(!error.effect_applied);
    }

    fn rename_effect(counter: &str, edits: u64) -> Record {
        let counters = [("replacements", edits), (counter, edits)]
            .into_iter()
            .map(|(name, count)| (name.to_owned(), Value::Int(i64::try_from(count).unwrap())))
            .collect();
        Record::new(RecordKind::Effect).with("summary", Value::Map(counters))
    }

    #[test]
    fn engine_counters_are_read_from_the_summary_of_the_effect_record() {
        let records = [rename_effect("lsp_edits", 7)];
        assert_eq!(engine_counter(&records, "lsp_edits"), Some(7));
        assert_eq!(engine_counter(&records, "syntax_edits"), None);
        let records = [rename_effect("syntax_edits", 3)];
        assert_eq!(engine_counter(&records, "syntax_edits"), Some(3));
        assert_eq!(engine_counter(&[], "lsp_edits"), None);
    }

    #[test]
    fn engine_edits_reach_the_summary_of_the_report() {
        let ctx = ReportContext::default();
        let records = [rename_effect("syntax_edits", 3)];
        let builder = ReportBuilder::changing(&ctx, "code.rename", ReportStatus::Ok);
        let report = with_engine_edits(builder, &records).build().unwrap();
        let summary = report.summary.unwrap();
        assert_eq!(summary.syntax_edits, Some(3));
        assert_eq!(summary.lsp_edits, None);
    }

    #[test]
    fn single_value_is_listed_as_one_row() {
        let page = records_page(&ResultData::from_value(Value::Int(3)), &[], None).unwrap();
        assert_eq!(page.record_type, RecordKind::Row);
        assert_eq!(page.matched, Some(1));
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0].get("value"), Some(&Value::Int(3)));
    }

    #[test]
    fn records_of_the_effect_are_left_out_of_the_rows() {
        let mut result = ResultData::from_records(vec![Record::new(RecordKind::Effect)]);
        assert!(records_page(&result, &[RecordKind::Effect], None).is_none());
        result.header = Some(Record::new(RecordKind::TestRun));
        let page = records_page(&result, &[RecordKind::Effect], None).unwrap();
        assert_eq!(page.record_type, RecordKind::TestRun);
        assert!(page.rows.is_empty());
    }

    #[test]
    fn report_kind_of_a_request_without_a_program_follows_its_input() {
        assert_eq!(input_kind(&Request::cursor("c_1")), PAGE_KIND);
        assert_eq!(input_kind(&Request::accept("c1")), ACCEPT_KIND);
        assert_eq!(input_kind(&Request::program("find")), PROGRAM_KIND);
    }

    fn engine_with(overrides: &str, state: &std::path::Path) -> Engine {
        Engine::open(
            EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
                .with_sources(
                    ConfigSources::isolated()
                        .with_overrides(crate::config::toml_table(overrides, "test").unwrap()),
                )
                .with_state_dir(state),
        )
        .unwrap()
    }

    #[test]
    fn results_dir_receives_the_full_result() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("results");
        let overrides = format!(
            "[output]\nresults_dir = {:?}\n",
            dir.to_string_lossy().replace('\\', "/")
        );
        let engine = engine_with(&overrides, &temp.path().join("state"));
        let first = engine.finish(
            removal(3),
            &prepared(&engine, RequestOptions::default()),
            None,
            Duration::ZERO,
        );
        let second = engine.finish(
            removal(2),
            &prepared(&engine, RequestOptions::default()),
            None,
            Duration::ZERO,
        );
        let named = |response: &Response| response.report.result_file.clone().unwrap();
        assert_ne!(named(&first), named(&second));
        assert!(first.report.changes.is_empty());
        first.validate().unwrap();
        let saved: Report = serde_json::from_slice(&std::fs::read(named(&first)).unwrap()).unwrap();
        assert_eq!(saved.changes.len(), 3);
        assert!(std::path::Path::new(&named(&second)).starts_with(&dir));
    }

    #[test]
    fn save_to_takes_precedence_over_results_dir() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("results");
        let overrides = format!(
            "[output]\nresults_dir = {:?}\n",
            dir.to_string_lossy().replace('\\', "/")
        );
        let engine = engine_with(&overrides, &temp.path().join("state"));
        let file = temp.path().join("chosen.json");
        let options = RequestOptions {
            save_to: Some(file.to_string_lossy().into_owned()),
            ..RequestOptions::default()
        };
        let response = engine.finish(
            removal(2),
            &prepared(&engine, options),
            None,
            Duration::ZERO,
        );
        assert_eq!(response.report.result_file.as_deref(), file.to_str());
        assert!(!dir.exists());
    }

    #[test]
    fn results_without_items_are_not_saved_to_results_dir() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("results");
        let overrides = format!(
            "[output]\nresults_dir = {:?}\n",
            dir.to_string_lossy().replace('\\', "/")
        );
        let engine = engine_with(&overrides, &temp.path().join("state"));
        let response = engine.finish(
            removal(0),
            &prepared(&engine, RequestOptions::default()),
            None,
            Duration::ZERO,
        );
        assert!(response.report.result_file.is_none());
        assert!(!dir.exists());
    }

    #[test]
    fn changed_project_file_reloads_the_cached_configuration() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        let file = project.join(nurt_contracts::config::PROJECT_FILE_NAME);
        std::fs::write(&file, "[report]\nmass_threshold = 11\n").unwrap();
        let engine = Engine::open(
            EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
                .with_sources(ConfigSources::isolated().with_project_dir(&project))
                .without_state_dir(),
        )
        .unwrap();
        let threshold = |engine: &Engine| {
            engine
                .config_for(None)
                .unwrap()
                .config()
                .report
                .mass_threshold
        };
        assert_eq!(threshold(&engine), 11);
        std::fs::write(&file, "[report]\nmass_threshold = 222\n").unwrap();
        assert_eq!(threshold(&engine), 222);
        std::fs::remove_file(&file).unwrap();
        assert_ne!(threshold(&engine), 222);
    }

    #[test]
    fn failures_before_execution_follow_the_report_rules() {
        let ctx = ReportContext::default();
        let compiled = Compiled {
            bound: nurt_testkit::fixtures::empty_program(),
            corrections: vec![
                serde_json::from_value(json!({
                    "id": "k1", "rule": "L01", "class": "F", "from": "fnd", "to": "find"
                }))
                .unwrap(),
            ],
            ran: Some("find \"/srv\"".to_owned()),
            ast_hash: None,
        };
        let changing = ProgramKind {
            kind: "remove".to_owned(),
            changing: true,
        };
        let error = Error::new(ErrorCode::OneEffect, "two effect stages");
        let report = failure(&ctx, &changing, Some(&compiled), error.clone());
        assert_eq!(report.status, ReportStatus::Failed);
        assert_eq!(report.kind, "remove");
        assert_eq!(report.error.as_ref(), Some(&error));
        assert_eq!(report.ran.as_deref(), Some("find \"/srv\""));
        assert_eq!(report.corrections.len(), 1);
        assert!(report.notable.is_empty());
        let reading = failure(&ctx, &ProgramKind::of(&compiled.bound), None, error);
        assert_eq!(reading.kind, PROGRAM_KIND);
        assert!(reading.corrections.is_empty());
    }

    #[test]
    fn polish_responses_carry_polish_messages_and_unchanged_codes() {
        let report = failed_report(
            "find",
            Error::new(ErrorCode::OneEffect, "two effect stages").with_found("remove"),
        );
        let polish = RequestOptions {
            language: Some(Language::Pl),
            ..RequestOptions::default()
        };
        let error = respond_with(&report, &polish).report.error.unwrap();
        assert_eq!(error.code(), ErrorCode::OneEffect);
        assert!(error.message.contains("etap"), "{}", error.message);
        assert_eq!(error.details["message_en"], json!("two effect stages"));
        let english = respond_with(&report, &RequestOptions::default());
        assert_eq!(english.report.error.unwrap().message, "two effect stages");
    }

    #[test]
    fn a_call_error_is_given_with_the_signature_of_its_command() {
        let unknown = Error::new(ErrorCode::UnknownParam, "`first` has no parameter `n`")
            .with_found("n")
            .with_help("first");
        let usage = usage_of(&unknown).unwrap();
        assert_eq!(usage, "first COUNT*");
        assert!(!usage.contains('\n'), "{usage}");

        let report = failed_report("find", unknown.clone());
        for options in [
            RequestOptions::default(),
            RequestOptions {
                language: Some(Language::Pl),
                ..RequestOptions::default()
            },
        ] {
            let response = respond_with(&report, &options);
            let error = response.report.error.unwrap();
            assert_eq!(error.details[USAGE_DETAIL], json!(usage));
            let text = response.rendered.unwrap().text;
            assert!(
                text.lines().any(|line| line == format!("  usage {usage}")),
                "{text}"
            );
        }
        assert_eq!(
            localized(unknown.clone(), Language::En).details[USAGE_DETAIL],
            json!(usage)
        );
        assert_eq!(usage_of(&localized(unknown, Language::En)), None);
    }

    #[test]
    fn an_error_that_is_not_about_the_call_of_a_command_has_no_signature() {
        let other_code = Error::new(ErrorCode::NotFound, "no such file").with_help("read");
        assert_eq!(usage_of(&other_code), None);
        let without_topic = Error::new(ErrorCode::MissingParam, "`put` needs `dir`");
        assert_eq!(usage_of(&without_topic), None);
        let function = Error::new(ErrorCode::MissingParam, "`put` needs `dir`").with_help("put");
        assert_eq!(usage_of(&function), None);
        let report = failed_report("find", function);
        let response = respond_with(&report, &RequestOptions::default());
        assert!(response.report.error.unwrap().details.is_empty());
    }

    #[test]
    fn report_kind_is_the_effect_command() {
        let bound: BoundDocument = serde_json::from_value(json!({
            "nurt": "1.0", "bound": "1.0", "catalog_rev": "cat-1", "corr_rev": "corr-1",
            "program": {"statements": [{
                "t": "pipeline",
                "head": {"t": "stage", "name": "find", "effect": "read", "phase": "source", "args": []},
                "stages": [{"t": "stage", "name": "remove", "effect": "local", "phase": "mutate", "args": []}]
            }]}
        }))
        .unwrap();
        assert_eq!(kind_of(&bound), ("remove".to_owned(), true));
        assert_eq!(
            kind_of(&nurt_testkit::fixtures::empty_program()),
            (PROGRAM_KIND.to_owned(), false)
        );
    }

    #[test]
    fn effect_pipelines_counts_the_pipelines_with_an_effect_stage() {
        let stage = |name: &str, effect: &str, phase: &str| json!({"t": "stage", "name": name, "effect": effect, "phase": phase, "args": []});
        let pipeline = |head: serde_json::Value, stages: Vec<serde_json::Value>| json!({"t": "pipeline", "head": head, "stages": stages});
        let bound = |statements: Vec<serde_json::Value>| -> BoundDocument {
            serde_json::from_value(json!({
                "nurt": "1.0", "bound": "1.0", "catalog_rev": "cat-1", "corr_rev": "corr-1",
                "program": {"statements": statements}
            }))
            .unwrap()
        };
        let read = || pipeline(stage("find", "read", "source"), Vec::new());
        let change = || {
            pipeline(
                stage("find", "read", "source"),
                vec![stage("remove", "local", "mutate")],
            )
        };
        assert_eq!(effect_pipelines(&bound(vec![read(), read()])), 0);
        assert_eq!(effect_pipelines(&bound(vec![read(), change()])), 1);
        assert_eq!(effect_pipelines(&bound(vec![change(), change()])), 2);
    }

    /// Checks that only an effect that selects targets can match nothing.
    #[test]
    fn only_an_effect_that_selects_targets_can_match_nothing() {
        let effect = |targets: Option<i64>| {
            let record = Record::new(RecordKind::Effect)
                .with("status", Value::Enum("ok".to_owned()))
                .with("kind", Value::Text("stop".to_owned()));
            match targets {
                Some(count) => record.with("targets", Value::Int(count)),
                None => record,
            }
        };
        // A command with changes lists them.
        assert!(targets_listed(true, [effect(None)].iter()));
        // `suspend`, `stop`, `trash.purge`: targets stated, no changes.
        assert!(!targets_listed(false, [effect(Some(1))].iter()));
        assert!(!targets_listed(
            false,
            [effect(Some(3)), effect(Some(0))].iter()
        ));
        // `git.fetch`: an effect that states no number of targets.
        assert!(!targets_listed(false, [effect(None)].iter()));
        // A selection that selected nothing, and an effect without records.
        assert!(targets_listed(false, [effect(Some(0))].iter()));
        assert!(targets_listed(false, std::iter::empty()));
        let other = Record::new(RecordKind::Job);
        assert!(targets_listed(false, [other].iter()));
        // A report of the log state selects no targets.
        let state = Record::new(RecordKind::LogState);
        assert!(!targets_listed(false, [state].iter()));
    }

    #[test]
    fn the_entry_of_an_undo_or_a_redo_is_named_by_its_effect_record() {
        let effect = |kind: &str, op: i64| {
            Record::new(RecordKind::Effect)
                .with("kind", Value::Text(kind.to_owned()))
                .with("op", Value::Int(op))
        };
        assert_eq!(recorded_op(&[effect("undo", 7)]), Some(7));
        assert_eq!(recorded_op(&[effect("redo", 9)]), Some(9));
        assert_eq!(recorded_op(&[effect("stop", 5)]), None);
        let row = Record::new(RecordKind::Row).with("op", Value::Int(3));
        assert_eq!(recorded_op(&[row]), None);
        assert_eq!(recorded_op(&[]), None);
    }

    #[test]
    fn the_entry_of_a_run_is_named_by_its_exec_record() {
        let exec = |op: Option<i64>| {
            let record = Record::new(RecordKind::Exec);
            match op {
                Some(op) => record.with("op", Value::Int(op)),
                None => record,
            }
        };
        assert_eq!(run_op(&[exec(Some(12))]), Some(12));
        assert_eq!(run_op(&[exec(None)]), None);
        let row = Record::new(RecordKind::Row).with("op", Value::Int(3));
        assert_eq!(run_op(&[row]), None);
        assert_eq!(run_op(&[]), None);
    }

    #[test]
    fn the_effect_kind_is_the_one_of_the_effect_command() {
        let bound: BoundDocument = serde_json::from_value(json!({
            "nurt": "1.0", "bound": "1.0", "catalog_rev": "cat-1", "corr_rev": "corr-1",
            "program": {"statements": [{
                "t": "pipeline",
                "head": {"t": "stage", "name": "find", "effect": "read", "phase": "source", "args": []},
                "stages": [{"t": "stage", "name": "run", "effect": "process", "phase": "run", "args": []}]
            }]}
        }))
        .unwrap();
        assert_eq!(effect_kind_of(&bound), Some(EffectKind::Process));
        assert_eq!(
            effect_kind_of(&nurt_testkit::fixtures::empty_program()),
            None
        );
    }

    #[test]
    fn only_a_length_that_the_call_gave_leaves_the_text_whole() {
        assert!(gives_whole_text(true));
        assert!(!gives_whole_text(false));
    }

    /// Response of a `read` of a whole file whose text has a header line and
    /// `lines` lines of `width` characters each.
    fn read_response(options: &RequestOptions, lines: usize, width: usize) -> Response {
        let mut response = respond_with(&Report::new(ReportStatus::Ok, "read"), options);
        let mut text = String::from("read  matched 1 · shown 1");
        for number in 0..lines {
            text.push('\n');
            text.push_str(&format!("{number:0width$}"));
        }
        response.rendered.as_mut().expect("a text").text = text;
        response
    }

    fn fitted(engine: &Engine, response: Response, request: &Request) -> Response {
        let prepared = engine.prepare(request).unwrap();
        let program = ProgramRef::of(&json!(["read"]), Some("read \"/a/f\"".to_owned()));
        engine.fit_text(response, None, &prepared, Some(&program))
    }

    fn text_of(response: &Response) -> &str {
        &response.rendered.as_ref().unwrap().text
    }

    #[test]
    fn a_text_up_to_the_budget_is_given_whole_and_a_longer_one_in_parts() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        assert_eq!(
            nurt_contracts::config::OutputConfig::default().budget(),
            4000
        );
        let request = Request::program("read \"/a/f\"");
        // 52 lines of 60 characters: 3.1 kB, within the budget of 4000.
        let response = read_response(&request.options, 52, 60);
        let whole = text_of(&response).to_owned();
        let given = fitted(&engine, response, &request);
        assert_eq!(text_of(&given), whole);
        assert!(given.report.continuation.is_none());
        // 1500 lines of 100 characters: 150 kB, a file that is given in parts.
        let response = read_response(&request.options, 1500, 100);
        let given = fitted(&engine, response, &request);
        let continuation = given.report.continuation.as_ref().expect("a continuation");
        assert!(continuation.shown <= 4000, "{}", continuation.shown);
        assert!(text_of(&given).contains("; more: next, the rest: next all]"));
    }

    #[test]
    fn the_conflicts_of_an_undo_preview_become_a_notice_and_none_leaves_it_out() {
        let conflict = |path: &str| {
            let mut fields = nurt_contracts::value::Fields::new();
            fields.insert("path".to_owned(), Value::Path(path.to_owned()));
            Value::Map(fields)
        };
        let record = |conflicts: Vec<Value>| {
            let mut after = nurt_contracts::value::Fields::new();
            after.insert("conflicts".to_owned(), Value::List(conflicts));
            Record::new(RecordKind::Effect).with("after", Value::Map(after))
        };
        let entry = preview_conflicts(&record(vec![conflict("/a/x.py"), conflict("/a/y.py")]))
            .expect("a notice");
        assert_eq!(entry.code, Notable::Conflicts);
        assert_eq!(entry.count, Some(2));
        let detail = entry.detail.unwrap();
        assert!(detail.contains("/a/x.py, /a/y.py"), "{detail}");
        assert!(detail.contains("E_LOG_CONFLICT"), "{detail}");
        assert!(preview_conflicts(&record(Vec::new())).is_none());
        assert!(preview_conflicts(&Record::new(RecordKind::Effect)).is_none());
    }

    #[test]
    fn a_call_overrides_the_budget_of_the_configuration() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let mut request = Request::program("read \"/a/f\"");
        request.options.budget_chars = Some(10_000);
        let response = read_response(&request.options, 100, 60);
        let whole = text_of(&response).to_owned();
        let given = fitted(&engine, response, &request);
        assert_eq!(text_of(&given), whole);
        request.options.budget_chars = Some(1000);
        let response = read_response(&request.options, 100, 60);
        let given = fitted(&engine, response, &request);
        let continuation = given.report.continuation.as_ref().expect("a continuation");
        assert!(continuation.shown <= 1000, "{}", continuation.shown);
    }

    #[test]
    fn an_explicit_max_chars_of_zero_gives_the_whole_text_of_a_huge_file() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let mut request = Request::program("read \"/a/f\"");
        request.options.max_chars = Some(0);
        let response = read_response(&request.options, 5000, 100);
        let whole = text_of(&response).to_owned();
        let given = fitted(&engine, response, &request);
        assert_eq!(text_of(&given), whole);
        assert!(given.report.continuation.is_none());
    }

    #[test]
    fn the_limit_of_a_read_is_the_most_lines_of_its_text() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let mut request = Request::program("read \"/a/f\"");
        request.options.limit = Some(10);
        let response = read_response(&request.options, 30, 20);
        let whole = text_of(&response).to_owned();
        let given = fitted(&engine, response, &request);
        let (head, summary) = text_of(&given).rsplit_once('\n').unwrap();
        // The header line, ten lines and the summary line.
        assert_eq!(head.lines().count(), 11);
        assert_eq!(head, whole.lines().take(11).collect::<Vec<_>>().join("\n"));
        // The header line is not a line of the file.
        assert!(summary.contains("10 of 30 lines"), "{summary}");
        let continuation = given.report.continuation.as_ref().expect("a continuation");
        assert_eq!(continuation.unit, ContinuationUnit::Chars);
        let total = u64::try_from(whole.chars().count()).unwrap();
        assert_eq!(
            continuation.shown + u64::try_from(continuation.remaining).unwrap(),
            total
        );
        // A limit that the call did not give does not cut the lines.
        let plain = Request::program("read \"/a/f\"");
        let response = read_response(&plain.options, 80, 20);
        let given = fitted(&engine, response, &plain);
        assert_eq!(text_of(&given).lines().count(), 81);
        // Nor does a text that has no more lines than the limit.
        let response = read_response(&request.options, 10, 20);
        let given = fitted(&engine, response, &request);
        assert!(given.report.continuation.is_none());
        assert_eq!(text_of(&given).lines().count(), 11);
    }

    #[test]
    fn the_summary_counts_the_lines_of_the_file_and_not_the_header() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let mut request = Request::program("read \"/a/f\"");
        request.options.limit = Some(10);
        let response = read_response(&request.options, 100, 20);
        let given = fitted(&engine, response, &request);
        let (_, summary) = text_of(&given).rsplit_once('\n').unwrap();
        assert!(summary.contains("10 of 100 lines"), "{summary}");
    }

    #[test]
    fn a_text_is_not_cut_when_the_call_names_a_file_for_the_result() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let mut request = Request::program("read \"/a/f\"");
        request.options.save_to = Some(temp.path().join("r.json").to_string_lossy().into_owned());
        let response = read_response(&request.options, 5000, 100);
        let whole = text_of(&response).to_owned();
        let given = fitted(&engine, response, &request);
        assert_eq!(text_of(&given), whole);
        assert!(given.report.continuation.is_none());
    }

    #[test]
    fn a_save_to_of_the_call_is_written_even_without_items() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine(&temp.path().join("state"));
        let file = temp.path().join("facts.json");
        let mut request = Request::program("remove");
        request.options.save_to = Some(file.to_string_lossy().into_owned());
        let prepared = engine.prepare(&request).unwrap();
        let response = engine.finish(removal(0), &prepared, None, Duration::ZERO);
        assert_eq!(response.report.result_file.as_deref(), file.to_str());
        let saved: Report = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved.kind, "remove");
    }

    #[test]
    fn the_saved_result_is_whole_when_the_page_and_the_text_are_cut() {
        let temp = tempfile::tempdir().unwrap();
        let engine = engine_with("[output]\nfirst_chars = 30\n", &temp.path().join("state"));
        let file = temp.path().join("all.json");
        let mut request = Request::program("remove");
        request.options.limit = Some(5);
        request.options.save_to = Some(file.to_string_lossy().into_owned());
        let prepared = engine.prepare(&request).unwrap();
        let response = engine.finish(removal(40), &prepared, None, Duration::ZERO);
        assert_eq!(response.report.result_file.as_deref(), file.to_str());
        let saved: Report = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved.changes.len(), 40);
        assert_eq!(saved.next_cursor, None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
