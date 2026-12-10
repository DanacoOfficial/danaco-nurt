// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/bootstrap.rs
// Responsibility:   The bootstrap sequence of Node: per-context scripts, process object, realm.js, node.js, web globals, switches, process.env.
// Dependencies:     nurt_js, nurt_node_bindings, nurt_nodehost::bootstrap::env, nurt_nodehost::bootstrap::process_object
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The bootstrap sequence of Node on the runtime of the host.
//!
//! [`bootstrap`] runs, in the order of `node::Realm::RunBootstrapping` and
//! `PrincipalRealm::BootstrapRealm` of Node, the scripts of the library
//! `nurt-node-lib`:
//!
//! 1. the per-context scripts `internal/per_context/primordials`,
//!    `domexception` and `messageport`, with the `exports`, `primordials`,
//!    `privateSymbols` and `perIsolateSymbols` objects
//!    ([`initialize_per_context`](builtins::initialize_per_context));
//! 2. the `process` object ([`create_process_object`]);
//! 3. `internal/bootstrap/realm`, with `process`, `getLinkedBinding`,
//!    `getInternalBinding` and `primordials`: it builds the internal module
//!    loader and calls `setInternalLoaders` of the binding `builtins`;
//! 4. `internal/bootstrap/node`, `internal/bootstrap/web/exposed-wildcard`,
//!    `internal/bootstrap/web/exposed-window-or-worker`, the thread switch
//!    (`is_main_thread` or `is_not_main_thread`) and the process-state switch
//!    (`does_own_process_state` or `does_not_own_process_state`), each with
//!    `process`, `require`, `internalBinding` and `primordials`;
//! 5. `process.env` ([`create_env_proxy`]).
//!
//! The entry points of `internal/main/` (for example `run_main_module` or
//! `eval_string`) run afterwards with [`start_execution`].
//!
//! The scripts read the properties of many internal bindings.
//! [`REQUIRED_BINDINGS`] lists the bindings that the scripts of the sequence
//! load at the top level; [`missing_bindings`] names those that the crate
//! `nurt-node-bindings` does not provide yet, so that a host reports one
//! precise error instead of the first `No such binding` that a script raises.
//!
//! The runtime has to have an [`Environment`] installed before
//! [`bootstrap`] runs, because `getInternalBinding` resolves bindings through
//! it.

mod env;
mod process_object;

use nurt_js::{
    EngineInfo, JsResult, Persistent, PropertyAttributes, PropertyDescriptor, PropertyKey, Scope,
    ScopeExt, Value,
};
use nurt_node_bindings::bindings::builtins;
use nurt_node_bindings::{Environment, errors, find_binding, internal_binding};

pub use env::{create_env_proxy, host_variables};
pub use process_object::{LTS_CODENAME, ProcessObject, create_process_object};

/// Id of the script that builds the internal module loader.
pub const REALM_SCRIPT: &str = "internal/bootstrap/realm";

/// Id of the script that sets up `process`, the globals and the timers.
pub const NODE_SCRIPT: &str = "internal/bootstrap/node";

/// Ids of the scripts that expose the web globals.
pub const WEB_SCRIPTS: [&str; 2] = [
    "internal/bootstrap/web/exposed-wildcard",
    "internal/bootstrap/web/exposed-window-or-worker",
];

/// Id of the script that fits `process` to the kind of thread.
pub const fn thread_script(main_thread: bool) -> &'static str {
    if main_thread {
        "internal/bootstrap/switches/is_main_thread"
    } else {
        "internal/bootstrap/switches/is_not_main_thread"
    }
}

/// Id of the script that fits `process` to the ownership of the process state
/// (the main thread owns it, a worker does not).
pub const fn process_state_script(owns_process_state: bool) -> &'static str {
    if owns_process_state {
        "internal/bootstrap/switches/does_own_process_state"
    } else {
        "internal/bootstrap/switches/does_not_own_process_state"
    }
}

/// Internal bindings that the scripts of the sequence load at the top level,
/// found by static analysis of the pinned `lib/`: the `internalBinding` calls
/// outside of functions in the modules that the five scripts of the bootstrap
/// reach through top-level `require` calls. A binding that a module loads
/// inside a function is not listed.
pub const REQUIRED_BINDINGS: [&str; 41] = [
    "async_context_frame",
    "async_wrap",
    "blob",
    "buffer",
    "builtins",
    "config",
    "constants",
    "contextify",
    "credentials",
    "crypto",
    "diagnostics_channel",
    "errors",
    "fs",
    "fs_dir",
    "fs_event_wrap",
    "icu",
    "inspector",
    "messaging",
    "mksnapshot",
    "module_wrap",
    "modules",
    "options",
    "os",
    "performance",
    "permission",
    "process_methods",
    "profiler",
    "sea",
    "signal_wrap",
    "string_decoder",
    "symbols",
    "task_queue",
    "timers",
    "trace_events",
    "types",
    "url",
    "url_pattern",
    "util",
    "uv",
    "wasm_web_api",
    "worker",
];

/// The names of [`REQUIRED_BINDINGS`] that the registry of
/// `nurt-node-bindings` does not contain.
pub fn missing_bindings() -> Vec<&'static str> {
    REQUIRED_BINDINGS
        .iter()
        .copied()
        .filter(|name| find_binding(name).is_none())
        .collect()
}

/// Checks that the engine of the runtime reads the bytecode that
/// `nurt-node-lib` embeds. The host calls it once with the description of its
/// runtime, before [`bootstrap`].
pub fn check_engine(info: &EngineInfo) -> Result<(), String> {
    builtins::check_bytecode_version(info.bytecode_version)
}

/// Result of [`bootstrap`].
#[derive(Clone, Copy, Debug)]
pub struct Bootstrapped {
    /// The `process` object.
    pub process: Persistent,
    /// The exit state array of the process, input of [`read_exit_state`].
    pub exit_fields: Persistent,
}

/// State of the exit of the process as the scripts left it in the exit state
/// array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitState {
    /// `process._exiting`: the `exit` event is being emitted or was emitted.
    pub exiting: bool,
    /// `process.exitCode`; `None` when no script assigned it.
    pub exit_code: Option<i32>,
}

/// Reads the exit state from the array that [`ProcessObject::exit_fields`]
/// (or [`Bootstrapped::exit_fields`]) names.
pub fn read_exit_state(scope: &mut dyn Scope, exit_fields: Value) -> JsResult<ExitState> {
    let mut raw = [0u8; builtins::EXIT_FIELD_COUNT * 4];
    let found = scope.with_bytes(exit_fields, &mut |data: &mut [u8]| {
        let length = data.len().min(raw.len());
        if let (Some(target), Some(source)) = (raw.get_mut(..length), data.get(..length)) {
            target.copy_from_slice(source);
        }
    });
    if !found {
        return Err(errors::invalid_state("the exit state array has no bytes"));
    }
    let field = |index: usize| {
        let start = index * 4;
        let bytes = raw
            .get(start..start + 4)
            .and_then(|chunk| <[u8; 4]>::try_from(chunk).ok())
            .unwrap_or_default();
        i32::from_ne_bytes(bytes)
    };
    let has_code = field(builtins::EXIT_FIELD_HAS_EXIT_CODE) != 0;
    Ok(ExitState {
        exiting: field(builtins::EXIT_FIELD_EXITING) != 0,
        exit_code: has_code.then(|| field(builtins::EXIT_FIELD_EXIT_CODE)),
    })
}

/// The `primordials` object of the runtime.
fn primordials_value(scope: &mut dyn Scope) -> JsResult<Value> {
    let Some(context) = builtins::per_context(scope) else {
        return Err(errors::invalid_state(
            "the per-context scripts have not run",
        ));
    };
    scope
        .persistent_get(context.primordials)
        .ok_or_else(|| errors::invalid_state("the primordials object was released"))
}

/// `getInternalBinding(name)` of `realm.js`: the exports object of the
/// internal binding `name`.
fn get_internal_binding(scope: &mut dyn Scope, call: &nurt_js::CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let Some(name) = scope.as_string(value) else {
        return Err(errors::invalid_arg_type(scope, "name", &["string"], value));
    };
    let environment = Environment::from_scope(scope)?;
    internal_binding(scope, &environment, &name)
}

/// `getLinkedBinding(name)` of `realm.js`: the runtime has no linked
/// bindings, so every name fails as in a Node build without them.
fn get_linked_binding(scope: &mut dyn Scope, call: &nurt_js::CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let Some(name) = scope.as_string(value) else {
        return Err(errors::invalid_arg_type(scope, "name", &["string"], value));
    };
    Err(errors::no_such_binding(&name))
}

/// Runs `internal/bootstrap/realm` with `process`.
fn run_realm(scope: &mut dyn Scope, process: Value) -> JsResult<Value> {
    let internal = scope.function_from("getInternalBinding", 1, get_internal_binding)?;
    run_realm_with(scope, process, internal)
}

/// Runs `internal/bootstrap/realm` with `process` and the function
/// `getInternalBinding` that the caller supplies.
fn run_realm_with(scope: &mut dyn Scope, process: Value, internal: Value) -> JsResult<Value> {
    let linked = scope.function_from("getLinkedBinding", 1, get_linked_binding)?;
    let primordials = primordials_value(scope)?;
    let function = builtins::compile_builtin(scope, REALM_SCRIPT)?;
    let receiver = scope.undefined();
    scope.call(
        function,
        receiver,
        &[process, linked, internal, primordials],
    )
}

/// Runs a bootstrap script or an entry point of `internal/main/` with the
/// arguments `(process, require, internalBinding, primordials)`.
///
/// This is `BuiltinLoader::CompileAndCall` for the kinds `kBootstrapScript` and
/// `kMainScript`. It fails with `ERR_INVALID_STATE` before `realm.js` ran,
/// because the two loaders do not exist before.
pub fn run_script(scope: &mut dyn Scope, id: &str, process: Value) -> JsResult<Value> {
    let Some((internal_binding, require)) = builtins::internal_loaders(scope) else {
        return Err(errors::invalid_state(
            "internal/bootstrap/realm has not run",
        ));
    };
    let primordials = primordials_value(scope)?;
    let function = builtins::compile_builtin(scope, id)?;
    let receiver = scope.undefined();
    scope.call(
        function,
        receiver,
        &[process, require, internal_binding, primordials],
    )
}

/// Runs the entry point `id` of `internal/main/`, for example
/// `internal/main/run_main_module`, the way `node::StartExecution` does.
pub fn start_execution(scope: &mut dyn Scope, id: &str, process: Value) -> JsResult<Value> {
    run_script(scope, id, process)
}

/// Defines `process.env` over the variables of the host process.
fn install_env(scope: &mut dyn Scope, process: Value) -> JsResult<()> {
    let variables = host_variables();
    let proxy = create_env_proxy(scope, &variables, cfg!(windows))?;
    let descriptor = PropertyDescriptor::data(proxy, PropertyAttributes::ALL);
    scope
        .define_property(process, PropertyKey::Name("env"), &descriptor)
        .map(|_| ())
}

/// Runs the per-context scripts and `internal/bootstrap/realm` on a context
/// whose `process` object the host of the node personality built.
///
/// `internal_binding` is the function `getInternalBinding` of the realm; the
/// host passes its own, so that the library and the host share the bindings
/// that both use. After the call the loaders of the library are available
/// through `builtins::internal_loaders`.
pub fn run_host_realm(
    scope: &mut dyn Scope,
    process: Value,
    internal_binding: Value,
) -> JsResult<()> {
    builtins::initialize_per_context(scope)?;
    run_realm_with(scope, process, internal_binding).map(|_| ())
}

/// Runs the bootstrap sequence on the context that `scope` belongs to.
///
/// The environment has to be installed with [`Environment::install`] and the
/// registry of `nurt-node-bindings` has to hold the bindings of
/// [`REQUIRED_BINDINGS`]. An exception of a script is returned as it is; the
/// state of the context after a failure is not usable.
pub fn bootstrap(scope: &mut dyn Scope, environment: &Environment) -> JsResult<Bootstrapped> {
    builtins::initialize_per_context(scope)?;
    let private_symbols = builtins::private_symbols(scope)?;
    let object = create_process_object(scope, environment.config(), private_symbols)?;
    let process = object.process;
    run_realm(scope, process)?;
    run_script(scope, NODE_SCRIPT, process)?;
    for id in WEB_SCRIPTS {
        run_script(scope, id, process)?;
    }
    let main_thread = environment.role().is_main();
    run_script(scope, thread_script(main_thread), process)?;
    run_script(scope, process_state_script(main_thread), process)?;
    install_env(scope, process)?;
    Ok(Bootstrapped {
        process: scope.persist(process, 1)?,
        exit_fields: scope.persist(object.exit_fields, 1)?,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
