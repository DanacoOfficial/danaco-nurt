// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/bootstrap/env.rs
// Responsibility:   The object behind process.env.
// Dependencies:     nurt_js
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The object behind `process.env`.
//!
//! Node builds `process.env` from a native interceptor over the environment
//! block of the process. This module builds the same object from a `Proxy`
//! that a script (`env_proxy.js`) defines over a table of the variables of
//! the process taken at start: values are strings, a name is case-insensitive
//! on Windows, and a descriptor that is not a plain data descriptor fails with
//! `ERR_INVALID_OBJECT_DEFINE_PROPERTY`. A child process receives the table
//! through the `env` option of `child_process`, which reads `process.env`, so
//! a change of the table reaches the children; native code reads the
//! environment block of the host process, which the table does not change.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

/// Text of the script that creates the proxy.
const SCRIPT: &str = include_str!("env_proxy.js");

/// File name of the script in stack traces.
const SCRIPT_NAME: &str = "node:nurt/env_proxy";

/// The variables of the host process as the pairs `(name, value)` in the order
/// of the environment block; a name or a value that is not valid UTF-8 is
/// converted with replacement characters.
pub fn host_variables() -> Vec<(String, String)> {
    std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

/// Creates the object for `process.env` over the given variables.
///
/// `case_insensitive` is `true` on Windows, where `PATH` and `Path` name one
/// variable.
pub fn create_env_proxy(
    scope: &mut dyn Scope,
    variables: &[(String, String)],
    case_insensitive: bool,
) -> JsResult<Value> {
    let factory = scope.eval_script(SCRIPT, &ScriptOptions::new(SCRIPT_NAME))?;
    let initial = scope.new_object_with_prototype(None)?;
    for (name, value) in variables {
        scope.set_string(initial, name, value)?;
    }
    let flag = scope.boolean(case_insensitive);
    let receiver = scope.undefined();
    scope.call(factory, receiver, &[initial, flag])
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
