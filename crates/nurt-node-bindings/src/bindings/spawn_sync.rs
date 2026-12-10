// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/spawn_sync.rs
// Responsibility:   The internalBinding('spawn_sync') binding: spawnSync, execSync and execFileSync.
// Dependencies:     nurt_js, crate::bindings::process_wrap, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `spawn_sync` binding.
//!
//! `spawn(options)` runs `options.file` with `options.args` and waits for it.
//! `options.stdio` holds the entries of `process_wrap`; a `pipe` entry 0 gets
//! `input` written to the child, the `pipe` entries 1 and 2 are collected.
//! `timeout` (milliseconds) and `maxBuffer` (bytes) end the child with
//! `killSignal`. The result is `{ pid, status, signal, output, error }`:
//! `output` is `[null, stdout, stderr]` with `Buffer`s for the collected
//! entries, `error` a negative error code (`ETIMEDOUT`, `ENOBUFS`, or the
//! failure to start).

use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nurt_js::{CallInfo, JsResult, PropertyKey, Scope, ScopeExt, Value, ValueKind};

use crate::bindings::process_wrap::{StdioEntry, build_command, exit_parts, stdio_entries};
use crate::environment::Environment;
use crate::uv;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "spawn", 1, spawn)
}

/// Returns the property with the given name of the object.
fn field(scope: &mut dyn Scope, object: Value, name: &str) -> JsResult<Value> {
    scope.get(object, PropertyKey::Name(name))
}

/// Returns the numeric property with the given name of the object when present.
fn number_field(scope: &mut dyn Scope, object: Value, name: &str) -> JsResult<Option<f64>> {
    let value = field(scope, object, name)?;
    Ok(match scope.kind(value) {
        ValueKind::Number => Some(scope.to_number(value)?),
        _ => None,
    })
}

/// Converts the given array value into a vector of strings.
fn strings(scope: &mut dyn Scope, array: Value) -> JsResult<Vec<String>> {
    if !scope.is_array(array) {
        return Ok(Vec::new());
    }
    let count = scope.array_length(array)?;
    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count {
        let item = scope.get(array, PropertyKey::Index(index))?;
        out.push(scope.to_rust_string(item)?);
    }
    Ok(out)
}

/// Reads a pipe of the child to the end on a thread, counting the bytes into
/// `total` and stopping at `limit`.
fn collect<R: Read + Send + 'static>(
    mut reader: R,
    total: Arc<AtomicUsize>,
    limit: Option<usize>,
    exceeded: Arc<AtomicBool>,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut chunk = [0_u8; 64 * 1024];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    out.extend_from_slice(chunk.get(..count).unwrap_or_default());
                    let sum = total.fetch_add(count, Ordering::Relaxed) + count;
                    if limit.is_some_and(|limit| sum > limit) {
                        exceeded.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        out
    })
}

/// Runs the child process described by the options synchronously and returns its result.
#[allow(clippy::cognitive_complexity, reason = "the options of spawnSync are read in the order of Node.js")]
fn spawn(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let options = call.arg(scope, 0);
    let file = field(scope, options, "file")?;
    let file = scope.to_rust_string(file)?;
    let args = field(scope, options, "args")?;
    let args = strings(scope, args)?;
    let cwd = field(scope, options, "cwd")?;
    let cwd = match scope.kind(cwd) {
        ValueKind::String => Some(scope.to_rust_string(cwd)?),
        _ => None,
    };
    let env = field(scope, options, "envPairs")?;
    let env_pairs = if scope.is_array(env) { Some(strings(scope, env)?) } else { None };
    let stdio = field(scope, options, "stdio")?;
    let entries = stdio_entries(scope, stdio)?;
    let mut input: Option<Vec<u8>> = None;
    if scope.is_array(stdio) {
        let first = scope.get(stdio, PropertyKey::Index(0))?;
        if matches!(scope.kind(first), ValueKind::Object) {
            let value = field(scope, first, "input")?;
            let mut bytes = Vec::new();
            if scope.with_bytes(value, &mut |data: &mut [u8]| bytes.extend_from_slice(data)) {
                input = Some(bytes);
            }
        }
    }
    let timeout = number_field(scope, options, "timeout")?.filter(|ms| *ms > 0.0);
    let max_buffer = number_field(scope, options, "maxBuffer")?
        .filter(|bytes| bytes.is_finite() && *bytes > 0.0)
        .map(num_traits::AsPrimitive::<usize>::as_);
    let kill_signal = num_traits::AsPrimitive::<i32>::as_(number_field(scope, options, "killSignal")?.unwrap_or(15.0));
    let mut flags = 0_u32;
    let hide = field(scope, options, "windowsHide")?;
    if scope.to_boolean(hide) {
        flags |= 2;
    }
    let verbatim = field(scope, options, "windowsVerbatimArguments")?;
    if scope.to_boolean(verbatim) {
        flags |= 4;
    }
    let result = scope.new_object()?;
    let mut command = build_command(scope, &file, &args, cwd, env_pairs, &entries, flags, true)?;
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            scope.set_number(result, "error", f64::from(uv::from_io_error(&error)))?;
            scope.set_number(result, "status", 0.0)?;
            let null = scope.null();
            scope.set_named(result, "signal", null)?;
            scope.set_named(result, "output", null)?;
            scope.set_number(result, "pid", 0.0)?;
            return Ok(result);
        }
    };
    let pid = child.id();
    if let Some(mut stdin) = child.stdin.take() {
        let data = input.unwrap_or_default();
        std::thread::spawn(move || {
            stdin.write_all(&data).ok();
        });
    }
    let total = Arc::new(AtomicUsize::new(0));
    let exceeded = Arc::new(AtomicBool::new(false));
    let out_reader = child.stdout.take().map(|pipe| collect(pipe, total.clone(), max_buffer, exceeded.clone()));
    let err_reader = child.stderr.take().map(|pipe| collect(pipe, total.clone(), max_buffer, exceeded.clone()));
    let started = Instant::now();
    let mut error_code: Option<i32> = None;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(error) => {
                error_code = Some(uv::from_io_error(&error));
                break None;
            }
        }
        let timed_out = timeout.is_some_and(|ms| started.elapsed() >= Duration::from_secs_f64(ms / 1000.0));
        if timed_out || exceeded.load(Ordering::Relaxed) {
            error_code = Some(
                uv::code_of_name(if timed_out { "ETIMEDOUT" } else { "ENOBUFS" }).unwrap_or(uv::UV_UNKNOWN),
            );
            let _ = crate::sys::kill(num_traits::AsPrimitive::<i32>::as_(pid), kill_signal);
            break child.wait().ok();
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let stdout = out_reader.and_then(|reader| reader.join().ok());
    let stderr = err_reader.and_then(|reader| reader.join().ok());
    scope.set_number(result, "pid", f64::from(pid))?;
    let (code, signal) = status.map_or((0, None), exit_parts);
    scope.set_number(result, "status", f64::from(code))?;
    let signal = match signal {
        Some(name) => scope.string(&name)?,
        None => scope.null(),
    };
    scope.set_named(result, "signal", signal)?;
    let mut output = vec![scope.null()];
    for (index, collected) in [(1_usize, stdout), (2, stderr)] {
        let wanted = matches!(entries.get(index), Some(StdioEntry::Pipe(_)));
        output.push(match collected {
            Some(bytes) if wanted => crate::bindings::fs::codec::make_buffer(scope, bytes)?,
            _ => scope.null(),
        });
    }
    let output = scope.new_array_from(&output)?;
    scope.set_named(result, "output", output)?;
    if let Some(code) = error_code {
        scope.set_number(result, "error", f64::from(code))?;
    }
    Ok(result)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
