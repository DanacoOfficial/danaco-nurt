// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/profiler.rs
// Responsibility:   The internalBinding('profiler') binding: the coverage profiler, which is not available.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `profiler` binding.
//!
//! The engine has no precise coverage, so `NODE_V8_COVERAGE` collects nothing:
//! `startCoverage`, `endCoverage` and `takeCoverage` do nothing, and
//! `setCoverageDirectory` and `setSourceMapCacheGetter` accept their argument
//! and ignore it. The functions exist because `lib/internal/process/pre_execution.js`
//! and `lib/internal/source_map/` read them without a guard.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;

const FUNCTIONS: [(&str, u32); 5] = [
    ("setCoverageDirectory", 1),
    ("setSourceMapCacheGetter", 1),
    ("startCoverage", 0),
    ("endCoverage", 0),
    ("takeCoverage", 0),
];

/// Defines the functions of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    for (name, length) in FUNCTIONS {
        scope.set_method(exports, name, length, ignore)?;
    }
    Ok(())
}

/// Accepts the call and returns undefined without any effect.
fn ignore(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
