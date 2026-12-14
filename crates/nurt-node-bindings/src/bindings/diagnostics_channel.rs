// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/diagnostics_channel.rs
// Responsibility:   The internalBinding('diagnostics_channel') binding: the subscriber counters of native channels.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `diagnostics_channel` binding.
//!
//! `lib/diagnostics_channel.js` shares one counter per native channel with the
//! native code: the `Uint32Array` `subscribers` is indexed by the index that
//! `linkNativeChannel(callback)` hands out. The runtime has no native channel
//! that publishes by itself, so `linkNativeChannel` never calls its callback,
//! no channel gets an index and the counters stay at zero.
//! `notifyChannelActive(index)` and `notifyChannelInactive(index)` do nothing.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, TypedArrayKind, Value};

use crate::environment::Environment;

/// Number of counters in `subscribers`.
pub const CHANNEL_COUNTERS: usize = 64;

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let buffer = scope.new_array_buffer(CHANNEL_COUNTERS * 4)?;
    let counters = scope.new_typed_array(TypedArrayKind::Uint32, buffer, 0, CHANNEL_COUNTERS)?;
    scope.set_named(exports, "subscribers", counters)?;
    scope.set_method(exports, "linkNativeChannel", 1, ignore)?;
    scope.set_method(exports, "notifyChannelActive", 1, ignore)?;
    scope.set_method(exports, "notifyChannelInactive", 1, ignore)?;
    Ok(())
}

/// Ignores the call and returns an undefined value.
fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
