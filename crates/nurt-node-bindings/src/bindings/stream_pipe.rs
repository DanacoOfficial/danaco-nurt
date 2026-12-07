// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/stream_pipe.rs
// Responsibility:   The internalBinding('stream_pipe') binding: the StreamPipe class that internal/http2/core reads at load time.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.8
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `stream_pipe` binding.
//!
//! `internal/http2/core` reads `StreamPipe` when it loads and constructs it only
//! for `respondWithFD` and `respondWithFile` of an HTTP/2 stream. HTTP/2
//! sessions are not available, so constructing the class fails with
//! `ERR_METHOD_NOT_IMPLEMENTED`.

use nurt_js::{CallInfo, ClassSpec, JsResult, Scope, ScopeExt, Value, native_fn};

use crate::environment::Environment;
use crate::errors;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let construct = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::method_not_implemented("StreamPipe"))
    });
    let class = scope.new_class(ClassSpec::new("StreamPipe", 2, construct))?;
    scope.set_named(exports, "StreamPipe", class)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
