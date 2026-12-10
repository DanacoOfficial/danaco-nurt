// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/signal_wrap.rs
// Responsibility:   The internalBinding('signal_wrap') binding: the Signal handle that process.on('SIGxxx') uses.
// Dependencies:     nurt_js, crate::environment, crate::errors, crate::loop_api, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `signal_wrap` binding.
//!
//! The class `Signal` is the handle that `lib/internal/process/signal.js` creates
//! for every signal that has a listener. It follows `src/signal_wrap.cc`:
//!
//! * `start(signum)` registers the signal with the event loop and returns `0`, or
//!   a negative `UV_*` code; each delivery calls `this.onsignal(signum)`;
//! * `stop()` unregisters the signal and returns `0`;
//! * `close(callback)`, `ref()`, `unref()`, `hasRef()` and `getAsyncId()` are the
//!   methods of a handle; the handle keeps the loop alive while it is referenced
//!   and active.
//!
//! The signal itself is delivered by the loop ([`LoopCore::signal_start`]).

use std::cell::Cell;
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, JsResult, MemberSpec, Persistent, Scope, ScopeExt, Value, ValueKind,
    native_fn,
};

use crate::environment::Environment;
use crate::errors;
use crate::loop_api::{HandleId, LoopCore, SignalCallback};
use crate::uv;

struct SignalState {
    handle: Cell<Option<HandleId>>,
    object: Cell<Option<Persistent>>,
    referenced: Cell<bool>,
}

/// Returns the signal state wrapped in the given value.
fn state(scope: &mut dyn Scope, this: Value) -> JsResult<Rc<SignalState>> {
    let wrapped = scope.wrapped(this)?;
    wrapped
        .and_then(|data| data.downcast::<SignalState>().ok())
        .ok_or_else(|| errors::invalid_this("Signal"))
}

/// Defines the class `Signal` on the exports object.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let lp: Rc<dyn LoopCore> = environment.loop_core().clone();

    let constructor = native_fn(|scope: &mut dyn Scope, call: &CallInfo<'_>| {
        if !call.is_construct_call() {
            return Err(errors::invalid_this("Signal"));
        }
        let record = SignalState {
            handle: Cell::new(None),
            object: Cell::new(None),
            referenced: Cell::new(true),
        };
        scope.wrap(call.this, Rc::new(record))?;
        Ok(call.this)
    });

    let start_loop = lp.clone();
    let start = native_fn(move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let record = state(scope, call.this)?;
        let number = call.arg(scope, 0);
        let signum = num_traits::AsPrimitive::<i32>::as_(scope.to_number(number)?);
        release(scope, &start_loop, &record);
        let object = scope.persist(call.this, 1)?;
        let callback: SignalCallback = Rc::new(move |scope: &mut dyn Scope, signum: i32| {
            let Some(target) = scope.persistent_get(object) else {
                return Ok(());
            };
            let handler = scope.get_named(target, "onsignal")?;
            if scope.kind(handler) != ValueKind::Function {
                return Ok(());
            }
            let argument = scope.number(f64::from(signum));
            scope.call(handler, target, &[argument])?;
            Ok(())
        });
        match start_loop.signal_start(signum, callback) {
            Ok(handle) => {
                if !record.referenced.get() {
                    start_loop.handle_unref(handle);
                }
                record.handle.set(Some(handle));
                record.object.set(Some(object));
                Ok(scope.number(0.0))
            }
            Err(error) => {
                scope.persistent_delete(object);
                Ok(scope.number(f64::from(uv::from_io_error(&error))))
            }
        }
    });

    let stop_loop = lp.clone();
    let stop = native_fn(move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let record = state(scope, call.this)?;
        release(scope, &stop_loop, &record);
        Ok(scope.number(0.0))
    });

    let close_loop = lp.clone();
    let close = native_fn(move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let record = state(scope, call.this)?;
        release(scope, &close_loop, &record);
        let callback = call.arg(scope, 0);
        if scope.kind(callback) == ValueKind::Function {
            let handle = scope.persist(callback, 1)?;
            let owner = scope.persist(call.this, 1)?;
            close_loop.post_pending(Box::new(move |scope: &mut dyn Scope| {
                let function = scope.persistent_get(handle);
                let receiver = scope.persistent_get(owner);
                scope.persistent_delete(handle);
                scope.persistent_delete(owner);
                if let (Some(function), Some(receiver)) = (function, receiver) {
                    scope.call(function, receiver, &[])?;
                }
                Ok(())
            }));
        }
        Ok(scope.undefined())
    });

    let ref_loop = lp.clone();
    let reference = native_fn(move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let record = state(scope, call.this)?;
        record.referenced.set(true);
        if let Some(handle) = record.handle.get() {
            ref_loop.handle_ref(handle);
        }
        Ok(scope.undefined())
    });

    let unref_loop = lp.clone();
    let unreference = native_fn(move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let record = state(scope, call.this)?;
        record.referenced.set(false);
        if let Some(handle) = record.handle.get() {
            unref_loop.handle_unref(handle);
        }
        Ok(scope.undefined())
    });

    let has_ref = native_fn(|scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let record = state(scope, call.this)?;
        Ok(scope.boolean(record.referenced.get()))
    });

    let async_id = native_fn(|scope: &mut dyn Scope, _call: &CallInfo<'_>| Ok(scope.number(-1.0)));

    let class = scope.new_class(
        ClassSpec::new("Signal", 0, constructor)
            .with_member(MemberSpec::method("start", start))
            .with_member(MemberSpec::method("stop", stop))
            .with_member(MemberSpec::method("close", close))
            .with_member(MemberSpec::method("ref", reference))
            .with_member(MemberSpec::method("unref", unreference))
            .with_member(MemberSpec::method("hasRef", has_ref))
            .with_member(MemberSpec::method("getAsyncId", async_id)),
    )?;
    scope.set_named(exports, "Signal", class)
}

/// Closes the loop handle of a started signal and drops the reference to the
/// JavaScript object.
fn release(scope: &mut dyn Scope, lp: &Rc<dyn LoopCore>, record: &SignalState) {
    if let Some(handle) = record.handle.take() {
        lp.handle_close(handle, None);
    }
    if let Some(object) = record.object.take() {
        scope.persistent_delete(object);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
