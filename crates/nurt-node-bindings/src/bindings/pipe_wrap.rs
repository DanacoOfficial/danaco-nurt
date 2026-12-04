// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/pipe_wrap.rs
// Responsibility:   The internalBinding('pipe_wrap') binding: pipe stream handles over descriptors and child process pipes.
// Dependencies:     nurt_js, crate::bindings::stream_wrap
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `pipe_wrap` binding.
//!
//! `new Pipe(type)` creates a stream handle (`constants.SOCKET`, `SERVER` or
//! `IPC`) with the members of `stream_wrap`. `pipe.open(fd)` attaches the
//! descriptor (the standard streams through the standard library); the pipes
//! of a child process are attached by the `process_wrap` binding. Named pipes
//! and Unix domain sockets (`bind`, `listen`, `connect`) are not implemented:
//! the methods return `UV_ENOTSUP`.

use std::rc::Rc;

use nurt_js::{CallInfo, ClassSpec, JsResult, MemberSpec, Scope, ScopeExt, Value, native_fn};

use crate::bindings::stream_wrap::{StreamState, endpoint_for, stream_class, stream_of};
use crate::environment::Environment;
use crate::uv;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    for (name, value) in [("SOCKET", 0.0), ("SERVER", 1.0), ("IPC", 2.0), ("UV_READABLE", 1.0), ("UV_WRITABLE", 2.0)] {
        scope.set_number(constants, name, value)?;
    }
    scope.set_named(exports, "constants", constants)?;
    let not_supported = || native_fn(|scope, _call| {
        Ok(scope.number(f64::from(uv::code_of_name("ENOTSUP").unwrap_or(uv::UV_UNKNOWN))))
    });
    let class = scope.new_class(
        stream_class("Pipe", native_fn(construct))
            .with_member(MemberSpec::method("open", native_fn(open)))
            .with_member(MemberSpec::method("bind", not_supported()))
            .with_member(MemberSpec::method("listen", not_supported()))
            .with_member(MemberSpec::method("connect", not_supported()))
            .with_member(MemberSpec::method("fchmod", not_supported()))
            .with_member(MemberSpec::method("setPendingInstances", native_fn(|scope, _call| Ok(scope.undefined())))),
    )?;
    scope.set_named(exports, "Pipe", class)?;
    let connect = scope.new_class(ClassSpec::new("PipeConnectWrap", 0, native_fn(|_scope, call| Ok(call.this))))?;
    scope.set_named(exports, "PipeConnectWrap", connect)
}

fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(StreamState::new()))?;
    Ok(call.this)
}

fn open(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = stream_of(scope, call.this)?;
    let fd = call.arg(scope, 0);
    let fd = scope.to_number(fd)? as i32;
    match endpoint_for(fd) {
        Ok(endpoint) => {
            state.fd.set(fd);
            *state.endpoint.borrow_mut() = Some(endpoint);
            Ok(scope.number(0.0))
        }
        Err(error) => Ok(scope.number(f64::from(uv::from_io_error(&error)))),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
