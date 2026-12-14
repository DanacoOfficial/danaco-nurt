// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/errors.rs
// Responsibility:   The internalBinding('errors') binding: exit codes, error callbacks and the uncaught exception trigger.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `errors` binding.
//!
//! Properties of `src/node_errors.cc`:
//!
//! * `exitCodes`: the table of exit codes (`kNoFailure`, `kGenericUserError`,
//!   ...);
//! * `setPrepareStackTraceCallback`, `setEnhanceStackForFatalException`,
//!   `setMaybeCacheGeneratedSourceMap`, `setGetSourceMapErrorSource` and
//!   `setSourceMapsEnabled`: the functions are stored in [`ErrorCallbacks`], the
//!   record of the runtime that the host reads when it formats an error;
//! * `noSideEffectsToString(value)`: a text for any value that runs no user
//!   code except reading the `name` and `message` data of an error;
//! * `triggerUncaughtException(error, fromPromise)`: throws `error` so that it
//!   unwinds to the host, which reports it as an uncaught exception;
//! * `getErrorSourcePositions(error)`: the engine does not report source
//!   positions of an error that was thrown earlier, so the object has an empty
//!   `sourceLine`, an empty `scriptResourceName` and zero positions.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nurt_js::{
    CallInfo, JsResult, ObjectClass, Persistent, PropertyKey, Scope, ScopeExt, Thrown, Value,
    ValueKind,
};

use crate::environment::Environment;
use crate::errors;

/// Key of the host data that holds the [`ErrorCallbacks`] of a runtime.
pub const ERROR_CALLBACKS_HOST_KEY: &str = "nurt.node.error_callbacks";

/// Exit codes of `internalBinding('errors').exitCodes`.
pub const EXIT_CODES: [(&str, i32); 13] = [
    ("kNoFailure", 0),
    ("kGenericUserError", 1),
    ("kInternalJSParseError", 3),
    ("kInternalJSEvaluationFailure", 4),
    ("kV8FatalError", 5),
    ("kInvalidFatalExceptionMonkeyPatching", 6),
    ("kExceptionInFatalExceptionHandler", 7),
    ("kUnsettledTopLevelAwait", 13),
    ("kInvalidCommandLineArgument", 9),
    ("kBootstrapFailure", 10),
    ("kInvalidCommandLineArgument2", 12),
    ("kStartupSnapshotFailure", 14),
    ("kAbort", 134),
];

/// The callbacks that `lib/` registers for the formatting of errors.
#[derive(Default)]
pub struct ErrorCallbacks {
    prepare_stack_trace: Cell<Option<Persistent>>,
    enhance_stack_before: Cell<Option<Persistent>>,
    enhance_stack_after: Cell<Option<Persistent>>,
    maybe_cache_source_map: Cell<Option<Persistent>>,
    source_map_error_source: Cell<Option<Persistent>>,
    source_maps_enabled: Cell<bool>,
    names: RefCell<Vec<&'static str>>,
}

impl ErrorCallbacks {
    /// The record of the runtime of `scope`.
    pub fn from_scope(scope: &mut dyn Scope) -> Option<Rc<ErrorCallbacks>> {
        scope.host_data_as::<ErrorCallbacks>(ERROR_CALLBACKS_HOST_KEY)
    }

    /// The function of `setPrepareStackTraceCallback`.
    pub fn prepare_stack_trace(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.prepare_stack_trace
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The `before` function of `setEnhanceStackForFatalException`.
    pub fn enhance_stack_before(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.enhance_stack_before
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The `after` function of `setEnhanceStackForFatalException`.
    pub fn enhance_stack_after(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.enhance_stack_after
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The function of `setMaybeCacheGeneratedSourceMap`.
    pub fn maybe_cache_source_map(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.maybe_cache_source_map
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The function of `setGetSourceMapErrorSource`.
    pub fn source_map_error_source(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.source_map_error_source
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The value of `setSourceMapsEnabled`.
    pub fn source_maps_enabled(&self) -> bool {
        self.source_maps_enabled.get()
    }

    /// Names of the callbacks that were set, in the order of the calls.
    pub fn registered(&self) -> Vec<&'static str> {
        self.names.borrow().clone()
    }

    /// Stores the function in the slot.
    fn store(
        &self,
        scope: &mut dyn Scope,
        slot: &Cell<Option<Persistent>>,
        name: &'static str,
        function: Value,
    ) -> JsResult<()> {
        let handle = scope.persist(function, 1)?;
        if let Some(previous) = slot.replace(Some(handle)) {
            scope.persistent_delete(previous);
        }
        self.names.borrow_mut().push(name);
        Ok(())
    }
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.store_host_data(ERROR_CALLBACKS_HOST_KEY, ErrorCallbacks::default());
    let codes = scope.new_object()?;
    for (name, code) in EXIT_CODES {
        scope.set_number(codes, name, f64::from(code))?;
    }
    scope.set_named(exports, "exitCodes", codes)?;
    scope.set_method(
        exports,
        "setPrepareStackTraceCallback",
        1,
        set_prepare_stack_trace,
    )?;
    scope.set_method(
        exports,
        "setEnhanceStackForFatalException",
        2,
        set_enhance_stack,
    )?;
    scope.set_method(
        exports,
        "setMaybeCacheGeneratedSourceMap",
        1,
        set_maybe_cache,
    )?;
    scope.set_method(exports, "setGetSourceMapErrorSource", 1, set_error_source)?;
    scope.set_method(exports, "setSourceMapsEnabled", 1, set_source_maps_enabled)?;
    scope.set_method(
        exports,
        "noSideEffectsToString",
        1,
        no_side_effects_to_string,
    )?;
    scope.set_method(
        exports,
        "triggerUncaughtException",
        2,
        trigger_uncaught_exception,
    )?;
    scope.set_method(
        exports,
        "getErrorSourcePositions",
        1,
        error_source_positions,
    )?;
    Ok(())
}

/// Returns the error callbacks of the scope.
fn callbacks(scope: &mut dyn Scope) -> JsResult<Rc<ErrorCallbacks>> {
    ErrorCallbacks::from_scope(scope)
        .ok_or_else(|| errors::invalid_state("the errors binding is not registered"))
}

/// Returns the function argument at the index.
fn function_argument(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    name: &str,
) -> JsResult<Value> {
    let value = call.arg(scope, index);
    if scope.kind(value) != ValueKind::Function {
        return Err(errors::invalid_arg_type(scope, name, &["function"], value));
    }
    Ok(value)
}

/// Sets the function that prepares the stack trace.
fn set_prepare_stack_trace(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let function = function_argument(scope, call, 0, "fn")?;
    let record = callbacks(scope)?;
    record.store(
        scope,
        &record.prepare_stack_trace,
        "prepareStackTrace",
        function,
    )?;
    Ok(scope.undefined())
}

/// Sets the function that enhances the stack.
fn set_enhance_stack(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let before = function_argument(scope, call, 0, "beforeInspector")?;
    let after = function_argument(scope, call, 1, "afterInspector")?;
    let record = callbacks(scope)?;
    record.store(
        scope,
        &record.enhance_stack_before,
        "enhanceStackBefore",
        before,
    )?;
    record.store(
        scope,
        &record.enhance_stack_after,
        "enhanceStackAfter",
        after,
    )?;
    Ok(scope.undefined())
}

/// Sets the function that caches the source of errors.
fn set_maybe_cache(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let function = function_argument(scope, call, 0, "fn")?;
    let record = callbacks(scope)?;
    record.store(
        scope,
        &record.maybe_cache_source_map,
        "maybeCacheSourceMap",
        function,
    )?;
    Ok(scope.undefined())
}

/// Sets the function that returns the source of an error.
fn set_error_source(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let function = function_argument(scope, call, 0, "fn")?;
    let record = callbacks(scope)?;
    record.store(
        scope,
        &record.source_map_error_source,
        "sourceMapErrorSource",
        function,
    )?;
    Ok(scope.undefined())
}

/// Sets whether source maps are enabled.
fn set_source_maps_enabled(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let enabled = scope.to_boolean(value);
    callbacks(scope)?.source_maps_enabled.set(enabled);
    Ok(scope.undefined())
}

/// Returns the text of the value without side effects.
fn no_side_effects_to_string(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let text = describe(scope, value)?;
    scope.string(&text)
}

/// Returns the description of the value.
fn describe(scope: &mut dyn Scope, value: Value) -> JsResult<String> {
    match scope.kind(value) {
        ValueKind::Symbol => {
            let description = scope
                .symbol_description(value)
                .flatten()
                .unwrap_or_default();
            Ok(format!("Symbol({description})"))
        }
        ValueKind::Object | ValueKind::Function | ValueKind::External => {
            if scope.object_class(value) == Some(ObjectClass::Error) {
                let name =
                    data_property(scope, value, "name")?.unwrap_or_else(|| "Error".to_string());
                let message = data_property(scope, value, "message")?.unwrap_or_default();
                return Ok(if message.is_empty() {
                    name
                } else {
                    format!("{name}: {message}")
                });
            }
            let constructor = data_property_value(scope, value, "constructor")?;
            let name = match constructor {
                Some(constructor) => data_property(scope, constructor, "name")?.unwrap_or_default(),
                None => String::new(),
            };
            Ok(if name.is_empty() {
                "#<Object>".to_string()
            } else {
                format!("#<{name}>")
            })
        }
        _ => scope.to_rust_string(value),
    }
}

/// The value of a data property found on the object or its prototypes; an
/// accessor is not run.
fn data_property_value(
    scope: &mut dyn Scope,
    object: Value,
    name: &str,
) -> JsResult<Option<Value>> {
    let mut current = object;
    for _ in 0..64 {
        if let Some(descriptor) =
            scope.get_own_property_descriptor(current, PropertyKey::Name(name))?
        {
            return Ok(descriptor.value);
        }
        let prototype = scope.get_prototype(current)?;
        if scope.kind(prototype) != ValueKind::Object
            && scope.kind(prototype) != ValueKind::Function
        {
            return Ok(None);
        }
        current = prototype;
    }
    Ok(None)
}

/// Returns the data property of the object with the name.
fn data_property(scope: &mut dyn Scope, object: Value, name: &str) -> JsResult<Option<String>> {
    let Some(value) = data_property_value(scope, object, name)? else {
        return Ok(None);
    };
    if scope.kind(value) == ValueKind::String {
        return Ok(scope.as_string(value));
    }
    Ok(None)
}

/// Triggers the uncaught exception handler.
fn trigger_uncaught_exception(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let error = call.arg(scope, 0);
    Err(Thrown::Value(error))
}

/// Returns the positions of the source of the error.
fn error_source_positions(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let positions = scope.new_object()?;
    scope.set_string(positions, "sourceLine", "")?;
    scope.set_string(positions, "scriptResourceName", "")?;
    scope.set_number(positions, "lineNumber", 0.0)?;
    scope.set_number(positions, "startColumn", 0.0)?;
    Ok(positions)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
