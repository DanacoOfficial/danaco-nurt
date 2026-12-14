// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/sea.rs
// Responsibility:   The internalBinding('sea') binding: a process that is not a single executable application.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `sea` binding.
//!
//! The runtime is never a single executable application, so `isSea()` is
//! `false`, `isExperimentalSeaWarningNeeded()` is `false`, `getAssetKeys()` is
//! an empty array and `getAsset(key)` is `undefined`. The virtual file system
//! of an application is not part of the runtime: `isVfsEnabled()` and
//! `isVfsArchiveEnabled()` are `false`.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;

/// Defines the functions of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "isSea", 0, answer_false)?;
    scope.set_method(exports, "isExperimentalSeaWarningNeeded", 0, answer_false)?;
    scope.set_method(exports, "isVfsEnabled", 0, answer_false)?;
    scope.set_method(exports, "isVfsArchiveEnabled", 0, answer_false)?;
    scope.set_method(exports, "getAssetKeys", 0, asset_keys)?;
    scope.set_method(exports, "getAsset", 1, asset)?;
    Ok(())
}

/// Returns false.
fn answer_false(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.boolean(false))
}

/// Returns an empty array of asset keys.
fn asset_keys(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    scope.new_array()
}

/// Returns undefined because no asset is embedded.
fn asset(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
