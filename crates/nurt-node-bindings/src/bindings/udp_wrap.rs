// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/udp_wrap.rs
// Responsibility:   The internalBinding('udp_wrap') binding: the UDP classes, without datagram support.
// Dependencies:     nurt_js, crate::environment, crate::uv
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `udp_wrap` binding.
//!
//! `lib/internal/child_process.js` and `lib/dgram.js` read the classes `UDP`
//! and `SendWrap` when they load. Nurt does not implement datagrams: the
//! methods of `UDP` return `UV_ENOTSUP`, so `dgram.createSocket().bind()`
//! reports the error.

use nurt_js::{CallInfo, ClassSpec, JsResult, MemberSpec, Scope, ScopeExt, Value, native_fn};

use crate::environment::Environment;
use crate::uv;

/// The methods of `UDP`.
const METHODS: [&str; 22] = [
    "open", "bind", "bind6", "connect", "connect6", "disconnect", "send", "send6", "recvStart",
    "recvStop", "getsockname", "getpeername", "addMembership", "dropMembership",
    "addSourceSpecificMembership", "dropSourceSpecificMembership", "setMulticastInterface",
    "setMulticastTTL", "setMulticastLoopback", "setBroadcast", "setTTL", "bufferSize",
];

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    scope.set_number(constants, "UV_UDP_IPV6ONLY", 1.0)?;
    scope.set_number(constants, "UV_UDP_REUSEADDR", 4.0)?;
    scope.set_number(constants, "UV_UDP_REUSEPORT", 8.0)?;
    scope.set_named(exports, "constants", constants)?;
    let mut udp = ClassSpec::new("UDP", 0, native_fn(|_scope, call| Ok(call.this)))
        .with_member(MemberSpec::method("close", native_fn(|scope, _call| Ok(scope.undefined()))))
        .with_member(MemberSpec::method("ref", native_fn(|scope, _call| Ok(scope.undefined()))))
        .with_member(MemberSpec::method("unref", native_fn(|scope, _call| Ok(scope.undefined()))))
        .with_member(MemberSpec::method("getAsyncId", native_fn(|scope, _call| Ok(scope.number(-1.0)))));
    for name in METHODS {
        udp = udp.with_member(MemberSpec::method(name, native_fn(not_supported)));
    }
    let udp = scope.new_class(udp)?;
    scope.set_named(exports, "UDP", udp)?;
    let send = scope.new_class(ClassSpec::new("SendWrap", 0, native_fn(|_scope, call| Ok(call.this))))?;
    scope.set_named(exports, "SendWrap", send)
}

fn not_supported(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(f64::from(uv::code_of_name("ENOTSUP").unwrap_or(uv::UV_UNKNOWN))))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
