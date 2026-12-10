// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/bootstrap/process_object.rs
// Responsibility:   Creation of the process object before the bootstrap scripts run.
// Dependencies:     nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Creation of the `process` object.
//!
//! The function [`create_process_object`] does what `CreateProcessObject` of
//! `src/node_process_object.cc` does: it makes an instance of a function named
//! `process`, stores the exit state array under the private symbol
//! `exit_info_private_symbol`, defines the read-only properties `version`,
//! `versions`, `arch`, `platform` and `release`, and the method `_rawDebug`.
//! Everything else on `process` comes from the bootstrap scripts and from
//! `patchProcessObject` of the `process_methods` binding.

use std::io::Write as _;

use nurt_js::{
    CallInfo, ClassSpec, JsResult, PropertyAttributes, PropertyDescriptor, PropertyKey, Scope,
    ScopeExt, TypedArrayKind, Value, native_fn,
};
use nurt_node_bindings::ProcessConfig;
use nurt_node_bindings::bindings::builtins::EXIT_FIELD_COUNT;

/// Code name of the long-term support line of the pinned Node version, the
/// value of `process.release.lts`. It changes together with the file
/// `NODE_VERSION` of `nurt-node-lib`.
pub const LTS_CODENAME: &str = "Lithium";

/// The object and the exit state array that it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessObject {
    /// The `process` object.
    pub process: Value,
    /// The `Int32Array` of `EXIT_FIELD_COUNT` fields that
    /// `process[exit_info_private_symbol]` holds: `kExiting`, `kExitCode` and
    /// `kHasExitCode`. The accessors `process.exitCode` and `process._exiting`
    /// of `bootstrap/node.js` read and write it.
    pub exit_fields: Value,
}

/// Defines a property that is enumerable, configurable and not writable, the
/// attributes of `READONLY_PROPERTY` in Node.
fn define_readonly(scope: &mut dyn Scope, object: Value, name: &str, value: Value) -> JsResult<()> {
    let attributes = PropertyAttributes::new(false, true, true);
    let descriptor = PropertyDescriptor::data(value, attributes);
    scope
        .define_property(object, PropertyKey::Name(name), &descriptor)
        .map(|_| ())
}

/// Defines a read-only string property on the object.
fn define_readonly_string(
    scope: &mut dyn Scope,
    object: Value,
    name: &str,
    text: &str,
) -> JsResult<()> {
    let value = scope.string(text)?;
    define_readonly(scope, object, name, value)
}

/// `process._rawDebug(...)`: writes the arguments, separated by spaces, and a
/// line break to the standard error stream without any formatting.
fn raw_debug(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mut parts = Vec::with_capacity(call.len());
    for &argument in call.args {
        parts.push(scope.to_rust_string(argument)?);
    }
    let mut stream = std::io::stderr().lock();
    writeln!(stream, "{}", parts.join(" ")).ok();
    Ok(scope.undefined())
}

/// Creates the `process` object for the runtime.
///
/// `private_symbols` is the table that
/// [`private_symbols`](nurt_node_bindings::bindings::builtins::private_symbols)
/// returns; the exit state array is stored under its entry
/// `exit_info_private_symbol`.
pub fn create_process_object(
    scope: &mut dyn Scope,
    config: &ProcessConfig,
    private_symbols: Value,
) -> JsResult<ProcessObject> {
    let class = scope.new_class(ClassSpec::new(
        "process",
        0,
        native_fn(|_scope, call| Ok(call.this)),
    ))?;
    let process = scope.construct(class, &[])?;

    let buffer = scope.new_array_buffer(EXIT_FIELD_COUNT * 4)?;
    let exit_fields = scope.new_typed_array(TypedArrayKind::Int32, buffer, 0, EXIT_FIELD_COUNT)?;
    let symbol = scope.get_named(private_symbols, "exit_info_private_symbol")?;
    let hidden = PropertyDescriptor::data(exit_fields, PropertyAttributes::METHOD);
    scope.define_property(process, PropertyKey::Value(symbol), &hidden)?;

    define_readonly_string(scope, process, "version", &config.version)?;
    let versions = scope.new_object()?;
    for (name, value) in &config.versions {
        define_readonly_string(scope, versions, name, value)?;
    }
    define_readonly(scope, process, "versions", versions)?;
    define_readonly_string(scope, process, "arch", nurt_node_bindings::node_arch())?;
    define_readonly_string(
        scope,
        process,
        "platform",
        nurt_node_bindings::node_platform(),
    )?;

    let release = scope.new_object()?;
    define_readonly_string(scope, release, "name", &config.release_name)?;
    define_readonly_string(scope, release, "lts", LTS_CODENAME)?;
    let tag = &config.version;
    let base = format!("https://nodejs.org/download/release/{tag}/node-{tag}");
    define_readonly_string(scope, release, "sourceUrl", &format!("{base}.tar.gz"))?;
    define_readonly_string(
        scope,
        release,
        "headersUrl",
        &format!("{base}-headers.tar.gz"),
    )?;
    define_readonly(scope, process, "release", release)?;

    scope.set_method(process, "_rawDebug", 0, raw_debug)?;
    Ok(ProcessObject {
        process,
        exit_fields,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
