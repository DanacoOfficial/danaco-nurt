// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/wasm_web_api.rs
// Responsibility:   The internalBinding('wasm_web_api') binding: the hook for WebAssembly.compileStreaming.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `wasm_web_api` binding.
//!
//! `lib/internal/wasm_web_api.js` installs the function that reads a
//! `Response` for `WebAssembly.compileStreaming` and
//! `WebAssembly.instantiateStreaming`. The engine owns the `WebAssembly`
//! namespace; `setImplementation(fn)` keeps the function in the host data of the
//! runtime under [`IMPLEMENTATION_HOST_KEY`] so that the host can hand it to
//! the engine.

use std::cell::Cell;
use std::rc::Rc;

use nurt_js::{CallInfo, JsResult, Persistent, Scope, ScopeExt, Value, ValueKind};

use crate::environment::Environment;
use crate::errors;

/// Key of the host data that holds the implementation of the streaming API.
pub const IMPLEMENTATION_HOST_KEY: &str = "nurt.node.wasm_web_api";

/// The function that `setImplementation` stored.
#[derive(Default)]
pub struct StreamingImplementation {
    function: Cell<Option<Persistent>>,
}

impl StreamingImplementation {
    /// The function of the runtime of `scope`; `None` before
    /// `setImplementation` ran.
    pub fn function(scope: &mut dyn Scope) -> Option<Value> {
        let state = scope.host_data_as::<StreamingImplementation>(IMPLEMENTATION_HOST_KEY)?;
        let handle = state.function.get()?;
        scope.persistent_get(handle)
    }
}

/// Defines `setImplementation` on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.store_host_data(IMPLEMENTATION_HOST_KEY, StreamingImplementation::default());
    scope.set_method(exports, "setImplementation", 1, set_implementation)?;
    Ok(())
}

/// Stores the implementation given as the first argument.
fn set_implementation(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let function = call.arg(scope, 0);
    if scope.kind(function) != ValueKind::Function {
        return Err(errors::invalid_arg_type(
            scope,
            "fn",
            &["function"],
            function,
        ));
    }
    let state: Rc<StreamingImplementation> = scope
        .host_data_as::<StreamingImplementation>(IMPLEMENTATION_HOST_KEY)
        .ok_or_else(|| errors::invalid_state("the wasm_web_api binding is not registered"))?;
    let handle = scope.persist(function, 1)?;
    if let Some(previous) = state.function.replace(Some(handle)) {
        scope.persistent_delete(previous);
    }
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
