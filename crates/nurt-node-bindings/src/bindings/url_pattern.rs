// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/url_pattern.rs
// Responsibility:   The internalBinding('url_pattern') binding: the URLPattern class, not implemented.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `url_pattern` binding.
//!
//! `lib/internal/url.js` reads the class `URLPattern` of the binding when it
//! loads, so the binding exists for the module to load. Nurt does not
//! implement the URL Pattern Standard: `new URLPattern()` throws
//! `ERR_METHOD_NOT_IMPLEMENTED`.

use nurt_js::{CallInfo, ClassSpec, JsResult, Scope, ScopeExt, Value, native_fn};

use crate::environment::Environment;
use crate::errors;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let class = scope.new_class(ClassSpec::new("URLPattern", 0, native_fn(construct)))?;
    scope.set_named(exports, "URLPattern", class)
}

fn construct(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("URLPattern"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
