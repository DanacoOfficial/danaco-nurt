// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::env
// Responsibility:   Environment of one execution.
// Dependencies:     nurt_catalog, nurt_contracts, nurt_testkit, nurt_types, rayon
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Environment of one execution.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nurt_catalog::Registry;
use nurt_contracts::config::Config;
use nurt_contracts::env::{Clock, Host};
use nurt_contracts::envelope::{DEFAULT_TIMEOUT, RequestOptions};
use nurt_contracts::error::{Error, ErrorCode, Result, Stage};
use nurt_contracts::fs::Fs;
use nurt_contracts::log::LogStore;
use nurt_contracts::services::Services;
use nurt_contracts::stage::{CancelToken, DiscardEvents, EventSink, Extensions, Limits};
use rayon::ThreadPool;

/// Adds one object to the extensions of a stage context.
type ExtensionInstaller = Arc<dyn Fn(&mut Extensions) + Send + Sync>;

/// Everything an execution may use: the registry of commands, the world
/// (file system, log, clock, host, services), the request (configuration,
/// options, cancellation, time limit) and the receiver of events.
///
/// The stage contexts of the execution are built from this environment with
/// [`nurt_contracts::stage::ExecCtxBuilder`]; stages never see the
/// environment itself.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use std::time::Duration;
/// use nurt_catalog::Registry;
/// use nurt_exec::ExecEnv;
/// use nurt_testkit::{clock::VirtualClock, host::TestHost, log::NoopLog, vfs::VirtualFs};
///
/// let clock = Arc::new(VirtualClock::new());
/// let fs = Arc::new(VirtualFs::new(clock.clone()));
/// let env = ExecEnv::new(
///     Arc::new(Registry::load_embedded()?),
///     fs.clone(),
///     Arc::new(NoopLog::new(fs)),
///     clock,
///     Arc::new(TestHost::linux()),
/// )
/// .with_timeout(Duration::from_secs(30));
/// assert_eq!(env.resolved_timeout()?, Some(Duration::from_secs(30)));
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
#[non_exhaustive]
pub struct ExecEnv {
    /// Command registry with the stage implementations.
    pub registry: Arc<Registry>,
    /// Read-only file system.
    pub fs: Arc<dyn Fs>,
    /// Operation log; the only path for changes. Absent in an
    /// environment for programs that only read.
    pub log: Option<Arc<dyn LogStore>>,
    /// Clock.
    pub clock: Arc<dyn Clock>,
    /// Host facts.
    pub host: Arc<dyn Host>,
    /// Effective configuration.
    pub config: Arc<Config>,
    /// Options of the request.
    pub options: Arc<RequestOptions>,
    /// Services of other command groups.
    pub services: Arc<Services>,
    /// Cancellation of the execution.
    pub cancel: CancelToken,
    /// Time limit of the program; when absent, the `timeout` option of the
    /// request, and without it the default time limit of requests.
    pub timeout: Option<Duration>,
    /// Receiver of the events of the execution.
    pub events: Arc<dyn EventSink>,
    /// State directory of the engine.
    pub state_dir: Option<PathBuf>,
    /// Thread pool shared by executions; when absent and the configuration
    /// allows more than one thread, the execution creates its own.
    pub pool: Option<Arc<ThreadPool>>,
    /// Hash of the executed program, reported in [`nurt_contracts::stage::Event::ExecStarted`].
    pub ast_hash: Option<String>,
    /// Values of the parameters of the script, in declaration order, bound
    /// before the run.
    pub params: Vec<(String, nurt_contracts::bound::BoundExpr)>,
    /// Named results given to the program before it runs, such as the facts
    /// of the session; a parameter of the script of the same name replaces
    /// the value.
    pub values: Vec<(String, nurt_contracts::value::Value)>,
    /// Seed of `random()` and `uuid()`; entropy of the process when absent.
    pub seed: Option<u64>,
    extensions: Vec<ExtensionInstaller>,
}

impl ExecEnv {
    /// Environment with the default configuration and request options, no
    /// services, a new cancellation token and an event sink that drops
    /// events.
    #[must_use]
    pub fn new(
        registry: Arc<Registry>,
        fs: Arc<dyn Fs>,
        log: Arc<dyn LogStore>,
        clock: Arc<dyn Clock>,
        host: Arc<dyn Host>,
    ) -> Self {
        Self::build(registry, fs, Some(log), clock, host)
    }

    /// An environment without a log, for programs that only read.
    ///
    /// An effect stage fails with `E_STAGE_FAILED` at the apply step; a
    /// preview, which ends after the plan of the effect, runs.
    #[must_use]
    pub fn read_only(
        registry: Arc<Registry>,
        fs: Arc<dyn Fs>,
        clock: Arc<dyn Clock>,
        host: Arc<dyn Host>,
    ) -> Self {
        Self::build(registry, fs, None, clock, host)
    }

    /// Builds an environment from the given parts, with the default configuration, options and services, a new cancellation token and no timeout.
    fn build(
        registry: Arc<Registry>,
        fs: Arc<dyn Fs>,
        log: Option<Arc<dyn LogStore>>,
        clock: Arc<dyn Clock>,
        host: Arc<dyn Host>,
    ) -> Self {
        Self {
            registry,
            fs,
            log,
            clock,
            host,
            config: Arc::default(),
            options: Arc::default(),
            services: Arc::default(),
            cancel: CancelToken::new(),
            timeout: None,
            events: Arc::new(DiscardEvents),
            state_dir: None,
            pool: None,
            ast_hash: None,
            params: Vec::new(),
            values: Vec::new(),
            seed: None,
            extensions: Vec::new(),
        }
    }

    /// Sets the configuration.
    #[must_use]
    pub fn with_config(mut self, config: Arc<Config>) -> Self {
        self.config = config;
        self
    }

    /// Sets the request options.
    #[must_use]
    pub fn with_options(mut self, options: Arc<RequestOptions>) -> Self {
        self.options = options;
        self
    }

    /// Sets the services of other command groups.
    #[must_use]
    pub fn with_services(mut self, services: Arc<Services>) -> Self {
        self.services = services;
        self
    }

    /// Sets the cancellation token.
    #[must_use]
    pub fn with_cancel(mut self, cancel: CancelToken) -> Self {
        self.cancel = cancel;
        self
    }

    /// Sets the time limit of the program.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Sets the receiver of events.
    #[must_use]
    pub fn with_events(mut self, events: Arc<dyn EventSink>) -> Self {
        self.events = events;
        self
    }

    /// Sets the state directory.
    #[must_use]
    pub fn with_state_dir(mut self, dir: PathBuf) -> Self {
        self.state_dir = Some(dir);
        self
    }

    /// Sets the shared thread pool.
    #[must_use]
    pub fn with_pool(mut self, pool: Arc<ThreadPool>) -> Self {
        self.pool = Some(pool);
        self
    }

    /// Adds an object to the extensions of the stage contexts, for example a
    /// cache that stages of other command groups read with
    /// [`nurt_contracts::stage::ExecCtx::extensions`].
    ///
    /// An object of a type that was already added replaces the earlier one.
    #[must_use]
    pub fn with_extension<T: ?Sized + Send + Sync + 'static>(mut self, object: Arc<T>) -> Self {
        self.extensions
            .push(Arc::new(move |extensions: &mut Extensions| {
                extensions.insert(Arc::clone(&object));
            }));
        self
    }

    /// Registers the objects added with [`ExecEnv::with_extension`].
    pub(crate) fn fill_extensions(&self, extensions: &mut Extensions) {
        for add in &self.extensions {
            add(extensions);
        }
    }

    /// Sets the hash of the executed program: `sha256:` and 64 lowercase
    /// hexadecimal digits, computed by the caller from the bound tree
    /// (`nurt_contracts::ast::strip_for_hash`); the executor reports it in
    /// the first event and does not compute it.
    #[must_use]
    pub fn with_ast_hash(mut self, hash: impl Into<String>) -> Self {
        self.ast_hash = Some(hash.into());
        self
    }

    /// Sets the values of the parameters of the script.
    #[must_use]
    pub fn with_params(mut self, params: Vec<(String, nurt_contracts::bound::BoundExpr)>) -> Self {
        self.params = params;
        self
    }

    /// Sets the named results given to the program before it runs.
    #[must_use]
    pub fn with_values(mut self, values: Vec<(String, nurt_contracts::value::Value)>) -> Self {
        self.values = values;
        self
    }

    /// Sets the seed of `random()` and `uuid()`.
    #[must_use]
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.seed = Some(seed);
        self
    }

    /// Returns `true` when the request asks for a preview.
    #[must_use]
    pub fn preview(&self) -> bool {
        self.options.preview == Some(true)
    }

    /// Time limit of the program: [`ExecEnv::timeout`], else the `timeout`
    /// option of the request, else the default of requests.
    ///
    /// # Errors
    ///
    /// Fails with `E_INVALID_VALUE` in stage `1` when the `timeout` option is
    /// not a duration.
    pub fn resolved_timeout(&self) -> Result<Option<Duration>> {
        if let Some(timeout) = self.timeout {
            return Ok(Some(timeout));
        }
        let text = self.options.timeout.as_deref().unwrap_or(DEFAULT_TIMEOUT);
        let duration = nurt_types::parse_duration(text).map_err(|error| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("the timeout `{text}` is not a duration: {error}"),
            )
            .with_stage(Stage::Bind)
            .with_found(text)
        })?;
        Ok(duration.to_std())
    }

    /// Resource limits of the stages from the configuration: the record
    /// limit, the largest text file and the number of threads (the number of
    /// processor cores of the host when the configuration leaves it open, and
    /// at least one).
    #[must_use]
    pub fn limits(&self) -> Limits {
        let config = &self.config.limits;
        Limits {
            max_records: config.max_records,
            max_file_bytes_text: config.max_file_bytes_text.bytes(),
            threads: config.threads.unwrap_or(self.host.info().cpus).max(1),
        }
    }
}

impl fmt::Debug for ExecEnv {
    /// Writes the debug description of the environment.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExecEnv")
            .field("registry", &self.registry.len())
            .field("options", &self.options)
            .field("cancel", &self.cancel)
            .field("timeout", &self.timeout)
            .field("state_dir", &self.state_dir)
            .field("pool", &self.pool.is_some())
            .field("ast_hash", &self.ast_hash)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "tests/env.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
