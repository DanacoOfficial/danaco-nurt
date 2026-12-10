// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/async_wrap.rs
// Responsibility:   The internalBinding('async_wrap') binding: the async id stack, the hook counters and the provider table.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `async_wrap` binding.
//!
//! `lib/internal/async_hooks.js` keeps its state in typed arrays that the
//! binding creates, as `src/async_wrap.cc` does:
//!
//! * `async_hook_fields` (`Uint32Array`, nine entries): the counters
//!   `kInit` ... `kUsesExecutionAsyncResource`; `kCheck` starts at 1;
//! * `async_id_fields` (`Float64Array`, four entries): `kExecutionAsyncId`,
//!   `kTriggerAsyncId`, `kAsyncIdCounter` (starts at 1) and
//!   `kDefaultTriggerAsyncId` (starts at -1);
//! * `async_ids_stack` (`Float64Array`): pairs of the ids that were current before
//!   each `pushAsyncContext`, replaced by a larger array when it is full, and
//!   `execution_async_resources` (an array);
//! * `constants`: the indices above; `Providers`: the table of provider names.
//!
//! The functions `setupHooks`, `setCallbackTrampoline`, `registerDestroyHook`,
//! `queueDestroyAsyncId`, `pushAsyncContext`, `popAsyncContext`,
//! `executionAsyncResource`, `clearAsyncIdStack`, `setPromiseHooks` and
//! `getPromiseHooks` follow the C++ functions. The promise hooks are kept in
//! [`PromiseHooks`] for the host, which passes them to the engine; `destroy`
//! hooks run from a microtask (`queueDestroyAsyncId`) or after the resource was
//! collected (`registerDestroyHook`).

use std::cell::Cell;
use std::rc::Rc;

use nurt_js::{
    CallInfo, ErrorKind, ErrorSpec, JsResult, Persistent, PropertyKey, Scope, ScopeExt, Thrown,
    TypedArrayKind, Value, ValueKind, native_fn,
};

use crate::environment::Environment;
use crate::errors;

/// Key of the host data that holds the state of the binding.
pub const STATE_HOST_KEY: &str = "nurt.node.async_wrap";

const K_INIT: u32 = 0;
const K_BEFORE: u32 = 1;
const K_AFTER: u32 = 2;
const K_DESTROY: u32 = 3;
const K_PROMISE_RESOLVE: u32 = 4;
const K_TOTALS: u32 = 5;
const K_CHECK: u32 = 6;
const K_STACK_LENGTH: u32 = 7;
const K_USES_EXECUTION_ASYNC_RESOURCE: u32 = 8;
const HOOK_FIELD_COUNT: usize = 9;

const K_EXECUTION_ASYNC_ID: usize = 0;
const K_TRIGGER_ASYNC_ID: usize = 1;
const K_ASYNC_ID_COUNTER: usize = 2;
const K_DEFAULT_TRIGGER_ASYNC_ID: usize = 3;
const ID_FIELD_COUNT: usize = 4;

const INITIAL_STACK_PAIRS: usize = 16;

/// The names of the providers, numbered from 0 in this order.
pub const PROVIDERS: [&str; 62] = [
    "NONE",
    "DIRHANDLE",
    "DNSCHANNEL",
    "ELDHISTOGRAM",
    "FILEHANDLE",
    "FILEHANDLECLOSEREQ",
    "BLOBREADER",
    "FSEVENTWRAP",
    "FSREQCALLBACK",
    "FSREQPROMISE",
    "GETADDRINFOREQWRAP",
    "GETNAMEINFOREQWRAP",
    "HEAPSNAPSHOT",
    "HTTP2SESSION",
    "HTTP2STREAM",
    "HTTP2PING",
    "HTTP2SETTINGS",
    "HTTPINCOMINGMESSAGE",
    "HTTPCLIENTREQUEST",
    "JSSTREAM",
    "JSUDPWRAP",
    "MESSAGEPORT",
    "PIPECONNECTWRAP",
    "PIPESERVERWRAP",
    "PIPEWRAP",
    "PROCESSWRAP",
    "PROMISE",
    "QUERYWRAP",
    "QUIC_ENDPOINT",
    "QUIC_LOGSTREAM",
    "QUIC_PACKET",
    "QUIC_SESSION",
    "QUIC_STREAM",
    "QUIC_UDP",
    "SHUTDOWNWRAP",
    "SIGNALWRAP",
    "STATWATCHER",
    "STREAMPIPE",
    "TCPCONNECTWRAP",
    "TCPSERVERWRAP",
    "TCPWRAP",
    "TTYWRAP",
    "UDPSENDWRAP",
    "UDPWRAP",
    "SIGINTWATCHDOG",
    "WORKER",
    "WORKERHEAPSNAPSHOT",
    "WRITEWRAP",
    "ZLIB",
    "CHECKPRIMEREQUEST",
    "PBKDF2REQUEST",
    "KEYPAIRGENREQUEST",
    "KEYGENREQUEST",
    "KEYEXPORTREQUEST",
    "CIPHERREQUEST",
    "DERIVEBITSREQUEST",
    "HASHREQUEST",
    "RANDOMBYTESREQUEST",
    "RANDOMPRIMEREQUEST",
    "SCRYPTREQUEST",
    "SIGNREQUEST",
    "TLSWRAP",
];

/// The four functions of `setPromiseHooks`: `init`, `before`, `after` and
/// `settled` (each may be absent).
#[derive(Clone, Copy, Debug, Default)]
pub struct PromiseHooks {
    /// Called when a promise is created.
    pub init: Option<Value>,
    /// Called before a reaction of a promise runs.
    pub before: Option<Value>,
    /// Called after a reaction of a promise ran.
    pub after: Option<Value>,
    /// Called when a promise is settled.
    pub settled: Option<Value>,
}

struct AsyncState {
    exports: Persistent,
    fields: Persistent,
    id_fields: Persistent,
    stack: Cell<Persistent>,
    resources: Persistent,
    hooks: Cell<Option<Persistent>>,
    trampoline: Cell<Option<Persistent>>,
    promise_hooks: [Cell<Option<Persistent>>; 4],
}

/// The promise hooks that `setPromiseHooks` stored, for the host that wires
/// them into the engine.
pub fn promise_hooks(scope: &mut dyn Scope) -> PromiseHooks {
    let Some(state) = scope.host_data_as::<AsyncState>(STATE_HOST_KEY) else {
        return PromiseHooks::default();
    };
    let mut get = |index: usize| {
        state
            .promise_hooks
            .get(index)
            .and_then(Cell::get)
            .and_then(|handle| scope.persistent_get(handle))
    };
    PromiseHooks {
        init: get(0),
        before: get(1),
        after: get(2),
        settled: get(3),
    }
}

/// Returns the asynchronous state of the scope.
fn state(scope: &mut dyn Scope) -> JsResult<Rc<AsyncState>> {
    scope
        .host_data_as::<AsyncState>(STATE_HOST_KEY)
        .ok_or_else(|| errors::invalid_state("the async_wrap binding is not registered"))
}

/// Returns the view of the typed array behind the handle.
fn view(scope: &mut dyn Scope, handle: Persistent) -> JsResult<Value> {
    scope
        .persistent_get(handle)
        .ok_or_else(|| errors::invalid_state("a table of async_wrap was released"))
}

/// Reads the 32-bit number at the index of the array behind the handle.
fn read_u32(scope: &mut dyn Scope, handle: Persistent, index: u32) -> JsResult<u32> {
    let array = view(scope, handle)?;
    let mut out = 0u32;
    scope.with_bytes(array, &mut |bytes: &mut [u8]| {
        let at = index as usize * 4;
        if let Some(chunk) = bytes.get(at..).and_then(<[u8]>::first_chunk::<4>) {
            out = u32::from_ne_bytes(*chunk);
        }
    });
    Ok(out)
}

/// Writes the 32-bit number at the index of the array behind the handle.
fn write_u32(scope: &mut dyn Scope, handle: Persistent, index: u32, value: u32) -> JsResult<()> {
    let array = view(scope, handle)?;
    scope.with_bytes(array, &mut |bytes: &mut [u8]| {
        let at = index as usize * 4;
        if let Some(chunk) = bytes.get_mut(at..at + 4) {
            chunk.copy_from_slice(&value.to_ne_bytes());
        }
    });
    Ok(())
}

/// Reads the floating point number at the index of the array.
fn read_f64(scope: &mut dyn Scope, array: Value, index: usize) -> f64 {
    let mut out = 0.0f64;
    scope.with_bytes(array, &mut |bytes: &mut [u8]| {
        let at = index * 8;
        if let Some(chunk) = bytes.get(at..at + 8) {
            let mut raw = [0u8; 8];
            raw.copy_from_slice(chunk);
            out = f64::from_ne_bytes(raw);
        }
    });
    out
}

/// Writes the floating point number at the index of the array.
fn write_f64(scope: &mut dyn Scope, array: Value, index: usize, value: f64) {
    scope.with_bytes(array, &mut |bytes: &mut [u8]| {
        let at = index * 8;
        if let Some(chunk) = bytes.get_mut(at..at + 8) {
            chunk.copy_from_slice(&value.to_ne_bytes());
        }
    });
}

/// Creates an array of floating point numbers of the length.
fn float_array(scope: &mut dyn Scope, length: usize) -> JsResult<Value> {
    let buffer = scope.new_array_buffer(length * 8)?;
    scope.new_typed_array(TypedArrayKind::Float64, buffer, 0, length)
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let buffer = scope.new_array_buffer(HOOK_FIELD_COUNT * 4)?;
    let fields = scope.new_typed_array(TypedArrayKind::Uint32, buffer, 0, HOOK_FIELD_COUNT)?;
    let id_fields = float_array(scope, ID_FIELD_COUNT)?;
    let stack = float_array(scope, INITIAL_STACK_PAIRS * 2)?;
    let resources = scope.new_array()?;
    write_f64(scope, id_fields, K_ASYNC_ID_COUNTER, 1.0);
    write_f64(scope, id_fields, K_DEFAULT_TRIGGER_ASYNC_ID, -1.0);

    let record = Rc::new(AsyncState {
        exports: scope.persist(exports, 1)?,
        fields: scope.persist(fields, 1)?,
        id_fields: scope.persist(id_fields, 1)?,
        stack: Cell::new(scope.persist(stack, 1)?),
        resources: scope.persist(resources, 1)?,
        hooks: Cell::new(None),
        trampoline: Cell::new(None),
        promise_hooks: Default::default(),
    });
    scope.set_host_data(STATE_HOST_KEY, record.clone());
    write_u32(scope, record.fields, K_CHECK, 1)?;

    scope.set_named(exports, "async_hook_fields", fields)?;
    scope.set_named(exports, "async_id_fields", id_fields)?;
    scope.set_named(exports, "async_ids_stack", stack)?;
    scope.set_named(exports, "execution_async_resources", resources)?;

    let constants = scope.new_object()?;
    for (name, value) in [
        ("kInit", K_INIT),
        ("kBefore", K_BEFORE),
        ("kAfter", K_AFTER),
        ("kDestroy", K_DESTROY),
        ("kPromiseResolve", K_PROMISE_RESOLVE),
        ("kTotals", K_TOTALS),
        ("kCheck", K_CHECK),
        ("kStackLength", K_STACK_LENGTH),
        (
            "kUsesExecutionAsyncResource",
            K_USES_EXECUTION_ASYNC_RESOURCE,
        ),
    ] {
        scope.set_number(constants, name, f64::from(value))?;
    }
    for (name, value) in [
        ("kExecutionAsyncId", K_EXECUTION_ASYNC_ID),
        ("kTriggerAsyncId", K_TRIGGER_ASYNC_ID),
        ("kAsyncIdCounter", K_ASYNC_ID_COUNTER),
        ("kDefaultTriggerAsyncId", K_DEFAULT_TRIGGER_ASYNC_ID),
    ] {
        scope.set_number(constants, name, value as f64)?;
    }
    scope.set_named(exports, "constants", constants)?;

    let providers = scope.new_object()?;
    for (index, name) in PROVIDERS.iter().enumerate() {
        scope.set_number(providers, name, index as f64)?;
    }
    scope.set_named(exports, "Providers", providers)?;

    scope.set_method(exports, "setupHooks", 1, setup_hooks)?;
    scope.set_method(exports, "setCallbackTrampoline", 1, set_callback_trampoline)?;
    scope.set_method(exports, "registerDestroyHook", 3, register_destroy_hook)?;
    scope.set_method(exports, "queueDestroyAsyncId", 1, queue_destroy_async_id)?;
    scope.set_method(exports, "pushAsyncContext", 2, push_async_context)?;
    scope.set_method(exports, "popAsyncContext", 1, pop_async_context)?;
    scope.set_method(
        exports,
        "executionAsyncResource",
        1,
        execution_async_resource,
    )?;
    scope.set_method(exports, "clearAsyncIdStack", 0, clear_async_id_stack)?;
    scope.set_method(exports, "setPromiseHooks", 4, set_promise_hooks)?;
    scope.set_method(exports, "getPromiseHooks", 0, get_promise_hooks)?;
    Ok(())
}

/// Keeps the value in the slot as a persistent handle.
fn keep(scope: &mut dyn Scope, slot: &Cell<Option<Persistent>>, value: Value) -> JsResult<()> {
    let handle = scope.persist(value, 1)?;
    if let Some(previous) = slot.replace(Some(handle)) {
        scope.persistent_delete(previous);
    }
    Ok(())
}

/// Sets up the hooks of the asynchronous resources.
fn setup_hooks(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let hooks = call.arg(scope, 0);
    let record = state(scope)?;
    keep(scope, &record.hooks, hooks)?;
    Ok(scope.undefined())
}

/// Sets the trampoline that runs the callbacks.
fn set_callback_trampoline(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let function = call.arg(scope, 0);
    let record = state(scope)?;
    keep(scope, &record.trampoline, function)?;
    Ok(scope.undefined())
}

/// Calls `hooks.destroy(async_id)` when the hooks were set up.
fn call_destroy(scope: &mut dyn Scope, record: &AsyncState, async_id: f64) -> JsResult<()> {
    let Some(hooks) = record
        .hooks
        .get()
        .and_then(|handle| scope.persistent_get(handle))
    else {
        return Ok(());
    };
    let destroy = scope.get_named(hooks, "destroy")?;
    if scope.kind(destroy) != ValueKind::Function {
        return Ok(());
    }
    let id = scope.number(async_id);
    scope.call(destroy, hooks, &[id])?;
    Ok(())
}

/// Queues the destruction of the asynchronous identifier.
fn queue_destroy_async_id(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let id = call.arg(scope, 0);
    let async_id = scope.to_number(id)?;
    if async_id <= 0.0 {
        return Ok(scope.undefined());
    }
    scope.enqueue_microtask(native_fn(
        move |scope: &mut dyn Scope, _call: &CallInfo<'_>| {
            let record = state(scope)?;
            call_destroy(scope, &record, async_id)?;
            Ok(scope.undefined())
        },
    ))?;
    Ok(scope.undefined())
}

/// Registers the hook that runs on destruction.
fn register_destroy_hook(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let resource = call.arg(scope, 0);
    let id = call.arg(scope, 1);
    let flag = call.arg(scope, 2);
    let async_id = scope.to_number(id)?;
    let flag = scope.persist(flag, 1)?;
    scope.add_finalizer(
        resource,
        Box::new(move |scope: &mut dyn Scope| {
            if let Some(flag) = scope.persistent_get(flag) {
                let truth = scope.boolean(true);
                scope.set_named(flag, "destroyed", truth).ok();
            }
            scope.persistent_delete(flag);
            if let Ok(record) = state(scope) {
                call_destroy(scope, &record, async_id).ok();
            }
        }),
    )?;
    Ok(scope.undefined())
}

/// Pushes an asynchronous context onto the stack.
fn push_async_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let async_id = call.arg(scope, 0);
    let async_id = scope.to_number(async_id)?;
    let trigger_id = call.arg(scope, 1);
    let trigger_id = scope.to_number(trigger_id)?;
    let record = state(scope)?;
    let offset = read_u32(scope, record.fields, K_STACK_LENGTH)? as usize;
    let mut stack = view(scope, record.stack.get())?;
    let capacity = scope.view_info(stack).map_or(0, |info| info.length);
    if offset * 2 + 2 > capacity {
        let grown = float_array(scope, capacity.max(2) * 2)?;
        let mut old: Vec<u8> = Vec::new();
        scope.with_bytes(stack, &mut |bytes: &mut [u8]| old = bytes.to_vec());
        scope.with_bytes(grown, &mut |bytes: &mut [u8]| {
            let size = old.len().min(bytes.len());
            if let (Some(target), Some(source)) = (bytes.get_mut(..size), old.get(..size)) {
                target.copy_from_slice(source);
            }
        });
        let handle = scope.persist(grown, 1)?;
        let previous = record.stack.replace(handle);
        scope.persistent_delete(previous);
        let exports = view(scope, record.exports)?;
        scope.set_named(exports, "async_ids_stack", grown)?;
        stack = grown;
    }
    let ids = view(scope, record.id_fields)?;
    let previous_execution = read_f64(scope, ids, K_EXECUTION_ASYNC_ID);
    let previous_trigger = read_f64(scope, ids, K_TRIGGER_ASYNC_ID);
    write_f64(scope, stack, offset * 2, previous_execution);
    write_f64(scope, stack, offset * 2 + 1, previous_trigger);
    write_u32(scope, record.fields, K_STACK_LENGTH, num_traits::AsPrimitive::<u32>::as_(offset) + 1)?;
    write_f64(scope, ids, K_EXECUTION_ASYNC_ID, async_id);
    write_f64(scope, ids, K_TRIGGER_ASYNC_ID, trigger_id);
    Ok(scope.undefined())
}

/// Pops an asynchronous context from the stack.
fn pop_async_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let async_id = call.arg(scope, 0);
    let async_id = scope.to_number(async_id)?;
    let record = state(scope)?;
    let length = read_u32(scope, record.fields, K_STACK_LENGTH)? as usize;
    if length == 0 {
        return Ok(scope.boolean(false));
    }
    let ids = view(scope, record.id_fields)?;
    if read_u32(scope, record.fields, K_CHECK)? > 0
        && read_f64(scope, ids, K_EXECUTION_ASYNC_ID).total_cmp(&async_id).is_ne()
    {
        // Node ends the process with this message; the emulation throws it
        // as a plain `Error`, so that the script sees the same text.
        return Err(Thrown::Error(ErrorSpec::new(
            ErrorKind::Error,
            format!(
                "async hook stack has become corrupted (actual: {}, expected: {async_id})",
                read_f64(scope, ids, K_EXECUTION_ASYNC_ID)
            ),
        )));
    }
    let offset = length - 1;
    let stack = view(scope, record.stack.get())?;
    let previous_execution = read_f64(scope, stack, 2 * offset);
    let previous_trigger = read_f64(scope, stack, 2 * offset + 1);
    write_f64(scope, ids, K_EXECUTION_ASYNC_ID, previous_execution);
    write_f64(scope, ids, K_TRIGGER_ASYNC_ID, previous_trigger);
    write_u32(scope, record.fields, K_STACK_LENGTH, num_traits::AsPrimitive::<u32>::as_(offset))?;
    Ok(scope.boolean(offset > 0))
}

/// Returns the resource of the current execution.
fn execution_async_resource(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let index = call.arg(scope, 0);
    let index = scope.to_number(index)?;
    let record = state(scope)?;
    let resources = view(scope, record.resources)?;
    if index < 0.0 {
        return Ok(scope.undefined());
    }
    scope.get(resources, PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(index)))
}

/// Clears the stack of asynchronous identifiers.
fn clear_async_id_stack(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let record = state(scope)?;
    let ids = view(scope, record.id_fields)?;
    write_f64(scope, ids, K_EXECUTION_ASYNC_ID, 0.0);
    write_f64(scope, ids, K_TRIGGER_ASYNC_ID, 0.0);
    write_u32(scope, record.fields, K_STACK_LENGTH, 0)?;
    let resources = view(scope, record.resources)?;
    let zero = scope.number(0.0);
    scope.set_named(resources, "length", zero)?;
    Ok(scope.undefined())
}

/// Sets the hooks of promises.
fn set_promise_hooks(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = state(scope)?;
    for (index, hook) in record.promise_hooks.iter().enumerate() {
        let value = call.arg(scope, index);
        if scope.kind(value) == ValueKind::Function {
            keep(scope, hook, value)?;
        } else if let Some(previous) = hook.take() {
            scope.persistent_delete(previous);
        }
    }
    Ok(scope.undefined())
}

/// Returns the hooks of promises.
fn get_promise_hooks(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let hooks = promise_hooks(scope);
    let mut items = Vec::with_capacity(4);
    for hook in [hooks.init, hooks.before, hooks.after, hooks.settled] {
        items.push(match hook {
            Some(function) => function,
            None => scope.undefined(),
        });
    }
    scope.new_array_from(&items)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
