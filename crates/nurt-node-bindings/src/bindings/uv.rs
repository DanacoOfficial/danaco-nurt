// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/uv.rs
// Responsibility:   The internalBinding('uv') binding: error names, messages and codes.
// Dependencies:     nurt_js, crate::uv, crate::errors, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `uv` binding.
//!
//! Exports the numeric constants `UV_<NAME>` and the functions
//! `errname(err)`, `getErrorMessage(err)` and `getErrorMap()` that
//! `lib/internal/errors.js` and `lib/util.js` call.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;
use crate::errors;
use crate::uv;

/// Fills the exports object of the `uv` binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    for entry in uv::entries() {
        scope.set_number(exports, &format!("UV_{}", entry.name), f64::from(entry.code))?;
    }
    scope.set_method(exports, "errname", 1, errname)?;
    scope.set_method(exports, "getErrorMessage", 1, error_message)?;
    scope.set_method(exports, "getErrorMap", 0, error_map)?;
    Ok(())
}

/// Reads the negative integer that `errname` and `getErrorMessage` take.
fn error_code(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<i32> {
    let value = call.arg(scope, 0);
    let Some(number) = scope.as_number(value) else {
        return Err(errors::invalid_arg_type(scope, "err", &["number"], value));
    };
    if number >= 0.0 {
        return Err(errors::out_of_range("err", "< 0", &format!("{number}")));
    }
    if number < f64::from(i32::MIN) {
        return Err(errors::out_of_range("err", ">= -2147483648", &format!("{number}")));
    }
    Ok(num_traits::AsPrimitive::<i32>::as_(number))
}

/// Returns the name of the error with the code given as the first argument.
fn errname(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let code = error_code(scope, call)?;
    scope.string(&uv::name(code))
}

/// Returns the message of the error with the code given as the first argument.
fn error_message(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let code = error_code(scope, call)?;
    scope.string(&uv::message(code))
}

/// Builds `new Map([[code, [name, message]], ...])`.
fn error_map(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let global = scope.global();
    let constructor = scope.get_named(global, "Map")?;
    let map = scope.construct(constructor, &[])?;
    let set = scope.get_named(map, "set")?;
    for entry in uv::entries() {
        let handles = scope.handle_scope_open();
        let key = scope.number(f64::from(entry.code));
        let name = scope.string(entry.name)?;
        let message = scope.string(entry.message)?;
        let pair = scope.new_array_from(&[name, message])?;
        let outcome = scope.call(set, map, &[key, pair]);
        scope.handle_scope_close(handles);
        outcome?;
    }
    Ok(map)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
