// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tasks.rs
// Responsibility:   The tick queue of process.nextTick and the tracking of unhandled rejections.
// Dependencies:     std, nurt_js, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The tick queue and the tracking of rejected promises.
//!
//! Node runs `process.nextTick` callbacks before the microtasks of the engine
//! and drains both queues after every callback of the event loop. The
//! [`TaskQueue`] holds the tick callbacks and the promises that were rejected
//! without a handler. The host drains it in the epilogue of the loop: ticks
//! first, then the microtasks, then the rejections that are still unhandled.
//!
//! The queue keeps values as [`Persistent`] handles, so that they survive the
//! frame in which `nextTick` was called.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use nurt_js::{
    CallInfo, FunctionSpec, JsResult, Persistent, Scope, ScopeExt, Value, ValueKind, native_fn,
};

use crate::errors;

/// Key of the host data that holds the queue of a runtime.
pub const TASK_QUEUE_HOST_KEY: &str = "nurt.node.task_queue";

struct TickEntry {
    callback: Persistent,
    args: Vec<Persistent>,
}

struct RejectionRecord {
    promise: Persistent,
    reason: Persistent,
}

/// A rejection that nothing handled, with the values of the current frame.
#[derive(Clone, Copy, Debug)]
pub struct UnhandledRejection {
    /// The rejected promise.
    pub promise: Value,
    /// The reason of the rejection.
    pub reason: Value,
}

/// The tick queue and the list of unhandled rejections of one runtime.
#[derive(Default)]
pub struct TaskQueue {
    ticks: RefCell<VecDeque<TickEntry>>,
    rejections: RefCell<Vec<RejectionRecord>>,
}

impl TaskQueue {
    /// The queue of the runtime of `scope`, created on first use.
    pub fn from_scope(scope: &mut dyn Scope) -> Rc<TaskQueue> {
        if let Some(queue) = scope.host_data_as::<TaskQueue>(TASK_QUEUE_HOST_KEY) {
            return queue;
        }
        let queue = Rc::new(TaskQueue::default());
        scope.set_host_data(TASK_QUEUE_HOST_KEY, queue.clone());
        queue
    }

    /// Appends a tick callback with its arguments.
    pub fn enqueue_tick(
        &self,
        scope: &mut dyn Scope,
        callback: Value,
        args: &[Value],
    ) -> JsResult<()> {
        let callback = scope.persist(callback, 1)?;
        let mut kept = Vec::with_capacity(args.len());
        for arg in args {
            kept.push(scope.persist(*arg, 1)?);
        }
        self.ticks.borrow_mut().push_back(TickEntry {
            callback,
            args: kept,
        });
        Ok(())
    }

    /// `true` when a tick callback is queued.
    pub fn has_ticks(&self) -> bool {
        !self.ticks.borrow().is_empty()
    }

    /// `true` when a rejection without a handler is recorded.
    pub fn has_rejections(&self) -> bool {
        !self.rejections.borrow().is_empty()
    }

    /// Runs the queued tick callbacks in order, including those that the
    /// callbacks queue. Returns `true` when at least one callback ran. A
    /// callback that throws stops the run; the callbacks that follow stay
    /// queued.
    pub fn run_ticks(&self, scope: &mut dyn Scope) -> JsResult<bool> {
        let mut ran = false;
        loop {
            let entry = self.ticks.borrow_mut().pop_front();
            let Some(entry) = entry else {
                return Ok(ran);
            };
            ran = true;
            let callback = scope.persistent_get(entry.callback);
            let mut args = Vec::with_capacity(entry.args.len());
            for arg in &entry.args {
                if let Some(value) = scope.persistent_get(*arg) {
                    args.push(value);
                }
            }
            scope.persistent_delete(entry.callback);
            for arg in &entry.args {
                scope.persistent_delete(*arg);
            }
            if let Some(callback) = callback {
                let receiver = scope.undefined();
                scope.call(callback, receiver, &args)?;
            }
        }
    }

    /// Records a rejection event of the engine: a rejection without a handler
    /// is added, a handler that was added later removes the record.
    pub fn record_rejection(
        &self,
        scope: &mut dyn Scope,
        promise: Value,
        reason: Value,
        handled: bool,
    ) {
        if handled {
            let mut records = self.rejections.borrow_mut();
            let mut index = 0;
            while let Some(record) = records.get(index) {
                let stored = scope.persistent_get(record.promise);
                let same = stored.is_some_and(|stored| scope.strict_equals(stored, promise));
                if same {
                    let removed = records.remove(index);
                    scope.persistent_delete(removed.promise);
                    scope.persistent_delete(removed.reason);
                } else {
                    index += 1;
                }
            }
            return;
        }
        let (Ok(promise), Ok(reason)) = (scope.persist(promise, 1), scope.persist(reason, 1))
        else {
            return;
        };
        self.rejections
            .borrow_mut()
            .push(RejectionRecord { promise, reason });
    }

    /// Takes the rejections that are still unhandled, with their values in the
    /// current frame.
    pub fn take_unhandled(&self, scope: &mut dyn Scope) -> Vec<UnhandledRejection> {
        let records: Vec<RejectionRecord> = std::mem::take(&mut *self.rejections.borrow_mut());
        let mut taken = Vec::with_capacity(records.len());
        for record in records {
            let promise = scope.persistent_get(record.promise);
            let reason = scope.persistent_get(record.reason);
            scope.persistent_delete(record.promise);
            scope.persistent_delete(record.reason);
            if let (Some(promise), Some(reason)) = (promise, reason) {
                taken.push(UnhandledRejection { promise, reason });
            }
        }
        taken
    }
}

/// Creates the function `process.nextTick(callback, ...args)`.
pub fn next_tick_function(scope: &mut dyn Scope) -> JsResult<Value> {
    let body = native_fn(|scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let callback = call.arg(scope, 0);
        if scope.kind(callback) != ValueKind::Function {
            return Err(errors::invalid_arg_type(
                scope,
                "callback",
                &["function"],
                callback,
            ));
        }
        let rest: Vec<Value> = call.args.iter().skip(1).copied().collect();
        TaskQueue::from_scope(scope).enqueue_tick(scope, callback, &rest)?;
        Ok(scope.undefined())
    });
    scope.new_function(FunctionSpec::new("nextTick", 1, body))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
