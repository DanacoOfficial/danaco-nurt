// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/watchdog.rs
// Responsibility:   The internalBinding('watchdog') binding: the TraceSigintWatchdog class that internal/watchdog extends.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `watchdog` binding.
//!
//! `internal/watchdog` extends `TraceSigintWatchdog` to print a stack trace on
//! `SIGINT` under `--trace-sigint`. The class is a JavaScript class whose
//! `start` and `stop` do nothing: the engine has no thread that interrupts a
//! running script to print its stack.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

const WATCHDOG_SOURCE: &str = r##"
'use strict';
class TraceSigintWatchdog {
  start() {}
  stop() {}
}
return TraceSigintWatchdog;
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(&[], WATCHDOG_SOURCE, &ScriptOptions::new("node:internal/nurt/watchdog").strict())?;
    let receiver = scope.undefined();
    let class = scope.call(factory, receiver, &[])?;
    scope.set_named(exports, "TraceSigintWatchdog", class)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
