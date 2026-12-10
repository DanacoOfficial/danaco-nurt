// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/internal_only_v8.rs
// Responsibility:   The internalBinding('internal_only_v8') binding: object queries, unavailable on this platform.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `internal_only_v8` binding.
//!
//! `lib/internal/heap_utils.js` reads `queryObjects` from this binding to serve
//! `v8.queryObjects()`, a debugging helper that walks the V8 heap. The engine
//! does not walk the heap, so the function fails with
//! `ERR_FEATURE_UNAVAILABLE_ON_PLATFORM`.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;
use crate::errors;

/// Defines the functions of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "queryObjects", 2, unavailable)?;
    Ok(())
}

/// Reports that the function is unavailable.
fn unavailable(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::feature_unavailable_on_platform("v8.queryObjects"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
