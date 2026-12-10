// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/contextify.rs
// Responsibility:   The internalBinding('contextify') binding: script and function compilation, vm contexts and syntax detection.
// Dependencies:     nurt_js, crate::environment, crate::errors, crate::bindings::builtins
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `contextify` binding.
//!
//! The binding implements what runs in the main context and the contexts of
//! `vm`:
//!
//! * `ContextifyScript(code, filename, lineOffset, columnOffset, cachedData,
//!   produceCachedData, parsingContext)`: compiles `code` as a script (a
//!   `SyntaxError` is thrown from the constructor). `runInContext(null, ...)`
//!   runs it in the main context, which is `vm.runInThisContext`;
//!   `runInContext(sandbox, timeout, ...)` runs it in the realm of a
//!   contextified object. The object has `sourceMapURL` and `sourceURL` (from
//!   the `//# sourceMappingURL=` and `//# sourceURL=` comments) and
//!   `cachedDataRejected` when cached data was given (always `true`, because
//!   the engine's bytecode is not accepted here); `createCachedData()` returns
//!   an empty buffer;
//! * `compileFunction(code, filename, lineOffset, columnOffset, cachedData,
//!   produceCachedData, parsingContext, contextExtensions, params,
//!   hostDefinedOptionId)`: `{ function, sourceMapURL, sourceURL }` for the body
//!   `code` with the parameters `params`. A parsing context compiles the
//!   function in the realm of that context; each context extension is an
//!   object whose properties are in scope of the body, as with `with`;
//! * `compileFunctionForCJSLoader(content, filename, isSeaMain, shouldDetectModule)`:
//!   the wrapper of a CommonJS module (`exports`, `require`, `module`,
//!   `__filename`, `__dirname`). When the source does not compile as CommonJS
//!   but parses as an ES module (and detection is on), the result has
//!   `canParseAsESM: true` and no function;
//! * `containsModuleSyntax(code, filename)`: the same test as a boolean;
//! * `makeContext(sandbox, ...)`: contextifies `sandbox` (see below) or, when
//!   the first argument is the symbol `vm.constants.DONT_CONTEXTIFY`, returns
//!   the global object of a fresh realm;
//! * `measureMemory(mode, execution)`: a resolved promise of the shape that V8
//!   reports, filled from the counters of the engine heap (an estimate of the
//!   whole runtime, not of one context);
//! * `startSigintWatchdog()`, `stopSigintWatchdog()` and
//!   `watchdogHasPendingSigint()`: no watchdog exists, so the last two answer
//!   `false`;
//! * `constants.measureMemory`: the numbers of the modes.
//!
//! # Contexts
//!
//! A context is a second `JSContext` of the same runtime (a realm) with its own
//! global object and built-ins. The realm hangs on the sandbox under the
//! private symbol `contextify_context_private_symbol`, which is what
//! `vm.isContext` tests, in an anchor object that keeps it alive. The engine
//! has no interceptor for the global object, so the sandbox and the global
//! object are kept in step by a helper that runs in the realm, before and
//! after every run of code in it:
//!
//! * every own string key of the sandbox becomes an accessor of the global
//!   object that reads and writes the sandbox, so later reads and writes are
//!   live, also from closures that run outside a call of `runInContext`;
//! * a name that the script creates on the global object (an implicit global,
//!   `globalThis.x = 1`, `var`, a function declaration) is copied to the
//!   sandbox after the run; an implicit global becomes an accessor, a `var` or
//!   function declaration (which the engine makes non-configurable) is copied
//!   in both directions at the next run;
//! * a name that the script deletes is deleted from the sandbox.
//!
//! Limits: properties that the sandbox inherits from its prototype are not
//! visible as globals; a `var` or function declaration does not see a change of
//! the sandbox that happens between two runs until the next run; `this` at the
//! top level of a script is the global object of the realm, not the sandbox;
//! `microtaskMode`, `codeGeneration` and `importModuleDynamically` of the
//! context are not applied. Objects of the sandbox keep the prototypes of the
//! main context, the objects that a script creates have the prototypes of the
//! realm, as in V8. `timeout` is enforced with the interrupt flag of the
//! runtime and fails with `ERR_SCRIPT_EXECUTION_TIMEOUT`.
//!
//! A `#!` line at the start of a module is turned into a comment of the same
//! length, so that line numbers do not change.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use nurt_js::{
    CallInfo, ClassSpec, CodeKind, ErrorKind, JsResult, MemberSpec, PropertyAttributes,
    PropertyDescriptor, PropertyKey, Scope, ScopeExt, ScriptOptions, Thrown, Value, ValueKind,
    native_fn,
};

use crate::bindings::builtins;
use crate::environment::Environment;
use crate::errors;

/// The name of the private symbol that marks a contextified object.
const CONTEXT_SYMBOL: &str = "contextify_context_private_symbol";

/// The helper that runs in a realm and keeps the sandbox and the global object
/// in step; see the module documentation. It is called with the sandbox and
/// returns `sync(entering)`.
const SYNC_SOURCE: &str = r#"(function (sandbox) {
  'use strict';
  const global = globalThis;
  const baseline = new Set(Reflect.ownKeys(global));
  const live = new Set();
  const copied = new Set();
  const descriptorOf = (object, name) => Reflect.getOwnPropertyDescriptor(object, name);
  const bind = (name) => {
    Reflect.defineProperty(global, name, {
      configurable: true,
      enumerable: true,
      get() { return sandbox[name]; },
      set(value) { sandbox[name] = value; },
    });
    live.add(name);
    copied.delete(name);
  };
  return function sync(entering) {
    if (entering) {
      for (const name of Reflect.ownKeys(sandbox)) {
        if (typeof name !== 'string' || live.has(name)) continue;
        const descriptor = descriptorOf(global, name);
        if (descriptor === undefined || descriptor.configurable) {
          bind(name);
        } else if (descriptor.writable) {
          global[name] = sandbox[name];
          copied.add(name);
        }
      }
      for (const name of copied) {
        if (descriptorOf(sandbox, name) !== undefined) global[name] = sandbox[name];
      }
      return;
    }
    for (const name of live) {
      if (descriptorOf(global, name) === undefined) {
        live.delete(name);
        Reflect.deleteProperty(sandbox, name);
      }
    }
    for (const name of Reflect.ownKeys(global)) {
      if (typeof name !== 'string' || live.has(name)) continue;
      const descriptor = descriptorOf(global, name);
      if (descriptor === undefined || !('value' in descriptor)) continue;
      if (copied.has(name)) {
        sandbox[name] = descriptor.value;
        continue;
      }
      if (baseline.has(name)) continue;
      sandbox[name] = descriptor.value;
      if (descriptor.configurable) bind(name); else copied.add(name);
    }
  };
})"#;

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

/// Answers false.
fn answer_false(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.boolean(false))
}

/// Starts the watchdog of the run time.
fn start_watchdog(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// The private symbol that marks contextified objects.
fn context_symbol(scope: &mut dyn Scope) -> JsResult<Value> {
    let table = builtins::private_symbols(scope)?;
    scope.get_named(table, CONTEXT_SYMBOL)
}

/// The anchor of the realm of a contextified object.
fn context_anchor(scope: &mut dyn Scope, context: Value, name: &str) -> JsResult<Value> {
    if !matches!(scope.kind(context), ValueKind::Object | ValueKind::Function) {
        return Err(errors::invalid_arg_type(scope, name, &["vm.Context"], context));
    }
    let symbol = context_symbol(scope)?;
    let anchor = scope.get(context, PropertyKey::Value(symbol))?;
    if scope.kind(anchor) != ValueKind::Object {
        return Err(errors::invalid_arg_type(scope, name, &["vm.Context"], context));
    }
    Ok(anchor)
}

/// Calls the helper of an anchor that keeps the sandbox and the global object
/// in step.
fn sync_context(scope: &mut dyn Scope, anchor: Value, entering: bool) -> JsResult<()> {
    let sync = scope.get_named(anchor, "sync")?;
    let undefined = scope.undefined();
    let flag = scope.boolean(entering);
    scope.call(sync, undefined, &[flag])?;
    Ok(())
}

/// `makeContext(sandbox, name, origin, strings, wasm, microtaskQueue,
/// hostDefinedOptionId)`.
fn make_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let symbol = context_symbol(scope)?;
    let anchor = scope.new_realm()?;
    let (result, sync) = if scope.kind(target) == ValueKind::Symbol {
        let global = scope.realm_global(anchor)?;
        let sync = scope.function_from("sync", 1, |scope, _call| Ok(scope.undefined()))?;
        (global, sync)
    } else {
        let options = ScriptOptions::new("node:vm");
        let factory = scope.eval_script_in_realm(anchor, SYNC_SOURCE, &options)?;
        let undefined = scope.undefined();
        let sync = scope.call(factory, undefined, &[target])?;
        (target, sync)
    };
    scope.set_named(anchor, "sync", sync)?;
    let marker = PropertyDescriptor::data(
        anchor,
        PropertyAttributes {
            writable: false,
            enumerable: false,
            configurable: false,
        },
    );
    if !scope.define_property(result, PropertyKey::Value(symbol), &marker)? {
        return Err(errors::invalid_arg_value(
            "contextObject",
            Some("must be an extensible object"),
            "the object",
        ));
    }
    sync_context(scope, anchor, true)?;
    Ok(result)
}

/// `measureMemory(mode, execution)`: a resolved promise with the estimate of
/// the memory of the runtime.
fn measure_memory(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mode = call.arg(scope, 0);
    let detailed = scope.as_number(mode).is_some_and(|mode| mode.partial_cmp(&1.0) == Some(std::cmp::Ordering::Equal));
    let estimate = scope.memory_usage().allocated_bytes as f64;
    let shape = |scope: &mut dyn Scope| -> JsResult<Value> {
        let entry = scope.new_object()?;
        scope.set_number(entry, "jsMemoryEstimate", estimate)?;
        let low = scope.number(estimate);
        let high = scope.number(estimate);
        let range = scope.new_array_from(&[low, high])?;
        scope.set_named(entry, "jsMemoryRange", range)?;
        Ok(entry)
    };
    let result = scope.new_object()?;
    let total = shape(scope)?;
    scope.set_named(result, "total", total)?;
    if detailed {
        let current = shape(scope)?;
        scope.set_named(result, "current", current)?;
        let other = scope.new_array()?;
        scope.set_named(result, "other", other)?;
    }
    scope.promise_resolve(result)
}

/// Stops a script after a time limit by setting the interrupt flag of the
/// runtime from a second thread.
struct Watchdog {
    cancel: mpsc::Sender<()>,
    fired: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Watchdog {
    /// Starts the watchdog that sets the flag after the milliseconds.
    fn start(flag: Arc<AtomicBool>, millis: u64) -> Watchdog {
        let (cancel, receiver) = mpsc::channel::<()>();
        let fired = Arc::new(AtomicBool::new(false));
        let mark = fired.clone();
        let thread = std::thread::spawn(move || {
            if receiver.recv_timeout(Duration::from_millis(millis))
                == Err(mpsc::RecvTimeoutError::Timeout)
            {
                mark.store(true, Ordering::SeqCst);
                flag.store(true, Ordering::SeqCst);
            }
        });
        Watchdog { cancel, fired, thread }
    }

    /// Ends the watchdog; `true` when it stopped the script.
    fn stop(self) -> bool {
        self.cancel.send(()).ok();
        self.thread.join().ok();
        self.fired.load(Ordering::SeqCst)
    }
}

/// Runs `run` between the two synchronisations of a realm, with the time limit
/// `timeout` in milliseconds when it is positive.
fn run_synced(
    scope: &mut dyn Scope,
    anchor: Value,
    timeout: Option<u64>,
    run: impl FnOnce(&mut dyn Scope) -> JsResult<Value>,
) -> JsResult<Value> {
    sync_context(scope, anchor, true)?;
    let flag = scope.interrupt_flag();
    let watchdog = timeout.map(|millis| Watchdog::start(flag.clone(), millis));
    let outcome = run(scope);
    let timed_out = watchdog.is_some_and(Watchdog::stop);
    if timed_out {
        flag.store(false, Ordering::SeqCst);
    }
    let synced = sync_context(scope, anchor, false);
    if timed_out && outcome.is_err() {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_SCRIPT_EXECUTION_TIMEOUT",
            format!("Script execution timed out after {}ms", timeout.unwrap_or(0)),
        ));
    }
    let value = outcome?;
    synced?;
    Ok(value)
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

/// Returns the string argument at the index.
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

/// Returns the line offset argument at the index.
fn line_offset(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> u32 {
    let value = call.arg(scope, index);
    let offset = scope.as_number(value).unwrap_or(0.0);
    num_traits::AsPrimitive::<u32>::as_(offset.max(0.0)).saturating_add(1)
}

/// Sets the properties of the comment of the source.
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

/// Constructs a script.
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

/// Runs the script in the context.
fn run_in_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = scope
        .wrapped(call.this)?
        .and_then(|data| data.downcast::<ScriptState>().ok())
        .ok_or_else(|| errors::invalid_this("ContextifyScript"))?;
    let context = call.arg(scope, 0);
    let options = ScriptOptions::new(state.filename.clone()).with_first_line(state.first_line);
    if matches!(scope.kind(context), ValueKind::Null | ValueKind::Undefined) {
        return scope.eval_script(&state.code, &options);
    }
    let anchor = context_anchor(scope, context, "contextifiedObject")?;
    let timeout = call.arg(scope, 1);
    let timeout = scope
        .as_number(timeout)
        .filter(|millis| *millis > 0.0)
        .map(num_traits::AsPrimitive::<u64>::as_);
    run_synced(scope, anchor, timeout, |scope| {
        scope.eval_script_in_realm(anchor, &state.code, &options)
    })
}

/// Creates the cached data of the script.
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

/// Compiles a function from the source.
fn compile_function(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let code = string_argument(scope, call, 0, "code")?;
    let filename = string_argument(scope, call, 1, "filename")?;
    let first_line = line_offset(scope, call, 2);
    let cached_data = call.arg(scope, 4);
    let parsing_context = call.arg(scope, 6);
    let extensions = call.arg(scope, 7);
    let params_value = call.arg(scope, 8);
    let anchor = if matches!(scope.kind(parsing_context), ValueKind::Object | ValueKind::Function) {
        Some(context_anchor(scope, parsing_context, "parsingContext")?)
    } else {
        None
    };
    let mut extension_values = Vec::new();
    if scope.is_array(extensions) {
        let count = scope.array_length(extensions)?;
        for index in 0..count {
            extension_values.push(scope.get(extensions, PropertyKey::Index(index))?);
        }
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
    if let Some(anchor) = anchor {
        sync_context(scope, anchor, true)?;
    }
    let function = if extension_values.is_empty() {
        match anchor {
            Some(anchor) => scope.compile_function_in_realm(anchor, &names, &code, &options)?,
            None => scope.compile_function(&names, &code, &options)?,
        }
    } else {
        // Each extension is an object in scope of the body, as with `with`; the
        // wrapper stays on the first line, so line numbers do not change.
        let extension_names: Vec<String> = (0..extension_values.len())
            .map(|index| format!("__nurt_extension_{index}"))
            .collect();
        let mut body = String::new();
        for name in &extension_names {
            body.push_str(&format!("with ({name}) {{"));
        }
        body.push_str(&format!("return function ({}) {{", names.join(", ")));
        body.push_str(&code);
        body.push_str("\n}");
        body.push_str(&"}".repeat(extension_names.len()));
        let outer_names: Vec<&str> = extension_names.iter().map(String::as_str).collect();
        let outer = match anchor {
            Some(anchor) => {
                scope.compile_function_in_realm(anchor, &outer_names, &body, &options)?
            }
            None => scope.compile_function(&outer_names, &body, &options)?,
        };
        let undefined = scope.undefined();
        scope.call(outer, undefined, &extension_values)?
    };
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

/// Compiles a function for the loader of CommonJS modules.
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

/// Reports whether the source contains the syntax of a module.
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
