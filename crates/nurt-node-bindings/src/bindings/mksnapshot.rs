// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/mksnapshot.rs
// Responsibility:   The internalBinding('mksnapshot') binding: a process that does not build a startup snapshot.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `mksnapshot` binding.
//!
//! The runtime never builds or restores a startup snapshot. The binding gives
//! `lib/internal/v8/startup_snapshot.js` what it reads at load time:
//! `isBuildingSnapshotBuffer` is a one-byte `Uint8Array` that holds `0`, the
//! three `set*` functions accept a callback and ignore it (no snapshot is ever
//! serialized or deserialized), and `runEmbedderPreload` does nothing.
//! `compileSerializeMain` fails with `ERR_METHOD_NOT_IMPLEMENTED`.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, TypedArrayKind, Value};

use crate::environment::Environment;
use crate::errors;

/// Name that Node gives the main script of a snapshot without a file.
pub const ANONYMOUS_MAIN_PATH: &str = "__node_anonymous_main";

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let buffer = scope.new_array_buffer(1)?;
    let flag = scope.new_typed_array(TypedArrayKind::Uint8, buffer, 0, 1)?;
    scope.set_named(exports, "isBuildingSnapshotBuffer", flag)?;
    scope.set_string(exports, "anonymousMainPath", ANONYMOUS_MAIN_PATH)?;
    scope.set_method(exports, "setSerializeCallback", 1, ignore)?;
    scope.set_method(exports, "setDeserializeCallback", 1, ignore)?;
    scope.set_method(exports, "setDeserializeMainFunction", 1, ignore)?;
    scope.set_method(exports, "runEmbedderPreload", 2, ignore)?;
    scope.set_method(exports, "compileSerializeMain", 2, compile_serialize_main)?;
    Ok(())
}

/// Ignores the call and returns an undefined value.
fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Reports that the main function cannot be compiled for a snapshot.
fn compile_serialize_main(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("compileSerializeMain"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
