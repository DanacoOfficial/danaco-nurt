// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/async_context_frame.rs
// Responsibility:   The internalBinding('async_context_frame') binding: the slot of the continuation-preserved embedder data.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `async_context_frame` binding.
//!
//! `lib/internal/async_context_frame.js` keeps the current `AsyncContextFrame`
//! in the slot that V8 calls the continuation-preserved embedder data. The
//! binding owns the slot of the runtime: `setContinuationPreservedEmbedderData`
//! stores a value and `getContinuationPreservedEmbedderData` returns it, or
//! `undefined` while the slot is empty. The engine does not copy the slot into
//! promise reactions, so the frame follows `await` only through the hooks of
//! `async_hooks`; the option `--async-context-frame` therefore defaults to off.

use std::cell::Cell;

use nurt_js::{CallInfo, JsResult, Persistent, Scope, ScopeExt, Value};

use crate::environment::Environment;
use crate::errors;

const STATE_KEY: &str = "nurt.node.async_context_frame";

#[derive(Default)]
struct FrameSlot {
    data: Cell<Option<Persistent>>,
}

/// Fills the exports object of the `async_context_frame` binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.store_host_data(STATE_KEY, FrameSlot::default());
    scope.set_method(exports, "getContinuationPreservedEmbedderData", 0, get_data)?;
    scope.set_method(exports, "setContinuationPreservedEmbedderData", 1, set_data)?;
    Ok(())
}

/// Returns the slot of the context frame of the scope.
fn slot(scope: &mut dyn Scope) -> JsResult<std::rc::Rc<FrameSlot>> {
    scope
        .host_data_as::<FrameSlot>(STATE_KEY)
        .ok_or_else(|| errors::invalid_state("the async_context_frame binding is not registered"))
}

/// Returns the data of the context frame.
fn get_data(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let slot = slot(scope)?;
    match slot
        .data
        .get()
        .and_then(|handle| scope.persistent_get(handle))
    {
        Some(value) => Ok(value),
        None => Ok(scope.undefined()),
    }
}

/// Sets the data of the context frame.
fn set_data(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let slot = slot(scope)?;
    let value = call.arg(scope, 0);
    let undefined = scope.undefined();
    let replacement = if scope.strict_equals(value, undefined) {
        None
    } else {
        Some(scope.persist(value, 1)?)
    };
    if let Some(previous) = slot.data.replace(replacement) {
        scope.persistent_delete(previous);
    }
    Ok(undefined)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
