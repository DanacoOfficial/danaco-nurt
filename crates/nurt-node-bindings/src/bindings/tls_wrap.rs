// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/tls_wrap.rs
// Responsibility:   The internalBinding('tls_wrap') binding: the TLSWrap class that the tls module extends at load time; TLS sockets are not available.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.8
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `tls_wrap` binding.
//!
//! The module `internal/tls/wrap` assigns methods to `TLSWrap.prototype` when
//! it loads, so the class must exist for `require('tls')` and
//! `require('https')` to succeed. Programs that only load these modules, such
//! as build tools that import a development server, work. Opening a TLS socket
//! calls `wrap`, which fails with `ERR_METHOD_NOT_IMPLEMENTED`; constructing
//! `TLSWrap` directly fails with `ERR_ILLEGAL_CONSTRUCTOR`.

use nurt_js::{CallInfo, ClassSpec, ErrorKind, JsResult, Scope, ScopeExt, Value, native_fn};

use crate::environment::Environment;
use crate::errors;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let construct = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_ILLEGAL_CONSTRUCTOR",
            "Illegal constructor",
        ))
    });
    let class = scope.new_class(ClassSpec::new("TLSWrap", 0, construct))?;
    scope.set_named(exports, "TLSWrap", class)?;
    scope.set_method(exports, "wrap", 3, wrap)?;
    let no_trace = scope.boolean(false);
    scope.set_named(exports, "HAVE_SSL_TRACE", no_trace)?;
    Ok(())
}

fn wrap(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("tls.connect"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
