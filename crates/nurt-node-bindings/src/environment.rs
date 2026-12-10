// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/environment.rs
// Responsibility:   Per-runtime state shared by the bindings: process configuration, loop, exit state, binding cache.
// Dependencies:     std, nurt_js, crate::loop_api
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Per-runtime state shared by the bindings.
//!
//! An [`Environment`] belongs to one runtime on one thread (the main thread
//! or a worker). The host builds it before the first script runs and installs
//! it with [`Environment::install`]; a binding reaches it through
//! [`Environment::from_scope`], or receives it as the argument of its
//! `register` function.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use nurt_js::{JsResult, Persistent, Scope, ScopeExt, Thrown};

use crate::errors;
use crate::loop_api::LoopCore;

/// Key under which the environment is stored in the host data of a runtime.
pub const ENVIRONMENT_HOST_KEY: &str = "nurt.node.environment";

/// Mode of `--unhandled-rejections`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnhandledRejections {
    /// Raise the rejection as an uncaught exception when no `unhandledRejection`
    /// handler exists (the default since Node 15).
    Throw,
    /// Raise the rejection as an uncaught exception, and only then emit
    /// `unhandledRejection`.
    Strict,
    /// Emit `unhandledRejection` and print a warning.
    Warn,
    /// Silence the rejections.
    None,
    /// Emit `unhandledRejection`, print a warning and set the exit code to 1.
    WarnWithErrorCode,
}

impl UnhandledRejections {
    /// Parses the value of `--unhandled-rejections=<mode>`.
    pub fn parse(text: &str) -> Option<UnhandledRejections> {
        match text {
            "throw" => Some(UnhandledRejections::Throw),
            "strict" => Some(UnhandledRejections::Strict),
            "warn" => Some(UnhandledRejections::Warn),
            "none" => Some(UnhandledRejections::None),
            "warn-with-error-code" => Some(UnhandledRejections::WarnWithErrorCode),
            _ => Option::None,
        }
    }

    /// The text of the option value.
    pub const fn as_str(self) -> &'static str {
        match self {
            UnhandledRejections::Throw => "throw",
            UnhandledRejections::Strict => "strict",
            UnhandledRejections::Warn => "warn",
            UnhandledRejections::None => "none",
            UnhandledRejections::WarnWithErrorCode => "warn-with-error-code",
        }
    }
}

/// Options of the command line that the runtime and the bindings read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeFlags {
    /// Mode for rejections that nothing handled.
    pub unhandled_rejections: UnhandledRejections,
    /// `--no-warnings`: process warnings are not printed.
    pub no_warnings: bool,
    /// `--trace-warnings`: warnings print their stack.
    pub trace_warnings: bool,
    /// `--no-deprecation`: deprecation warnings are not printed.
    pub no_deprecation: bool,
    /// `--trace-deprecation`: deprecation warnings print their stack.
    pub trace_deprecation: bool,
    /// `--throw-deprecation`: deprecations throw.
    pub throw_deprecation: bool,
    /// `--enable-source-maps`.
    pub enable_source_maps: bool,
    /// `--max-old-space-size` in MiB.
    pub max_old_space_mib: usize,
    /// `--stack-size` in KiB.
    pub stack_size_kib: usize,
    /// `--conditions` and `-C`: extra conditions of `exports` resolution.
    pub conditions: Vec<String>,
    /// `--experimental-*` flags that were given, with the `--` prefix.
    pub experimental: Vec<String>,
}

impl Default for NodeFlags {
    /// Returns the default Node flags.
    fn default() -> NodeFlags {
        NodeFlags {
            unhandled_rejections: UnhandledRejections::Throw,
            no_warnings: false,
            trace_warnings: false,
            no_deprecation: false,
            trace_deprecation: false,
            throw_deprecation: false,
            enable_source_maps: false,
            max_old_space_mib: nurt_js::DEFAULT_MAX_OLD_SPACE_MIB,
            stack_size_kib: nurt_js::DEFAULT_STACK_SIZE_KIB,
            conditions: Vec::new(),
            experimental: Vec::new(),
        }
    }
}

/// Identity of the process as `process` reports it. The host supplies the
/// values; the version of Node comes from the host, which reads the pinned
/// version of the library layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessConfig {
    /// `process.argv`: the executable, the script and the script arguments.
    pub argv: Vec<String>,
    /// `process.execArgv`: the options of the executable.
    pub exec_argv: Vec<String>,
    /// `process.execPath`.
    pub exec_path: String,
    /// `process.argv0`: `argv[0]` as received.
    pub argv0: String,
    /// `process.title` at start.
    pub title: String,
    /// `process.version`, with the `v` prefix, for example `v26.14.0`.
    pub version: String,
    /// `process.versions` as ordered pairs.
    pub versions: Vec<(String, String)>,
    /// `process.release.name`.
    pub release_name: String,
    /// Options of the command line.
    pub flags: NodeFlags,
}

/// `process.platform` of the build: `linux`, `darwin` or `win32`.
pub fn node_platform() -> &'static str {
    if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        std::env::consts::OS
    }
}

/// `process.arch` of the build: `x64`, `arm64`, `ia32`, `arm`, ...
pub fn node_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        "powerpc64" => "ppc64",
        other => other,
    }
}

/// Role of the thread that owns an environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadRole {
    /// The main thread of the process.
    Main,
    /// A `worker_threads` worker with the given `threadId`.
    Worker {
        /// Identifier of the worker, `process.threadId`.
        thread_id: u32,
    },
}

impl ThreadRole {
    /// `true` for the main thread (`isMainThread`).
    pub const fn is_main(self) -> bool {
        matches!(self, ThreadRole::Main)
    }

    /// `threadId`: zero on the main thread.
    pub const fn thread_id(self) -> u32 {
        match self {
            ThreadRole::Main => 0,
            ThreadRole::Worker { thread_id } => thread_id,
        }
    }
}

/// State of the exit of the process: the values behind `process.exitCode` and
/// the flag that is set while the `exit` event runs.
#[derive(Debug, Default)]
pub struct ExitInfo {
    exiting: Cell<bool>,
    exit_code: Cell<Option<i32>>,
}

impl ExitInfo {
    /// `true` while the process emits `exit` or after it did.
    pub fn is_exiting(&self) -> bool {
        self.exiting.get()
    }

    /// Sets the exiting flag.
    pub fn set_exiting(&self, exiting: bool) {
        self.exiting.set(exiting);
    }

    /// Value of `process.exitCode`; `None` when it is not set.
    pub fn exit_code(&self) -> Option<i32> {
        self.exit_code.get()
    }

    /// Sets or clears `process.exitCode`.
    pub fn set_exit_code(&self, code: Option<i32>) {
        self.exit_code.set(code);
    }
}

/// State of one runtime that the bindings share.
pub struct Environment {
    config: ProcessConfig,
    loop_core: Rc<dyn LoopCore>,
    role: ThreadRole,
    title: RefCell<String>,
    exit_info: ExitInfo,
    exit_request: Cell<Option<i32>>,
    bindings: RefCell<HashMap<&'static str, Persistent>>,
}

impl Environment {
    /// Builds the environment of a runtime.
    pub fn new(
        config: ProcessConfig,
        loop_core: Rc<dyn LoopCore>,
        role: ThreadRole,
    ) -> Environment {
        let title = RefCell::new(config.title.clone());
        Environment {
            config,
            loop_core,
            role,
            title,
            exit_info: ExitInfo::default(),
            exit_request: Cell::new(None),
            bindings: RefCell::new(HashMap::new()),
        }
    }

    /// Stores the environment in the host data of the runtime of `scope` and
    /// returns the shared handle.
    pub fn install(self, scope: &mut dyn Scope) -> Rc<Environment> {
        let shared = Rc::new(self);
        scope.set_host_data(ENVIRONMENT_HOST_KEY, shared.clone());
        shared
    }

    /// The environment of the runtime of `scope`; fails with
    /// `ERR_INVALID_STATE` when none was installed.
    pub fn from_scope(scope: &mut dyn Scope) -> JsResult<Rc<Environment>> {
        match scope.host_data_as::<Environment>(ENVIRONMENT_HOST_KEY) {
            Some(environment) => Ok(environment),
            None => Err(errors::invalid_state(
                "the Node environment is not installed",
            )),
        }
    }

    /// Identity of the process.
    pub fn config(&self) -> &ProcessConfig {
        &self.config
    }

    /// The event loop.
    pub fn loop_core(&self) -> &Rc<dyn LoopCore> {
        &self.loop_core
    }

    /// Role of the thread.
    pub fn role(&self) -> ThreadRole {
        self.role
    }

    /// Current `process.title`.
    pub fn title(&self) -> String {
        self.title.borrow().clone()
    }

    /// Sets `process.title`.
    pub fn set_title(&self, title: &str) {
        *self.title.borrow_mut() = title.to_owned();
    }

    /// The state behind `process.exitCode`.
    pub fn exit_info(&self) -> &ExitInfo {
        &self.exit_info
    }

    /// Records that the process has to end with `code` and returns the failure
    /// that unwinds the running script without running `catch` or `finally`
    /// blocks. A binding returns it as its `Err`; the loop and the host see
    /// the request through [`exit_request`](Environment::exit_request).
    pub fn request_exit(&self, code: i32) -> Thrown {
        self.exit_request.set(Some(code));
        Thrown::exit()
    }

    /// The code of a pending exit request.
    pub fn exit_request(&self) -> Option<i32> {
        self.exit_request.get()
    }

    /// The cached exports object of an internal binding.
    pub fn cached_binding(&self, name: &str) -> Option<Persistent> {
        self.bindings.borrow().get(name).copied()
    }

    /// Caches the exports object of an internal binding.
    pub fn cache_binding(&self, name: &'static str, exports: Persistent) {
        self.bindings.borrow_mut().insert(name, exports);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
