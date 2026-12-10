// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/trace_events.rs
// Responsibility:   The internalBinding('trace_events') binding: tracing with every category disabled.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `trace_events` binding.
//!
//! The runtime has no trace agent, so every category is disabled for the whole
//! life of the process: `isTraceCategoryEnabled` answers `false`,
//! `getCategoryEnabledBuffer(category)` returns a one-byte `Uint8Array` that
//! holds `0`, `trace(...)` records nothing, `getEnabledCategories()` is
//! `undefined`, and `hasAgent` is `false`. `CategorySet` accepts `enable` and
//! `disable` and keeps no state. `usePerfetto` is `false`, which selects the
//! phase characters of the JSON trace format in `lib/internal/trace_events.js`.

use nurt_js::{
    CallInfo, ClassSpec, JsResult, MemberSpec, Scope, ScopeExt, TypedArrayKind, Value, native_fn,
};

use crate::environment::Environment;

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_bool(exports, "usePerfetto", false)?;
    scope.set_bool(exports, "hasAgent", false)?;
    scope.set_method(exports, "isTraceCategoryEnabled", 1, answer_false)?;
    scope.set_method(exports, "getCategoryEnabledBuffer", 1, category_buffer)?;
    scope.set_method(exports, "setTraceCategoryStateUpdateHandler", 1, ignore)?;
    scope.set_method(exports, "trace", 5, ignore)?;
    scope.set_method(exports, "getEnabledCategories", 0, ignore)?;
    let class = scope.new_class(
        ClassSpec::new(
            "CategorySet",
            1,
            native_fn(|_scope: &mut dyn Scope, call: &CallInfo<'_>| Ok(call.this)),
        )
        .with_member(MemberSpec::method("enable", native_fn(ignore_member)))
        .with_member(MemberSpec::method("disable", native_fn(ignore_member))),
    )?;
    scope.set_named(exports, "CategorySet", class)?;
    Ok(())
}

/// Accepts the call and returns undefined without any effect.
fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Accepts the call on a member and returns undefined without any effect.
fn ignore_member(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Returns false.
fn answer_false(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.boolean(false))
}

/// Returns the buffer that holds the state of the trace categories.
fn category_buffer(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let buffer = scope.new_array_buffer(1)?;
    scope.new_typed_array(TypedArrayKind::Uint8, buffer, 0, 1)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
