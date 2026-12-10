// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/task_queue.rs
// Responsibility:   The internalBinding('task_queue') binding: the tick callback, microtasks and promise rejection events.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `task_queue` binding.
//!
//! `lib/internal/process/task_queues.js` implements `process.nextTick` and the
//! processing of rejected promises in JavaScript and drives them through this
//! binding, as in `src/node_task_queue.cc`:
//!
//! * `tickInfo`: a `Uint8Array` of two flags, `kHasTickScheduled` (index 0) and
//!   `kHasRejectionToWarn` (index 1), that the script sets and the host reads;
//! * `setTickCallback(fn)`: the function `processTicksAndRejections` that the
//!   host calls after every callback of the event loop when a flag is set;
//! * `setPromiseRejectCallback(fn)`: the function `promiseRejectHandler`
//!   that the host calls for every rejection event of the engine, with the type
//!   (`promiseRejectEvents`), the promise and the value;
//! * `enqueueMicrotask(fn)`: queues `fn` as a microtask;
//! * `runMicrotasks()`: drains the microtask queue through the
//!   [`MicrotaskRunner`] that the host installs with
//!   [`TaskQueueHooks::set_microtask_runner`]; the engine owns the queue and
//!   a callback cannot reach it any other way. Without a runner the function
//!   does nothing, because the host drains the queue itself after the callback.
//!
//! [`TaskQueueHooks`] is the host side of the binding.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nurt_js::{
    CallInfo, JsResult, Persistent, Scope, ScopeExt, TypedArrayKind, Value, ValueKind, native_fn,
};

use crate::environment::Environment;
use crate::errors;

/// Key of the host data that holds the [`TaskQueueHooks`] of a runtime.
pub const HOOKS_HOST_KEY: &str = "nurt.node.task_queue_hooks";

/// Index of `kHasTickScheduled` in `tickInfo`.
pub const K_HAS_TICK_SCHEDULED: usize = 0;
/// Index of `kHasRejectionToWarn` in `tickInfo`.
pub const K_HAS_REJECTION_TO_WARN: usize = 1;

/// Type of a rejection event, as `promiseRejectEvents` numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromiseRejectEvent {
    /// A promise was rejected and has no handler.
    RejectWithNoHandler = 0,
    /// A handler was added to a promise that had been reported.
    HandlerAddedAfterReject = 1,
    /// `resolve` was called on a settled promise.
    ResolveAfterResolved = 2,
    /// `reject` was called on a settled promise.
    RejectAfterResolved = 3,
}

/// Function that drains the microtask queue of the engine.
pub type MicrotaskRunner = Rc<dyn Fn(&mut dyn Scope) -> JsResult<()>>;

/// The callbacks and flags that the binding stores for the host.
#[derive(Default)]
pub struct TaskQueueHooks {
    tick_info: Cell<Option<Persistent>>,
    tick_callback: Cell<Option<Persistent>>,
    reject_callback: Cell<Option<Persistent>>,
    runner: RefCell<Option<MicrotaskRunner>>,
}

impl TaskQueueHooks {
    /// The hooks of the runtime of `scope`; `None` before the binding is
    /// registered.
    pub fn from_scope(scope: &mut dyn Scope) -> Option<Rc<TaskQueueHooks>> {
        scope.host_data_as::<TaskQueueHooks>(HOOKS_HOST_KEY)
    }

    /// Installs the function that `runMicrotasks` calls.
    pub fn set_microtask_runner(&self, runner: MicrotaskRunner) {
        *self.runner.borrow_mut() = Some(runner);
    }

    /// The function of `setTickCallback`.
    pub fn tick_callback(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.tick_callback
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The function of `setPromiseRejectCallback`.
    pub fn reject_callback(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.reject_callback
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// `true` when `process.nextTick` queued a callback.
    pub fn has_tick_scheduled(&self, scope: &mut dyn Scope) -> bool {
        self.flag(scope, K_HAS_TICK_SCHEDULED)
    }

    /// `true` when the script recorded a rejection that has to be reported.
    pub fn has_rejection_to_warn(&self, scope: &mut dyn Scope) -> bool {
        self.flag(scope, K_HAS_REJECTION_TO_WARN)
    }

    /// Returns the value of the flag at the given index of the shared flags array.
    fn flag(&self, scope: &mut dyn Scope, index: usize) -> bool {
        let Some(view) = self
            .tick_info
            .get()
            .and_then(|handle| scope.persistent_get(handle))
        else {
            return false;
        };
        let mut set = false;
        scope.with_bytes(view, &mut |bytes: &mut [u8]| {
            set = bytes.get(index).copied().unwrap_or(0) != 0;
        });
        set
    }

    /// Calls the function of `setPromiseRejectCallback` with the event, the
    /// promise and the value (or the reason). Does nothing when no function
    /// was set.
    pub fn report_rejection(
        &self,
        scope: &mut dyn Scope,
        event: PromiseRejectEvent,
        promise: Value,
        value: Value,
    ) -> JsResult<()> {
        let Some(callback) = self.reject_callback(scope) else {
            return Ok(());
        };
        let kind = scope.number(f64::from(event as u8));
        let receiver = scope.undefined();
        scope.call(callback, receiver, &[kind, promise, value])?;
        Ok(())
    }

    /// Calls the function of `setTickCallback` when a tick or a rejection is
    /// pending. Returns `true` when it ran.
    pub fn run_tick_callback(&self, scope: &mut dyn Scope) -> JsResult<bool> {
        if !self.has_tick_scheduled(scope) && !self.has_rejection_to_warn(scope) {
            return Ok(false);
        }
        let Some(callback) = self.tick_callback(scope) else {
            return Ok(false);
        };
        let receiver = scope.undefined();
        scope.call(callback, receiver, &[])?;
        Ok(true)
    }
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let hooks = Rc::new(TaskQueueHooks::default());
    scope.set_host_data(HOOKS_HOST_KEY, hooks.clone());

    let buffer = scope.new_array_buffer(2)?;
    let tick_info = scope.new_typed_array(TypedArrayKind::Uint8, buffer, 0, 2)?;
    hooks.tick_info.set(Some(scope.persist(tick_info, 1)?));
    scope.set_named(exports, "tickInfo", tick_info)?;

    let events = scope.new_object()?;
    for (name, event) in [
        (
            "kPromiseRejectWithNoHandler",
            PromiseRejectEvent::RejectWithNoHandler,
        ),
        (
            "kPromiseHandlerAddedAfterReject",
            PromiseRejectEvent::HandlerAddedAfterReject,
        ),
        (
            "kPromiseResolveAfterResolved",
            PromiseRejectEvent::ResolveAfterResolved,
        ),
        (
            "kPromiseRejectAfterResolved",
            PromiseRejectEvent::RejectAfterResolved,
        ),
    ] {
        scope.set_number(events, name, f64::from(event as u8))?;
    }
    scope.set_named(exports, "promiseRejectEvents", events)?;

    scope.set_method(exports, "setTickCallback", 1, set_tick_callback)?;
    scope.set_method(exports, "setPromiseRejectCallback", 1, set_reject_callback)?;
    scope.set_method(exports, "enqueueMicrotask", 1, enqueue_microtask)?;
    scope.set_method(exports, "runMicrotasks", 0, run_microtasks)?;
    Ok(())
}

/// Returns the task queue hooks stored in the host data.
fn hooks(scope: &mut dyn Scope) -> JsResult<Rc<TaskQueueHooks>> {
    TaskQueueHooks::from_scope(scope)
        .ok_or_else(|| errors::invalid_state("the task_queue binding is not registered"))
}

/// Stores the function given as the first argument in the given slot of the hooks.
fn store(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    slot: fn(&TaskQueueHooks) -> &Cell<Option<Persistent>>,
) -> JsResult<Value> {
    let function = call.arg(scope, 0);
    if scope.kind(function) != ValueKind::Function {
        return Err(errors::invalid_arg_type(
            scope,
            "fn",
            &["function"],
            function,
        ));
    }
    let record = hooks(scope)?;
    let handle = scope.persist(function, 1)?;
    if let Some(previous) = slot(&record).replace(Some(handle)) {
        scope.persistent_delete(previous);
    }
    Ok(scope.undefined())
}

/// Stores the callback that runs after each tick.
fn set_tick_callback(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.tick_callback)
}

/// Stores the callback that handles rejected promises.
fn set_reject_callback(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.reject_callback)
}

/// Adds the function given as the first argument to the microtask queue.
fn enqueue_microtask(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let function = call.arg(scope, 0);
    if scope.kind(function) != ValueKind::Function {
        return Err(errors::invalid_arg_type(
            scope,
            "callback",
            &["function"],
            function,
        ));
    }
    let handle = scope.persist(function, 1)?;
    scope.enqueue_microtask(native_fn(
        move |scope: &mut dyn Scope, _call: &CallInfo<'_>| {
            let function = scope.persistent_get(handle);
            scope.persistent_delete(handle);
            match function {
                Some(function) => {
                    let receiver = scope.undefined();
                    scope.call(function, receiver, &[])
                }
                None => Ok(scope.undefined()),
            }
        },
    ))?;
    Ok(scope.undefined())
}

/// Runs the queued microtasks.
fn run_microtasks(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let record = hooks(scope)?;
    let runner = record.runner.borrow().clone();
    if let Some(runner) = runner {
        runner(scope)?;
    }
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
