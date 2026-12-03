// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/worker.rs
// Responsibility:   The internalBinding('worker') binding: the identity of the thread; workers are not started.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `worker` binding.
//!
//! The properties that `lib/` reads to tell the thread apart: `isMainThread`,
//! `isInternalThread` (always `false`), `ownsProcessState`, `threadId`,
//! `threadName` and the table of resource limits (`resourceLimits`, a
//! `Float64Array` of `kTotalResourceLimitCount` entries, zero on the main
//! thread). `getEnvMessagePort()` is `undefined`, because no message port is
//! attached to the environment.
//!
//! The class `Worker` exists so that `lib/internal/worker.js` loads, but
//! constructing it fails with `ERR_METHOD_NOT_IMPLEMENTED`: `worker_threads`
//! needs a second runtime on a second thread, which the package W16.15
//! delivers.

use nurt_js::{CallInfo, ClassSpec, JsResult, Scope, ScopeExt, TypedArrayKind, Value, native_fn};

use crate::environment::Environment;
use crate::errors;

/// Index of the young generation limit in `resourceLimits`.
pub const K_MAX_YOUNG_GENERATION_SIZE_MB: u32 = 0;
/// Index of the old generation limit in `resourceLimits`.
pub const K_MAX_OLD_GENERATION_SIZE_MB: u32 = 1;
/// Index of the code range limit in `resourceLimits`.
pub const K_CODE_RANGE_SIZE_MB: u32 = 2;
/// Index of the stack size limit in `resourceLimits`.
pub const K_STACK_SIZE_MB: u32 = 3;
/// Number of entries of `resourceLimits`.
pub const K_TOTAL_RESOURCE_LIMIT_COUNT: u32 = 4;

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let role = environment.role();
    scope.set_bool(exports, "isMainThread", role.is_main())?;
    scope.set_bool(exports, "isInternalThread", false)?;
    scope.set_bool(exports, "ownsProcessState", role.is_main())?;
    scope.set_number(exports, "threadId", f64::from(role.thread_id()))?;
    let name = if role.is_main() { "main" } else { "worker" };
    scope.set_string(exports, "threadName", name)?;
    for (constant, value) in [
        ("kMaxYoungGenerationSizeMb", K_MAX_YOUNG_GENERATION_SIZE_MB),
        ("kMaxOldGenerationSizeMb", K_MAX_OLD_GENERATION_SIZE_MB),
        ("kCodeRangeSizeMb", K_CODE_RANGE_SIZE_MB),
        ("kStackSizeMb", K_STACK_SIZE_MB),
        ("kTotalResourceLimitCount", K_TOTAL_RESOURCE_LIMIT_COUNT),
    ] {
        scope.set_number(exports, constant, f64::from(value))?;
    }
    let count = K_TOTAL_RESOURCE_LIMIT_COUNT as usize;
    let buffer = scope.new_array_buffer(count * 8)?;
    let limits = scope.new_typed_array(TypedArrayKind::Float64, buffer, 0, count)?;
    scope.set_named(exports, "resourceLimits", limits)?;
    scope.set_method(exports, "getEnvMessagePort", 0, env_message_port)?;
    let constructor = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::method_not_implemented("Worker"))
    });
    let class = scope.new_class(ClassSpec::new("Worker", 0, constructor))?;
    scope.set_named(exports, "Worker", class)?;
    Ok(())
}

fn env_message_port(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
