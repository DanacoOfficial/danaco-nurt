// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/contextify.rs
// Responsibility:   The internalBinding('contextify') binding: script and function compilation in the main context and syntax detection.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `contextify` binding.
//!
//! The runtime has one JavaScript context, so the binding implements what runs
//! in it and rejects what needs a second one:
//!
//! * `ContextifyScript(code, filename, lineOffset, columnOffset, cachedData,
//!   produceCachedData, parsingContext)`: compiles `code` as a script (a
//!   `SyntaxError` is thrown from the constructor). `runInContext(null, ...)`
//!   runs it in the main context, which is `vm.runInThisContext`. The object has
//!   `sourceMapURL` and `sourceURL` (from the `//# sourceMappingURL=` and
//!   `//# sourceURL=` comments) and `cachedDataRejected` when cached data was
//!   given (always `true`, because the engine's bytecode is not accepted here);
//!   `createCachedData()` returns an empty buffer. Running the script in a
//!   contextified object fails with `ERR_METHOD_NOT_IMPLEMENTED`;
//! * `compileFunction(code, filename, lineOffset, columnOffset, cachedData,
//!   produceCachedData, parsingContext, contextExtensions, params,
//!   hostDefinedOptionId)`: `{ function, sourceMapURL, sourceURL }` for the body
//!   `code` with the parameters `params`; a parsing context or context
//!   extensions fail with `ERR_METHOD_NOT_IMPLEMENTED`;
//! * `compileFunctionForCJSLoader(content, filename, isSeaMain, shouldDetectModule)`:
//!   the wrapper of a CommonJS module (`exports`, `require`, `module`,
//!   `__filename`, `__dirname`). When the source does not compile as CommonJS
//!   but parses as an ES module (and detection is on), the result has
//!   `canParseAsESM: true` and no function;
//! * `containsModuleSyntax(code, filename)`: the same test as a boolean;
//! * `makeContext` fails with `ERR_METHOD_NOT_IMPLEMENTED` (package W16.15 adds
//!   `vm` contexts), `measureMemory` too;
//! * `startSigintWatchdog()`, `stopSigintWatchdog()` and
//!   `watchdogHasPendingSigint()`: no watchdog exists, so the last two answer
//!   `false`;
//! * `constants.measureMemory`: the numbers of the modes.
//!
//! A `#!` line at the start of a module is turned into a comment of the same
//! length, so that line numbers do not change.

use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, CodeKind, JsResult, MemberSpec, Scope, ScopeExt, ScriptOptions, Thrown,
    Value, ValueKind, native_fn,
};

use crate::environment::Environment;
use crate::errors;

const CJS_PARAMETERS: [&str; 5] = ["exports", "require", "module", "__filename", "__dirname"];

struct ScriptState {
    code: String,
    filename: String,
    first_line: u32,
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "compileFunction", 10, compile_function)?;
    scope.set_method(
        exports,
        "compileFunctionForCJSLoader",
        4,
        compile_function_for_cjs_loader,
    )?;
    scope.set_method(exports, "containsModuleSyntax", 4, contains_module_syntax)?;
    scope.set_method(exports, "makeContext", 7, make_context)?;
    scope.set_method(exports, "measureMemory", 2, measure_memory)?;
    scope.set_method(exports, "startSigintWatchdog", 0, start_watchdog)?;
    scope.set_method(exports, "stopSigintWatchdog", 0, answer_false)?;
    scope.set_method(exports, "watchdogHasPendingSigint", 0, answer_false)?;

    let constants = scope.new_object()?;
    let measure = scope.new_object()?;
    let mode = scope.new_object()?;
    scope.set_number(mode, "SUMMARY", 0.0)?;
    scope.set_number(mode, "DETAILED", 1.0)?;
    scope.set_named(measure, "mode", mode)?;
    let execution = scope.new_object()?;
    scope.set_number(execution, "DEFAULT", 0.0)?;
    scope.set_number(execution, "EAGER", 1.0)?;
    scope.set_named(measure, "execution", execution)?;
    scope.set_named(constants, "measureMemory", measure)?;
    scope.set_named(exports, "constants", constants)?;

    let constructor = native_fn(script_constructor);
    let class = scope.new_class(
        ClassSpec::new("ContextifyScript", 7, constructor)
            .with_member(MemberSpec::method(
                "runInContext",
                native_fn(run_in_context),
            ))
            .with_member(MemberSpec::method(
                "createCachedData",
                native_fn(create_cached_data),
            )),
    )?;
    scope.set_named(exports, "ContextifyScript", class)
}

fn answer_false(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.boolean(false))
}

fn start_watchdog(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

fn make_context(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("vm.createContext"))
}

fn measure_memory(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("vm.measureMemory"))
}

/// The text after `marker` up to the end of its line, for the last comment of
/// the form `//# <marker><value>` in `source`.
fn comment_value(source: &str, marker: &str) -> Option<String> {
    let needle = format!("//# {marker}=");
    let start = source.rfind(&needle)? + needle.len();
    let rest = &source[start..];
    let line = rest.split(['\n', '\r']).next().unwrap_or("").trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

/// Turns a leading `#!` line into a comment of the same length.
fn neutralize_hashbang(source: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = source.strip_prefix("#!") {
        let mut changed = String::with_capacity(source.len());
        changed.push_str("//");
        changed.push_str(rest);
        std::borrow::Cow::Owned(changed)
    } else {
        std::borrow::Cow::Borrowed(source)
    }
}

fn string_argument(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    name: &str,
) -> JsResult<String> {
    let value = call.arg(scope, index);
    if scope.kind(value) != ValueKind::String {
        return Err(errors::invalid_arg_type(scope, name, &["string"], value));
    }
    scope.to_rust_string(value)
}

fn line_offset(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> u32 {
    let value = call.arg(scope, index);
    let offset = scope.as_number(value).unwrap_or(0.0);
    (offset.max(0.0) as u32).saturating_add(1)
}

fn set_comment_properties(scope: &mut dyn Scope, target: Value, source: &str) -> JsResult<()> {
    for (name, marker) in [
        ("sourceMapURL", "sourceMappingURL"),
        ("sourceURL", "sourceURL"),
    ] {
        let value = match comment_value(source, marker) {
            Some(text) => scope.string(&text)?,
            None => scope.undefined(),
        };
        scope.set_named(target, name, value)?;
    }
    Ok(())
}

fn script_constructor(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    if !call.is_construct_call() {
        return Err(errors::invalid_this("ContextifyScript"));
    }
    let code = string_argument(scope, call, 0, "code")?;
    let filename = string_argument(scope, call, 1, "filename")?;
    let first_line = line_offset(scope, call, 2);
    let cached_data = call.arg(scope, 4);
    let options = ScriptOptions::new(filename.clone()).with_first_line(first_line);
    scope.check_syntax(&code, CodeKind::Script, &options)?;
    scope.wrap(
        call.this,
        Rc::new(ScriptState {
            code: code.clone(),
            filename,
            first_line,
        }),
    )?;
    set_comment_properties(scope, call.this, &code)?;
    if scope.kind(cached_data) != ValueKind::Undefined {
        let rejected = scope.boolean(true);
        scope.set_named(call.this, "cachedDataRejected", rejected)?;
    }
    Ok(call.this)
}

fn run_in_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = scope
        .wrapped(call.this)?
        .and_then(|data| data.downcast::<ScriptState>().ok())
        .ok_or_else(|| errors::invalid_this("ContextifyScript"))?;
    let context = call.arg(scope, 0);
    if !matches!(scope.kind(context), ValueKind::Null | ValueKind::Undefined) {
        return Err(errors::method_not_implemented("vm.runInContext"));
    }
    let options = ScriptOptions::new(state.filename.clone()).with_first_line(state.first_line);
    scope.eval_script(&state.code, &options)
}

fn create_cached_data(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let global = scope.global();
    let buffer = scope.get_named(global, "Buffer")?;
    if scope.kind(buffer) == ValueKind::Function {
        let alloc = scope.get_named(buffer, "alloc")?;
        let zero = scope.number(0.0);
        return scope.call(alloc, buffer, &[zero]);
    }
    let array = scope.new_array_buffer(0)?;
    scope.new_typed_array(nurt_js::TypedArrayKind::Uint8, array, 0, 0)
}

fn compile_function(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let code = string_argument(scope, call, 0, "code")?;
    let filename = string_argument(scope, call, 1, "filename")?;
    let first_line = line_offset(scope, call, 2);
    let cached_data = call.arg(scope, 4);
    let parsing_context = call.arg(scope, 6);
    let extensions = call.arg(scope, 7);
    let params_value = call.arg(scope, 8);
    if scope.kind(parsing_context) != ValueKind::Undefined {
        return Err(errors::method_not_implemented("vm parsing contexts"));
    }
    if scope.is_array(extensions) && scope.array_length(extensions)? > 0 {
        return Err(errors::method_not_implemented("vm context extensions"));
    }
    let mut parameters = Vec::new();
    if scope.is_array(params_value) {
        let count = scope.array_length(params_value)?;
        for index in 0..count {
            let item = scope.get(params_value, nurt_js::PropertyKey::Index(index))?;
            parameters.push(scope.to_rust_string(item)?);
        }
    }
    let names: Vec<&str> = parameters.iter().map(String::as_str).collect();
    let options = ScriptOptions::new(filename).with_first_line(first_line);
    let function = scope.compile_function(&names, &code, &options)?;
    let result = scope.new_object()?;
    scope.set_named(result, "function", function)?;
    set_comment_properties(scope, result, &code)?;
    if scope.kind(cached_data) != ValueKind::Undefined {
        let rejected = scope.boolean(true);
        scope.set_named(result, "cachedDataRejected", rejected)?;
    }
    Ok(result)
}

/// Compiles `content` as the body of a CommonJS wrapper.
fn compile_commonjs(scope: &mut dyn Scope, content: &str, filename: &str) -> JsResult<Value> {
    let body = neutralize_hashbang(content);
    let options = ScriptOptions::new(filename);
    scope.compile_function(&CJS_PARAMETERS, &body, &options)
}

/// `true` when `content` fails to compile as CommonJS and parses as a module.
fn parses_only_as_module(scope: &mut dyn Scope, content: &str, filename: &str) -> JsResult<bool> {
    let body = neutralize_hashbang(content);
    let options = ScriptOptions::new(filename);
    match scope.compile_function(&CJS_PARAMETERS, &body, &options) {
        Ok(_) => Ok(false),
        Err(Thrown::Terminated(kind)) => Err(Thrown::Terminated(kind)),
        Err(_) => Ok(scope
            .check_syntax(&body, CodeKind::Module, &options)
            .is_ok()),
    }
}

fn compile_function_for_cjs_loader(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let content = string_argument(scope, call, 0, "content")?;
    let filename = string_argument(scope, call, 1, "filename")?;
    let detect = call.arg(scope, 3);
    let detect = scope.to_boolean(detect);
    let result = scope.new_object()?;
    let rejected = scope.boolean(false);
    scope.set_named(result, "cachedDataRejected", rejected)?;
    set_comment_properties(scope, result, &content)?;
    match compile_commonjs(scope, &content, &filename) {
        Ok(function) => {
            scope.set_named(result, "function", function)?;
            let can_parse = scope.boolean(false);
            scope.set_named(result, "canParseAsESM", can_parse)?;
            Ok(result)
        }
        Err(failure) => {
            if detect && !matches!(failure, Thrown::Terminated(_)) {
                let body = neutralize_hashbang(&content);
                let options = ScriptOptions::new(filename.as_str());
                if scope
                    .check_syntax(&body, CodeKind::Module, &options)
                    .is_ok()
                {
                    let function = scope.undefined();
                    scope.set_named(result, "function", function)?;
                    let can_parse = scope.boolean(true);
                    scope.set_named(result, "canParseAsESM", can_parse)?;
                    return Ok(result);
                }
            }
            Err(failure)
        }
    }
}

fn contains_module_syntax(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let code = string_argument(scope, call, 0, "code")?;
    let filename = call.arg(scope, 1);
    let filename = if scope.kind(filename) == ValueKind::String {
        scope.to_rust_string(filename)?
    } else {
        String::from("[eval]")
    };
    let answer = parses_only_as_module(scope, &code, &filename)?;
    Ok(scope.boolean(answer))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
