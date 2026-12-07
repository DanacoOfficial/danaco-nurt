// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/js_stream.rs
// Responsibility:   The internalBinding('js_stream') binding: the JSStream class that the module internal/js_stream_socket reads at load time.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.8
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `js_stream` binding.
//!
//! `internal/js_stream_socket` reads `JSStream` when it loads; the module is
//! loaded by `internal/tls/wrap`, so `require('tls')` and `require('https')`
//! need the class. A `JSStream` handle carries a TLS connection over a stream
//! written in JavaScript, and TLS sockets are not available, so constructing
//! the class fails with `ERR_METHOD_NOT_IMPLEMENTED`.

use nurt_js::{CallInfo, ClassSpec, JsResult, Scope, ScopeExt, Value, native_fn};

use crate::environment::Environment;
use crate::errors;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let construct = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::method_not_implemented("JSStream"))
    });
    let class = scope.new_class(ClassSpec::new("JSStream", 0, construct))?;
    scope.set_named(exports, "JSStream", class)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
