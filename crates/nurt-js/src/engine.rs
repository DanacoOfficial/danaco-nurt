// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/engine.rs
// Responsibility:   The JsEngine trait, the backend traits and the Runtime and Context types.
// Dependencies:     std, crate::scope, crate::module, crate::options, crate::error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The [`JsEngine`] trait, the backend traits and the [`Runtime`] and
//! [`Context`] types.
//!
//! A backend implements three small traits: [`JsEngine`] (a factory),
//! [`RuntimeBackend`] and [`ContextBackend`]. Everything else is the facade:
//! [`Runtime`] and [`Context`] own a boxed backend and forward to it, so the
//! code of the Node layer names only the types of this crate, whichever engine
//! runs underneath.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{EngineError, JsResult};
use crate::module::{ModuleHost, PromiseHook, RejectionHook};
use crate::options::{EngineInfo, RuntimeOptions, ScriptOptions};
use crate::scope::Scope;

/// Callback that the engine polls while a script runs; returning `true`
/// terminates the script with [`Termination::Interrupted`](crate::Termination).
pub type InterruptHandler = Box<dyn FnMut() -> bool>;

/// Counters of the memory of a runtime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryUsage {
    /// Bytes that the engine currently holds.
    pub allocated_bytes: u64,
    /// Number of live allocations.
    pub allocation_count: u64,
    /// Number of live objects.
    pub object_count: u64,
    /// Number of live strings.
    pub string_count: u64,
    /// Number of live function objects.
    pub function_count: u64,
    /// Number of atoms (interned names).
    pub atom_count: u64,
}

/// Factory of runtimes of one engine.
///
/// The implementation of an engine is a unit type that implements this trait.
/// A second engine is added by a second implementation and a Cargo feature
/// that selects it as the default engine of the crate; no code above the
/// facade changes.
pub trait JsEngine {
    /// Description of the engine.
    fn info(&self) -> EngineInfo;

    /// Creates a runtime on the calling thread. The runtime belongs to that
    /// thread for its whole life.
    fn new_runtime(&self, options: &RuntimeOptions)
    -> Result<Box<dyn RuntimeBackend>, EngineError>;
}

/// Backend side of a [`Runtime`].
///
/// All methods take `&self`: the backend keeps its state behind interior
/// mutability, because native callbacks re-enter the runtime while a call is
/// running.
pub trait RuntimeBackend {
    /// Description of the engine.
    fn info(&self) -> EngineInfo;

    /// Creates a context with a fresh global object and the built-ins of the
    /// language.
    fn new_context(&self) -> Result<Box<dyn ContextBackend>, EngineError>;

    /// Sets the heap limit in bytes; `None` removes it.
    fn set_memory_limit(&self, limit: Option<usize>);

    /// Sets the stack limit in bytes; `None` restores the default of the engine.
    fn set_stack_limit(&self, limit: Option<usize>);

    /// Sets the number of allocated bytes that triggers a collection.
    fn set_gc_threshold(&self, threshold: Option<usize>);

    /// Installs the interrupt callback; `None` removes it.
    fn set_interrupt_handler(&self, handler: Option<InterruptHandler>);

    /// The flag behind [`InterruptHandle`]. While the flag is set the engine
    /// terminates the running script, regardless of the interrupt callback.
    fn interrupt_flag(&self) -> Arc<AtomicBool>;

    /// Installs the host of the module system; `None` removes it, and every
    /// `import` then fails with `ERR_MODULE_NOT_FOUND`.
    fn set_module_host(&self, host: Option<Rc<dyn ModuleHost>>);

    /// Installs the callback of the rejection tracking; `None` removes it.
    fn set_rejection_hook(&self, hook: Option<RejectionHook>);

    /// Installs the callback of the promise lifecycle events. A backend whose
    /// [`Capabilities::promise_hooks`](crate::Capabilities::promise_hooks) is
    /// `false` returns [`EngineError::Unsupported`].
    fn set_promise_hook(&self, hook: Option<PromiseHook>) -> Result<(), EngineError>;

    /// Runs queued jobs (promise reactions and microtasks) until the queue is
    /// empty and returns the number of jobs run. A job that throws stops the
    /// run and returns the exception; the remaining jobs stay queued.
    fn run_microtasks(&self) -> Result<usize, EngineError>;

    /// `true` when at least one job is queued.
    fn has_pending_jobs(&self) -> bool;

    /// Runs the finalizers that the collector queued and returns their number.
    fn drain_finalizers(&self) -> Result<usize, EngineError>;

    /// Runs a garbage collection.
    fn collect_garbage(&self);

    /// Counters of the memory of the runtime.
    fn memory_usage(&self) -> MemoryUsage;
}

/// Backend side of a [`Context`].
pub trait ContextBackend {
    /// Enters the context and calls `callback` with a scope. The scope and its
    /// handles end when the call returns.
    fn with(&self, callback: &mut dyn FnMut(&mut dyn Scope));
}

/// Thread-safe handle that stops a running script of a runtime.
///
/// The handle can be cloned and sent to other threads: a watchdog timer, a
/// signal handler, the `terminate()` of a worker. Setting it makes the engine
/// terminate the script at the next poll of the interrupt callback with
/// [`Termination::Interrupted`](crate::Termination::Interrupted); the
/// exception cannot be caught by script code. The flag stays set until
/// [`clear`](InterruptHandle::clear).
#[derive(Clone, Debug)]
pub struct InterruptHandle {
    flag: Arc<AtomicBool>,
}

impl InterruptHandle {
    /// Builds a handle over the flag of a runtime. Backends are the only
    /// callers; the public way is [`Runtime::interrupt_handle`].
    pub fn from_flag(flag: Arc<AtomicBool>) -> InterruptHandle {
        InterruptHandle { flag }
    }

    /// Requests the termination of the running script.
    pub fn interrupt(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    /// Withdraws a request.
    pub fn clear(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }

    /// `true` while a request is pending.
    pub fn is_set(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// A JavaScript runtime: one heap, one job queue, one module registry.
///
/// A runtime belongs to the thread that created it and is neither `Send` nor
/// `Sync`. Each `worker_threads` worker creates its own runtime on its own
/// thread; runtimes exchange data only through messages and
/// [`SharedBlock`](crate::SharedBlock).
pub struct Runtime {
    backend: Box<dyn RuntimeBackend>,
}

#[cfg(feature = "engine-quickjs")]
impl Runtime {
    /// Creates a runtime of the default engine on the calling thread.
    pub fn new(options: &RuntimeOptions) -> Result<Runtime, EngineError> {
        Runtime::with_engine(crate::default_engine(), options)
    }
}

impl Runtime {
    /// Creates a runtime of the given engine on the calling thread.
    pub fn with_engine(
        engine: &dyn JsEngine,
        options: &RuntimeOptions,
    ) -> Result<Runtime, EngineError> {
        engine
            .new_runtime(options)
            .map(|backend| Runtime { backend })
    }

    /// Description of the engine behind the runtime.
    pub fn info(&self) -> EngineInfo {
        self.backend.info()
    }

    /// Creates a context with a fresh global object.
    pub fn new_context(&self) -> Result<Context, EngineError> {
        self.backend
            .new_context()
            .map(|backend| Context { backend })
    }

    /// Sets the heap limit in bytes; `None` removes it. When the limit is
    /// reached the engine throws a `RangeError` with the message
    /// `out of memory`, or, when it cannot, ends the call with
    /// [`EngineError::OutOfMemory`].
    pub fn set_memory_limit(&self, limit: Option<usize>) {
        self.backend.set_memory_limit(limit);
    }

    /// Sets the stack limit in bytes. When script code nests deeper, the engine
    /// throws a `RangeError` with the message `Maximum call stack size
    /// exceeded`.
    pub fn set_stack_limit(&self, limit: Option<usize>) {
        self.backend.set_stack_limit(limit);
    }

    /// Sets the number of allocated bytes that triggers a collection.
    pub fn set_gc_threshold(&self, threshold: Option<usize>) {
        self.backend.set_gc_threshold(threshold);
    }

    /// Installs a callback that the engine polls while a script runs;
    /// returning `true` terminates the script. The callback runs on the thread
    /// of the runtime and so cannot be triggered from outside; for that use
    /// [`interrupt_handle`](Runtime::interrupt_handle).
    pub fn set_interrupt_handler(&self, handler: Option<InterruptHandler>) {
        self.backend.set_interrupt_handler(handler);
    }

    /// Handle that other threads use to stop a running script.
    pub fn interrupt_handle(&self) -> InterruptHandle {
        InterruptHandle::from_flag(self.backend.interrupt_flag())
    }

    /// Installs the host of the module system.
    pub fn set_module_host(&self, host: Option<Rc<dyn ModuleHost>>) {
        self.backend.set_module_host(host);
    }

    /// Installs the callback of the rejection tracking of promises.
    pub fn set_rejection_hook(&self, hook: Option<RejectionHook>) {
        self.backend.set_rejection_hook(hook);
    }

    /// Installs the callback of the promise lifecycle events; see
    /// [`RuntimeBackend::set_promise_hook`].
    pub fn set_promise_hook(&self, hook: Option<PromiseHook>) -> Result<(), EngineError> {
        self.backend.set_promise_hook(hook)
    }

    /// Runs queued jobs until the queue is empty and returns their number; see
    /// [`RuntimeBackend::run_microtasks`].
    pub fn run_microtasks(&self) -> Result<usize, EngineError> {
        self.backend.run_microtasks()
    }

    /// `true` when at least one job is queued.
    pub fn has_pending_jobs(&self) -> bool {
        self.backend.has_pending_jobs()
    }

    /// Runs the finalizers that the collector queued and returns their number.
    pub fn drain_finalizers(&self) -> Result<usize, EngineError> {
        self.backend.drain_finalizers()
    }

    /// Runs a garbage collection.
    pub fn collect_garbage(&self) {
        self.backend.collect_garbage();
    }

    /// Counters of the memory of the runtime.
    pub fn memory_usage(&self) -> MemoryUsage {
        self.backend.memory_usage()
    }
}

/// A JavaScript context: a global object with the built-ins of the language.
///
/// A context belongs to the runtime that created it and to the thread of that
/// runtime.
pub struct Context {
    backend: Box<dyn ContextBackend>,
}

impl Context {
    /// Enters the context and calls `callback` with a scope; the result of the
    /// callback is the result of the call. The error is
    /// [`EngineError::Internal`] when the backend did not run the callback.
    pub fn with<R>(&self, callback: impl FnOnce(&mut dyn Scope) -> R) -> Result<R, EngineError> {
        let mut pending = Some(callback);
        let mut output = None;
        self.backend.with(&mut |scope| {
            if let Some(callback) = pending.take() {
                output = Some(callback(scope));
            }
        });
        output.ok_or_else(|| EngineError::Internal("the backend did not run the callback".into()))
    }

    /// Enters the context and calls `callback`; an exception that escapes the
    /// callback becomes an [`EngineError::Exception`] with the detached
    /// description of the thrown value.
    pub fn run<R>(
        &self,
        callback: impl FnOnce(&mut dyn Scope) -> JsResult<R>,
    ) -> Result<R, EngineError> {
        self.with(|scope| match callback(scope) {
            Ok(value) => Ok(value),
            Err(thrown) => Err(scope.describe_thrown(&thrown)),
        })?
    }

    /// Runs a script and returns the string conversion of its completion value.
    pub fn eval_to_string(
        &self,
        source: &str,
        options: &ScriptOptions,
    ) -> Result<String, EngineError> {
        self.run(|scope| {
            let value = scope.eval_script(source, options)?;
            scope.to_rust_string(value)
        })
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
