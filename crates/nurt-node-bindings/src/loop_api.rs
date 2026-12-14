// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/loop_api.rs
// Responsibility:   Interface of the event loop: handles, requests, phases, callbacks and the remote handle.
// Dependencies:     std, mio, nurt_js
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interface of the event loop.
//!
//! The loop follows the phases of libuv, in the order in which Node runs them
//! in one iteration:
//!
//! 1. **timers**: due timers run in the order of their due time;
//! 2. **pending**: callbacks that operations posted with
//!    [`LoopCore::post_pending`] run;
//! 3. **idle** and **prepare** handles run;
//! 4. **poll**: the loop waits for I/O readiness (epoll, kqueue or IOCP through
//!    `mio`), for the completion of thread pool work and for tasks that other
//!    threads posted, no longer than until the next timer is due; it does not
//!    wait when an idle handle, a pending callback or a check handle is
//!    active, or when the loop is stopping;
//! 5. **check** handles run (the `setImmediate` queue);
//! 6. **closing**: the close callbacks of the handles that were closed in this
//!    iteration run.
//!
//! The loop is alive while at least one handle that is active and referenced
//! exists, or at least one request is outstanding. [`LoopCore::run`] returns
//! when the loop is no longer alive. After every callback that the loop runs
//! at the top level, the loop calls the epilogue set with
//! [`LoopCore::set_epilogue`]; the host uses it to run `process.nextTick`
//! callbacks and the microtask queue, so that they run before the next
//! callback, as in Node.
//!
//! All methods take `&self`: the loop is single-threaded and keeps its state
//! behind interior mutability, because callbacks re-enter it. The loop is not
//! `Send`. Other threads use the [`LoopRemote`] that [`LoopCore::remote`]
//! returns.

use std::any::Any;
use std::io;
use std::rc::Rc;
use std::sync::Arc;

use mio::Interest;
use mio::event::Source;
use nurt_js::{Context, EngineError, JsResult, Scope, Thrown};

/// Default number of thread pool threads (`UV_THREADPOOL_SIZE`).
pub const DEFAULT_THREADPOOL_SIZE: usize = 4;

/// Largest number of thread pool threads that libuv accepts.
pub const MAX_THREADPOOL_SIZE: usize = 1024;

/// Number of thread pool threads for a value of `UV_THREADPOOL_SIZE`: the
/// default for an absent, empty or unparsable value, otherwise the value
/// limited to `1..=MAX_THREADPOOL_SIZE`.
pub fn threadpool_size_from_env(value: Option<&str>) -> usize {
    match value
        .map(str::trim)
        .and_then(|text| text.parse::<usize>().ok())
    {
        Some(0) | None => DEFAULT_THREADPOOL_SIZE,
        Some(size) => size.min(MAX_THREADPOOL_SIZE),
    }
}

/// Identifier of a handle of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HandleId(u64);

impl HandleId {
    /// Builds an identifier from its number. The loop is the only caller.
    pub const fn from_raw(raw: u64) -> HandleId {
        HandleId(raw)
    }

    /// The number of the identifier.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Identifier of a request of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RequestId(u64);

impl RequestId {
    /// Builds an identifier from its number. The loop is the only caller.
    pub const fn from_raw(raw: u64) -> RequestId {
        RequestId(raw)
    }

    /// The number of the identifier.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Kind of a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HandleKind {
    /// A timer: fires once after a timeout, or repeatedly.
    Timer,
    /// Runs in every iteration before polling and keeps the poll from
    /// waiting.
    Idle,
    /// Runs in every iteration before polling.
    Prepare,
    /// Runs in every iteration after polling; the `setImmediate` queue.
    Check,
    /// Wakes the loop from other threads; see [`LoopRemote::send_async`].
    Async,
    /// A signal subscription; see [`LoopCore::signal_start`].
    Signal,
    /// An I/O source; see [`LoopCore::io_register`].
    Io,
    /// A handle without a built-in behavior that code uses to keep the loop
    /// alive, for example a child process or a pending file system watch.
    Generic,
}

/// Phase of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoopPhase {
    /// The loop is not running.
    Stopped,
    /// Timers run.
    Timers,
    /// Pending callbacks run.
    Pending,
    /// Idle and prepare handles run.
    IdlePrepare,
    /// The loop waits for events and dispatches them.
    Poll,
    /// Check handles run.
    Check,
    /// Close callbacks run.
    Closing,
}

/// Mode of [`LoopCore::run`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RunMode {
    /// Run until the loop is no longer alive or [`LoopCore::stop`] is called.
    Default,
    /// Run one iteration; wait for events when there is nothing else to do.
    Once,
    /// Run one iteration without waiting for events.
    NoWait,
}

/// Result of [`LoopCore::run`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RunOutcome {
    /// The loop is no longer alive: no active referenced handle and no
    /// outstanding request remain.
    Drained,
    /// The loop returned while still alive (after [`LoopCore::stop`], or after
    /// one iteration in the modes `Once` and `NoWait`).
    Alive,
    /// A callback ended with a host exit request (`process.exit`); the code is
    /// in the environment. The loop does not run further callbacks.
    Exit,
}

/// Readiness that an I/O callback receives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Readiness {
    /// The source can be read.
    pub readable: bool,
    /// The source can be written.
    pub writable: bool,
    /// The source reports an error.
    pub error: bool,
    /// The reading half is closed.
    pub read_closed: bool,
    /// The writing half is closed.
    pub write_closed: bool,
    /// Priority data (out-of-band) is available.
    pub priority: bool,
}

/// Callback of a handle: the timer fired, the idle, prepare or check handle
/// ran, the async handle was signaled, or the generic handle was triggered.
pub type HandleCallback = Rc<dyn Fn(&mut dyn Scope) -> JsResult<()>>;

/// Callback of an I/O source with the readiness that mio reported.
pub type IoCallback = Rc<dyn Fn(&mut dyn Scope, Readiness) -> JsResult<()>>;

/// Callback of a signal subscription with the number of the signal.
pub type SignalCallback = Rc<dyn Fn(&mut dyn Scope, i32) -> JsResult<()>>;

/// Callback that runs once after a handle was closed.
pub type CloseCallback = Box<dyn FnOnce(&mut dyn Scope) -> JsResult<()>>;

/// Callback that runs once in the pending phase.
pub type PendingCallback = Box<dyn FnOnce(&mut dyn Scope) -> JsResult<()>>;

/// Result of a unit of thread pool work; the completion callback downcasts it
/// to the type that the work produced.
pub type WorkOutput = Box<dyn Any + Send>;

/// Blocking work that runs on a thread of the pool.
pub type WorkFn = Box<dyn FnOnce() -> WorkOutput + Send>;

/// Completion of a unit of work.
pub enum WorkCompletion {
    /// The work ran; its output.
    Done(WorkOutput),
    /// The request was canceled before it started
    /// ([`LoopCore::cancel_request`]); the work did not run.
    Canceled,
}

/// Callback that runs on the thread of the loop with the outcome of the work.
pub type CompletionFn = Box<dyn FnOnce(&mut dyn Scope, WorkCompletion) -> JsResult<()>>;

/// Task that another thread posts to the loop; it runs on the thread of the
/// loop in the poll phase.
pub type RemoteTask = Box<dyn FnOnce(&mut dyn Scope) -> JsResult<()> + Send>;

/// Handler for an exception that escaped a callback of the loop. It returns
/// `Ok` when the exception was handled (the `uncaughtException` listeners ran)
/// and `Err` when the process has to end; in the second case
/// [`LoopCore::run`] stops and returns [`RunOutcome::Exit`] for an exit
/// request, or the error otherwise.
pub type ExceptionHandler = Rc<dyn Fn(&mut dyn Scope, Thrown) -> JsResult<()>>;

/// Code that runs after every callback of the top level; it runs the tick
/// queue and the microtasks, the equivalent of `InternalCallbackScope::Close`.
pub type Epilogue = Rc<dyn Fn(&mut dyn Scope) -> JsResult<()>>;

/// Operations of the sink that other threads post to; implemented by the
/// loop and used through [`LoopRemote`].
pub trait RemoteSink: Send + Sync {
    /// Queues a task and wakes the loop. Returns `false` when the loop was
    /// destroyed; the task is dropped.
    fn post(&self, task: RemoteTask) -> bool;

    /// Wakes the loop without a task.
    fn wake(&self);

    /// Signals the async handle; returns `false` when the handle is closed or
    /// the loop was destroyed. Several signals before the callback runs
    /// collapse into one callback.
    fn send_async(&self, id: HandleId) -> bool;
}

/// Thread-safe handle to the loop. It is the only part of the loop that other
/// threads (workers, the thread pool, threadsafe functions of N-API, signal
/// watchers) touch.
#[derive(Clone)]
pub struct LoopRemote {
    sink: Arc<dyn RemoteSink>,
}

impl LoopRemote {
    /// Wraps a sink. The loop is the only caller.
    pub fn new(sink: Arc<dyn RemoteSink>) -> LoopRemote {
        LoopRemote { sink }
    }

    /// Queues `task` to run on the thread of the loop and wakes the loop; `false`
    /// when the loop no longer exists.
    pub fn post(&self, task: RemoteTask) -> bool {
        self.sink.post(task)
    }

    /// Wakes the loop so that it re-evaluates its state.
    pub fn wake(&self) {
        self.sink.wake();
    }

    /// Signals an async handle created with [`HandleKind::Async`].
    pub fn send_async(&self, id: HandleId) -> bool {
        self.sink.send_async(id)
    }
}

impl std::fmt::Debug for LoopRemote {
    /// Formats the value for debug output.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LoopRemote")
    }
}

/// Configuration of a loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopConfig {
    /// Number of thread pool threads, from [`threadpool_size_from_env`]. The
    /// threads start on the first request.
    pub threadpool_size: usize,
}

impl Default for LoopConfig {
    /// Returns the default loop configuration.
    fn default() -> LoopConfig {
        LoopConfig {
            threadpool_size: DEFAULT_THREADPOOL_SIZE,
        }
    }
}

/// The event loop as the bindings see it.
pub trait LoopCore {
    // ----- time -------------------------------------------------------------

    /// Time of the loop in milliseconds, a monotonic clock that the loop
    /// refreshes at the start of every iteration (`uv_now`). The origin is
    /// the start of the loop.
    fn now(&self) -> u64;

    /// Refreshes the time of the loop (`uv_update_time`).
    fn update_time(&self);

    /// High resolution monotonic time in nanoseconds (`uv_hrtime`).
    fn hrtime_ns(&self) -> u64;

    // ----- handles ----------------------------------------------------------

    /// Creates a handle that is neither started nor closed. A new handle is
    /// referenced.
    fn create_handle(&self, kind: HandleKind, callback: HandleCallback) -> HandleId;

    /// Starts a handle of the kind `Idle`, `Prepare`, `Check` or `Generic`
    /// (it then counts as active). Timers start with
    /// [`timer_start`](LoopCore::timer_start). Returns `false` for an unknown
    /// or closing handle.
    fn handle_start(&self, id: HandleId) -> bool;

    /// Stops a handle; the handle stays open and can start again.
    fn handle_stop(&self, id: HandleId);

    /// Closes a handle. The handle becomes inactive at once; `on_close` runs in
    /// the closing phase of the current iteration. A closed handle identifier
    /// is invalid after the callback.
    fn handle_close(&self, id: HandleId, on_close: Option<CloseCallback>);

    /// References a handle: while it is active it keeps the loop alive.
    fn handle_ref(&self, id: HandleId);

    /// Removes the reference of a handle: it no longer keeps the loop alive.
    fn handle_unref(&self, id: HandleId);

    /// `true` when the handle is referenced.
    fn handle_has_ref(&self, id: HandleId) -> bool;

    /// `true` when the handle is started and not closed.
    fn handle_is_active(&self, id: HandleId) -> bool;

    /// `true` when the handle was closed and its close callback has not run.
    fn handle_is_closing(&self, id: HandleId) -> bool;

    // ----- timers -----------------------------------------------------------

    /// Starts or restarts a timer of kind `Timer`. It fires after `timeout_ms`
    /// of loop time and then every `repeat_ms` when `repeat_ms` is not zero.
    /// Returns `false` for a handle of another kind.
    fn timer_start(&self, id: HandleId, timeout_ms: u64, repeat_ms: u64) -> bool;

    /// Restarts a repeating timer with its repeat interval; `false` when the
    /// timer never had a repeat interval (`uv_timer_again`).
    fn timer_again(&self, id: HandleId) -> bool;

    /// Sets the repeat interval used after the next firing.
    fn timer_set_repeat(&self, id: HandleId, repeat_ms: u64);

    /// Milliseconds until the timer is due, zero when it is overdue; `None`
    /// for a timer that is not started.
    fn timer_due_in(&self, id: HandleId) -> Option<u64>;

    // ----- I/O --------------------------------------------------------------

    /// Registers an I/O source and returns its handle. The callback runs in the
    /// poll phase when the source is ready for the interest. The handle is
    /// active and referenced; unreference it for a source that must not keep
    /// the loop alive. The caller keeps the source and passes it again to
    /// [`io_reregister`](LoopCore::io_reregister) and
    /// [`io_deregister`](LoopCore::io_deregister).
    fn io_register(
        &self,
        source: &mut dyn Source,
        interest: Interest,
        callback: IoCallback,
    ) -> io::Result<HandleId>;

    /// Changes the interest of a registered source.
    fn io_reregister(
        &self,
        id: HandleId,
        source: &mut dyn Source,
        interest: Interest,
    ) -> io::Result<()>;

    /// Removes a source from the poller and closes its handle.
    fn io_deregister(&self, id: HandleId, source: &mut dyn Source) -> io::Result<()>;

    // ----- signals ----------------------------------------------------------

    /// Subscribes to a signal (`SIGINT`, `SIGTERM`, `SIGHUP`, ... on Unix;
    /// `SIGINT` and `SIGBREAK` on Windows). The callback runs in the poll
    /// phase. The handle is active and referenced.
    fn signal_start(&self, signum: i32, callback: SignalCallback) -> io::Result<HandleId>;

    // ----- requests ---------------------------------------------------------

    /// Queues blocking work for the thread pool. `completion` runs on the
    /// thread of the loop in the poll phase. The request counts as
    /// outstanding until `completion` has run.
    fn submit_work(&self, work: WorkFn, completion: CompletionFn) -> RequestId;

    /// Cancels a request that has not started; its completion runs with
    /// [`WorkCompletion::Canceled`]. Returns `false` when the work already
    /// started or finished.
    fn cancel_request(&self, id: RequestId) -> bool;

    /// Registers an outstanding request that is not thread pool work, for
    /// example a connect in progress. The loop stays alive until
    /// [`request_end`](LoopCore::request_end).
    fn request_begin(&self) -> RequestId;

    /// Ends a request of [`request_begin`](LoopCore::request_begin).
    fn request_end(&self, id: RequestId);

    /// Queues a callback for the pending phase of the next iteration; it keeps
    /// the loop alive until it has run. Operations that finish synchronously
    /// use it to call their callbacks asynchronously, as libuv does.
    fn post_pending(&self, callback: PendingCallback);

    // ----- state ------------------------------------------------------------

    /// Number of handles that are active and referenced.
    fn active_handle_count(&self) -> usize;

    /// Number of outstanding requests.
    fn active_request_count(&self) -> usize;

    /// `true` when the loop has an active referenced handle, an outstanding
    /// request, or a pending callback (`uv_loop_alive`).
    fn is_alive(&self) -> bool;

    /// Number of completed iterations.
    fn iteration(&self) -> u64;

    /// Phase that the loop is in.
    fn phase(&self) -> LoopPhase;

    // ----- control ----------------------------------------------------------

    /// Installs the handler for the exceptions that escape callbacks.
    fn set_exception_handler(&self, handler: ExceptionHandler);

    /// Installs the code that runs after every callback of the top level.
    fn set_epilogue(&self, epilogue: Epilogue);

    /// Runs the loop on the calling thread; `context` is the context in which
    /// the callbacks run. A failure of the engine that no handler absorbs is
    /// the error.
    fn run(&self, context: &Context, mode: RunMode) -> Result<RunOutcome, EngineError>;

    /// Asks the running loop to return after the current iteration
    /// (`uv_stop`).
    fn stop(&self);

    /// Handle for other threads.
    fn remote(&self) -> LoopRemote;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
