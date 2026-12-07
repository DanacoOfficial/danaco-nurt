// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings
// Responsibility:   Native bindings, event loop and thread pool of the Node.js compatibility layer.
// Dependencies:     nurt_js, mio, libc, thiserror
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native side of the Node.js compatibility layer of Danaco Nurt.
//!
//! The crate holds what `lib/` of Node reaches through `internalBinding`:
//!
//! * [`loop_api`]: the event loop interface ([`LoopCore`]) with its handles,
//!   requests, phases and the thread-safe [`LoopRemote`]; the thread pool of
//!   blocking work is reached through [`LoopCore::submit_work`];
//! * [`environment`]: the per-runtime [`Environment`] with the process
//!   identity, the loop and the exit state;
//! * [`registry`] and [`bindings`]: the list of bindings and the
//!   `internalBinding(name)` lookup; each binding is one module of
//!   `src/bindings/` with one `register` function;
//! * [`errors`] and [`uv`]: the `ERR_*` errors and the libuv errors
//!   (`UVException`) that every binding throws.
//!
//! The crate names no engine type; it is written against `nurt-js`.

#![deny(missing_docs)]

pub mod addons;
pub mod bindings;
mod dns_client;
pub mod dotenv;
pub mod environment;
pub mod errors;
pub mod esm_scan;
pub mod event_loop;
mod h2engine;
mod local_socket;
pub mod loop_api;
pub mod registry;
mod signals;
#[cfg(unix)]
mod sockets;
mod sys;
pub mod tasks;
pub mod thread_pool;
mod tls;
pub mod uv;
#[cfg(windows)]
mod windows_pipe;

pub use bindings::process_methods::{
    MEMORY_PROBE_HOST_KEY, MemoryProbe, mark_process_start, process_uptime_seconds,
};
pub use environment::{
    ENVIRONMENT_HOST_KEY, Environment, ExitInfo, NodeFlags, ProcessConfig, ThreadRole,
    UnhandledRejections, node_arch, node_platform,
};
pub use event_loop::{EventLoop, hrtime_ns};
pub use loop_api::{
    CloseCallback, CompletionFn, DEFAULT_THREADPOOL_SIZE, Epilogue, ExceptionHandler,
    HandleCallback, HandleId, HandleKind, IoCallback, LoopConfig, LoopCore, LoopPhase, LoopRemote,
    MAX_THREADPOOL_SIZE, PendingCallback, Readiness, RemoteSink, RemoteTask, RequestId, RunMode,
    RunOutcome, SignalCallback, WorkCompletion, WorkFn, WorkOutput, threadpool_size_from_env,
};
pub use registry::{BindingDef, RegisterFn, binding_names, find_binding, internal_binding};
pub use tasks::{TASK_QUEUE_HOST_KEY, TaskQueue, UnhandledRejection, next_tick_function};
pub use thread_pool::WorkPanicked;
pub use uv::{UV_EOF, UV_UNKNOWN, UvEntry, UvException};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
