// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/process_methods.rs
// Responsibility:   The internalBinding('process_methods') binding: process information and control.
// Dependencies:     std, nurt_js, crate::environment, crate::errors, crate::uv, crate::sys, crate::dotenv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `process_methods` binding.
//!
//! Exports the functions that `lib/internal/process/per_thread.js` and
//! `lib/internal/bootstrap/node.js` call, in the shape of Node: `hrtime`,
//! `hrtimeBigInt` and `hrtimeBuffer`, `cwd`, `chdir`, `umask`, `memoryUsage`,
//! `rss`, `cpuUsage`, `resourceUsage`, `uptime`, `reallyExit`, `_kill`,
//! `abort`, `_rawDebug`, `availableMemory`, `constrainedMemory`,
//! `loadEnvFile`, `patchProcessObject`; and `createEnv`, which builds the
//! object behind `process.env`.

use std::ffi::OsString;
use std::io::Write;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use nurt_js::{
    CallInfo, ErrorKind, JsResult, MemoryUsage, Persistent, PropertyAttributes, PropertyDescriptor, PropertyKey,
    Scope, ScopeExt, Thrown, TypedArrayKind, Value, ValueKind,
};

use crate::environment::Environment;
use crate::errors::{self, codes};
use crate::event_loop::hrtime_ns;
use crate::uv::UvException;
use crate::{dotenv, sys};

/// Key of the host data that holds the [`MemoryProbe`] of a runtime.
pub const MEMORY_PROBE_HOST_KEY: &str = "nurt.node.memory_probe";

/// Source of the heap figures of `process.memoryUsage()`. The host stores one
/// in the host data of the runtime under [`MEMORY_PROBE_HOST_KEY`].
pub struct MemoryProbe(pub Rc<dyn Fn() -> MemoryUsage>);

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Marks the start of the process for `process.uptime()`; the first call
/// counts.
pub fn mark_process_start() {
    let _ = PROCESS_START.get_or_init(Instant::now);
}

/// Seconds since [`mark_process_start`] was first called.
pub fn process_uptime_seconds() -> f64 {
    PROCESS_START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

struct ProcessState {
    hrtime: Persistent,
}

const STATE_KEY: &str = "nurt.node.process_methods";

/// Fills the exports object of the `process_methods` binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    mark_process_start();
    let buffer = scope.new_array_buffer(12)?;
    let view = scope.new_typed_array(TypedArrayKind::Uint32, buffer, 0, 3)?;
    let hrtime = scope.persist(view, 1)?;
    scope.store_host_data(STATE_KEY, ProcessState { hrtime });
    scope.set_named(exports, "hrtimeBuffer", view)?;
    scope.set_method(exports, "hrtime", 0, hrtime_fn)?;
    scope.set_method(exports, "hrtimeBigInt", 0, hrtime_bigint)?;
    scope.set_method(exports, "cwd", 0, cwd)?;
    scope.set_method(exports, "chdir", 1, chdir)?;
    scope.set_method(exports, "umask", 1, umask)?;
    scope.set_method(exports, "memoryUsage", 1, memory_usage)?;
    scope.set_method(exports, "rss", 0, rss)?;
    scope.set_method(exports, "cpuUsage", 1, cpu_usage)?;
    scope.set_method(exports, "resourceUsage", 1, resource_usage)?;
    scope.set_method(exports, "uptime", 0, uptime)?;
    scope.set_method(exports, "reallyExit", 1, really_exit)?;
    scope.set_method(exports, "_kill", 2, kill)?;
    scope.set_method(exports, "abort", 0, abort)?;
    scope.set_method(exports, "_rawDebug", 1, raw_debug)?;
    scope.set_method(exports, "availableMemory", 0, available_memory)?;
    scope.set_method(exports, "constrainedMemory", 0, constrained_memory)?;
    scope.set_method(exports, "loadEnvFile", 1, load_env_file)?;
    scope.set_method(exports, "patchProcessObject", 1, patch_process_object)?;
    scope.set_method(exports, "createEnv", 0, create_env)?;
    scope.set_method(exports, "dlopen", 3, dlopen)?;
    Ok(())
}

/// `process.dlopen(module, filename, flags)`: loads a native add-on through the
/// loader that the host registered.
fn dlopen(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let module = call.arg(scope, 0);
    let filename = call.arg(scope, 1);
    let filename = scope.to_rust_string(filename)?;
    let flags = num_traits::AsPrimitive::<i32>::as_(call.get(2).and_then(|value| scope.as_number(value)).unwrap_or(0.0));
    let Some(loader) = crate::addons::addon_loader() else {
        return Err(errors::node_error(
            nurt_js::ErrorKind::Error,
            "ERR_DLOPEN_FAILED",
            format!("Cannot load the native addon {filename}: addons are not supported by this build"),
        ));
    };
    loader(scope, module, &filename, flags)?;
    Ok(scope.undefined())
}

/// Returns the process state stored in the host data.
fn state(scope: &mut dyn Scope) -> JsResult<Rc<ProcessState>> {
    scope
        .host_data_as::<ProcessState>(STATE_KEY)
        .ok_or_else(|| errors::invalid_state("the process_methods binding is not registered"))
}

/// Writes the given numbers into the target typed array.
fn write_f64s(scope: &mut dyn Scope, target: Value, values: &[f64]) -> JsResult<()> {
    let mut written = false;
    let wrote = scope.with_bytes(target, &mut |bytes| {
        for (slot, value) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(values) {
            slot.copy_from_slice(&value.to_ne_bytes());
        }
        written = true;
    });
    if wrote && written { Ok(()) } else { Err(errors::invalid_arg_type(scope, "array", &["Float64Array"], target)) }
}

/// Returns the high-resolution time as seconds and nanoseconds.
fn hrtime_fn(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let ns = hrtime_ns();
    let seconds = ns / 1_000_000_000;
    let nanos = (ns % 1_000_000_000) as u32;
    let words = [(seconds >> 32) as u32, num_traits::AsPrimitive::<u32>::as_(seconds), nanos];
    let handle = state(scope)?.hrtime;
    let view = scope
        .persistent_get(handle)
        .ok_or_else(|| errors::invalid_state("the hrtime buffer was released"))?;
    scope.with_bytes(view, &mut |bytes| {
        for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            slot.copy_from_slice(&word.to_ne_bytes());
        }
    });
    Ok(scope.undefined())
}

/// Returns the high-resolution time in nanoseconds as a big integer.
fn hrtime_bigint(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let ns = hrtime_ns();
    let handle = state(scope)?.hrtime;
    let view = scope
        .persistent_get(handle)
        .ok_or_else(|| errors::invalid_state("the hrtime buffer was released"))?;
    scope.with_bytes(view, &mut |bytes| {
        if let Some(head) = bytes.first_chunk_mut::<8>() {
            *head = ns.to_ne_bytes();
        }
    });
    Ok(scope.undefined())
}

/// Returns the current working directory of the process.
fn cwd(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    match std::env::current_dir() {
        Ok(path) => scope.string(&path.to_string_lossy()),
        Err(error) => Err(UvException::from_io(&error, "uv_cwd").into_thrown()),
    }
}

/// Changes the current working directory to the path given as the first argument.
fn chdir(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let argument = call.arg(scope, 0);
    let Some(directory) = scope.as_string(argument) else {
        return Err(errors::invalid_arg_type(scope, "directory", &["string"], argument));
    };
    if !crate::environment::Environment::from_scope(scope)?.role().is_main() {
        return Err(errors::node_error(
            ErrorKind::Error,
            codes::ERR_WORKER_UNSUPPORTED_OPERATION,
            "process.chdir() is not supported in workers",
        ));
    }
    match std::env::set_current_dir(&directory) {
        Ok(()) => Ok(scope.undefined()),
        Err(error) => {
            let here = std::env::current_dir().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
            Err(UvException::from_io(&error, "chdir").with_path(here).with_dest(directory).into_thrown())
        }
    }
}

/// Returns the current file creation mask and sets a new one when the argument is given.
fn umask(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let argument = call.arg(scope, 0);
    let requested = match scope.kind(argument) {
        ValueKind::Undefined => None,
        ValueKind::Number => {
            let number = scope.as_number(argument).unwrap_or(f64::NAN);
            if !(0.0..=4_294_967_295.0).contains(&number) || number.fract() != 0.0 {
                return Err(errors::out_of_range("mask", ">= 0 && <= 4294967295", &format!("{number}")));
            }
            Some(num_traits::AsPrimitive::<u32>::as_(number))
        }
        _ => return Err(errors::invalid_arg_type(scope, "mask", &["number"], argument)),
    };
    let old = sys::umask(requested);
    Ok(scope.number(f64::from(old)))
}

/// Fills the target array with the memory usage of the process.
fn memory_usage(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let heap = scope
        .host_data_as::<MemoryProbe>(MEMORY_PROBE_HOST_KEY)
        .map(|probe| (probe.0)().allocated_bytes as f64)
        .unwrap_or(0.0);
    let rss = sys::rss_bytes() as f64;
    write_f64s(scope, target, &[rss, heap, heap, 0.0, 0.0])?;
    Ok(scope.undefined())
}

/// Returns the resident set size of the process in bytes.
fn rss(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(sys::rss_bytes() as f64))
}

/// Fills the target array with the processor usage of the process.
fn cpu_usage(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let usage = sys::resource_usage();
    write_f64s(scope, target, &[usage[0], usage[1]])?;
    Ok(scope.undefined())
}

/// Fills the target array with the resource usage of the process.
fn resource_usage(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    write_f64s(scope, target, &sys::resource_usage())?;
    Ok(scope.undefined())
}

/// Returns the process uptime in seconds.
fn uptime(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(process_uptime_seconds()))
}

/// Converts the given value into an exit code.
fn exit_code_of(scope: &mut dyn Scope, value: Value) -> i32 {
    match scope.kind(value) {
        ValueKind::Number => scope.as_number(value).map(|number| num_traits::AsPrimitive::<i32>::as_(num_traits::AsPrimitive::<i64>::as_(number))).unwrap_or(0),
        _ => 0,
    }
}

/// Terminates the process with the exit code given as the first argument.
fn really_exit(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let argument = call.arg(scope, 0);
    let code = exit_code_of(scope, argument);
    let environment = Environment::from_scope(scope)?;
    environment.exit_info().set_exiting(true);
    if environment.role().is_main() {
        std::io::stdout().flush().ok();
        std::io::stderr().flush().ok();
        std::process::exit(code);
    }
    Err(environment.request_exit(code))
}

/// Sends the signal given as the second argument to the process given as the first argument.
fn kill(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let (pid_value, signal_value) = (call.arg(scope, 0), call.arg(scope, 1));
    let (Some(pid), Some(signal)) = (scope.as_number(pid_value), scope.as_number(signal_value)) else {
        return Err(errors::invalid_arg_type(scope, "pid", &["number"], pid_value));
    };
    let code = sys::kill(num_traits::AsPrimitive::<i32>::as_(pid), num_traits::AsPrimitive::<i32>::as_(signal));
    Ok(scope.number(f64::from(code)))
}

/// Aborts the process immediately.
fn abort(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    std::process::abort()
}

/// Writes the text given as the first argument to the standard error stream.
fn raw_debug(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let argument = call.arg(scope, 0);
    let text = scope.to_rust_string(argument)?;
    let mut stderr = std::io::stderr();
    writeln!(stderr, "{text}").ok();
    Ok(scope.undefined())
}

/// Returns the amount of available memory in bytes.
fn available_memory(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(sys::available_memory() as f64))
}

/// Returns the memory limit imposed on the process.
fn constrained_memory(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.number(0.0))
}

/// Loads environment variables from the file given as the first argument.
fn load_env_file(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let argument = call.arg(scope, 0);
    let path = match scope.kind(argument) {
        ValueKind::Undefined => ".env".to_owned(),
        ValueKind::String => scope.as_string(argument).unwrap_or_default(),
        _ => return Err(errors::invalid_arg_type(scope, "path", &["string"], argument)),
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => return Err(UvException::from_io(&error, "open").with_path(path).into_thrown()),
    };
    for (key, value) in dotenv::parse(&text) {
        if key.is_empty() || key.contains(['=', '\0']) || value.contains('\0') {
            continue;
        }
        if std::env::var_os(&key).is_none() {
            sys::set_env(key.as_ref(), value.as_ref());
        }
    }
    Ok(scope.undefined())
}

/// Patches the process object with the values of the running process.
fn patch_process_object(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let process = call.arg(scope, 0);
    let environment = Environment::from_scope(scope)?;
    let config = environment.config();
    let argv = string_array(scope, &config.argv)?;
    scope.set_named(process, "argv", argv)?;
    let exec_argv = string_array(scope, &config.exec_argv)?;
    scope.set_named(process, "execArgv", exec_argv)?;
    scope.set_string(process, "execPath", &config.exec_path)?;
    scope.set_string(process, "argv0", &config.argv0)?;
    scope.set_string(process, "title", &environment.title())?;
    scope.set_number(process, "pid", f64::from(std::process::id()))?;
    scope.set_number(process, "ppid", f64::from(sys::parent_pid()))?;
    scope.set_number(process, "debugPort", 9229.0)?;
    let versions = scope.new_object()?;
    for (name, version) in &config.versions {
        let text = scope.string(version)?;
        let descriptor = PropertyDescriptor::data(text, PropertyAttributes::new(false, true, false));
        scope.define_property(versions, PropertyKey::Name(name), &descriptor)?;
    }
    scope.set_named(process, "versions", versions)?;
    Ok(scope.undefined())
}

/// Converts the given strings into an array value.
fn string_array(scope: &mut dyn Scope, items: &[String]) -> JsResult<Value> {
    let mut values = Vec::with_capacity(items.len());
    for item in items {
        values.push(scope.string(item)?);
    }
    scope.new_array_from(&values)
}

/// Converts the given value into an environment variable name.
fn env_key(scope: &mut dyn Scope, value: Value) -> Option<OsString> {
    scope.as_string(value).map(OsString::from)
}

/// Returns the value of the environment variable with the given name.
fn env_get(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let (target, key_value) = (call.arg(scope, 0), call.arg(scope, 1));
    if let Some(key) = env_key(scope, key_value)
        && let Some(value) = std::env::var_os(&key) {
            return scope.string(&value.to_string_lossy());
        }
    let global = scope.global();
    let reflect = scope.get_named(global, "Reflect")?;
    let getter = scope.get_named(reflect, "get")?;
    scope.call(getter, reflect, &[target, key_value])
}

/// Sets the environment variable with the given name to the given value.
fn env_set(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let (key_value, value) = (call.arg(scope, 1), call.arg(scope, 2));
    let Some(key) = env_key(scope, key_value) else {
        return Err(errors::invalid_arg_type(scope, "key", &["string"], key_value));
    };
    if scope.kind(value) == ValueKind::Symbol {
        return Err(Thrown::type_error("Cannot convert a Symbol value to a string"));
    }
    let text = scope.to_rust_string(value)?;
    let invalid = key.is_empty() || key.to_string_lossy().contains(['=', '\0']) || text.contains('\0');
    if invalid {
        return Err(errors::invalid_arg_value("key", Some("is not a valid environment variable name"), &key.to_string_lossy()));
    }
    sys::set_env(&key, text.as_ref());
    Ok(scope.boolean(true))
}

/// Returns whether the environment variable with the given name exists.
fn env_has(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let key_value = call.arg(scope, 1);
    let present = env_key(scope, key_value).is_some_and(|key| std::env::var_os(key).is_some());
    Ok(scope.boolean(present))
}

/// Deletes the environment variable with the given name.
fn env_delete(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let key_value = call.arg(scope, 1);
    if let Some(key) = env_key(scope, key_value)
        && !key.is_empty() && !key.to_string_lossy().contains(['=', '\0']) {
            sys::remove_env(&key);
        }
    Ok(scope.boolean(true))
}

/// Returns the names of all environment variables.
fn env_keys(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let mut values = Vec::new();
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy();
        if name.is_empty() || name.starts_with('=') {
            continue;
        }
        values.push(scope.string(&name)?);
    }
    scope.new_array_from(&values)
}

/// Returns the property descriptor of the environment variable with the given name.
fn env_descriptor(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let key_value = call.arg(scope, 1);
    let Some(key) = env_key(scope, key_value) else {
        return Ok(scope.undefined());
    };
    let Some(value) = std::env::var_os(&key) else {
        return Ok(scope.undefined());
    };
    let descriptor = scope.new_object()?;
    let text = scope.string(&value.to_string_lossy())?;
    scope.set_named(descriptor, "value", text)?;
    scope.set_bool(descriptor, "writable", true)?;
    scope.set_bool(descriptor, "enumerable", true)?;
    scope.set_bool(descriptor, "configurable", true)?;
    Ok(descriptor)
}

/// Defines an environment variable from the given property descriptor.
fn env_define(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let descriptor = call.arg(scope, 2);
    let value = scope.get_named(descriptor, "value")?;
    let key_value = call.arg(scope, 1);
    let target = call.arg(scope, 0);
    let forwarded = CallInfo { callee: call.callee, this: call.this, args: &[target, key_value, value], new_target: None };
    env_set(scope, &forwarded)
}

/// Creates the object that exposes the environment variables.
fn create_env(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let handler = scope.new_object()?;
    scope.set_method(handler, "get", 3, env_get)?;
    scope.set_method(handler, "set", 4, env_set)?;
    scope.set_method(handler, "has", 2, env_has)?;
    scope.set_method(handler, "deleteProperty", 2, env_delete)?;
    scope.set_method(handler, "ownKeys", 1, env_keys)?;
    scope.set_method(handler, "getOwnPropertyDescriptor", 2, env_descriptor)?;
    scope.set_method(handler, "defineProperty", 3, env_define)?;
    let target = scope.new_object()?;
    let global = scope.global();
    let proxy = scope.get_named(global, "Proxy")?;
    scope.construct(proxy, &[target, handler])
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
