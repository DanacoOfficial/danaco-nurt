// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/heap_utils.rs
// Responsibility:   The internalBinding('heap_utils') binding: heap snapshots, unavailable on this platform.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `heap_utils` binding.
//!
//! `lib/v8.js` reads `createHeapSnapshotStream` and `triggerHeapSnapshot` from
//! this binding to serve `v8.getHeapSnapshot()` and `v8.writeHeapSnapshot()`.
//! The engine takes no V8 heap snapshot, so both functions fail with
//! `ERR_FEATURE_UNAVAILABLE_ON_PLATFORM`, the same error that Node reports for a
//! build without the snapshot support.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;
use crate::errors;

/// Defines the functions of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "createHeapSnapshotStream", 1, unavailable)?;
    scope.set_method(exports, "triggerHeapSnapshot", 2, unavailable)?;
    Ok(())
}

/// Reports that the function is unavailable.
fn unavailable(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::feature_unavailable_on_platform("v8.writeHeapSnapshot"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
