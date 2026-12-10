// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/host.rs
// Responsibility:   The host: runtime, environment, event loop, main script and the exit sequence.
// Dependencies:     std, nurt_js, nurt_node_bindings, crate::options, crate::exit_code, crate::version
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The host of the node personality.
//!
//! [`execute`] builds the runtime, the event loop and the environment,
//! evaluates the bootstrap script, runs the main script, drives the loop until
//! nothing is left to do and then runs the exit sequence of Node:
//! `beforeExit` (repeated while the loop becomes alive again), then `exit`.

use std::cell::{Cell, OnceCell};
use std::io::{IsTerminal, Read, Write};
use std::rc::Rc;

use nurt_js::{
    CodeKind, Context, EngineError, EngineInfo, ErrorSpec, JsResult, Persistent, PromiseEvent,
    PromiseHook, PromiseState, RejectionEvent, Runtime, RuntimeOptions, Scope, ScopeExt,
    ScriptOptions, Termination, Thrown, Value, ValueKind, native_fn,
};
use nurt_node_bindings::bindings::errors::ErrorCallbacks;
use nurt_node_bindings::bindings::task_queue::{PromiseRejectEvent, TaskQueueHooks};
use nurt_node_bindings::bindings::{async_wrap, builtins};
use nurt_node_bindings::{
    Environment, EventLoop, HandleId, LoopConfig, LoopCore, MEMORY_PROBE_HOST_KEY, MemoryProbe,
    ProcessConfig, RunMode, RunOutcome, SignalCallback, TaskQueue, ThreadRole, internal_binding,
    mark_process_start, next_tick_function, threadpool_size_from_env,
};

use crate::exit_code;
use crate::loaders::{self, LoaderState};
use crate::options::{InputType, NodeOptions};
use crate::signals;
use crate::version;

mod worker_host;

const BOOTSTRAP_SOURCE: &str = include_str!("bootstrap.js");

/// State that the closures of the host share.
pub(crate) struct HostState {
    runtime: Rc<Runtime>,
    lp: Rc<EventLoop>,
    env: OnceCell<Rc<Environment>>,
    internals: Cell<Option<Persistent>>,
    host_object: Cell<Option<Persistent>>,
    origin: Cell<&'static str>,
    loaders: Rc<LoaderState>,
    main_promise: Cell<Option<Persistent>>,
    microtask_runner_wired: Cell<bool>,
    promise_hooks_active: Cell<bool>,
}

impl HostState {
    /// Returns the environment of the host or an error when it is not set up.
    fn env(&self) -> JsResult<Rc<Environment>> {
        self.env
            .get()
            .cloned()
            .ok_or_else(|| Thrown::error("the environment is not installed"))
    }

    /// Returns the internals object of the host, if it exists.
    fn internals(&self, scope: &mut dyn Scope) -> Option<Value> {
        let handle = self.internals.get()?;
        scope.persistent_get(handle)
    }
}

/// Why the run ended early.
enum Stop {
    /// The process has to end with the code of the exit request.
    Exit,
    /// A failure that no script can handle.
    Fatal(String),
}

/// Writes text to the standard output (`fd` 1) or the standard error (`fd` 2).
pub(crate) fn write_stream(fd: i32, text: &str) {
    if fd == 2 {
        let mut stream = std::io::stderr().lock();
        stream.write_all(text.as_bytes()).ok();
        stream.flush().ok();
    } else {
        let mut stream = std::io::stdout().lock();
        stream.write_all(text.as_bytes()).ok();
        stream.flush().ok();
    }
}

/// Converts the failure of the engine into a thrown value.
fn engine_failure(error: EngineError) -> Thrown {
    match error {
        EngineError::Terminated(kind) => Thrown::Terminated(kind),
        EngineError::Exception(exception) => {
            let mut spec = ErrorSpec::error(exception.message);
            if let Some(code) = exception.code {
                spec = spec.with_code(code);
            }
            if let Some(stack) = exception.stack {
                spec = spec.with_property("stack", stack);
            }
            Thrown::Error(spec)
        }
        other => Thrown::error(other.to_string()),
    }
}

/// Runs the pending microtasks and converts a failure.
fn run_microtasks(state: &HostState) -> JsResult<()> {
    match state.runtime.run_microtasks() {
        Ok(_) => Ok(()),
        Err(error) => Err(engine_failure(error)),
    }
}

/// Processes the rejected promises that nothing handled.
fn process_rejections(
    scope: &mut dyn Scope,
    state: &Rc<HostState>,
    queue: &TaskQueue,
) -> JsResult<bool> {
    let list = queue.take_unhandled(scope);
    if list.is_empty() {
        return Ok(false);
    }
    let Some(internals) = state.internals(scope) else {
        return Ok(true);
    };
    let handler = scope.get_named(internals, "processRejection")?;
    let mode = state.env()?.config().flags.unhandled_rejections.as_str();
    for item in list {
        let mode_value = scope.string(mode)?;
        state.origin.set("unhandledRejection");
        let outcome = scope.call(handler, internals, &[item.reason, item.promise, mode_value]);
        outcome?;
        state.origin.set("uncaughtException");
    }
    Ok(true)
}

/// Runs the tick queue, the microtasks and the rejection checks until none of
/// them has work left, in the order of Node: ticks, microtasks, rejections.
pub(crate) fn drain(scope: &mut dyn Scope, state: &Rc<HostState>) -> JsResult<()> {
    sync_library_hooks(scope, state);
    let queue = TaskQueue::from_scope(scope);
    run_microtasks(state)?;
    while queue.has_ticks() || queue.has_rejections() || library_ticks_pending(scope) {
        loop {
            queue.run_ticks(scope)?;
            let library_ran = run_library_ticks(scope)?;
            run_microtasks(state)?;
            if queue.has_ticks() || library_ran {
                continue;
            }
            let processed = process_rejections(scope, state, &queue)?;
            if !processed && !queue.has_ticks() {
                break;
            }
        }
    }
    Ok(())
}

/// Connects what the library of `lib/` registered through the bindings with
/// the host: the microtask runner of `task_queue` and the promise hooks of
/// `async_wrap`. The bindings register on the first `internalBinding` call, so
/// the connection is repeated at every drain until it holds.
fn sync_library_hooks(scope: &mut dyn Scope, state: &Rc<HostState>) {
    if !state.microtask_runner_wired.get()
        && let Some(hooks) = TaskQueueHooks::from_scope(scope)
    {
        let runtime = state.runtime.clone();
        hooks.set_microtask_runner(Rc::new(move |_scope: &mut dyn Scope| {
            runtime.run_microtasks().map(|_| ()).map_err(engine_failure)
        }));
        state.microtask_runner_wired.set(true);
    }
    let hooks = async_wrap::promise_hooks(scope);
    let wanted = hooks.init.is_some()
        || hooks.before.is_some()
        || hooks.after.is_some()
        || hooks.settled.is_some();
    if wanted == state.promise_hooks_active.get() {
        return;
    }
    let hook: Option<PromiseHook> = if wanted {
        Some(Box::new(
            |scope: &mut dyn Scope, event: PromiseEvent, promise: Value, parent: Option<Value>| {
                let hooks = async_wrap::promise_hooks(scope);
                let (function, extra) = match event {
                    PromiseEvent::Init => (hooks.init, parent),
                    PromiseEvent::Resolve => (hooks.settled, None),
                    PromiseEvent::Before => (hooks.before, None),
                    PromiseEvent::After => (hooks.after, None),
                };
                let Some(function) = function else {
                    return;
                };
                let receiver = scope.undefined();
                match extra {
                    Some(parent) => scope.call(function, receiver, &[promise, parent]),
                    None => scope.call(function, receiver, &[promise]),
                }
                .ok();
            },
        ))
    } else {
        None
    };
    if state.runtime.set_promise_hook(hook).is_ok() {
        state.promise_hooks_active.set(wanted);
    }
}

/// `true` when the tick callback of `lib/` has a tick or a rejection to run.
fn library_ticks_pending(scope: &mut dyn Scope) -> bool {
    match TaskQueueHooks::from_scope(scope) {
        Some(hooks) => hooks.has_tick_scheduled(scope) || hooks.has_rejection_to_warn(scope),
        None => false,
    }
}

/// Runs the tick callback that `lib/internal/process/task_queues` registered;
/// `false` when none is registered or nothing is scheduled.
fn run_library_ticks(scope: &mut dyn Scope) -> JsResult<bool> {
    match TaskQueueHooks::from_scope(scope) {
        Some(hooks) => hooks.run_tick_callback(scope),
        None => Ok(false),
    }
}

/// The text of a fatal error from the enhancers that `lib/` registered:
/// `before` runs first and `after` returns the text to print.
fn enhanced_fatal_text(scope: &mut dyn Scope, error: Value) -> Option<String> {
    let callbacks = ErrorCallbacks::from_scope(scope)?;
    let receiver = scope.undefined();
    if let Some(before) = callbacks.enhance_stack_before(scope) {
        scope.call(before, receiver, &[error]).ok();
    }
    let after = callbacks.enhance_stack_after(scope)?;
    let value = scope.call(after, receiver, &[error]).ok()?;
    scope.as_string(value)
}

/// Prints the text of a fatal error.
fn print_fatal(scope: &mut dyn Scope, state: &HostState, error: Value) {
    let enhanced = enhanced_fatal_text(scope, error);
    let text = match (enhanced, state.internals(scope)) {
        (Some(text), _) => text,
        (None, Some(internals)) => {
            let formatted = scope
                .get_named(internals, "formatError")
                .and_then(|function| scope.call(function, internals, &[error]))
                .and_then(|value| scope.to_rust_string(value));
            formatted.unwrap_or_else(|_| scope.describe_exception(error).report())
        }
        (None, None) => scope.describe_exception(error).report(),
    };
    write_stream(
        2,
        &format!("{text}\n\nNode.js {}\n", version::version_string()),
    );
}

/// Handles an exception that no script caught. Returns `Ok` when a listener of
/// `uncaughtException` took it, and the failure that ends the process
/// otherwise.
pub(crate) fn report_uncaught(
    scope: &mut dyn Scope,
    state: &Rc<HostState>,
    thrown: Thrown,
) -> JsResult<()> {
    let origin = state.origin.replace("uncaughtException");
    let error = match thrown {
        Thrown::Value(value) => value,
        Thrown::Error(spec) => scope.new_error(&spec)?,
        Thrown::Terminated(kind) => return Err(Thrown::Terminated(kind)),
    };
    let env = state.env()?;
    let Some(internals) = state.internals(scope) else {
        print_fatal(scope, state, error);
        return Err(env.request_exit(exit_code::UNCAUGHT_EXCEPTION));
    };
    let verdict = num_traits::AsPrimitive::<i64>::as_(
        scope
            .get_named(internals, "fatal")
            .and_then(|function| {
                let origin_value = scope.string(origin)?;
                scope.call(function, internals, &[error, origin_value])
            })
            .ok()
            .and_then(|value| scope.as_number(value))
            .unwrap_or(1.0),
    );
    if verdict == -1 {
        return Ok(());
    }
    if verdict == -4 {
        // A worker thread reported the error to its parent; the thread ends.
        return Err(env.request_exit(exit_code::UNCAUGHT_EXCEPTION));
    }
    if verdict == -2 {
        let failure = scope
            .get_named(internals, "listenerFailure")
            .and_then(|function| scope.call(function, internals, &[]));
        if let Ok(failure) = failure {
            print_fatal(scope, state, failure);
        }
        return Err(env.request_exit(exit_code::EXCEPTION_HANDLER_FAILURE));
    }
    print_fatal(scope, state, error);
    Err(env.request_exit(i32::try_from(verdict).unwrap_or(exit_code::UNCAUGHT_EXCEPTION)))
}

/// Converts the result of a run into a stop reason or success.
fn settle(scope: &mut dyn Scope, state: &Rc<HostState>, result: JsResult<()>) -> Result<(), Stop> {
    match result {
        Ok(()) => Ok(()),
        Err(thrown) => match report_uncaught(scope, state, thrown) {
            Ok(()) => Ok(()),
            Err(Thrown::Terminated(Termination::Exit)) => Err(Stop::Exit),
            Err(other) => Err(Stop::Fatal(scope.describe_thrown(&other).to_string())),
        },
    }
}

/// Installs the host object that the bootstrap scripts use.
fn install_host_object(scope: &mut dyn Scope, state: &Rc<HostState>) -> JsResult<Value> {
    let host = scope.new_object()?;
    scope.set_method(host, "write", 2, |scope, call| {
        let (fd_value, text_value) = (call.arg(scope, 0), call.arg(scope, 1));
        let fd = num_traits::AsPrimitive::<i32>::as_(scope.as_number(fd_value).unwrap_or(1.0));
        let text = scope.to_rust_string(text_value)?;
        write_stream(fd, &text);
        Ok(scope.undefined())
    })?;
    let tick = next_tick_function(scope)?;
    scope.set_named(host, "nextTick", tick)?;
    let ticks = state.clone();
    scope.set_method(host, "runTicks", 0, move |scope, _call| {
        drain(scope, &ticks)?;
        Ok(scope.undefined())
    })?;
    scope.set_method(host, "queueMicrotask", 1, |scope, call| {
        let callback = call.arg(scope, 0);
        let kept = scope.persist(callback, 1)?;
        let job = native_fn(move |scope, _call| {
            let function = scope.persistent_get(kept);
            scope.persistent_delete(kept);
            if let Some(function) = function {
                let receiver = scope.undefined();
                scope.call(function, receiver, &[])?;
            }
            Ok(scope.undefined())
        });
        scope.enqueue_microtask(job)?;
        Ok(scope.undefined())
    })?;
    let watch_state = state.clone();
    scope.set_method(host, "signalWatch", 1, move |scope, call| {
        let name_value = call.arg(scope, 0);
        let name = scope.to_rust_string(name_value)?;
        let Some(number) = signals::number_of(&name) else {
            return Ok(scope.undefined());
        };
        let notify = watch_state.clone();
        let callback: SignalCallback = Rc::new(move |scope: &mut dyn Scope, _signum: i32| {
            let Some(handle) = notify.host_object.get() else {
                return Ok(());
            };
            let Some(host) = scope.persistent_get(handle) else {
                return Ok(());
            };
            let function = scope.get_named(host, "onSignal")?;
            let name_value = scope.string(&name)?;
            scope.call(function, host, &[name_value])?;
            Ok(())
        });
        match watch_state.lp.signal_start(number, callback) {
            Ok(id) => {
                watch_state.lp.handle_unref(id);
                Ok(scope.number(id.raw() as f64))
            }
            Err(_) => Ok(scope.undefined()),
        }
    })?;
    let unwatch_state = state.clone();
    scope.set_method(host, "signalUnwatch", 1, move |scope, call| {
        let id_value = call.arg(scope, 0);
        if let Some(raw) = scope.as_number(id_value) {
            unwatch_state.lp.handle_close(
                HandleId::from_raw(num_traits::AsPrimitive::<u64>::as_(raw)),
                None,
            );
        }
        Ok(scope.undefined())
    })?;
    // `startLibrary()` starts the library of Node when it has not run yet and
    // returns its `require` of built-in modules.
    let library = state.clone();
    scope.set_method(host, "startLibrary", 0, move |scope, _call| {
        library.loaders.ensure_library(scope)?;
        match builtins::internal_loaders(scope) {
            Some((_, require)) => Ok(require),
            None => Err(Thrown::error("the library of Node is not available")),
        }
    })?;
    let table = scope.new_object()?;
    for (name, number) in signals::TABLE {
        scope.set_number(table, name, f64::from(*number))?;
    }
    scope.set_named(host, "signals", table)?;
    Ok(host)
}

/// Sets up the process with the configuration and runs the bootstrap.
fn setup(
    scope: &mut dyn Scope,
    state: &Rc<HostState>,
    config: ProcessConfig,
    role: ThreadRole,
) -> JsResult<()> {
    let flags = config.flags.clone();
    let env = Environment::new(config, state.lp.clone(), role).install(scope);
    state.env.set(env.clone()).ok();
    let runtime = state.runtime.clone();
    scope.store_host_data(
        MEMORY_PROBE_HOST_KEY,
        MemoryProbe(Rc::new(move || runtime.memory_usage())),
    );
    let host = install_host_object(scope, state)?;
    state.host_object.set(Some(scope.persist(host, 1)?));
    let binding_env = env.clone();
    let internal = scope.function_from("internalBinding", 1, move |scope, call| {
        let name_value = call.arg(scope, 0);
        let name = scope.to_rust_string(name_value)?;
        internal_binding(scope, &binding_env, &name)
    })?;
    let settings = scope.new_object()?;
    scope.set_string(settings, "version", &version::version_string())?;
    scope.set_string(settings, "arch", nurt_node_bindings::node_arch())?;
    scope.set_string(settings, "platform", nurt_node_bindings::node_platform())?;
    scope.set_string(settings, "releaseName", "node")?;
    let flag_object = scope.new_object()?;
    scope.set_bool(flag_object, "noWarnings", flags.no_warnings)?;
    scope.set_bool(flag_object, "noDeprecation", flags.no_deprecation)?;
    scope.set_named(settings, "flags", flag_object)?;
    let options = ScriptOptions::new("node:internal/bootstrap/nurt");
    let bootstrap = scope.eval_script(BOOTSTRAP_SOURCE, &options)?;
    let receiver = scope.undefined();
    let internals = scope.call(bootstrap, receiver, &[host, internal, settings])?;
    state.internals.set(Some(scope.persist(internals, 1)?));
    loaders::install(scope, &state.loaders)?;
    let starter = Rc::downgrade(state);
    state
        .loaders
        .set_library_starter(Rc::new(move |scope: &mut dyn Scope| {
            let Some(state) = starter.upgrade() else {
                return Err(Thrown::error("the host state was released"));
            };
            start_library(scope, &state)
        }));
    Ok(())
}

/// Starts the JavaScript library of Node on the context of the host: the
/// per-context scripts and `internal/bootstrap/realm` with the `process`
/// object of the host, then the hook `adoptLibrary` of the bootstrap script,
/// which connects the timers of the library to the event loop.
///
/// The loader calls this function once, before the first built-in module that
/// the bootstrap script does not provide, so that `node -e 1` does not pay for
/// the library.
fn start_library(scope: &mut dyn Scope, state: &HostState) -> JsResult<()> {
    let Some(internals) = state.internals(scope) else {
        return Err(Thrown::error("the bootstrap hooks are not installed"));
    };
    let binding = scope.get_named(internals, "libraryInternalBinding")?;
    let global = scope.global();
    let process = scope.get_named(global, "process")?;
    crate::bootstrap::run_host_realm(scope, process, binding)?;
    let Some((_, require)) = builtins::internal_loaders(scope) else {
        return Err(Thrown::error(
            "internal/bootstrap/realm did not set the loaders",
        ));
    };
    let adopt = scope.get_named(internals, "adoptLibrary")?;
    scope.call(adopt, internals, &[require])?;
    Ok(())
}

/// Returns the file URL of the path.
fn file_url(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/') {
        format!("file://{normalized}")
    } else {
        format!("file:///{normalized}")
    }
}

/// Creates the thrown error of a file that cannot be loaded.
fn load_failure(path: &str, error: &std::io::Error) -> Thrown {
    let message = if error.kind() == std::io::ErrorKind::NotFound {
        format!("Cannot find module '{path}'")
    } else {
        format!("Cannot read '{path}': {error}")
    };
    Thrown::Error(ErrorSpec::error(message).with_code("MODULE_NOT_FOUND"))
}

/// Evaluates the code under the name.
fn evaluate(
    scope: &mut dyn Scope,
    state: &Rc<HostState>,
    name: &str,
    text: &str,
    module: bool,
    print: bool,
    check: bool,
) -> JsResult<()> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let owned;
    let text = if let Some(rest) = text.strip_prefix("#!") {
        owned = format!("//{rest}");
        owned.as_str()
    } else {
        text
    };
    let options = ScriptOptions::new(name);
    if check {
        let kind = if module {
            CodeKind::Module
        } else {
            CodeKind::Script
        };
        return scope.check_syntax(text, kind, &options);
    }
    if module {
        let url = if name.starts_with('[') {
            state.loaders.eval_url(name)
        } else {
            file_url(name)
        };
        let promise = scope.eval_module(text, &url)?;
        state.main_promise.set(Some(scope.persist(promise, 1)?));
        return Ok(());
    }
    if name.starts_with('[') {
        state.loaders.prepare_eval(scope, name)?;
    }
    let value = scope.eval_script(text, &options)?;
    if print && let Some(internals) = state.internals(scope) {
        let function = scope.get_named(internals, "print")?;
        scope.call(function, internals, &[value])?;
    }
    Ok(())
}

/// Runs the `-r` modules and then the `--import` modules, in the order of
/// Node. An `--import` module that waits on the event loop is not supported
/// before the main script and is reported.
fn run_preloads(
    scope: &mut dyn Scope,
    state: &Rc<HostState>,
    options: &NodeOptions,
) -> JsResult<()> {
    for request in &options.require {
        state.loaders.preload(scope, request)?;
    }
    for specifier in &options.import {
        let promise = state.loaders.import_from_cwd(scope, specifier)?;
        drain(scope, state)?;
        match scope.promise_state(promise) {
            Some(PromiseState::Fulfilled) => {}
            Some(PromiseState::Rejected) => {
                scope.promise_mark_handled(promise)?;
                let reason = scope
                    .promise_result(promise)
                    .unwrap_or_else(|| scope.undefined());
                return Err(Thrown::Value(reason));
            }
            _ => {
                return Err(Thrown::error_with_code(
                    "ERR_IMPORT_PRELOAD_PENDING",
                    format!(
                        "The --import module '{specifier}' did not finish before the main script; waiting on the event loop is not supported there"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Runs the main script or module of the options.
fn run_main(scope: &mut dyn Scope, state: &Rc<HostState>, options: &NodeOptions) -> JsResult<()> {
    let module = options.input_type == InputType::Module;
    if !options.check {
        run_preloads(scope, state, options)?;
    }
    if let Some(code) = &options.eval {
        return evaluate(
            scope,
            state,
            "[eval]",
            code,
            module,
            options.print,
            options.check,
        );
    }
    if options.read_stdin || (options.script.is_none() && !std::io::stdin().is_terminal()) {
        let mut text = String::new();
        if let Err(error) = std::io::stdin().read_to_string(&mut text) {
            return Err(Thrown::error(format!(
                "cannot read the standard input: {error}"
            )));
        }
        return evaluate(scope, state, "[stdin]", &text, module, false, options.check);
    }
    let Some(script) = &options.script else {
        write_stream(
            2,
            "node: the interactive mode is not available in this build\n",
        );
        return Err(state.env()?.request_exit(exit_code::UNCAUGHT_EXCEPTION));
    };
    if !options.check {
        if let Some(promise) = state.loaders.run_main(scope, script)? {
            state.main_promise.set(Some(scope.persist(promise, 1)?));
        }
        return Ok(());
    }
    let absolute = std::path::absolute(script).unwrap_or_else(|_| std::path::PathBuf::from(script));
    let path = absolute.to_string_lossy().into_owned();
    let bytes = std::fs::read(&absolute).map_err(|error| load_failure(&path, &error))?;
    let text = String::from_utf8_lossy(&bytes);
    let is_module = path.ends_with(".mjs") || module;
    evaluate(scope, state, &path, &text, is_module, false, options.check)
}

/// `true` when the evaluation promise of the main ES module is still pending
/// after the event loop ran dry: an unsettled top-level await.
fn main_is_unsettled(scope: &mut dyn Scope, state: &HostState) -> bool {
    let Some(promise) = state
        .main_promise
        .get()
        .and_then(|handle| scope.persistent_get(handle))
    else {
        return false;
    };
    scope.promise_state(promise) == Some(PromiseState::Pending)
}

/// Calls the hook of the internals by name and returns its numeric result.
fn call_hook(scope: &mut dyn Scope, state: &HostState, name: &str) -> JsResult<Option<f64>> {
    let Some(internals) = state.internals(scope) else {
        return Ok(None);
    };
    let function = scope.get_named(internals, name)?;
    let value = scope.call(function, internals, &[])?;
    Ok(match scope.kind(value) {
        ValueKind::Number => scope.as_number(value),
        _ => None,
    })
}

/// Returns the exit code that the script requested.
fn exit_request_code(state: &HostState) -> i32 {
    state
        .env
        .get()
        .and_then(|env| env.exit_request())
        .unwrap_or(exit_code::UNCAUGHT_EXCEPTION)
}

/// Builds the configuration of the process from the options.
fn build_config(options: &NodeOptions, program: &str, engine: &EngineInfo) -> ProcessConfig {
    let exec_path = std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| program.to_owned());
    let mut argv = vec![exec_path.clone()];
    if let Some(script) = &options.script {
        let absolute =
            std::path::absolute(script).unwrap_or_else(|_| std::path::PathBuf::from(script));
        argv.push(absolute.to_string_lossy().into_owned());
    }
    argv.extend(options.script_args.iter().cloned());
    ProcessConfig {
        argv,
        exec_argv: options.exec_argv.clone(),
        exec_path,
        argv0: program.to_owned(),
        title: options.title.clone().unwrap_or_else(|| "node".to_owned()),
        version: version::version_string(),
        versions: version::process_versions(engine.name, engine.version),
        release_name: "node".to_owned(),
        flags: options.flags.clone(),
    }
}

/// Installs the hooks that run when the event loop becomes idle.
fn install_loop_hooks(state: &Rc<HostState>) {
    let drain_state = state.clone();
    state.lp.set_epilogue(Rc::new(move |scope: &mut dyn Scope| {
        drain(scope, &drain_state)
    }));
    let exception_state = state.clone();
    state
        .lp
        .set_exception_handler(Rc::new(move |scope: &mut dyn Scope, thrown: Thrown| {
            report_uncaught(scope, &exception_state, thrown)
        }));
    state.runtime.set_rejection_hook(Some(Box::new(
        |scope: &mut dyn Scope, event: &RejectionEvent| {
            if let Some(hooks) = TaskQueueHooks::from_scope(scope)
                && hooks.reject_callback(scope).is_some()
            {
                let kind = if event.handled {
                    PromiseRejectEvent::HandlerAddedAfterReject
                } else {
                    PromiseRejectEvent::RejectWithNoHandler
                };
                hooks
                    .report_rejection(scope, kind, event.promise, event.reason)
                    .ok();
                return;
            }
            TaskQueue::from_scope(scope).record_rejection(
                scope,
                event.promise,
                event.reason,
                event.handled,
            );
        },
    )));
}

/// Reports the reason of the stop and returns the exit code.
fn report_stop(stop: Stop, state: &HostState) -> i32 {
    match stop {
        Stop::Exit => exit_request_code(state),
        Stop::Fatal(message) => {
            write_stream(2, &format!("{message}\n"));
            exit_code::UNCAUGHT_EXCEPTION
        }
    }
}

/// Runs one start of the node personality with parsed options and returns the
/// exit code of the process.
pub(crate) fn execute(options: NodeOptions, program: &str) -> i32 {
    mark_process_start();
    nurt_napi::install();
    nurt_node_bindings::bindings::worker::set_entry(worker_host::run);
    for file in &options.env_files {
        if nurt_node_bindings::dotenv::apply_file(file).is_err() {
            write_stream(2, &format!("node: {file}: not found\n"));
            return exit_code::INVALID_ARGUMENT;
        }
    }
    if options
        .exec_argv
        .iter()
        .any(|argument| argument == "--experimental-transform-types")
    {
        write_stream(
            2,
            "node: --experimental-transform-types was removed; use --experimental-strip-types\n",
        );
        return exit_code::INVALID_ARGUMENT;
    }
    let runtime_options = RuntimeOptions::unlimited()
        .with_max_old_space_mib(options.flags.max_old_space_mib)
        .with_stack_size_kib(options.flags.stack_size_kib);
    let runtime = match Runtime::new(&runtime_options) {
        Ok(runtime) => Rc::new(runtime),
        Err(error) => {
            write_stream(2, &format!("node: {error}\n"));
            return exit_code::UNCAUGHT_EXCEPTION;
        }
    };
    let context: Context = match runtime.new_context() {
        Ok(context) => context,
        Err(error) => {
            write_stream(2, &format!("node: {error}\n"));
            return exit_code::UNCAUGHT_EXCEPTION;
        }
    };
    let pool_size = threadpool_size_from_env(std::env::var("UV_THREADPOOL_SIZE").ok().as_deref());
    let event_loop = match EventLoop::new(LoopConfig {
        threadpool_size: pool_size,
    }) {
        Ok(event_loop) => Rc::new(event_loop),
        Err(error) => {
            write_stream(2, &format!("node: cannot create the event loop: {error}\n"));
            return exit_code::UNCAUGHT_EXCEPTION;
        }
    };
    let state = Rc::new(HostState {
        runtime: runtime.clone(),
        lp: event_loop,
        env: OnceCell::new(),
        internals: Cell::new(None),
        host_object: Cell::new(None),
        origin: Cell::new("uncaughtException"),
        loaders: LoaderState::new(&options),
        main_promise: Cell::new(None),
        microtask_runner_wired: Cell::new(false),
        promise_hooks_active: Cell::new(false),
    });
    runtime.set_module_host(Some(state.loaders.module_host()));
    install_loop_hooks(&state);
    let config = build_config(&options, program, &runtime.info());
    let first = context.with(|scope| -> Result<(), Stop> {
        if let Err(thrown) = setup(scope, &state, config, ThreadRole::Main) {
            return Err(Stop::Fatal(scope.describe_thrown(&thrown).to_string()));
        }
        let main = run_main(scope, &state, &options);
        settle(scope, &state, main)?;
        let drained = drain(scope, &state);
        settle(scope, &state, drained)
    });
    match first {
        Ok(Ok(())) => {}
        Ok(Err(stop)) => return report_stop(stop, &state),
        Err(error) => {
            write_stream(2, &format!("node: {error}\n"));
            return exit_code::UNCAUGHT_EXCEPTION;
        }
    }
    if options.check {
        return exit_code::SUCCESS;
    }
    loop {
        match state.lp.run(&context, RunMode::Default) {
            Ok(RunOutcome::Exit) => return exit_request_code(&state),
            Ok(_) => {}
            Err(error) => {
                write_stream(2, &format!("node: {error}\n"));
                return exit_code::UNCAUGHT_EXCEPTION;
            }
        }
        let before = context.with(|scope| -> Result<(), Stop> {
            let hook = call_hook(scope, &state, "beforeExit").map(|_| ());
            settle(scope, &state, hook)?;
            let drained = drain(scope, &state);
            settle(scope, &state, drained)
        });
        match before {
            Ok(Ok(())) => {}
            Ok(Err(stop)) => return report_stop(stop, &state),
            Err(error) => {
                write_stream(2, &format!("node: {error}\n"));
                return exit_code::UNCAUGHT_EXCEPTION;
            }
        }
        if !state.lp.is_alive() {
            break;
        }
    }
    let ended = context.with(|scope| -> Result<i32, Stop> {
        let unsettled = main_is_unsettled(scope, &state);
        if unsettled {
            write_stream(2, "Warning: Detected unsettled top-level await\n");
        }
        match call_hook(scope, &state, "exit") {
            Ok(_) if unsettled => Ok(exit_code::UNSETTLED_TOP_LEVEL_AWAIT),
            Ok(code) => Ok(num_traits::AsPrimitive::<i32>::as_(code.unwrap_or(0.0))),
            Err(thrown) => {
                settle(scope, &state, Err(thrown))?;
                Ok(0)
            }
        }
    });
    match ended {
        Ok(Ok(code)) => code,
        Ok(Err(stop)) => report_stop(stop, &state),
        Err(error) => {
            write_stream(2, &format!("node: {error}\n"));
            exit_code::UNCAUGHT_EXCEPTION
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
