// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/builtins.rs
// Responsibility:   The internalBinding('builtins') binding: the loader of the built-in modules, the per-context scripts and the symbol tables.
// Dependencies:     nurt_js, nurt_node_lib, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `builtins` binding.
//!
//! `lib/internal/bootstrap/realm.js` reads from it `builtinIds`,
//! `compileFunction(id)` and `setInternalLoaders(internalBinding, require)`;
//! `lib/internal/bootstrap/node.js` reads `config` and `hasCachedBuiltins()`;
//! `process.binding('natives')` reads `natives`. Each property has the
//! meaning that `src/node_builtins.cc` of Node gives it:
//!
//! * `builtinIds`: the ids of every embedded module of `nurt-node-lib`;
//! * `builtinCategories`: `{ canBeRequired, cannotBeRequired }`, lists of ids;
//! * `config`: the JSON text that `process.config` parses;
//! * `natives`: an object from id to source text. With bytecode embedded the
//!   object is empty, because the text is not part of the binary; the crate
//!   feature `source` of `nurt-node-lib` fills it;
//! * `compileFunction(id)`: the function that wraps the module, ready to be
//!   called with the arguments of its kind (see
//!   [`BuiltinKind::parameters`](nurt_node_lib::BuiltinKind::parameters));
//! * `hasCachedBuiltins()`: `true` when the modules are embedded as bytecode;
//! * `setInternalLoaders(internalBinding, require)`: stores the two loader
//!   functions that `realm.js` creates; the host passes them to the bootstrap
//!   scripts (see [`internal_loaders`]);
//! * `importBuiltinSourceTextModule(id)`: fails with
//!   `ERR_METHOD_NOT_IMPLEMENTED`, because the library holds no ES module.
//!
//! The module also owns what Node's `InitializePrimordials` builds before any
//! other script runs: the per-context `exports` and `primordials` objects, the
//! table of private symbols and the table of per-isolate symbols. The bindings
//! `util` (`privateSymbols`) and `symbols` read the tables from here, so that
//! every script of a runtime sees the same symbol values.

use std::rc::Rc;

use nurt_js::{
    CallInfo, ErrorKind, JsResult, Persistent, PropertyDescriptor, PropertyKey, Scope, ScopeExt,
    ScriptOptions, Value,
};
use nurt_node_lib::Payload;

use crate::environment::Environment;
use crate::errors;

/// Key of the host data that holds the two internal loader functions.
const LOADERS_KEY: &str = "nurt.node.internal_loaders";

/// Key of the host data that holds the symbol tables.
const SYMBOLS_KEY: &str = "nurt.node.symbol_tables";

/// Key of the host data that holds the per-context objects.
const PER_CONTEXT_KEY: &str = "nurt.node.per_context";

/// Ids of the per-context scripts, in the order that Node runs them.
pub const PER_CONTEXT_SCRIPTS: [&str; 3] = [
    "internal/per_context/primordials",
    "internal/per_context/domexception",
    "internal/per_context/messageport",
];

/// Index of `process.exitCode` state fields in the typed array that
/// `process[exit_info_private_symbol]` holds: `kExiting`.
pub const EXIT_FIELD_EXITING: usize = 0;

/// Index of the field `kExitCode`.
pub const EXIT_FIELD_EXIT_CODE: usize = 1;

/// Index of the field `kHasExitCode`.
pub const EXIT_FIELD_HAS_EXIT_CODE: usize = 2;

/// Number of fields of the exit state array.
pub const EXIT_FIELD_COUNT: usize = 3;

/// Private symbols of Node (`PER_ISOLATE_PRIVATE_SYMBOL_PROPERTIES`): the
/// name of the property and the description of the symbol. V8 keeps these
/// symbols out of reach of reflection; the engine behind `nurt-js` has no
/// private symbols, so they are ordinary symbols here.
pub const PRIVATE_SYMBOLS: [(&str, &str); 22] = [
    ("arrow_message_private_symbol", "node:arrowMessage"),
    (
        "contextify_context_private_symbol",
        "node:contextify:context",
    ),
    ("decorated_private_symbol", "node:decorated"),
    (
        "empty_context_frame_sentinel_symbol",
        "node:empty_context_frame_sentinel",
    ),
    (
        "ffi_pointer_address_private_symbol",
        "node:ffi:pointer_address",
    ),
    ("transfer_mode_private_symbol", "node:transfer_mode"),
    (
        "host_defined_option_symbol",
        "node:host_defined_option_symbol",
    ),
    (
        "js_transferable_wrapper_private_symbol",
        "node:js_transferable_wrapper",
    ),
    (
        "entry_point_module_private_symbol",
        "node:entry_point_module",
    ),
    (
        "entry_point_promise_private_symbol",
        "node:entry_point_promise",
    ),
    ("module_source_private_symbol", "node:module_source"),
    (
        "module_export_names_private_symbol",
        "node:module_export_names",
    ),
    (
        "module_circular_visited_private_symbol",
        "node:module_circular_visited",
    ),
    ("module_export_private_symbol", "node:module_export"),
    (
        "module_first_parent_private_symbol",
        "node:module_first_parent",
    ),
    (
        "module_last_parent_private_symbol",
        "node:module_last_parent",
    ),
    ("napi_type_tag", "node:napi:type_tag"),
    ("napi_wrapper", "node:napi:wrapper"),
    (
        "untransferable_object_private_symbol",
        "node:untransferableObject",
    ),
    ("exit_info_private_symbol", "node:exit_info_private_symbol"),
    ("promise_trace_id", "node:promise_trace_id"),
    (
        "source_map_data_private_symbol",
        "node:source_map_data_private_symbol",
    ),
];

/// Per-isolate symbols of Node (`PER_ISOLATE_SYMBOL_PROPERTIES`): the name
/// of the property and the description of the symbol. The table that
/// [`per_isolate_symbols`] returns holds each symbol under its description.
pub const PER_ISOLATE_SYMBOLS: [(&str, &str); 27] = [
    ("fs_use_promises_symbol", "fs_use_promises_symbol"),
    ("async_id_symbol", "async_id_symbol"),
    ("ffi_sb_shared_buffer_symbol", "ffi_sb_shared_buffer_symbol"),
    ("ffi_sb_invoke_slow_symbol", "ffi_sb_invoke_slow_symbol"),
    ("ffi_sb_arguments_symbol", "ffi_sb_arguments_symbol"),
    ("ffi_sb_return_symbol", "ffi_sb_return_symbol"),
    ("constructor_key_symbol", "constructor_key_symbol"),
    ("handle_onclose_symbol", "handle_onclose"),
    ("no_message_symbol", "no_message_symbol"),
    (
        "messaging_deserialize_symbol",
        "messaging_deserialize_symbol",
    ),
    ("imported_cjs_symbol", "imported_cjs_symbol"),
    ("messaging_transfer_symbol", "messaging_transfer_symbol"),
    ("messaging_clone_symbol", "messaging_clone_symbol"),
    (
        "messaging_transfer_list_symbol",
        "messaging_transfer_list_symbol",
    ),
    ("oninit_symbol", "oninit"),
    ("owner_symbol", "owner_symbol"),
    ("onpskexchange_symbol", "onpskexchange"),
    ("resource_symbol", "resource_symbol"),
    ("trigger_async_id_symbol", "trigger_async_id_symbol"),
    (
        "builtin_source_text_module_hdo",
        "builtin_source_text_module_hdo",
    ),
    ("embedder_module_hdo", "embedder_module_hdo"),
    (
        "source_text_module_default_hdo",
        "source_text_module_default_hdo",
    ),
    ("vm_context_no_contextify", "vm_context_no_contextify"),
    (
        "vm_dynamic_import_default_internal",
        "vm_dynamic_import_default_internal",
    ),
    (
        "vm_dynamic_import_main_context_default",
        "vm_dynamic_import_main_context_default",
    ),
    (
        "vm_dynamic_import_missing_flag",
        "vm_dynamic_import_missing_flag",
    ),
    (
        "vm_dynamic_import_no_callback",
        "vm_dynamic_import_no_callback",
    ),
];

/// The JSON text that `process.config` parses. It reports the build as
/// Node reports a build without the optional components: no OpenSSL
/// symbols that the library reads, no inspector, no type stripping.
const CONFIG_JSON: &str = concat!(
    "{\"target_defaults\":{\"cflags\":[],\"default_configuration\":\"Release\",",
    "\"defines\":[],\"include_dirs\":[],\"libraries\":[]},",
    "\"variables\":{\"asan\":0,\"coverage\":false,\"host_arch\":\"x64\",",
    "\"icu_small\":false,\"napi_build_version\":\"10\",\"node_module_version\":147,",
    "\"node_prefix\":\"/usr/local\",\"node_shared\":false,\"node_use_amaro\":false,",
    "\"node_use_dtls\":false,\"node_use_ffi\":false,\"node_use_openssl\":false,",
    "\"node_use_quic\":false,\"openssl_version\":0,\"shlib_suffix\":\"so.147\",",
    "\"v8_enable_i18n_support\":0}}"
);

/// The two loader functions that `realm.js` hands over.
#[derive(Clone, Copy, Debug)]
struct InternalLoaders {
    internal_binding: Persistent,
    require: Persistent,
}

/// Handles of the per-context objects.
#[derive(Clone, Copy, Debug)]
pub struct PerContext {
    /// The per-context exports object (`node:per_context_binding_exports`):
    /// `DOMException`, `QuotaExceededError` and `emitMessage` end up on it.
    pub exports: Persistent,
    /// The `primordials` object, with a null prototype.
    pub primordials: Persistent,
}

/// Handles of the two symbol tables.
#[derive(Clone, Copy, Debug)]
struct SymbolTables {
    private_symbols: Persistent,
    per_isolate_symbols: Persistent,
}

/// Fills the exports object of the `builtins` binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    fill_exports(scope, exports)
}

/// Defines the properties of the binding on `exports` and freezes the object.
///
/// [`register`] calls it; it needs no [`Environment`], so a test can fill a
/// plain object.
pub fn fill_exports(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    let mut ids = Vec::with_capacity(nurt_node_lib::builtin_count());
    for id in nurt_node_lib::builtin_ids() {
        ids.push(scope.string(id)?);
    }
    let list = scope.new_array_from(&ids)?;
    scope.set_named(exports, "builtinIds", list)?;
    scope.set_string(exports, "config", CONFIG_JSON)?;
    define_getter(scope, exports, "builtinCategories", categories)?;
    define_getter(scope, exports, "natives", natives)?;
    scope.set_method(exports, "compileFunction", 1, compile_function)?;
    scope.set_method(exports, "hasCachedBuiltins", 0, has_cached_builtins)?;
    scope.set_method(exports, "setInternalLoaders", 2, set_internal_loaders)?;
    scope.set_method(
        exports,
        "importBuiltinSourceTextModule",
        1,
        import_source_text_module,
    )?;
    scope.freeze(exports)
}

/// Defines an enumerable accessor property with a getter and no setter.
fn define_getter(
    scope: &mut dyn Scope,
    object: Value,
    name: &str,
    getter: fn(&mut dyn Scope, &CallInfo<'_>) -> JsResult<Value>,
) -> JsResult<()> {
    let function = scope.function_from(name, 0, getter)?;
    let descriptor = PropertyDescriptor::accessor(Some(function), None, true, false);
    scope
        .define_property(object, PropertyKey::Name(name), &descriptor)
        .map(|_| ())
}

/// The failure of `compileFunction` and `compile_builtin` for an unknown id:
/// `Error [ERR_MODULE_NOT_FOUND]: Cannot find module <id>`.
fn module_not_found(id: &str) -> nurt_js::Thrown {
    errors::node_error(
        ErrorKind::Error,
        "ERR_MODULE_NOT_FOUND",
        format!("Cannot find module {id}"),
    )
}

/// The function that wraps the built-in module `id`.
///
/// With bytecode the function is the completion value of the bytecode; with
/// the text it is compiled with the parameters of the kind of the module. The
/// caller calls the function with the arguments of the kind and `undefined`
/// as the receiver.
pub fn compile_builtin(scope: &mut dyn Scope, id: &str) -> JsResult<Value> {
    let Some(builtin) = nurt_node_lib::find(id) else {
        return Err(module_not_found(id));
    };
    match builtin.payload() {
        Payload::Bytecode(bytes) => scope.eval_bytecode(bytes),
        Payload::Source(text) => {
            let options = ScriptOptions::new(builtin.file_name());
            scope.compile_function(builtin.kind().parameters(), text, &options)
        }
    }
}

/// Compiles the function of the built-in module.
fn compile_function(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let Some(id) = scope.as_string(value) else {
        return Err(errors::invalid_arg_type(scope, "id", &["string"], value));
    };
    compile_builtin(scope, &id)
}

/// Reports whether the built-in modules are cached.
fn has_cached_builtins(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.boolean(nurt_node_lib::has_bytecode()))
}

/// Reports that importing source text modules is not supported.
fn import_source_text_module(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented(
        "internalBinding('builtins').importBuiltinSourceTextModule",
    ))
}

/// Builds `{ cannotBeRequired, canBeRequired }`: the ids that user code can
/// require with the default options, and the other ids.
fn categories(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let mut allowed = Vec::new();
    let mut blocked = Vec::new();
    for id in nurt_node_lib::builtin_ids() {
        let value = scope.string(id)?;
        if nurt_node_lib::can_be_required_by_users(id) {
            allowed.push(value);
        } else {
            blocked.push(value);
        }
    }
    let cannot = scope.new_array_from(&blocked)?;
    let can = scope.new_array_from(&allowed)?;
    let result = scope.new_object()?;
    scope.set_named(result, "cannotBeRequired", cannot)?;
    scope.set_named(result, "canBeRequired", can)?;
    Ok(result)
}

/// Builds the object from id to source text; empty when the library embeds
/// bytecode.
fn natives(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let object = scope.new_object()?;
    for builtin in nurt_node_lib::builtins() {
        if let Payload::Source(text) = builtin.payload() {
            let handles = scope.handle_scope_open();
            let outcome = match scope.string(text) {
                Ok(value) => scope.set_named(object, builtin.id(), value),
                Err(thrown) => Err(thrown),
            };
            scope.handle_scope_close(handles);
            outcome?;
        }
    }
    Ok(object)
}

/// Sets the internal loaders.
fn set_internal_loaders(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let internal_binding = call.arg(scope, 0);
    let require = call.arg(scope, 1);
    if !scope.is_callable(internal_binding) {
        return Err(errors::invalid_arg_type(
            scope,
            "internalBinding",
            &["function"],
            internal_binding,
        ));
    }
    if !scope.is_callable(require) {
        return Err(errors::invalid_arg_type(
            scope,
            "require",
            &["function"],
            require,
        ));
    }
    let loaders = InternalLoaders {
        internal_binding: scope.persist(internal_binding, 1)?,
        require: scope.persist(require, 1)?,
    };
    let _ = scope.store_host_data(LOADERS_KEY, loaders);
    Ok(scope.undefined())
}

/// The ids of the modules that the loader serves, sorted: every embedded
/// file of `nurt-node-lib`.
pub fn library_ids() -> impl Iterator<Item = &'static str> {
    nurt_node_lib::builtin_ids()
}

/// `true` when the library embeds bytecode, `false` when it embeds text.
pub fn library_has_bytecode() -> bool {
    nurt_node_lib::has_bytecode()
}

/// Checks that the engine reads the bytecode that the library embeds.
///
/// `engine_version` is `EngineInfo::bytecode_version` of the runtime. The
/// check passes for a library that embeds text. The host calls it once, before
/// the first bytecode runs, so that a mismatch is reported as one error and
/// not as a failure of the first module.
pub fn check_bytecode_version(engine_version: u32) -> Result<(), String> {
    match nurt_node_lib::bytecode_version() {
        Some(embedded) if embedded != engine_version => Err(format!(
            "the library embeds bytecode of version {embedded}, but the engine reads version {engine_version}"
        )),
        _ => Ok(()),
    }
}

/// The loaders that `realm.js` stored with `setInternalLoaders`:
/// `(internalBinding, require)`. `None` until `realm.js` has run. The host
/// passes the pair as the arguments `internalBinding` and `require` of the
/// bootstrap scripts and of the entry points of `internal/main/`.
pub fn internal_loaders(scope: &mut dyn Scope) -> Option<(Value, Value)> {
    let loaders = scope.host_data_as::<InternalLoaders>(LOADERS_KEY)?;
    let internal_binding = scope.persistent_get(loaders.internal_binding)?;
    let require = scope.persistent_get(loaders.require)?;
    Some((internal_binding, require))
}

/// Creates the two symbol tables on first use and returns their handles.
fn symbol_tables(scope: &mut dyn Scope) -> JsResult<Rc<SymbolTables>> {
    if let Some(tables) = scope.host_data_as::<SymbolTables>(SYMBOLS_KEY) {
        return Ok(tables);
    }
    let private_symbols = symbol_table(scope, &PRIVATE_SYMBOLS, SymbolKey::Name)?;
    let per_isolate_symbols = symbol_table(scope, &PER_ISOLATE_SYMBOLS, SymbolKey::Description)?;
    let tables = SymbolTables {
        private_symbols: scope.persist(private_symbols, 1)?,
        per_isolate_symbols: scope.persist(per_isolate_symbols, 1)?,
    };
    let _ = scope.store_host_data(SYMBOLS_KEY, tables);
    scope
        .host_data_as::<SymbolTables>(SYMBOLS_KEY)
        .ok_or_else(|| errors::invalid_state("the symbol tables were not stored"))
}

/// The property under which a symbol table holds a symbol. Node keys the
/// private symbols by the name of the property (`arrow_message_private_symbol`)
/// and the per-isolate symbols by the description of the symbol
/// (`handle_onclose`, `oninit`), and the library destructures both tables
/// by these keys.
#[derive(Clone, Copy)]
enum SymbolKey {
    Name,
    Description,
}

/// An object with a null prototype that holds one new symbol per entry under
/// the key that `key` selects.
fn symbol_table(scope: &mut dyn Scope, entries: &[(&str, &str)], key: SymbolKey) -> JsResult<Value> {
    let table = scope.new_object_with_prototype(None)?;
    for &(name, description) in entries {
        let symbol = scope.symbol(Some(description))?;
        let property = match key {
            SymbolKey::Name => name,
            SymbolKey::Description => description,
        };
        scope.set_named(table, property, symbol)?;
    }
    Ok(table)
}

/// The object that `internalBinding('util').privateSymbols` returns: a null
/// prototype object from the name of a private symbol to the symbol. The same
/// object comes back on every call in a runtime.
pub fn private_symbols(scope: &mut dyn Scope) -> JsResult<Value> {
    let tables = symbol_tables(scope)?;
    scope
        .persistent_get(tables.private_symbols)
        .ok_or_else(|| errors::invalid_state("the table of private symbols was released"))
}

/// The object that `internalBinding('symbols')` returns its entries from and
/// that the per-context scripts receive as `perIsolateSymbols`. The same
/// object comes back on every call in a runtime.
pub fn per_isolate_symbols(scope: &mut dyn Scope) -> JsResult<Value> {
    let tables = symbol_tables(scope)?;
    scope
        .persistent_get(tables.per_isolate_symbols)
        .ok_or_else(|| errors::invalid_state("the table of per-isolate symbols was released"))
}

/// The per-context objects; `None` until [`initialize_per_context`] ran.
pub fn per_context(scope: &mut dyn Scope) -> Option<Rc<PerContext>> {
    scope.host_data_as::<PerContext>(PER_CONTEXT_KEY)
}

/// A value that a per-context script exported, for example `DOMException`,
/// `QuotaExceededError` or `emitMessage`. Fails with `ERR_INVALID_STATE`
/// before [`initialize_per_context`] ran.
pub fn per_context_export(scope: &mut dyn Scope, name: &str) -> JsResult<Value> {
    let Some(context) = per_context(scope) else {
        return Err(errors::invalid_state(
            "the per-context scripts have not run",
        ));
    };
    let Some(exports) = scope.persistent_get(context.exports) else {
        return Err(errors::invalid_state(
            "the per-context exports were released",
        ));
    };
    scope.get_named(exports, name)
}

/// Runs what Node's `InitializePrimordials` runs, once per runtime: creates
/// the per-context `exports` and `primordials` objects, the two symbol tables,
/// and calls `primordials`, `domexception` and `messageport` of
/// `internal/per_context/` with the arguments
/// `(exports, primordials, privateSymbols, perIsolateSymbols)`.
///
/// A second call fails with `ERR_INVALID_STATE`.
pub fn initialize_per_context(scope: &mut dyn Scope) -> JsResult<Rc<PerContext>> {
    if per_context(scope).is_some() {
        return Err(errors::invalid_state("the per-context scripts already ran"));
    }
    let private = private_symbols(scope)?;
    let per_isolate = per_isolate_symbols(scope)?;
    let exports = scope.new_object()?;
    let primordials = scope.new_object_with_prototype(None)?;
    scope.set_named(exports, "primordials", primordials)?;
    let handles = PerContext {
        exports: scope.persist(exports, 1)?,
        primordials: scope.persist(primordials, 1)?,
    };
    let _ = scope.store_host_data(PER_CONTEXT_KEY, handles);
    let receiver = scope.undefined();
    for id in PER_CONTEXT_SCRIPTS {
        let function = compile_builtin(scope, id)?;
        scope.call(
            function,
            receiver,
            &[exports, primordials, private, per_isolate],
        )?;
    }
    per_context(scope).ok_or_else(|| errors::invalid_state("the per-context state was not stored"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
