// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/worker.rs
// Responsibility:   The internalBinding('worker') binding: the identity of the thread and the Worker handle that runs a runtime on a second thread.
// Dependencies:     nurt_js, crate::bindings::messaging, crate::environment, crate::errors, crate::loop_api
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `worker` binding.
//!
//! The properties that `lib/` reads to tell the thread apart: `isMainThread`,
//! `isInternalThread` (always `false`), `ownsProcessState`, `threadId`,
//! `threadName` and the table of resource limits (`resourceLimits`, a
//! `Float64Array` of `kTotalResourceLimitCount` entries, zero on the main
//! thread). `getEnvMessagePort()` returns the port that connects a worker to the
//! thread that created it, and `undefined` on the main thread.
//!
//! The class `Worker` is the handle of `lib/internal/worker.js`. Its constructor
//! takes `(url, env, execArgv, resourceLimits, trackUnmanagedFds, isInternal,
//! name)`, allocates the `threadId`, creates the pair of ports of the thread
//! (`messagePort` on the parent side) and the async handle that keeps the loop
//! of the parent alive while the worker runs. `startThread()` starts an
//! operating system thread that calls the entry function that the host
//! registered with [`set_entry`]: the entry builds a runtime, an event loop and
//! an environment of the role `Worker` and runs until the loop is no longer
//! alive, the script exits or `stopThread()` asks it to stop. The outcome
//! reaches the parent through the async handle, which calls `onexit(code,
//! customError, customReason)`.
//!
//! Limits: a worker shares the process, so `resourceLimits` are accepted and
//! read back as zero (the heap of a worker is not limited separately);
//! `takeHeapSnapshot` and the profile functions are not available; the loop
//! utilization functions report no data.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use nurt_js::{
    CallInfo, ClassSpec, InterruptHandle, JsResult, KeyFilter, MemberSpec, Persistent, PropertyKey,
    Scope, ScopeExt, TypedArrayKind, Value, ValueKind, native_fn,
};

use crate::bindings::messaging::ports::{PortShared, new_port};
use crate::environment::{Environment, ProcessConfig};
use crate::errors;
use crate::loop_api::{HandleCallback, HandleId, HandleKind, LoopCore, LoopRemote};

/// Index of the young generation limit in `resourceLimits`.
pub const K_MAX_YOUNG_GENERATION_SIZE_MB: u32 = 0;
/// Index of the old generation limit in `resourceLimits`.
pub const K_MAX_OLD_GENERATION_SIZE_MB: u32 = 1;
/// Index of the code range limit in `resourceLimits`.
pub const K_CODE_RANGE_SIZE_MB: u32 = 2;
/// Index of the stack size limit in `resourceLimits`.
pub const K_STACK_SIZE_MB: u32 = 3;
/// Number of entries of `resourceLimits`.
pub const K_TOTAL_RESOURCE_LIMIT_COUNT: u32 = 4;

/// Key of the host data of a worker thread that holds its [`WorkerContext`].
pub const WORKER_CONTEXT_KEY: &str = "nurt.node.worker.context";

/// Key of the host data that holds the object of the environment port.
const ENV_PORT_KEY: &str = "nurt.node.worker.env_port";

/// Size of the stack of the operating system thread of a worker.
const THREAD_STACK_BYTES: usize = 16 * 1024 * 1024;

static NEXT_THREAD_ID: AtomicU32 = AtomicU32::new(1);

/// The environment variables of a worker.
#[derive(Clone, Debug)]
pub enum WorkerEnv {
    /// A copy of the variables of the parent taken when the worker was created.
    Copy(Vec<(String, String)>),
    /// The variables of the process, shared with the parent.
    Share,
    /// The variables that the `env` option gave.
    Custom(Vec<(String, String)>),
}

/// Controls a running worker from other threads.
#[derive(Default)]
pub struct WorkerControl {
    stop: AtomicBool,
    interrupt: Mutex<Option<InterruptHandle>>,
    remote: Mutex<Option<LoopRemote>>,
}

impl WorkerControl {
    /// `true` after `stopThread()` was called.
    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Connects the control to the runtime and the loop of the worker thread.
    pub fn attach(&self, interrupt: InterruptHandle, remote: LoopRemote) {
        *self.interrupt.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(interrupt);
        *self.remote.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(remote);
        if self.stop_requested() {
            self.request_stop();
        }
    }

    /// Asks the worker to stop: the running script is interrupted and the loop
    /// wakes up.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.interrupt.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
            handle.interrupt();
        }
        if let Some(remote) = self.remote.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
            remote.wake();
        }
    }
}

/// What a worker thread needs to start.
pub struct WorkerLaunch {
    /// The `threadId` of the worker.
    pub thread_id: u32,
    /// The name of the thread (`options.name`).
    pub name: String,
    /// The end of the environment port that belongs to the worker.
    pub env_port: Arc<PortShared>,
    /// The environment variables of the worker.
    pub env: WorkerEnv,
    /// `options.execArgv`, when given.
    pub exec_argv: Option<Vec<String>>,
    /// The process configuration of the parent.
    pub config: ProcessConfig,
    /// The control that `stopThread()` uses.
    pub control: Arc<WorkerControl>,
}

/// How a worker thread ended.
#[derive(Clone, Debug, Default)]
pub struct WorkerOutcome {
    /// The exit code of the worker.
    pub exit_code: i32,
    /// The code and the message of an error of the worker itself, for example
    /// `ERR_WORKER_OUT_OF_MEMORY`.
    pub error: Option<(String, String)>,
}

/// The entry function of a worker thread, registered by the host.
pub type WorkerEntry = fn(WorkerLaunch) -> WorkerOutcome;

static ENTRY: OnceLock<WorkerEntry> = OnceLock::new();

/// Registers the entry function of worker threads. The first call wins.
pub fn set_entry(entry: WorkerEntry) {
    ENTRY.set(entry).ok();
}

/// The context of a worker thread, stored in the host data of its runtime.
pub struct WorkerContext {
    /// The `threadId` of the worker.
    pub thread_id: u32,
    /// The name of the thread.
    pub name: String,
    /// The end of the environment port that belongs to the worker.
    pub env_port: Arc<PortShared>,
    /// The environment variables of the worker.
    pub env: WorkerEnv,
    /// `options.execArgv`, when given.
    pub exec_argv: Option<Vec<String>>,
}

/// The state behind a `Worker` object of the parent.
struct WorkerHandle {
    launch: RefCell<Option<WorkerLaunch>>,
    control: Arc<WorkerControl>,
    handle: HandleId,
    core: Rc<dyn LoopCore>,
    outcome: Arc<Mutex<Option<WorkerOutcome>>>,
    started: Cell<bool>,
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let role = environment.role();
    scope.set_bool(exports, "isMainThread", role.is_main())?;
    scope.set_bool(exports, "isInternalThread", false)?;
    scope.set_bool(exports, "ownsProcessState", role.is_main())?;
    scope.set_number(exports, "threadId", f64::from(role.thread_id()))?;
    let name = if role.is_main() {
        "main".to_owned()
    } else {
        scope
            .host_data_as::<WorkerContext>(WORKER_CONTEXT_KEY)
            .map_or_else(|| "worker".to_owned(), |context| context.name.clone())
    };
    scope.set_string(exports, "threadName", &name)?;
    for (constant, value) in [
        ("kMaxYoungGenerationSizeMb", K_MAX_YOUNG_GENERATION_SIZE_MB),
        ("kMaxOldGenerationSizeMb", K_MAX_OLD_GENERATION_SIZE_MB),
        ("kCodeRangeSizeMb", K_CODE_RANGE_SIZE_MB),
        ("kStackSizeMb", K_STACK_SIZE_MB),
        ("kTotalResourceLimitCount", K_TOTAL_RESOURCE_LIMIT_COUNT),
    ] {
        scope.set_number(exports, constant, f64::from(value))?;
    }
    let limits = new_limits(scope)?;
    scope.set_named(exports, "resourceLimits", limits)?;
    scope.set_method(exports, "getEnvMessagePort", 0, env_message_port)?;
    let class = scope.new_class(
        ClassSpec::new("Worker", 7, native_fn(worker_construct))
            .with_member(MemberSpec::method("startThread", native_fn(start_thread)))
            .with_member(MemberSpec::method("stopThread", native_fn(stop_thread)))
            .with_member(MemberSpec::method("ref", native_fn(ref_worker)))
            .with_member(MemberSpec::method("unref", native_fn(unref_worker)))
            .with_member(MemberSpec::method("hasRef", native_fn(has_ref_worker)))
            .with_member(MemberSpec::method("getResourceLimits", native_fn(get_resource_limits)))
            .with_member(MemberSpec::method("loopIdleTime", native_fn(loop_time)))
            .with_member(MemberSpec::method("loopStartTime", native_fn(loop_time))),
    )?;
    scope.set_named(exports, "Worker", class)?;
    Ok(())
}

/// Creates the array that holds the resource limits of the worker.
fn new_limits(scope: &mut dyn Scope) -> JsResult<Value> {
    let count = K_TOTAL_RESOURCE_LIMIT_COUNT as usize;
    let buffer = scope.new_array_buffer(count * 8)?;
    scope.new_typed_array(TypedArrayKind::Float64, buffer, 0, count)
}

/// The port that connects a worker to its parent.
fn env_message_port(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(context) = scope.host_data_as::<WorkerContext>(WORKER_CONTEXT_KEY) else {
        return Ok(scope.undefined());
    };
    if let Some(kept) = scope.host_data_as::<Persistent>(ENV_PORT_KEY)
        && let Some(port) = scope.persistent_get(*kept)
    {
        return Ok(port);
    }
    let port = new_port(scope, context.env_port.clone())?;
    let kept = scope.persist(port, 1)?;
    scope.store_host_data(ENV_PORT_KEY, kept);
    Ok(port)
}

/// The pairs of an object of strings, in the order of its keys.
fn string_pairs(scope: &mut dyn Scope, object: Value) -> JsResult<Vec<(String, String)>> {
    let mut pairs = Vec::new();
    for key in scope.own_keys(object, KeyFilter::OWN_ENUMERABLE_STRINGS)? {
        let name = scope.to_rust_string(key)?;
        let value = scope.get(object, PropertyKey::Name(&name))?;
        pairs.push((name, scope.to_rust_string(value)?));
    }
    Ok(pairs)
}

/// Converts the given list value into a vector of strings when it is an array.
fn string_list(scope: &mut dyn Scope, list: Value) -> JsResult<Option<Vec<String>>> {
    if !scope.is_array(list) {
        return Ok(None);
    }
    let mut items = Vec::new();
    for index in 0..scope.array_length(list)? {
        let item = scope.get(list, PropertyKey::Index(index))?;
        items.push(scope.to_rust_string(item)?);
    }
    Ok(Some(items))
}

/// Constructs a worker from the arguments of the call.
fn worker_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    if !call.is_construct_call() {
        return Err(errors::invalid_this("Worker"));
    }
    let Some(_entry) = ENTRY.get() else {
        return Err(errors::method_not_implemented("Worker"));
    };
    let environment = Environment::from_scope(scope)?;
    let core = environment.loop_core().clone();
    let env_value = call.arg(scope, 1);
    let env = match scope.kind(env_value) {
        ValueKind::Null => WorkerEnv::Copy(std::env::vars().collect()),
        ValueKind::Object => WorkerEnv::Custom(string_pairs(scope, env_value)?),
        _ => WorkerEnv::Share,
    };
    let exec_argv = call.arg(scope, 2);
    let exec_argv = string_list(scope, exec_argv)?;
    let name_value = call.arg(scope, 6);
    let name = match scope.kind(name_value) {
        ValueKind::String => scope.to_rust_string(name_value)?,
        _ => "WorkerThread".to_owned(),
    };
    let thread_id = NEXT_THREAD_ID.fetch_add(1, Ordering::SeqCst);
    let (parent_side, child_side) = PortShared::pair();
    let message_port = new_port(scope, parent_side)?;
    let control = Arc::new(WorkerControl::default());
    let outcome: Arc<Mutex<Option<WorkerOutcome>>> = Arc::new(Mutex::new(None));
    let object = scope.persist(call.this, 1)?;
    let slot = outcome.clone();
    let finishing = core.clone();
    let handle_cell: Rc<Cell<Option<HandleId>>> = Rc::new(Cell::new(None));
    let handle_for_callback = handle_cell.clone();
    let callback: HandleCallback = Rc::new(move |scope: &mut dyn Scope| {
        let finished = slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        let Some(finished) = finished else {
            return Ok(());
        };
        if let Some(handle) = handle_for_callback.take() {
            finishing.handle_close(handle, None);
        }
        let Some(worker) = scope.persistent_get(object) else {
            return Ok(());
        };
        scope.persistent_delete(object);
        let onexit = scope.get_named(worker, "onexit")?;
        if scope.is_callable(onexit) {
            let code = scope.number(f64::from(finished.exit_code));
            let (error, reason) = match &finished.error {
                Some((code, reason)) => (scope.string(code)?, scope.string(reason)?),
                None => (scope.undefined(), scope.undefined()),
            };
            scope.call(onexit, worker, &[code, error, reason])?;
        }
        Ok(())
    });
    let handle = core.create_handle(HandleKind::Async, callback);
    handle_cell.set(Some(handle));
    scope.set_named(call.this, "messagePort", message_port)?;
    scope.set_number(call.this, "threadId", f64::from(thread_id))?;
    let launch = WorkerLaunch {
        thread_id,
        name,
        env_port: child_side,
        env,
        exec_argv,
        config: environment.config().clone(),
        control: control.clone(),
    };
    scope.wrap(
        call.this,
        Rc::new(WorkerHandle {
            launch: RefCell::new(Some(launch)),
            control,
            handle,
            core,
            outcome,
            started: Cell::new(false),
        }),
    )?;
    Ok(call.this)
}

/// Returns the worker handle wrapped in the receiver of the call.
fn this_worker(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<WorkerHandle>> {
    scope
        .wrapped(call.this)?
        .and_then(|data| data.downcast::<WorkerHandle>().ok())
        .ok_or_else(|| errors::invalid_this("Worker"))
}

/// Starts the thread of the worker.
fn start_thread(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let worker = this_worker(scope, call)?;
    let Some(launch) = worker.launch.borrow_mut().take() else {
        return Ok(scope.undefined());
    };
    let Some(entry) = ENTRY.get().copied() else {
        return Err(errors::method_not_implemented("Worker"));
    };
    worker.started.set(true);
    let outcome = worker.outcome.clone();
    let remote = worker.core.remote();
    let handle = worker.handle;
    let spawned = std::thread::Builder::new()
        .name(format!("nurt-worker-{}", launch.thread_id))
        .stack_size(THREAD_STACK_BYTES)
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| entry(launch)))
                .unwrap_or_else(|_| WorkerOutcome {
                    exit_code: 1,
                    error: Some((
                        "ERR_WORKER_INIT_FAILED".to_owned(),
                        "Worker initialization failure: the thread panicked".to_owned(),
                    )),
                });
            *outcome.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(result);
            remote.send_async(handle);
        });
    if let Err(error) = spawned {
        *worker.outcome.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(WorkerOutcome {
                exit_code: 1,
                error: Some(("ERR_WORKER_INIT_FAILED".to_owned(), error.to_string())),
            });
        worker.core.remote().send_async(worker.handle);
    }
    Ok(scope.undefined())
}

/// Stops the thread of the worker.
fn stop_thread(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let worker = this_worker(scope, call)?;
    worker.control.request_stop();
    if !worker.started.get() {
        *worker.outcome.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(WorkerOutcome { exit_code: 1, error: None });
        worker.core.remote().send_async(worker.handle);
    }
    Ok(scope.undefined())
}

/// Makes the worker keep the event loop alive.
fn ref_worker(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let worker = this_worker(scope, call)?;
    worker.core.handle_ref(worker.handle);
    Ok(scope.undefined())
}

/// Makes the worker no longer keep the event loop alive.
fn unref_worker(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let worker = this_worker(scope, call)?;
    worker.core.handle_unref(worker.handle);
    Ok(scope.undefined())
}

/// Returns whether the worker keeps the event loop alive.
fn has_ref_worker(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let worker = this_worker(scope, call)?;
    let referenced = worker.core.handle_has_ref(worker.handle);
    Ok(scope.boolean(referenced))
}

/// Returns the array of the resource limits of the worker.
fn get_resource_limits(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    new_limits(scope)
}

/// Returns the current loop time in milliseconds.
fn loop_time(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(-1.0))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
