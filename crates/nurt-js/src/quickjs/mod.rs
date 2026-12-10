// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/quickjs/mod.rs
// Responsibility:   QuickJS-ng backend: engine, runtime and context implementations of the facade traits.
// Dependencies:     std, rquickjs (qjs), crate
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! QuickJS-ng backend.
//!
//! The backend drives the C library through the `qjs` module of `rquickjs`
//! (the bindings of `rquickjs-sys`). It does not use the safe wrappers of
//! `rquickjs`, because the facade needs operations that the wrappers do not
//! expose: `new.target` in native calls, attributes of properties, private
//! host data on objects, and handles that outlive a Rust lifetime parameter.
//! All `unsafe` code of the crate is in this module and carries a comment
//! that states the invariant it relies on.
//!
//! Layout:
//!
//! * `state`: the shared state of a runtime and the handle table;
//! * `classes`: the engine classes of native functions and host data;
//! * `scope`, `scope_impl`: the frame and the implementation of the scope;
//! * `hooks`: the C callbacks of the engine;
//! * `sab`: the registry of shared memory.

#![allow(
    unsafe_code,
    reason = "this module is the foreign function boundary of the engine; every block states its invariant"
)]

mod classes;
mod hooks;
mod sab;
mod scope;
mod scope_impl;
mod state;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, c_void};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rquickjs::qjs::*;

use self::scope::QjsScope;
use self::state::{Globals, RtShared};
use crate::{
    Capabilities, ContextBackend, EngineError, EngineInfo, InterruptHandler, JsEngine, MemoryUsage,
    ModuleHost, PromiseHook, RejectionHook, RuntimeBackend, RuntimeOptions, Scope,
};

/// The QuickJS-ng engine.
#[derive(Clone, Copy, Debug, Default)]
pub struct QuickJsEngine;

/// Returns the version of the engine.
fn engine_version() -> &'static str {
    // SAFETY: `JS_GetVersion` returns a pointer to a static NUL terminated string.
    unsafe { CStr::from_ptr(JS_GetVersion()) }
        .to_str()
        .unwrap_or("unknown")
}

/// Returns the version of the bytecode format derived from the engine version.
fn bytecode_version() -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in engine_version().bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Returns the description of the engine.
fn describe() -> EngineInfo {
    EngineInfo {
        name: "quickjs-ng",
        version: engine_version(),
        bytecode_version: bytecode_version(),
        capabilities: Capabilities {
            promise_hooks: true,
            weak_references: true,
            shared_memory: true,
            rejection_tracking: true,
            bytecode: true,
            intl: false,
            jit: false,
        },
    }
}

impl JsEngine for QuickJsEngine {
    /// Returns the description of the engine.
    fn info(&self) -> EngineInfo {
        describe()
    }

    /// Creates a runtime with the options.
    fn new_runtime(
        &self,
        options: &RuntimeOptions,
    ) -> Result<Box<dyn RuntimeBackend>, EngineError> {
        // SAFETY: creates a runtime and registers the state that the C
        // callbacks reach through its opaque pointer; the pointers are owned
        // by the `RtShared` that is created at the end of this block.
        unsafe {
            let rt = JS_NewRuntime();
            if rt.is_null() {
                return Err(EngineError::OutOfMemory);
            }
            let interrupt_flag = Arc::new(AtomicBool::new(false));
            let globals = Box::into_raw(Box::new(Globals {
                shared: RefCell::new(Weak::new()),
                finalizer_queue: RefCell::new(VecDeque::new()),
                shutting_down: Cell::new(false),
                fn_class: Cell::new(0),
                host_class: Cell::new(0),
                interrupt_flag: interrupt_flag.clone(),
            }));
            JS_SetRuntimeOpaque(rt, globals as *mut c_void);
            if !classes::register_classes(rt, &*globals) {
                JS_FreeRuntime(rt);
                drop(Box::from_raw(globals));
                return Err(EngineError::Internal(
                    "the engine classes could not be registered".into(),
                ));
            }
            let functions = sab::functions();
            JS_SetSharedArrayBufferFunctions(rt, &functions);
            JS_SetInterruptHandler(rt, Some(hooks::interrupt_callback), globals as *mut c_void);
            JS_SetHostPromiseRejectionTracker(
                rt,
                Some(hooks::rejection_callback),
                globals as *mut c_void,
            );
            JS_SetModuleLoaderFunc2(
                rt,
                None,
                Some(hooks::loader_callback),
                None,
                globals as *mut c_void,
            );
            JS_SetModuleNormalizeFunc2(rt, Some(hooks::normalize_callback));
            let shared = Rc::new(RtShared {
                rt,
                globals,
                table: RefCell::new(Vec::new()),
                epoch: Cell::new(1),
                host_data: RefCell::new(HashMap::new()),
                module_host: RefCell::new(None),
                syntax_only: Cell::new(false),
                rejection_hook: RefCell::new(None),
                promise_hook: RefCell::new(None),
                interrupt_handler: RefCell::new(None),
                interrupt_flag,
                exit_pending: Cell::new(false),
                persist: RefCell::new(HashMap::new()),
                next_persist: Cell::new(1),
                atoms: Cell::new(None),
                modules: RefCell::new(HashMap::new()),
                synthetic: RefCell::new(HashMap::new()),
                job_ctx: Cell::new(std::ptr::null_mut()),
            });
            *(*globals).shared.borrow_mut() = Rc::downgrade(&shared);
            let backend = QuickJsRuntime { shared };
            backend.set_memory_limit(options.memory_limit);
            backend.set_stack_limit(options.stack_limit);
            backend.set_gc_threshold(options.gc_threshold);
            Ok(Box::new(backend))
        }
    }
}

/// Runtime backend of the QuickJS engine.
struct QuickJsRuntime {
    shared: Rc<RtShared>,
}

impl QuickJsRuntime {
    /// The context in which finalizers and jobs without a context run; it is
    /// created on first use.
    fn service_context(&self) -> Result<*mut JSContext, EngineError> {
        let current = self.shared.job_ctx.get();
        if !current.is_null() {
            return Ok(current);
        }
        // SAFETY: creates a context of the runtime of this backend.
        let ctx = unsafe { JS_NewContext(self.shared.rt) };
        if ctx.is_null() {
            return Err(EngineError::OutOfMemory);
        }
        self.shared.job_ctx.set(ctx);
        Ok(ctx)
    }

    /// Describes the pending failure of the context as an engine error.
    fn describe_failure(&self, ctx: *mut JSContext) -> EngineError {
        let mut scope = QjsScope::enter(self.shared.clone(), ctx);
        let thrown = scope.take_exception();
        let dyn_scope: &mut dyn Scope = &mut scope;
        dyn_scope.describe_thrown(&thrown)
    }
}

impl RuntimeBackend for QuickJsRuntime {
    /// Returns the description of the engine.
    fn info(&self) -> EngineInfo {
        describe()
    }

    /// Creates a context in the runtime.
    fn new_context(&self) -> Result<Box<dyn ContextBackend>, EngineError> {
        // SAFETY: creates a context of the runtime of this backend.
        let ctx = unsafe { JS_NewContext(self.shared.rt) };
        if ctx.is_null() {
            return Err(EngineError::OutOfMemory);
        }
        Ok(Box::new(QuickJsContext {
            shared: self.shared.clone(),
            ctx,
        }))
    }

    /// Sets or removes the memory limit of the runtime.
    fn set_memory_limit(&self, limit: Option<usize>) {
        // SAFETY: the runtime is alive while `shared` is.
        unsafe { JS_SetMemoryLimit(self.shared.rt, limit.unwrap_or(0) as size_t) };
    }

    /// Sets or resets the stack limit of the runtime.
    fn set_stack_limit(&self, limit: Option<usize>) {
        let bytes = limit.unwrap_or(JS_DEFAULT_STACK_SIZE as usize);
        // SAFETY: the runtime is alive while `shared` is.
        unsafe { JS_SetMaxStackSize(self.shared.rt, bytes as size_t) };
    }

    /// Sets the threshold of the garbage collector when given.
    fn set_gc_threshold(&self, threshold: Option<usize>) {
        if let Some(bytes) = threshold {
            // SAFETY: the runtime is alive while `shared` is.
            unsafe { JS_SetGCThreshold(self.shared.rt, bytes as size_t) };
        }
    }

    /// Sets the handler that decides whether to interrupt execution.
    fn set_interrupt_handler(&self, handler: Option<InterruptHandler>) {
        *self.shared.interrupt_handler.borrow_mut() = handler;
    }

    /// Returns the flag that interrupts execution when set.
    fn interrupt_flag(&self) -> Arc<AtomicBool> {
        self.shared.interrupt_flag.clone()
    }

    /// Sets the host that loads modules.
    fn set_module_host(&self, host: Option<Rc<dyn ModuleHost>>) {
        *self.shared.module_host.borrow_mut() = host;
    }

    /// Sets the hook for unhandled promise rejections.
    fn set_rejection_hook(&self, hook: Option<RejectionHook>) {
        *self.shared.rejection_hook.borrow_mut() = hook;
    }

    /// Sets the hook for promise events.
    fn set_promise_hook(&self, hook: Option<PromiseHook>) -> Result<(), EngineError> {
        let installed = hook.is_some();
        *self.shared.promise_hook.borrow_mut() = hook;
        let callback: JSPromiseHook = if installed {
            Some(hooks::promise_hook_callback)
        } else {
            None
        };
        // SAFETY: the runtime is alive; the opaque pointer is unused by the callback.
        unsafe { JS_SetPromiseHook(self.shared.rt, callback, std::ptr::null_mut()) };
        Ok(())
    }

    /// Runs the pending microtasks and returns how many were executed.
    fn run_microtasks(&self) -> Result<usize, EngineError> {
        let mut executed = 0usize;
        loop {
            let mut job_ctx: *mut JSContext = std::ptr::null_mut();
            // SAFETY: executes one queued job of the runtime of this backend.
            let rc = unsafe { JS_ExecutePendingJob(self.shared.rt, &mut job_ctx) };
            if rc == 0 {
                return Ok(executed);
            }
            executed += 1;
            if rc < 0 {
                let ctx = if job_ctx.is_null() {
                    self.service_context()?
                } else {
                    job_ctx
                };
                return Err(self.describe_failure(ctx));
            }
        }
    }

    /// Reports whether the runtime has pending jobs.
    fn has_pending_jobs(&self) -> bool {
        // SAFETY: queries the runtime of this backend.
        unsafe { JS_IsJobPending(self.shared.rt) }
    }

    /// Runs the pending finalizers and returns how many were run.
    fn drain_finalizers(&self) -> Result<usize, EngineError> {
        let mut count = 0usize;
        loop {
            // SAFETY: the globals live as long as `shared`.
            let next = unsafe {
                (*self.shared.globals)
                    .finalizer_queue
                    .borrow_mut()
                    .pop_front()
            };
            let Some(finalizer) = next else {
                return Ok(count);
            };
            let ctx = self.service_context()?;
            let mut scope = QjsScope::enter(self.shared.clone(), ctx);
            let dyn_scope: &mut dyn Scope = &mut scope;
            finalizer(dyn_scope);
            count += 1;
        }
    }

    /// Runs the garbage collector.
    fn collect_garbage(&self) {
        // SAFETY: runs the collector of the runtime of this backend.
        unsafe { JS_RunGC(self.shared.rt) };
    }

    /// Returns the memory usage of the runtime.
    fn memory_usage(&self) -> MemoryUsage {
        // SAFETY: fills a plain counter structure; zero is a valid initial state.
        let usage = unsafe {
            let mut usage: JSMemoryUsage = std::mem::zeroed();
            JS_ComputeMemoryUsage(self.shared.rt, &mut usage);
            usage
        };
        let count = |value: i64| u64::try_from(value).unwrap_or(0);
        MemoryUsage {
            allocated_bytes: count(usage.malloc_size),
            allocation_count: count(usage.malloc_count),
            object_count: count(usage.obj_count),
            string_count: count(usage.str_count),
            function_count: count(usage.js_func_count),
            atom_count: count(usage.atom_count),
        }
    }
}

/// Context backend of the QuickJS engine.
struct QuickJsContext {
    shared: Rc<RtShared>,
    ctx: *mut JSContext,
}

impl ContextBackend for QuickJsContext {
    fn with(&self, callback: &mut dyn FnMut(&mut dyn Scope)) {
        let mut scope = QjsScope::enter(self.shared.clone(), self.ctx);
        let dyn_scope: &mut dyn Scope = &mut scope;
        callback(dyn_scope);
    }
}

impl Drop for QuickJsContext {
    /// Releases the context.
    fn drop(&mut self) {
        // SAFETY: releases the reference that `new_context` created; the
        // runtime is alive because `shared` holds it.
        unsafe { JS_FreeContext(self.ctx) };
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
