// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/util.rs
// Responsibility:   The internalBinding('util') binding: object inspection helpers, lazy properties, handle type guessing and call sites.
// Dependencies:     nurt_js, libc, crate::bindings::builtins, crate::dotenv, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `util` binding.
//!
//! The functions of `src/node_util.cc` that `lib/util.js`,
//! `lib/internal/util.js` and `lib/internal/util/inspect.js` read:
//!
//! * constants: `kPending`, `kFulfilled`, `kRejected`, the property filters
//!   (`ALL_PROPERTIES`, `ONLY_WRITABLE`, `ONLY_ENUMERABLE`, `ONLY_CONFIGURABLE`,
//!   `SKIP_STRINGS`, `SKIP_SYMBOLS`), the exit fields and the transfer modes;
//!   `privateSymbols` is the table of [`builtins`];
//! * inspection: `getPromiseDetails`, `getProxyDetails`, `previewEntries`,
//!   `getOwnNonIndexProperties`, `getConstructorName`, `getExternalValue`,
//!   `markPromiseAsHandled`. The engine does not expose the target and handler
//!   of a proxy or the pending entries of a map or set iterator:
//!   `getProxyDetails` answers `undefined` and `previewEntries` of an iterator
//!   answers an empty list, so `util.inspect` shows such values through their
//!   public interface;
//! * `defineLazyProperties(target, id, keys, enumerable)`: accessors that load
//!   `require(id)[key]` on the first access and replace themselves by a data
//!   property;
//! * `guessHandleType(fd)`: the index of the kind of the descriptor in the
//!   list `['TCP', 'TTY', 'UDP', 'FILE', 'PIPE', 'UNKNOWN']` of
//!   `lib/internal/util.js`, as `GuessHandleType` of Node returns it; an
//!   invalid descriptor is `UNKNOWN` (5), as `uv_guess_handle` reports it;
//! * `getCallSites(frames)`, `getCallerLocation()` and `isInsideNodeModules()`,
//!   read from the stack text of an error that the engine creates;
//! * `parseEnv(text)` (the dotenv parser of [`crate::dotenv`]), `sleep(ms)`,
//!   `isConstructor(fn)`, `constructSharedArrayBuffer(length)`,
//!   `getSharedArrayBufferGrowable(buffer)`, `isArrayBufferDetached(buffer)` and
//!   the class `WeakReference`;
//! * `shouldAbortOnUncaughtToggle`: a one-element `Uint32Array`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nurt_js::{
    CallInfo, ClassSpec, ErrorSpec, JsResult, KeyFilter, MemberSpec, ObjectClass, Persistent,
    PromiseState, PropertyAttributes, PropertyDescriptor, PropertyKey, Scope, ScopeExt,
    TypedArrayKind, Value, ValueKind, native_fn,
};

use crate::bindings::builtins;
use crate::dotenv;
use crate::environment::Environment;
use crate::errors;

const FILTER_ONLY_WRITABLE: u32 = 1;
const FILTER_ONLY_ENUMERABLE: u32 = 2;
const FILTER_ONLY_CONFIGURABLE: u32 = 4;
const FILTER_SKIP_STRINGS: u32 = 8;
const FILTER_SKIP_SYMBOLS: u32 = 16;

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = scope.new_object()?;
    for (name, value) in [
        ("kPending", 0),
        ("kFulfilled", 1),
        ("kRejected", 2),
        ("kExiting", 0),
        ("kExitCode", 1),
        ("kHasExitCode", 2),
        ("ALL_PROPERTIES", 0),
        ("ONLY_WRITABLE", FILTER_ONLY_WRITABLE),
        ("ONLY_ENUMERABLE", FILTER_ONLY_ENUMERABLE),
        ("ONLY_CONFIGURABLE", FILTER_ONLY_CONFIGURABLE),
        ("SKIP_STRINGS", FILTER_SKIP_STRINGS),
        ("SKIP_SYMBOLS", FILTER_SKIP_SYMBOLS),
        ("kDisallowCloneAndTransfer", 0),
        ("kTransferable", 1),
        ("kCloneable", 2),
    ] {
        scope.set_number(constants, name, f64::from(value))?;
    }
    scope.set_named(exports, "constants", constants)?;
    let private_symbols = builtins::private_symbols(scope)?;
    scope.set_named(exports, "privateSymbols", private_symbols)?;
    let buffer = scope.new_array_buffer(4)?;
    let toggle = scope.new_typed_array(TypedArrayKind::Uint32, buffer, 0, 1)?;
    scope.set_named(exports, "shouldAbortOnUncaughtToggle", toggle)?;

    scope.set_method(exports, "getPromiseDetails", 1, get_promise_details)?;
    scope.set_method(exports, "getProxyDetails", 2, get_proxy_details)?;
    scope.set_method(exports, "previewEntries", 2, preview_entries)?;
    scope.set_method(
        exports,
        "getOwnNonIndexProperties",
        2,
        get_own_non_index_properties,
    )?;
    scope.set_method(exports, "getConstructorName", 1, get_constructor_name)?;
    scope.set_method(exports, "getExternalValue", 1, get_external_value)?;
    scope.set_method(exports, "markPromiseAsHandled", 1, mark_promise_as_handled)?;
    scope.set_method(exports, "defineLazyProperties", 4, define_lazy_properties)?;
    scope.set_method(exports, "guessHandleType", 1, guess_handle_type)?;
    scope.set_method(exports, "getCallSites", 1, get_call_sites)?;
    scope.set_method(exports, "getCallerLocation", 0, get_caller_location)?;
    scope.set_method(exports, "isInsideNodeModules", 2, is_inside_node_modules)?;
    scope.set_method(exports, "parseEnv", 1, parse_env)?;
    scope.set_method(exports, "sleep", 1, sleep)?;
    scope.set_method(exports, "isConstructor", 1, is_constructor)?;
    scope.set_method(
        exports,
        "constructSharedArrayBuffer",
        1,
        construct_shared_array_buffer,
    )?;
    scope.set_method(
        exports,
        "getSharedArrayBufferGrowable",
        1,
        shared_array_buffer_growable,
    )?;
    scope.set_method(
        exports,
        "isArrayBufferDetached",
        1,
        is_array_buffer_detached,
    )?;
    define_weak_reference(scope, exports)?;
    Ok(())
}

/// Returns the state and the result of the promise given as the first argument.
fn get_promise_details(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let promise = call.arg(scope, 0);
    let Some(state) = scope.promise_state(promise) else {
        return Ok(scope.undefined());
    };
    match state {
        PromiseState::Pending => {
            let pending = scope.number(0.0);
            scope.new_array_from(&[pending])
        }
        PromiseState::Fulfilled | PromiseState::Rejected => {
            let code = if state == PromiseState::Fulfilled {
                1.0
            } else {
                2.0
            };
            let code = scope.number(code);
            let result = match scope.promise_result(promise) {
                Some(result) => result,
                None => scope.undefined(),
            };
            scope.new_array_from(&[code, result])
        }
    }
}

/// Returns undefined because proxy details are not available.
fn get_proxy_details(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Marks the promise given as the first argument as handled.
fn mark_promise_as_handled(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let promise = call.arg(scope, 0);
    scope.promise_mark_handled(promise)?;
    Ok(scope.undefined())
}

/// Returns the preview entries of the collection given as the first argument.
fn preview_entries(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let object = call.arg(scope, 0);
    let wants_pair = call.len() > 1;
    let class = scope.object_class(object);
    let (entries, key_value) = match class {
        Some(ObjectClass::Map) => (flatten_pairs(scope, object)?, true),
        Some(ObjectClass::Set) => (list_values(scope, object)?, false),
        Some(ObjectClass::MapIterator) => (Vec::new(), true),
        Some(ObjectClass::SetIterator) => (Vec::new(), false),
        Some(ObjectClass::WeakMap) => (Vec::new(), true),
        Some(ObjectClass::WeakSet) => (Vec::new(), false),
        _ => return Ok(scope.undefined()),
    };
    let list = scope.new_array_from(&entries)?;
    if !wants_pair {
        return Ok(list);
    }
    let flag = scope.boolean(key_value);
    scope.new_array_from(&[list, flag])
}

/// `Array.from(iterable)` as a vector of values.
fn list_values(scope: &mut dyn Scope, iterable: Value) -> JsResult<Vec<Value>> {
    let global = scope.global();
    let array = scope.get_named(global, "Array")?;
    let from = scope.get_named(array, "from")?;
    let list = scope.call(from, array, &[iterable])?;
    let length = scope.array_length(list)?;
    let mut values = Vec::with_capacity(length as usize);
    for index in 0..length {
        values.push(scope.get(list, PropertyKey::Index(index))?);
    }
    Ok(values)
}

/// Flattens the entries of the map into a vector of keys and values.
fn flatten_pairs(scope: &mut dyn Scope, map: Value) -> JsResult<Vec<Value>> {
    let pairs = list_values(scope, map)?;
    let mut flat = Vec::with_capacity(pairs.len() * 2);
    for pair in pairs {
        flat.push(scope.get(pair, PropertyKey::Index(0))?);
        flat.push(scope.get(pair, PropertyKey::Index(1))?);
    }
    Ok(flat)
}

/// `true` for a key text that is a canonical array index.
fn is_array_index(text: &str) -> bool {
    if text.is_empty() || (text.len() > 1 && text.starts_with('0')) {
        return false;
    }
    text.parse::<u32>().is_ok_and(|number| number != u32::MAX)
        && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Returns the own properties of the object given as the first argument that are not indices.
fn get_own_non_index_properties(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let object = call.arg(scope, 0);
    let filter = call.arg(scope, 1);
    let bits = num_traits::AsPrimitive::<u32>::as_(scope.as_number(filter).unwrap_or(0.0));
    let selection = KeyFilter {
        own_only: true,
        strings: bits & FILTER_SKIP_STRINGS == 0,
        symbols: bits & FILTER_SKIP_SYMBOLS == 0,
        only_enumerable: bits & FILTER_ONLY_ENUMERABLE != 0,
        only_writable: bits & FILTER_ONLY_WRITABLE != 0,
        only_configurable: bits & FILTER_ONLY_CONFIGURABLE != 0,
        index_keys_as_numbers: false,
    };
    let keys = scope.own_keys(object, selection)?;
    let mut kept = Vec::with_capacity(keys.len());
    for key in keys {
        if scope.kind(key) == ValueKind::String {
            let text = scope.as_string(key).unwrap_or_default();
            if is_array_index(&text) {
                continue;
            }
        }
        kept.push(key);
    }
    scope.new_array_from(&kept)
}

/// Returns the name of the constructor of the object given as the first argument.
fn get_constructor_name(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let object = call.arg(scope, 0);
    if !matches!(scope.kind(object), ValueKind::Object | ValueKind::Function) {
        return Err(errors::invalid_arg_type(
            scope,
            "object",
            &["object"],
            object,
        ));
    }
    let mut current = object;
    for _ in 0..256 {
        if let Some(descriptor) =
            scope.get_own_property_descriptor(current, PropertyKey::Name("constructor"))?
            && let Some(constructor) = descriptor.value
                && scope.kind(constructor) == ValueKind::Function {
                    let name = scope.get_named(constructor, "name")?;
                    if scope.kind(name) == ValueKind::String {
                        let text = scope.as_string(name).unwrap_or_default();
                        if !text.is_empty() {
                            return scope.string(&text);
                        }
                    }
                }
        let prototype = scope.get_prototype(current)?;
        if !matches!(
            scope.kind(prototype),
            ValueKind::Object | ValueKind::Function
        ) {
            break;
        }
        current = prototype;
    }
    scope.string("")
}

/// Returns the value held by the external value given as the first argument.
fn get_external_value(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    if scope.kind(value) != ValueKind::External {
        return Err(errors::invalid_arg_type(
            scope,
            "external",
            &["external"],
            value,
        ));
    }
    scope.bigint_from_u64(0)
}

/// `defineLazyProperties(target, id, keys, enumerable)`. The argument `id` is
/// either the identifier of one module whose export `key` each property
/// returns, or an object that maps each key to the identifier of a module
/// that exports one value, as the module `stream` passes it; the property
/// then returns the exports of that module.
fn define_lazy_properties(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let id_value = call.arg(scope, 1);
    let id_map = scope.kind(id_value) == ValueKind::Object;
    let shared_id = if id_map {
        None
    } else {
        Some(scope.to_rust_string(id_value)?)
    };
    let keys = call.arg(scope, 2);
    if !scope.is_array(keys) {
        return Err(errors::invalid_arg_type(scope, "keys", &["Array"], keys));
    }
    let enumerable = match call.get(3) {
        Some(flag) if scope.kind(flag) != ValueKind::Undefined => scope.to_boolean(flag),
        _ => true,
    };
    let length = scope.array_length(keys)?;
    for index in 0..length {
        let key_value = scope.get(keys, PropertyKey::Index(index))?;
        let key = scope.to_rust_string(key_value)?;
        let (id, whole_module) = match &shared_id {
            Some(id) => (id.clone(), false),
            None => {
                let value = scope.get_named(id_value, &key)?;
                (scope.to_rust_string(value)?, true)
            }
        };
        let getter = lazy_getter(scope, id, key.clone(), whole_module, enumerable)?;
        let setter = lazy_setter(scope, key.clone(), enumerable)?;
        let descriptor = PropertyDescriptor::accessor(Some(getter), Some(setter), enumerable, true);
        scope.define_property(target, PropertyKey::Name(&key), &descriptor)?;
    }
    Ok(scope.undefined())
}

/// Defines a lazy getter that loads the value on the first access.
fn lazy_getter(
    scope: &mut dyn Scope,
    id: String,
    key: String,
    whole_module: bool,
    enumerable: bool,
) -> JsResult<Value> {
    let name = key.clone();
    scope.function_from(
        &name,
        0,
        move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
            let Some((_, require)) = builtins::internal_loaders(scope) else {
                return Err(errors::invalid_state("the internal loaders are not set"));
            };
            let module_id = scope.string(&id)?;
            let receiver = scope.undefined();
            let module = scope.call(require, receiver, &[module_id])?;
            let value = if whole_module {
                module
            } else {
                scope.get_named(module, &key)?
            };
            let attributes = PropertyAttributes {
                writable: true,
                enumerable,
                configurable: true,
            };
            let descriptor = PropertyDescriptor::data(value, attributes);
            scope.define_property(call.this, PropertyKey::Name(&key), &descriptor)?;
            Ok(value)
        },
    )
}

/// Defines the setter that replaces the lazy property with the assigned value.
fn lazy_setter(scope: &mut dyn Scope, key: String, enumerable: bool) -> JsResult<Value> {
    let name = key.clone();
    scope.function_from(
        &name,
        1,
        move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
            let value = call.arg(scope, 0);
            let attributes = PropertyAttributes {
                writable: true,
                enumerable,
                configurable: true,
            };
            let descriptor = PropertyDescriptor::data(value, attributes);
            scope.define_property(call.this, PropertyKey::Name(&key), &descriptor)?;
            Ok(scope.undefined())
        },
    )
}

/// Returns the type of the handle behind the descriptor given as the first argument.
fn guess_handle_type(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let number = scope.as_number(value).unwrap_or(-1.0);
    let fd = if number >= 0.0 && number <= f64::from(i32::MAX) {
        num_traits::AsPrimitive::<i32>::as_(number)
    } else {
        -1
    };
    let index = match handle::kind_of(fd) {
        "TCP" => 0.0,
        "TTY" => 1.0,
        "UDP" => 2.0,
        "FILE" => 3.0,
        "PIPE" => 4.0,
        _ => 5.0,
    };
    Ok(scope.number(index))
}

#[cfg(unix)]
mod handle {
    /// The kind of the descriptor `fd`, as `uv_guess_handle` names it.
    #[allow(
        unsafe_code,
        reason = "fstat, isatty and getsockopt take a descriptor and plain buffers"
    )]
    /// Returns the name of the handle type of the given descriptor.
    pub(super) fn kind_of(fd: i32) -> &'static str {
        if fd < 0 {
            return "INVALID";
        }
        // SAFETY: isatty reads the state of a descriptor and has no memory arguments.
        if unsafe { libc::isatty(fd) } == 1 {
            return "TTY";
        }
        // SAFETY: a zeroed stat is a valid out buffer for fstat.
        let mut status: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: the buffer is a valid stat record.
        if unsafe { libc::fstat(fd, &mut status) } != 0 {
            return "INVALID";
        }
        let kind = status.st_mode & libc::S_IFMT;
        if kind == libc::S_IFREG || kind == libc::S_IFCHR {
            return "FILE";
        }
        if kind == libc::S_IFIFO {
            return "PIPE";
        }
        if kind != libc::S_IFSOCK {
            return "UNKNOWN";
        }
        let mut socket_type: libc::c_int = 0;
        let mut length = num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::c_int>());
        // SAFETY: the pointers refer to a c_int and its length.
        let queried = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_TYPE,
                std::ptr::addr_of_mut!(socket_type).cast(),
                &mut length,
            )
        };
        if queried != 0 {
            return "UNKNOWN";
        }
        // SAFETY: a zeroed sockaddr_storage is a valid out buffer for getsockname.
        let mut address: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
        let mut address_length = num_traits::AsPrimitive::<libc::socklen_t>::as_(std::mem::size_of::<libc::sockaddr_storage>());
        // SAFETY: the pointers refer to the storage and its length.
        let named = unsafe {
            libc::getsockname(
                fd,
                std::ptr::addr_of_mut!(address).cast(),
                &mut address_length,
            )
        };
        if named != 0 {
            return "UNKNOWN";
        }
        let family = libc::c_int::from(address.ss_family);
        match (socket_type, family) {
            (libc::SOCK_STREAM, libc::AF_UNIX) => "PIPE",
            (libc::SOCK_STREAM, libc::AF_INET | libc::AF_INET6) => "TCP",
            (libc::SOCK_DGRAM, libc::AF_INET | libc::AF_INET6) => "UDP",
            _ => "UNKNOWN",
        }
    }
}

#[cfg(windows)]
mod handle {
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
    };
    use windows_sys::Win32::System::Console::GetConsoleMode;

    /// The kind of the descriptor `fd`, as `uv_guess_handle` names it.
    #[allow(unsafe_code, reason = "the Win32 file type queries take a handle")]
    pub(super) fn kind_of(fd: i32) -> &'static str {
        if fd < 0 {
            return "INVALID";
        }
        // SAFETY: the function maps a C runtime descriptor to a handle.
        let raw = unsafe { libc::get_osfhandle(fd) };
        let handle = raw as HANDLE;
        if raw == -1 || handle == INVALID_HANDLE_VALUE {
            return "INVALID";
        }
        // SAFETY: the handle is valid for the duration of the call.
        match unsafe { GetFileType(handle) } {
            FILE_TYPE_CHAR => {
                let mut mode = 0u32;
                // SAFETY: the pointer refers to a u32.
                if unsafe { GetConsoleMode(handle, &mut mode) } != 0 {
                    "TTY"
                } else {
                    "FILE"
                }
            }
            FILE_TYPE_DISK => "FILE",
            FILE_TYPE_PIPE => "PIPE",
            _ => "UNKNOWN",
        }
    }
}

/// One frame of a parsed stack text.
struct Frame {
    function: String,
    file: String,
    line: u32,
    column: u32,
}

/// Parses the `    at name (file:line:column)` and `    at file:line:column`
/// lines of the stack text of an error. Frames without a position (`native`)
/// are kept with line and column zero.
fn parse_stack(stack: &str) -> Vec<Frame> {
    let mut frames = Vec::new();
    for line in stack.lines() {
        let Some(text) = line.trim_start().strip_prefix("at ") else {
            continue;
        };
        let (function, location) = match text.rfind(" (") {
            Some(open) if text.ends_with(')') => (&text[..open], &text[open + 2..text.len() - 1]),
            _ => ("", text),
        };
        let mut parts = location.rsplitn(3, ':');
        let column = parts.next().and_then(|part| part.parse::<u32>().ok());
        let row = parts.next().and_then(|part| part.parse::<u32>().ok());
        let file = parts.next();
        let frame = match (file, row, column) {
            (Some(file), Some(row), Some(column)) => Frame {
                function: function.to_string(),
                file: file.to_string(),
                line: row,
                column,
            },
            _ => Frame {
                function: function.to_string(),
                file: location.to_string(),
                line: 0,
                column: 0,
            },
        };
        frames.push(frame);
    }
    frames
}

/// Returns the frames of the current call stack.
fn current_frames(scope: &mut dyn Scope) -> JsResult<Vec<Frame>> {
    let error = scope.new_error(&ErrorSpec::error(""))?;
    let stack = scope.get_named(error, "stack")?;
    let text = scope.as_string(stack).unwrap_or_default();
    let mut frames = parse_stack(&text);
    while frames.first().is_some_and(|frame| frame.file == "native") {
        frames.remove(0);
    }
    Ok(frames)
}

/// Returns the call sites of the current call stack.
fn get_call_sites(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let count = call.arg(scope, 0);
    let count = num_traits::AsPrimitive::<usize>::as_(scope.as_number(count).unwrap_or(10.0).max(0.0));
    let frames = current_frames(scope)?;
    let mut sites = Vec::new();
    for frame in frames.into_iter().skip(1).take(count) {
        let site = scope.new_object()?;
        scope.set_string(site, "functionName", &frame.function)?;
        scope.set_string(site, "scriptId", "0")?;
        scope.set_string(site, "scriptName", &frame.file)?;
        scope.set_number(site, "lineNumber", f64::from(frame.line))?;
        scope.set_number(site, "columnNumber", f64::from(frame.column))?;
        scope.set_number(site, "column", f64::from(frame.column))?;
        sites.push(site);
    }
    scope.new_array_from(&sites)
}

/// Returns the location of the caller of the current function.
fn get_caller_location(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let frames = current_frames(scope)?;
    let Some(frame) = frames.get(2) else {
        return Ok(scope.undefined());
    };
    let line = scope.number(f64::from(frame.line));
    let column = scope.number(f64::from(frame.column));
    let file = scope.string(&frame.file)?;
    scope.new_array_from(&[line, column, file])
}

/// Returns whether the caller is located inside the node_modules directory.
fn is_inside_node_modules(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let frames = current_frames(scope)?;
    for frame in frames.iter().skip(1) {
        if frame.file.starts_with("node:") || frame.file.is_empty() {
            continue;
        }
        let inside =
            frame.file.contains("/node_modules/") || frame.file.contains("\\node_modules\\");
        return Ok(scope.boolean(inside));
    }
    Ok(scope.boolean(false))
}

/// Parses the content of an environment file given as the first argument.
fn parse_env(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let content = call.arg(scope, 0);
    let content = scope.to_rust_string(content)?;
    let result = scope.new_object()?;
    for (name, value) in dotenv::parse(&content) {
        scope.set_string(result, &name, &value)?;
    }
    Ok(result)
}

/// Suspends the current thread for the number of milliseconds given as the first argument.
fn sleep(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let milliseconds = call.arg(scope, 0);
    let milliseconds = scope.as_number(milliseconds).unwrap_or(0.0).max(0.0);
    std::thread::sleep(Duration::from_millis(num_traits::AsPrimitive::<u64>::as_(milliseconds)));
    Ok(scope.undefined())
}

/// Returns whether the value given as the first argument is a constructor.
fn is_constructor(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let answer = scope.is_constructor(value);
    Ok(scope.boolean(answer))
}

/// Constructs a shared array buffer from the arguments of the call.
fn construct_shared_array_buffer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let length = call.arg(scope, 0);
    let global = scope.global();
    let constructor = scope.get_named(global, "SharedArrayBuffer")?;
    scope.construct(constructor, &[length])
}

/// Returns whether the shared array buffer given as the first argument is growable.
fn shared_array_buffer_growable(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let growable = scope.get_named(buffer, "growable")?;
    let answer = scope.as_bool(growable).unwrap_or(false);
    Ok(scope.boolean(answer))
}

/// Returns whether the array buffer given as the first argument is detached.
fn is_array_buffer_detached(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let answer = scope.is_detached(buffer);
    Ok(scope.boolean(answer))
}

/// State of one `WeakReference`: a weak handle that becomes strong while the
/// reference count is above zero.
struct WeakReferenceState {
    weak: Persistent,
    strong: Cell<Option<Persistent>>,
    count: Cell<u32>,
}

/// Returns the weak reference state wrapped in the given value.
fn weak_state(scope: &mut dyn Scope, this: Value) -> JsResult<Rc<WeakReferenceState>> {
    let wrapped = scope.wrapped(this)?;
    wrapped
        .and_then(|data| data.downcast::<WeakReferenceState>().ok())
        .ok_or_else(|| errors::invalid_this("WeakReference"))
}

/// Defines the weak reference class on the exports object.
fn define_weak_reference(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    let constructor = native_fn(|scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let target = call.arg(scope, 0);
        let global = scope.global();
        let weak_ref = scope.get_named(global, "WeakRef")?;
        let reference = scope.construct(weak_ref, &[target])?;
        let state = WeakReferenceState {
            weak: scope.persist(reference, 1)?,
            strong: Cell::new(None),
            count: Cell::new(0),
        };
        scope.wrap(call.this, Rc::new(state))?;
        Ok(call.this)
    });
    let get = native_fn(|scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let state = weak_state(scope, call.this)?;
        if let Some(target) = state
            .strong
            .get()
            .and_then(|handle| scope.persistent_get(handle))
        {
            return Ok(target);
        }
        let Some(reference) = scope.persistent_get(state.weak) else {
            return Ok(scope.undefined());
        };
        let deref = scope.get_named(reference, "deref")?;
        scope.call(deref, reference, &[])
    });
    let increment = native_fn(|scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let state = weak_state(scope, call.this)?;
        state.count.set(state.count.get() + 1);
        if state.count.get() == 1
            && let Some(reference) = scope.persistent_get(state.weak) {
                let deref = scope.get_named(reference, "deref")?;
                let target = scope.call(deref, reference, &[])?;
                if scope.kind(target) != ValueKind::Undefined {
                    state.strong.set(Some(scope.persist(target, 1)?));
                }
            }
        Ok(scope.undefined())
    });
    let decrement = native_fn(|scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let state = weak_state(scope, call.this)?;
        let count = state.count.get().saturating_sub(1);
        state.count.set(count);
        if count == 0
            && let Some(strong) = state.strong.take() {
                scope.persistent_delete(strong);
            }
        Ok(scope.undefined())
    });
    let class = scope.new_class(
        ClassSpec::new("WeakReference", 1, constructor)
            .with_member(MemberSpec::method("get", get))
            .with_member(MemberSpec::method("incRef", increment))
            .with_member(MemberSpec::method("decRef", decrement)),
    )?;
    scope.set_named(exports, "WeakReference", class)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
