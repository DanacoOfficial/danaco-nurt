// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/permission.rs
// Responsibility:   The internalBinding('permission') binding: the permission model, which is switched off.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `permission` binding.
//!
//! The permission model (`--permission`) is not implemented, and
//! `getOptionValue('--permission')` is always `false`, so `lib/` never asks it
//! for a decision it has to refuse. The binding answers as Node does when the
//! model is off: `has(scope, reference)` returns `true` and `drop(scope,
//! reference)` does nothing.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;

/// Defines `has` and `drop` on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "has", 2, has)?;
    scope.set_method(exports, "drop", 2, drop_permission)?;
    Ok(())
}

fn has(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.boolean(true))
}

fn drop_permission(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
