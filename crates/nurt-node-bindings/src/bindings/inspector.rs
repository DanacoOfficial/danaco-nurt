// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/inspector.rs
// Responsibility:   The internalBinding('inspector') binding: the behavior of Node built without the inspector.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `inspector` binding.
//!
//! The runtime has no inspector (`config.hasInspector` is `false`), but a few
//! scripts of the bootstrap read the binding without a guard. The functions
//! behave as in a Node built without the inspector:
//!
//! * `callAndPauseOnStart(fn, thisArg, ...args)` calls `fn` at once, because
//!   there is no debugger to pause for;
//! * `consoleCall(inspectorMethod, nodeMethod, ...args)` calls `nodeMethod`;
//! * `registerAsyncHook`, `setConsoleExtensionInstaller`, `setupNetworkTracking`,
//!   `emitProtocolEvent` and `putNetworkResource` do nothing;
//! * `isEnabled()` and `waitForDebugger()` answer `false`, `url()` answers
//!   `undefined`;
//! * `open()` and the constructors `Connection` and `MainThreadConnection` fail
//!   with `ERR_INSPECTOR_NOT_AVAILABLE`.

use nurt_js::{CallInfo, ClassSpec, ErrorKind, JsResult, Scope, ScopeExt, Value, native_fn};

use crate::environment::Environment;
use crate::errors;

const NOT_AVAILABLE: &str = "ERR_INSPECTOR_NOT_AVAILABLE";

/// Builds the error of an inspector that is not available.
fn not_available() -> nurt_js::Thrown {
    errors::node_error(
        ErrorKind::Error,
        NOT_AVAILABLE,
        "Inspector is not available",
    )
}

/// Defines the functions and the classes of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    for name in [
        "registerAsyncHook",
        "setConsoleExtensionInstaller",
        "setupNetworkTracking",
        "emitProtocolEvent",
        "putNetworkResource",
    ] {
        scope.set_method(exports, name, 1, ignore)?;
    }
    scope.set_method(exports, "isEnabled", 0, answer_false)?;
    scope.set_method(exports, "waitForDebugger", 0, answer_false)?;
    scope.set_method(exports, "url", 0, ignore)?;
    scope.set_method(exports, "open", 3, open)?;
    scope.set_method(exports, "callAndPauseOnStart", 2, call_and_pause_on_start)?;
    scope.set_method(exports, "consoleCall", 2, console_call)?;
    for name in ["Connection", "MainThreadConnection"] {
        let constructor =
            native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| Err(not_available()));
        let class = scope.new_class(ClassSpec::new(name, 1, constructor))?;
        scope.set_named(exports, name, class)?;
    }
    Ok(())
}

/// Ignores the call and returns an undefined value.
fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Answers false.
fn answer_false(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.boolean(false))
}

/// Reports that the inspector cannot be opened.
fn open(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(not_available())
}

/// Calls the function and pauses on the start.
fn call_and_pause_on_start(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let function = call.arg(scope, 0);
    let receiver = call.arg(scope, 1);
    let rest: Vec<Value> = call.args.iter().skip(2).copied().collect();
    scope.call(function, receiver, &rest)
}

/// Forwards the call of the console.
fn console_call(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let node_method = call.arg(scope, 1);
    let rest: Vec<Value> = call.args.iter().skip(2).copied().collect();
    scope.call(node_method, call.this, &rest)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
