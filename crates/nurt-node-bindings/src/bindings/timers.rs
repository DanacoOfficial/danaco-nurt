// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/timers.rs
// Responsibility:   The internalBinding('timers') binding: the timer handle and the immediate queue.
// Dependencies:     nurt_js, crate::environment, crate::loop_api, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `timers` binding.
//!
//! The binding follows `src/timers.cc` of Node. JavaScript keeps the lists of
//! timers and immediates; the binding owns three handles of the loop:
//!
//! * a timer handle that fires `processTimers(now)` and is re-armed with the
//!   expiry that the function returns (positive: the handle keeps the loop
//!   alive; negative: it does not; zero: no timer is left);
//! * a check handle that calls `processImmediate()` in the check phase of
//!   every iteration in which `immediateInfo[kCount]` is not zero;
//! * an idle handle that keeps the poll phase from blocking while referenced
//!   immediates exist.
//!
//! Exports: `setupTimers`, `scheduleTimer`, `toggleTimerRef`,
//! `toggleImmediateRef`, `getLibuvNow`, `immediateInfo` and `timeoutInfo`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nurt_js::{CallInfo, JsResult, Persistent, Scope, ScopeExt, TypedArrayKind, Value, ValueKind};

use crate::environment::Environment;
use crate::errors;
use crate::loop_api::{HandleId, HandleKind, LoopCore};

const STATE_KEY: &str = "nurt.node.timers";
const IMMEDIATE_COUNT: usize = 0;
const IMMEDIATE_REF_COUNT: usize = 1;

struct TimersState {
    base: u64,
    lp: Rc<dyn LoopCore>,
    process_immediate: RefCell<Option<Persistent>>,
    process_timers: RefCell<Option<Persistent>>,
    immediate_info: Persistent,
    timer: Cell<Option<HandleId>>,
    idle: Cell<Option<HandleId>>,
}

impl TimersState {
    /// Returns the identifier of the timer handle when it exists.
    fn timer_handle(&self) -> Option<HandleId> {
        self.timer.get()
    }

    /// Returns the loop time elapsed since the base time.
    fn now(&self) -> u64 {
        self.lp.update_time();
        self.lp.now().saturating_sub(self.base)
    }

    /// Sets whether the pending immediate callbacks keep the event loop alive.
    fn set_immediate_ref(&self, referenced: bool) {
        let Some(idle) = self.idle.get() else {
            return;
        };
        if referenced {
            self.lp.handle_start(idle);
        } else {
            self.lp.handle_stop(idle);
        }
    }

    /// Schedules the timer to fire after the given duration.
    fn schedule(&self, duration: u64) {
        if let Some(timer) = self.timer_handle() {
            self.lp.timer_start(timer, duration, 0);
        }
    }
}

/// Returns the timers state stored in the host data.
fn state(scope: &mut dyn Scope) -> JsResult<Rc<TimersState>> {
    scope
        .host_data_as::<TimersState>(STATE_KEY)
        .ok_or_else(|| errors::invalid_state("the timers binding is not registered"))
}

fn read_info(scope: &mut dyn Scope, handle: Persistent) -> Option<[u32; 3]> {
    let view = scope.persistent_get(handle)?;
    let mut words = [0u32; 3];
    let read = scope.with_bytes(view, &mut |bytes| {
        for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_ne_bytes(*chunk);
        }
    });
    read.then_some(words)
}

/// Runs the timer callback for the timers that are due.
fn fire_timers(scope: &mut dyn Scope, timers: &TimersState) -> JsResult<()> {
    let callback = timers.process_timers.borrow().and_then(|handle| scope.persistent_get(handle));
    let Some(callback) = callback else {
        return Ok(());
    };
    let now = scope.number(timers.now() as f64);
    let receiver = scope.undefined();
    let outcome = scope.call(callback, receiver, &[now]);
    let result = match outcome {
        Ok(result) => result,
        Err(thrown) => {
            timers.schedule(1);
            if let Some(timer) = timers.timer_handle() {
                timers.lp.handle_ref(timer);
            }
            return Err(thrown);
        }
    };
    let expiry = num_traits::AsPrimitive::<i64>::as_(scope.as_number(result).unwrap_or(0.0));
    let Some(timer) = timers.timer_handle() else {
        return Ok(());
    };
    if expiry != 0 {
        let remaining = expiry.abs() - i64::try_from(timers.now()).unwrap_or(i64::MAX);
        timers.schedule(if remaining > 0 { num_traits::AsPrimitive::<u64>::as_(remaining) } else { 1 });
        if expiry > 0 {
            timers.lp.handle_ref(timer);
        } else {
            timers.lp.handle_unref(timer);
        }
    } else {
        timers.lp.handle_unref(timer);
    }
    Ok(())
}

/// Runs the pending immediate callbacks.
fn check_immediates(scope: &mut dyn Scope, timers: &TimersState) -> JsResult<()> {
    let Some(info) = read_info(scope, timers.immediate_info) else {
        return Ok(());
    };
    if info[IMMEDIATE_COUNT] == 0 {
        return Ok(());
    }
    let callback = timers.process_immediate.borrow().and_then(|handle| scope.persistent_get(handle));
    if let Some(callback) = callback {
        let receiver = scope.undefined();
        scope.call(callback, receiver, &[])?;
    }
    if let Some(after) = read_info(scope, timers.immediate_info)
        && after[IMMEDIATE_REF_COUNT] == 0 {
            timers.set_immediate_ref(false);
        }
    Ok(())
}

/// Fills the exports object of the `timers` binding.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let lp = environment.loop_core().clone();
    let immediate_buffer = scope.new_array_buffer(12)?;
    let immediate_info = scope.new_typed_array(TypedArrayKind::Uint32, immediate_buffer, 0, 3)?;
    let timer_buffer = scope.new_array_buffer(4)?;
    let timer_info = scope.new_typed_array(TypedArrayKind::Int32, timer_buffer, 0, 1)?;
    let info_handle = scope.persist(immediate_info, 1)?;
    let timers = Rc::new(TimersState {
        base: lp.now(),
        lp: lp.clone(),
        process_immediate: RefCell::new(None),
        process_timers: RefCell::new(None),
        immediate_info: info_handle,
        timer: Cell::new(None),
        idle: Cell::new(None),
    });
    let fire = timers.clone();
    let timer = lp.create_handle(HandleKind::Timer, Rc::new(move |scope: &mut dyn Scope| fire_timers(scope, &fire)));
    lp.handle_unref(timer);
    timers.timer.set(Some(timer));
    let idle = lp.create_handle(HandleKind::Idle, Rc::new(|_scope: &mut dyn Scope| Ok(())));
    timers.idle.set(Some(idle));
    let check_state = timers.clone();
    let check = lp.create_handle(
        HandleKind::Check,
        Rc::new(move |scope: &mut dyn Scope| check_immediates(scope, &check_state)),
    );
    lp.handle_unref(check);
    lp.handle_start(check);
    scope.set_host_data(STATE_KEY, timers);
    scope.set_named(exports, "immediateInfo", immediate_info)?;
    scope.set_named(exports, "timeoutInfo", timer_info)?;
    scope.set_method(exports, "setupTimers", 2, setup_timers)?;
    scope.set_method(exports, "scheduleTimer", 1, schedule_timer)?;
    scope.set_method(exports, "toggleTimerRef", 1, toggle_timer_ref)?;
    scope.set_method(exports, "toggleImmediateRef", 1, toggle_immediate_ref)?;
    scope.set_method(exports, "getLibuvNow", 0, get_libuv_now)?;
    Ok(())
}

/// Sets up the timers with the callbacks given as the arguments.
fn setup_timers(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let (immediate, timers_callback) = (call.arg(scope, 0), call.arg(scope, 1));
    for (name, value) in [("processImmediate", immediate), ("processTimers", timers_callback)] {
        if scope.kind(value) != ValueKind::Function {
            return Err(errors::invalid_arg_type(scope, name, &["function"], value));
        }
    }
    let timers = state(scope)?;
    let immediate_handle = scope.persist(immediate, 1)?;
    let timers_handle = scope.persist(timers_callback, 1)?;
    *timers.process_immediate.borrow_mut() = Some(immediate_handle);
    *timers.process_timers.borrow_mut() = Some(timers_handle);
    Ok(scope.undefined())
}

/// Schedules the timer to fire after the duration given as the first argument.
fn schedule_timer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let duration_value = call.arg(scope, 0);
    let Some(duration) = scope.as_number(duration_value) else {
        return Err(errors::invalid_arg_type(scope, "duration", &["number"], duration_value));
    };
    let timers = state(scope)?;
    let delay = if duration.is_finite() && duration > 1.0 { num_traits::AsPrimitive::<u64>::as_(duration) } else { 1 };
    timers.schedule(delay);
    Ok(scope.undefined())
}

/// Sets whether the timer keeps the event loop alive.
fn toggle_timer_ref(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let flag = call.arg(scope, 0);
    let referenced = scope.to_boolean(flag);
    let timers = state(scope)?;
    if let Some(timer) = timers.timer_handle() {
        if referenced {
            timers.lp.handle_ref(timer);
        } else {
            timers.lp.handle_unref(timer);
        }
    }
    Ok(scope.undefined())
}

/// Sets whether the pending immediate callbacks keep the event loop alive.
fn toggle_immediate_ref(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let flag = call.arg(scope, 0);
    let referenced = scope.to_boolean(flag);
    state(scope)?.set_immediate_ref(referenced);
    Ok(scope.undefined())
}

/// Returns the current loop time in milliseconds.
fn get_libuv_now(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let timers = state(scope)?;
    Ok(scope.number(timers.now() as f64))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
