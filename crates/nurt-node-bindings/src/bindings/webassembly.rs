// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/webassembly.rs
// Responsibility:   The internalBinding('webassembly') binding: the WebAssembly namespace of JavaScript on wasmtime.
// Dependencies:     nurt_js, wasmtime, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `webassembly` binding.
//!
//! The binding builds the global `WebAssembly` of JavaScript on `wasmtime`.
//! The host bootstrap defines the global as an accessor, so neither this module
//! nor `wasmtime` runs before the first use of `WebAssembly`.
//!
//! The classes (`Module`, `Instance`, `Memory`, `Table`, `Global`), the errors
//! (`CompileError`, `LinkError`, `RuntimeError`) and the functions (`validate`,
//! `compile`, `instantiate`) are written in JavaScript on top of a small set of
//! native functions that work with integer handles:
//!
//! | Native function | Use |
//! |---|---|
//! | `validate(bytes)`, `moduleCompile(bytes)`, `moduleInfo(id)` | modules |
//! | `instantiate(module, imports)` | instances; returns the exports |
//! | `funcCall(id, args)` | calls an exported function |
//! | `memoryNew`, `memoryBuffer`, `memoryGrow` | memories; the buffer aliases the memory |
//! | `tableNew`, `tableGet`, `tableSet`, `tableGrow`, `tableLength` | tables of functions |
//! | `globalNew`, `globalGet`, `globalSet` | globals |
//!
//! One store serves the whole thread, so a memory, a table or a global can be
//! shared by several instances. A function that an instance imports from
//! JavaScript is called through the scope that runs the call into the module.
//! An exception of such a function stops the module and is thrown again
//! unchanged. The memory of a module is exposed to JavaScript as an
//! `ArrayBuffer` over the same bytes; the base address of a memory does not
//! move when the memory grows, and the buffer is replaced after a growth.
//!
//! Not implemented: threads and shared memory, exceptions, garbage-collected
//! references, tables of `externref`, `compileStreaming` and
//! `instantiateStreaming`.

#![allow(
    unsafe_code,
    reason = "the memory of a module is shared with an ArrayBuffer, and the imports of a module call back into the scope that runs it"
)]

use std::cell::{Cell, RefCell};

use nurt_js::{
    CallInfo, ErrorKind, JsResult, PropertyKey, Scope, ScopeExt, Thrown, Value, ValueKind,
};
use wasmtime::{
    Config, Engine, Extern, ExternType, Func, FuncType, Global, GlobalType, Instance, Memory,
    MemoryType, Module, Mutability, Ref, RefType, Store, Table, TableType, Trap, Val, ValType,
};

use crate::environment::Environment;
use crate::errors;

/// The size of a page of a memory.
const PAGE: usize = 65_536;

struct MemoryRecord {
    memory: Memory,
    /// The buffer that JavaScript received last, and the size it covers.
    buffer: Option<(u64, usize)>,
}

struct Host {
    engine: Engine,
    store: *mut Store<()>,
    modules: Vec<Module>,
    funcs: Vec<Func>,
    memories: Vec<MemoryRecord>,
    tables: Vec<Table>,
    globals: Vec<Global>,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static SCOPE: Cell<Option<*mut (dyn Scope + 'static)>> = const { Cell::new(None) };
    static PENDING: RefCell<Option<Thrown>> = const { RefCell::new(None) };
}

/// Runs `action` with `scope` available to the functions that a module
/// imports from JavaScript.
fn with_scope<R>(scope: &mut dyn Scope, action: impl FnOnce() -> R) -> R {
    let raw: *mut dyn Scope = scope;
    // SAFETY: the pointer is used only while `action` runs, which is inside the
    // borrow of `scope`, and it is restored afterwards.
    let raw: *mut (dyn Scope + 'static) = unsafe { std::mem::transmute(raw) };
    let previous = SCOPE.replace(Some(raw));
    let result = action();
    SCOPE.set(previous);
    result
}

/// Runs the action on the thread-local WebAssembly host.
fn host<R>(action: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            let mut config = Config::new();
            config.wasm_bulk_memory(true);
            let engine = Engine::new(&config).unwrap_or_default();
            let store = Box::into_raw(Box::new(Store::new(&engine, ())));
            *slot = Some(Host {
                engine,
                store,
                modules: Vec::new(),
                funcs: Vec::new(),
                memories: Vec::new(),
                tables: Vec::new(),
                globals: Vec::new(),
            });
        }
        match slot.as_mut() {
            Some(host) => action(host),
            None => unreachable_host(),
        }
    })
}

/// Panics because the WebAssembly host is not initialized.
#[allow(clippy::panic, reason = "the slot was filled above")]
fn unreachable_host() -> ! {
    panic!("the WebAssembly host is not initialized")
}

/// The store of the thread. The store lives as long as the thread, and
/// re-entrant calls from imported functions use it as `Caller` does.
fn store() -> &'static mut Store<()> {
    let raw = host(|host| host.store);
    // SAFETY: the store is leaked at creation and never freed; nested use
    // happens only on the thread that owns it.
    unsafe { &mut *raw }
}

/// Returns the engine of the WebAssembly host.
fn engine() -> Engine {
    host(|host| host.engine.clone())
}

/// Builds the error with the given code and message.
fn failure(code: &str, message: impl Into<String>) -> Thrown {
    errors::node_error(ErrorKind::Error, code, message)
}

/// Returns the name of the kind of the external type.
fn kind_name(ty: &ExternType) -> &'static str {
    match ty {
        ExternType::Func(_) => "function",
        ExternType::Global(_) => "global",
        ExternType::Table(_) => "table",
        ExternType::Memory(_) => "memory",
        _ => "tag",
    }
}

/// Returns the name of the value type.
fn type_name(ty: &ValType) -> &'static str {
    match ty {
        ValType::I32 => "i32",
        ValType::I64 => "i64",
        ValType::F32 => "f32",
        ValType::F64 => "f64",
        ValType::V128 => "v128",
        _ => "anyfunc",
    }
}

/// Returns the zero value of the given type.
fn zero(ty: &ValType) -> Val {
    match ty {
        ValType::I32 => Val::I32(0),
        ValType::I64 => Val::I64(0),
        ValType::F32 => Val::F32(0),
        ValType::F64 => Val::F64(0),
        _ => Val::null_func_ref(),
    }
}

/// Converts the number into a 32-bit integer.
fn to_int32(number: f64) -> i32 {
    if number.is_finite() {
        num_traits::AsPrimitive::<i32>::as_(num_traits::AsPrimitive::<u32>::as_(
            number.trunc().rem_euclid(4_294_967_296.0),
        ))
    } else {
        0
    }
}

/// Converts a JavaScript value to a value of `ty`.
fn to_val(scope: &mut dyn Scope, ty: &ValType, value: Value) -> JsResult<Val> {
    Ok(match ty {
        ValType::I32 => Val::I32(to_int32(scope.to_number(value)?)),
        ValType::I64 => match scope.as_bigint_i64(value) {
            Some((number, _)) => Val::I64(number),
            None => {
                let text = scope.to_rust_string(value).unwrap_or_default();
                return Err(errors::node_error(
                    ErrorKind::TypeError,
                    "ERR_INVALID_ARG_TYPE",
                    format!("Cannot convert {text} to a BigInt"),
                ));
            }
        },
        ValType::F32 => {
            Val::F32(num_traits::AsPrimitive::<f32>::as_(scope.to_number(value)?).to_bits())
        }
        ValType::F64 => Val::F64(scope.to_number(value)?.to_bits()),
        _ => Val::null_func_ref(),
    })
}

/// Converts a value of a module to a JavaScript value.
fn from_val(scope: &mut dyn Scope, value: &Val) -> JsResult<Value> {
    Ok(match value {
        Val::I32(number) => scope.number(f64::from(*number)),
        Val::I64(number) => scope.bigint_from_i64(*number)?,
        Val::F32(bits) => scope.number(f64::from(f32::from_bits(*bits))),
        Val::F64(bits) => scope.number(f64::from_bits(*bits)),
        _ => scope.null(),
    })
}

/// Returns the bytes of the given buffer value.
fn bytes_of(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    let mut out = Vec::new();
    if scope.with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes)) {
        Ok(out)
    } else {
        Err(errors::invalid_arg_type(
            scope,
            "bytes",
            &["Buffer", "TypedArray", "ArrayBuffer"],
            value,
        ))
    }
}

/// Returns the number at the given index of the arguments.
fn number_arg(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> JsResult<f64> {
    let value = call.arg(scope, index);
    scope.to_number(value)
}

/// Returns the index at the given position of the arguments.
fn index_arg(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> JsResult<usize> {
    Ok(num_traits::AsPrimitive::<usize>::as_(number_arg(
        scope, call, index,
    )?))
}

/// The failure of a call into a module: the pending exception of an import, or
/// the trap.
fn call_failure(error: &wasmtime::Error) -> Thrown {
    if let Some(pending) = PENDING.with(|cell| cell.borrow_mut().take()) {
        return pending;
    }
    if let Some(trap) = error.downcast_ref::<Trap>() {
        let message = match trap {
            Trap::UnreachableCodeReached => "unreachable".to_owned(),
            Trap::MemoryOutOfBounds => "memory access out of bounds".to_owned(),
            Trap::IntegerDivisionByZero => "divide by zero".to_owned(),
            Trap::IntegerOverflow => "divide result unrepresentable".to_owned(),
            Trap::BadConversionToInteger => "float unrepresentable in integer range".to_owned(),
            Trap::TableOutOfBounds => "table index is out of bounds".to_owned(),
            Trap::IndirectCallToNull | Trap::BadSignature => {
                "null function or function signature mismatch".to_owned()
            }
            Trap::StackOverflow => "Maximum call stack size exceeded".to_owned(),
            other => other.to_string(),
        };
        if matches!(trap, Trap::StackOverflow) {
            return errors::node_error(ErrorKind::RangeError, "WASM_STACK_OVERFLOW", message);
        }
        return failure("WASM_RUNTIME", message);
    }
    failure(
        "WASM_RUNTIME",
        format!("{error}")
            .lines()
            .next()
            .unwrap_or("trap")
            .to_owned(),
    )
}

// Modules.

/// Returns whether the bytes given as the first argument form a valid module.
fn validate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let bytes = bytes_of(scope, value)?;
    let valid = Module::validate(&engine(), &bytes).is_ok();
    Ok(scope.boolean(valid))
}

/// Compiles the module from the bytes given as the first argument.
fn module_compile(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let bytes = bytes_of(scope, value)?;
    match Module::new(&engine(), &bytes) {
        Ok(module) => {
            let id = host(|host| {
                host.modules.push(module);
                host.modules.len() - 1
            });
            Ok(scope.number(id as f64))
        }
        Err(error) => {
            let text = format!("{error:#}");
            Err(failure(
                "WASM_COMPILE",
                text.lines().next().unwrap_or("invalid module").to_owned(),
            ))
        }
    }
}

/// Returns the imports and the exports of the module given as the first argument.
fn module_info(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let id = index_arg(scope, call, 0)?;
    let Some(module) = host(|host| host.modules.get(id).cloned()) else {
        return Err(failure("WASM_COMPILE", "invalid module handle"));
    };
    let imports = scope.new_array()?;
    for (position, import) in module.imports().enumerate() {
        let entry = scope.new_object()?;
        scope.set_string(entry, "module", import.module())?;
        scope.set_string(entry, "name", import.name())?;
        scope.set_string(entry, "kind", kind_name(&import.ty()))?;
        scope.set(
            imports,
            PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(position)),
            entry,
        )?;
    }
    let exports = scope.new_array()?;
    for (position, export) in module.exports().enumerate() {
        let entry = scope.new_object()?;
        scope.set_string(entry, "name", export.name())?;
        scope.set_string(entry, "kind", kind_name(&export.ty()))?;
        scope.set(
            exports,
            PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(position)),
            entry,
        )?;
    }
    let info = scope.new_object()?;
    scope.set_named(info, "imports", imports)?;
    scope.set_named(info, "exports", exports)?;
    Ok(info)
}

// Registries.

/// Registers the function in the host and returns its index.
fn register_func(func: Func) -> usize {
    host(|host| {
        host.funcs.push(func);
        host.funcs.len() - 1
    })
}

/// Registers the memory in the host and returns its index.
fn register_memory(memory: Memory) -> usize {
    host(|host| {
        host.memories.push(MemoryRecord {
            memory,
            buffer: None,
        });
        host.memories.len() - 1
    })
}

/// Registers the table in the host and returns its index.
fn register_table(table: Table) -> usize {
    host(|host| {
        host.tables.push(table);
        host.tables.len() - 1
    })
}

/// Registers the global in the host and returns its index.
fn register_global(global: Global) -> usize {
    host(|host| {
        host.globals.push(global);
        host.globals.len() - 1
    })
}

// Instances.

/// A function that a module imports from JavaScript.
fn import_function(ty: &FuncType, function: u64) -> JsResult<Func> {
    let results: Vec<ValType> = ty.results().collect();
    let func = Func::new(store(), ty.clone(), move |_caller, params, out| {
        let scope_pointer = SCOPE.get();
        let Some(raw) = scope_pointer else {
            return Err(wasmtime::Error::msg(
                "no script scope for an imported function",
            ));
        };
        // SAFETY: the pointer was set by `with_scope` for the duration of the call.
        let scope: &mut dyn Scope = unsafe { &mut *raw };
        let outcome = (|| -> JsResult<()> {
            let Some(target) = scope.persistent_get(nurt_js::Persistent::from_raw(function)) else {
                return Err(failure(
                    "WASM_RUNTIME",
                    "the imported function was released",
                ));
            };
            let mut arguments = Vec::with_capacity(params.len());
            for value in params {
                arguments.push(from_val(scope, value)?);
            }
            let receiver = scope.undefined();
            let returned = scope.call(target, receiver, &arguments)?;
            match results.len() {
                0 => {}
                1 => {
                    if let (Some(slot), Some(ty)) = (out.first_mut(), results.first()) {
                        *slot = to_val(scope, ty, returned)?;
                    }
                }
                _ => {
                    for (position, (ty, slot)) in results.iter().zip(out.iter_mut()).enumerate() {
                        let item = scope.get(
                            returned,
                            PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(position)),
                        )?;
                        *slot = to_val(scope, ty, item)?;
                    }
                }
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => Ok(()),
            Err(thrown) => {
                PENDING.with(|cell| *cell.borrow_mut() = Some(thrown));
                Err(wasmtime::Error::msg("exception of an imported function"))
            }
        }
    });
    Ok(func)
}

/// Reads the descriptor at the given index of the list.
fn descriptor(scope: &mut dyn Scope, list: Value, index: usize) -> JsResult<(String, Value)> {
    let entry = scope.get(
        list,
        PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(index)),
    )?;
    let kind = scope.get(entry, PropertyKey::Index(0))?;
    let value = scope.get(entry, PropertyKey::Index(1))?;
    Ok((scope.to_rust_string(kind)?, value))
}

/// Returns the handle index stored in the given value.
fn handle_of(scope: &mut dyn Scope, value: Value) -> JsResult<usize> {
    Ok(num_traits::AsPrimitive::<usize>::as_(
        scope.to_number(value)?,
    ))
}

/// Instantiates the module given as the first argument with the imports given as the second argument.
fn instantiate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let module_id = index_arg(scope, call, 0)?;
    let list = call.arg(scope, 1);
    let Some(module) = host(|host| host.modules.get(module_id).cloned()) else {
        return Err(failure("WASM_LINK", "invalid module handle"));
    };
    let mut externs = Vec::new();
    for (position, import) in module.imports().enumerate() {
        let (kind, value) = descriptor(scope, list, position)?;
        let external = match (kind.as_str(), import.ty()) {
            ("function", ExternType::Func(ty)) => {
                let function = scope.persist(value, 1)?;
                Extern::Func(import_function(&ty, function.id())?)
            }
            ("wfunction", ExternType::Func(_)) => {
                let id = handle_of(scope, value)?;
                match host(|host| host.funcs.get(id).copied()) {
                    Some(func) => Extern::Func(func),
                    None => return Err(failure("WASM_LINK", "invalid function handle")),
                }
            }
            ("memory", ExternType::Memory(_)) => {
                let id = handle_of(scope, value)?;
                match host(|host| host.memories.get(id).map(|record| record.memory)) {
                    Some(memory) => Extern::Memory(memory),
                    None => return Err(failure("WASM_LINK", "invalid memory handle")),
                }
            }
            ("table", ExternType::Table(_)) => {
                let id = handle_of(scope, value)?;
                match host(|host| host.tables.get(id).copied()) {
                    Some(table) => Extern::Table(table),
                    None => return Err(failure("WASM_LINK", "invalid table handle")),
                }
            }
            ("global", ExternType::Global(_)) => {
                let id = handle_of(scope, value)?;
                match host(|host| host.globals.get(id).copied()) {
                    Some(global) => Extern::Global(global),
                    None => return Err(failure("WASM_LINK", "invalid global handle")),
                }
            }
            ("number", ExternType::Global(ty)) => {
                let content = ty.content().clone();
                let initial = to_val(scope, &content, value)?;
                let global = Global::new(
                    store(),
                    GlobalType::new(content, Mutability::Const),
                    initial,
                )
                .map_err(|error| failure("WASM_LINK", format!("{error}")))?;
                Extern::Global(global)
            }
            (_, other) => {
                return Err(failure(
                    "WASM_LINK",
                    format!(
                        "Import #{position} \"{}\" \"{}\": {} import requires a matching value",
                        import.module(),
                        import.name(),
                        kind_name(&other)
                    ),
                ));
            }
        };
        externs.push(external);
    }
    let created = with_scope(scope, || Instance::new(store(), &module, &externs));
    let instance = match created {
        Ok(instance) => instance,
        Err(error) => {
            if PENDING.with(|cell| cell.borrow().is_some())
                || error.downcast_ref::<Trap>().is_some()
            {
                return Err(call_failure(&error));
            }
            let text = format!("{error:#}");
            return Err(failure(
                "WASM_LINK",
                text.lines().next().unwrap_or("link error").to_owned(),
            ));
        }
    };
    let exports = scope.new_array()?;
    for (position, export) in module.exports().enumerate() {
        let Some(external) = instance.get_export(&mut *store(), export.name()) else {
            continue;
        };
        let entry = scope.new_array()?;
        let name = scope.string(export.name())?;
        scope.set(entry, PropertyKey::Index(0), name)?;
        let (kind, id, extra) = match external {
            Extern::Func(func) => {
                let count = func.ty(&*store()).params().len();
                ("function", register_func(func), count)
            }
            Extern::Memory(memory) => ("memory", register_memory(memory), 0),
            Extern::Table(table) => ("table", register_table(table), 0),
            Extern::Global(global) => ("global", register_global(global), 0),
            _ => continue,
        };
        let kind_value = scope.string(kind)?;
        scope.set(entry, PropertyKey::Index(1), kind_value)?;
        let id_value = scope.number(id as f64);
        scope.set(entry, PropertyKey::Index(2), id_value)?;
        let extra_value = scope.number(extra as f64);
        scope.set(entry, PropertyKey::Index(3), extra_value)?;
        scope.set(
            exports,
            PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(position)),
            entry,
        )?;
    }
    Ok(exports)
}

/// Calls the function given as the first argument with the remaining arguments.
fn func_call(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let id = index_arg(scope, call, 0)?;
    let arguments = call.arg(scope, 1);
    let Some(func) = host(|host| host.funcs.get(id).copied()) else {
        return Err(failure("WASM_RUNTIME", "invalid function handle"));
    };
    let ty = func.ty(&*store());
    let params: Vec<ValType> = ty.params().collect();
    let results: Vec<ValType> = ty.results().collect();
    let mut values = Vec::with_capacity(params.len());
    for (position, param) in params.iter().enumerate() {
        let item = scope.get(
            arguments,
            PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(position)),
        )?;
        values.push(to_val(scope, param, item)?);
    }
    let mut out: Vec<Val> = results.iter().map(zero).collect();
    let outcome = with_scope(scope, || func.call(store(), &values, &mut out));
    if let Err(error) = outcome {
        return Err(call_failure(&error));
    }
    match out.as_slice() {
        [] => Ok(scope.undefined()),
        [only] => from_val(scope, only),
        _ => {
            let mut items = Vec::with_capacity(out.len());
            for value in &out {
                items.push(from_val(scope, value)?);
            }
            scope.new_array_from(&items)
        }
    }
}

// Memories.

/// Creates a memory from the descriptor given as the first argument.
fn memory_new(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let initial = num_traits::AsPrimitive::<u32>::as_(number_arg(scope, call, 0)?);
    let maximum = call.arg(scope, 1);
    let maximum = match scope.kind(maximum) {
        ValueKind::Undefined | ValueKind::Null => None,
        _ => Some(num_traits::AsPrimitive::<u32>::as_(
            scope.to_number(maximum)?,
        )),
    };
    let range = |error: wasmtime::Error| {
        errors::node_error(ErrorKind::RangeError, "WASM_RANGE", format!("{error}"))
    };
    let ty = MemoryType::new(initial, maximum).map_err(range)?;
    let memory = Memory::new(store(), ty).map_err(range)?;
    Ok(scope.number(register_memory(memory) as f64))
}

/// The bytes of a memory, exposed to an `ArrayBuffer`.
struct MemoryBytes {
    pointer: *mut u8,
    length: usize,
}

// SAFETY: the base address of a memory does not move while the memory lives,
// and the memory lives as long as the store, which is never freed.
unsafe impl nurt_js::ExternalBytes for MemoryBytes {
    /// Returns the bytes of the memory as a mutable slice.
    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: see above; the length is the size of the memory when the
        // buffer was created.
        unsafe { std::slice::from_raw_parts_mut(self.pointer, self.length) }
    }
}

/// Returns the buffer that exposes the bytes of the memory.
fn memory_buffer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let id = index_arg(scope, call, 0)?;
    let Some((memory, buffer)) = host(|host| {
        host.memories
            .get(id)
            .map(|record| (record.memory, record.buffer))
    }) else {
        return Err(failure("WASM_RUNTIME", "invalid memory handle"));
    };
    let size = memory.data_size(&*store());
    if let Some((reference, covered)) = buffer {
        let kept = scope.persistent_get(nurt_js::Persistent::from_raw(reference));
        if let Some(existing) = kept {
            if covered == size {
                return Ok(existing);
            }
            scope.detach_array_buffer(existing)?;
        }
        scope.persistent_delete(nurt_js::Persistent::from_raw(reference));
    }
    let owner = MemoryBytes {
        pointer: memory.data_ptr(&*store()),
        length: size,
    };
    let value = scope.new_external_array_buffer(Box::new(owner))?;
    let reference = scope.persist(value, 1)?;
    host(|host| {
        if let Some(record) = host.memories.get_mut(id) {
            record.buffer = Some((reference.id(), size));
        }
    });
    Ok(value)
}

/// Grows the memory by the number of pages given as the second argument.
fn memory_grow(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let id = index_arg(scope, call, 0)?;
    let delta = num_traits::AsPrimitive::<u64>::as_(number_arg(scope, call, 1)?);
    let Some(memory) = host(|host| host.memories.get(id).map(|record| record.memory)) else {
        return Err(failure("WASM_RUNTIME", "invalid memory handle"));
    };
    match memory.grow(store(), delta) {
        Ok(previous) => Ok(scope.number(previous as f64)),
        Err(_) => Err(errors::node_error(
            ErrorKind::RangeError,
            "WASM_RANGE",
            "WebAssembly.Memory.grow(): Maximum memory size exceeded",
        )),
    }
}

// Tables.

/// Creates a table from the descriptor given as the first argument.
fn table_new(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let initial = num_traits::AsPrimitive::<u32>::as_(number_arg(scope, call, 0)?);
    let maximum = call.arg(scope, 1);
    let maximum = match scope.kind(maximum) {
        ValueKind::Undefined | ValueKind::Null => None,
        _ => Some(num_traits::AsPrimitive::<u32>::as_(
            scope.to_number(maximum)?,
        )),
    };
    let range = |error: wasmtime::Error| {
        errors::node_error(ErrorKind::RangeError, "WASM_RANGE", format!("{error}"))
    };
    let ty = TableType::new(RefType::FUNCREF, initial, maximum).map_err(range)?;
    let table = Table::new(store(), ty, Ref::Func(None)).map_err(range)?;
    Ok(scope.number(register_table(table) as f64))
}

/// Returns the table given as the first argument.
fn table_of(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Table> {
    let id = index_arg(scope, call, 0)?;
    host(|host| host.tables.get(id).copied())
        .ok_or_else(|| failure("WASM_RUNTIME", "invalid table handle"))
}

/// Returns the element of the table at the given index.
fn table_get(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let table = table_of(scope, call)?;
    let index = num_traits::AsPrimitive::<u64>::as_(number_arg(scope, call, 1)?);
    match table.get(store(), index) {
        Some(Ref::Func(Some(func))) => {
            let id = register_func(func);
            let count = func.ty(&*store()).params().len();
            let items = [scope.number(id as f64), scope.number(count as f64)];
            scope.new_array_from(&items)
        }
        Some(_) => Ok(scope.null()),
        None => Err(errors::node_error(
            ErrorKind::RangeError,
            "WASM_RANGE",
            "WebAssembly.Table.get(): invalid address",
        )),
    }
}

/// Sets the element of the table at the given index.
fn table_set(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let table = table_of(scope, call)?;
    let index = num_traits::AsPrimitive::<u64>::as_(number_arg(scope, call, 1)?);
    let target = call.arg(scope, 2);
    let reference = match scope.kind(target) {
        ValueKind::Null | ValueKind::Undefined => Ref::Func(None),
        _ => {
            let id = num_traits::AsPrimitive::<usize>::as_(scope.to_number(target)?);
            match host(|host| host.funcs.get(id).copied()) {
                Some(func) => Ref::Func(Some(func)),
                None => return Err(failure("WASM_RUNTIME", "invalid function handle")),
            }
        }
    };
    table.set(store(), index, reference).map_err(|_| {
        errors::node_error(
            ErrorKind::RangeError,
            "WASM_RANGE",
            "WebAssembly.Table.set(): invalid address",
        )
    })?;
    Ok(scope.undefined())
}

/// Grows the table by the number of elements given as the second argument.
fn table_grow(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let table = table_of(scope, call)?;
    let delta = num_traits::AsPrimitive::<u64>::as_(number_arg(scope, call, 1)?);
    match table.grow(store(), delta, Ref::Func(None)) {
        Ok(previous) => Ok(scope.number(previous as f64)),
        Err(_) => Err(errors::node_error(
            ErrorKind::RangeError,
            "WASM_RANGE",
            "WebAssembly.Table.grow(): failed to grow table",
        )),
    }
}

/// Returns the length of the table.
fn table_length(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let table = table_of(scope, call)?;
    let size = table.size(&*store());
    Ok(scope.number(size as f64))
}

// Globals.

/// Returns the value type with the given name when it exists.
fn value_type(name: &str) -> Option<ValType> {
    match name {
        "i32" => Some(ValType::I32),
        "i64" => Some(ValType::I64),
        "f32" => Some(ValType::F32),
        "f64" => Some(ValType::F64),
        _ => None,
    }
}

/// Creates a global from the descriptor and the value given in the arguments.
fn global_new(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let mutable = call.arg(scope, 1);
    let mutable = scope.to_boolean(mutable);
    let initial = call.arg(scope, 2);
    let Some(ty) = value_type(&name) else {
        return Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_INVALID_ARG_VALUE",
            "WebAssembly.Global(): Descriptor property 'value' must be a WebAssembly type",
        ));
    };
    let value = if matches!(scope.kind(initial), ValueKind::Undefined) {
        zero(&ty)
    } else {
        to_val(scope, &ty, initial)?
    };
    let mutability = if mutable {
        Mutability::Var
    } else {
        Mutability::Const
    };
    match Global::new(store(), GlobalType::new(ty, mutability), value) {
        Ok(global) => Ok(scope.number(register_global(global) as f64)),
        Err(error) => Err(failure("WASM_RUNTIME", format!("{error}"))),
    }
}

/// Returns the global given as the first argument.
fn global_of(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Global> {
    let id = index_arg(scope, call, 0)?;
    host(|host| host.globals.get(id).copied())
        .ok_or_else(|| failure("WASM_RUNTIME", "invalid global handle"))
}

/// Returns the value of the global.
fn global_get(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let global = global_of(scope, call)?;
    let value = global.get(store());
    from_val(scope, &value)
}

/// Sets the value of the global.
fn global_set(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let global = global_of(scope, call)?;
    let ty = global.ty(&*store());
    if ty.mutability() == Mutability::Const {
        return Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_INVALID_ARG_VALUE",
            "WebAssembly.Global.value: Can't set the value of an immutable global.",
        ));
    }
    let item = call.arg(scope, 1);
    let value = to_val(scope, ty.content(), item)?;
    global
        .set(store(), value)
        .map_err(|error| failure("WASM_RUNTIME", format!("{error}")))?;
    Ok(scope.undefined())
}

/// Returns the type of the global.
fn global_type(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let global = global_of(scope, call)?;
    let ty = global.ty(&*store());
    let object = scope.new_object()?;
    scope.set_string(object, "value", type_name(ty.content()))?;
    scope.set_bool(object, "mutable", ty.mutability() == Mutability::Var)?;
    Ok(object)
}

/// Runs `action` over the bytes of the memory `id`.
pub(crate) fn with_memory<R>(id: usize, action: impl FnOnce(&mut [u8]) -> R) -> Option<R> {
    let memory = host(|host| host.memories.get(id).map(|record| record.memory))?;
    let length = memory.data_size(&*store());
    let pointer = memory.data_ptr(&*store());
    // SAFETY: the base address of a memory does not move and the length was
    // read on the previous lines; the caller does not call into the module meanwhile.
    let bytes = unsafe { std::slice::from_raw_parts_mut(pointer, length) };
    Some(action(bytes))
}

/// The `WebAssembly` namespace. It is the body of a function with the
/// parameter `native` (the functions of this binding) that returns the
/// namespace object.
const WEBASSEMBLY_SOURCE: &str = r##"
'use strict';
const kHandle = Symbol.for('nurt.wasm.handle');
const { defineProperty, freeze } = Object;

function defineError(name) {
  const E = class extends Error {};
  defineProperty(E, 'name', { value: name, configurable: true });
  defineProperty(E.prototype, 'name', { value: name, writable: true, configurable: true });
  return E;
}
const CompileError = defineError('CompileError');
const LinkError = defineError('LinkError');
const RuntimeError = defineError('RuntimeError');

function convert(error, prefix) {
  switch (error && error.code) {
    case 'WASM_COMPILE': return new CompileError(prefix + error.message);
    case 'WASM_LINK': return new LinkError(prefix + error.message);
    case 'WASM_RUNTIME': return new RuntimeError(error.message);
    default: return error;
  }
}

function guard(prefix, action) {
  try {
    return action();
  } catch (error) {
    throw convert(error, prefix);
  }
}

function brand(Class, tag) {
  defineProperty(Class.prototype, Symbol.toStringTag, { value: tag, configurable: true });
}

function toBytes(source, prefix) {
  if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) return source;
  if (typeof SharedArrayBuffer !== 'undefined' && source instanceof SharedArrayBuffer) return source;
  throw new TypeError(prefix + 'Argument 0 must be a buffer source');
}

function requireNew(target, name) {
  if (target === undefined) throw new TypeError("WebAssembly." + name + " must be invoked with 'new'");
}

function setHandle(object, id) {
  defineProperty(object, kHandle, { value: id });
}

// Functions.
const functions = new Map();
function wrapFunction(id, count) {
  let wrapper = functions.get(id);
  if (wrapper !== undefined) return wrapper;
  wrapper = (...args) => native.funcCall(id, args);
  defineProperty(wrapper, 'name', { value: String(id), configurable: true });
  defineProperty(wrapper, 'length', { value: count, configurable: true });
  setHandle(wrapper, id);
  functions.set(id, wrapper);
  return wrapper;
}

// Modules.
const moduleData = new WeakMap();
function moduleOf(value, prefix) {
  const data = moduleData.get(value);
  if (data === undefined) throw new TypeError(prefix + 'Argument 0 must be a WebAssembly.Module');
  return data;
}
class Module {
  constructor(bytes) {
    requireNew(new.target, 'Module');
    const prefix = 'WebAssembly.Module(): ';
    const id = guard(prefix, () => native.moduleCompile(toBytes(bytes, prefix)));
    moduleData.set(this, { id, info: native.moduleInfo(id) });
  }

  static imports(module) {
    return moduleOf(module, 'WebAssembly.Module.imports(): ').info.imports.map((item) => ({ ...item }));
  }

  static exports(module) {
    return moduleOf(module, 'WebAssembly.Module.exports(): ').info.exports.map((item) => ({ ...item }));
  }

  static customSections(module) {
    moduleOf(module, 'WebAssembly.Module.customSections(): ');
    return [];
  }
}
brand(Module, 'WebAssembly.Module');

// Memories.
const memories = new Map();
function limit(descriptor, name, prefix) {
  const value = descriptor[name];
  if (value === undefined) return undefined;
  const number = Number(value);
  if (!Number.isFinite(number) || number < 0 || number > 4294967295) {
    throw new TypeError(prefix + "Property '" + name + "': value " + String(value) + ' is out of range');
  }
  return Math.trunc(number);
}
class Memory {
  constructor(descriptor) {
    requireNew(new.target, 'Memory');
    const prefix = 'WebAssembly.Memory(): ';
    if (descriptor === null || typeof descriptor !== 'object') {
      throw new TypeError(prefix + 'Argument 0 must be a memory descriptor');
    }
    const initial = limit(descriptor, 'initial', prefix);
    if (initial === undefined) throw new TypeError(prefix + "Property 'initial' is required");
    const maximum = limit(descriptor, 'maximum', prefix);
    const id = guard(prefix, () => native.memoryNew(initial, maximum));
    setHandle(this, id);
    memories.set(id, this);
  }

  get buffer() {
    return native.memoryBuffer(this[kHandle]);
  }

  grow(delta) {
    return native.memoryGrow(this[kHandle], Number(delta));
  }
}
brand(Memory, 'WebAssembly.Memory');
function wrapMemory(id) {
  let memory = memories.get(id);
  if (memory === undefined) {
    memory = Object.create(Memory.prototype);
    setHandle(memory, id);
    memories.set(id, memory);
  }
  return memory;
}

// Tables.
const tables = new Map();
class Table {
  constructor(descriptor) {
    requireNew(new.target, 'Table');
    const prefix = 'WebAssembly.Table(): ';
    if (descriptor === null || typeof descriptor !== 'object') {
      throw new TypeError(prefix + 'Argument 0 must be a table descriptor');
    }
    if (descriptor.element !== 'anyfunc' && descriptor.element !== 'funcref') {
      throw new TypeError(prefix + "Descriptor property 'element' must be a WebAssembly reference type");
    }
    const initial = limit(descriptor, 'initial', prefix);
    if (initial === undefined) throw new TypeError(prefix + "Property 'initial' is required");
    const id = guard(prefix, () => native.tableNew(initial, limit(descriptor, 'maximum', prefix)));
    setHandle(this, id);
    tables.set(id, this);
  }

  get length() {
    return native.tableLength(this[kHandle]);
  }

  get(index) {
    const entry = native.tableGet(this[kHandle], Number(index));
    return entry === null ? null : wrapFunction(entry[0], entry[1]);
  }

  set(index, value = null) {
    if (value !== null && (typeof value !== 'function' || value[kHandle] === undefined)) {
      throw new TypeError('WebAssembly.Table.set(): Argument 1 is invalid for table: function-typed object expected');
    }
    native.tableSet(this[kHandle], Number(index), value === null ? null : value[kHandle]);
  }

  grow(delta) {
    return native.tableGrow(this[kHandle], Number(delta));
  }
}
brand(Table, 'WebAssembly.Table');
function wrapTable(id) {
  let table = tables.get(id);
  if (table === undefined) {
    table = Object.create(Table.prototype);
    setHandle(table, id);
    tables.set(id, table);
  }
  return table;
}

// Globals.
const globals = new Map();
class Global {
  constructor(descriptor, value) {
    requireNew(new.target, 'Global');
    const prefix = 'WebAssembly.Global(): ';
    if (descriptor === null || typeof descriptor !== 'object') {
      throw new TypeError(prefix + 'Argument 0 must be a global descriptor');
    }
    const id = native.globalNew(String(descriptor.value), !!descriptor.mutable, value);
    setHandle(this, id);
    globals.set(id, this);
  }

  get value() {
    return native.globalGet(this[kHandle]);
  }

  set value(value) {
    native.globalSet(this[kHandle], value);
  }

  valueOf() {
    return native.globalGet(this[kHandle]);
  }
}
brand(Global, 'WebAssembly.Global');
function wrapGlobal(id) {
  let global = globals.get(id);
  if (global === undefined) {
    global = Object.create(Global.prototype);
    setHandle(global, id);
    globals.set(id, global);
  }
  return global;
}

// Instances.
function isObject(value) {
  return value !== null && (typeof value === 'object' || typeof value === 'function');
}
function resolveImports(imports, importObject, prefix) {
  if (imports.length > 0 && !isObject(importObject)) {
    throw new TypeError(prefix + 'Imports argument must be present and must be an object');
  }
  return imports.map((item, index) => {
    const space = importObject[item.module];
    const where = prefix + 'Import #' + index + ' "' + item.module + '"';
    if (!isObject(space)) throw new TypeError(where + ': module is not an object or function');
    const value = space[item.name];
    const label = where + ' "' + item.name + '": ';
    switch (item.kind) {
      case 'function':
        if (typeof value !== 'function') throw new LinkError(label + 'function import requires a callable');
        return value[kHandle] === undefined ? ['function', value] : ['wfunction', value[kHandle]];
      case 'memory':
        if (!(value instanceof Memory)) throw new LinkError(label + 'memory import must be a WebAssembly.Memory object');
        return ['memory', value[kHandle]];
      case 'table':
        if (!(value instanceof Table)) throw new LinkError(label + 'table import requires a WebAssembly.Table');
        return ['table', value[kHandle]];
      default:
        if (value instanceof Global) return ['global', value[kHandle]];
        if (typeof value === 'number' || typeof value === 'bigint') return ['number', value];
        throw new LinkError(label + 'global import must be a number, valid Wasm reference, or WebAssembly.Global object');
    }
  });
}
const instanceExports = new WeakMap();
class Instance {
  constructor(module, importObject) {
    requireNew(new.target, 'Instance');
    const prefix = 'WebAssembly.Instance(): ';
    const data = moduleOf(module, prefix);
    const descriptors = resolveImports(data.info.imports, importObject, prefix);
    const list = guard(prefix, () => native.instantiate(data.id, descriptors));
    const exports = Object.create(null);
    for (const [name, kind, id, extra] of list) {
      switch (kind) {
        case 'function': exports[name] = wrapFunction(id, extra); break;
        case 'memory': exports[name] = wrapMemory(id); break;
        case 'table': exports[name] = wrapTable(id); break;
        default: exports[name] = wrapGlobal(id);
      }
    }
    instanceExports.set(this, freeze(exports));
  }

  get exports() {
    return instanceExports.get(this);
  }
}
brand(Instance, 'WebAssembly.Instance');

// The functions of the namespace.
function validate(source) {
  return native.validate(toBytes(source, 'WebAssembly.validate(): '));
}

function compile(source) {
  return new Promise((resolve) => resolve(new Module(source)));
}

function instantiate(source, importObject) {
  return new Promise((resolve) => {
    if (source instanceof Module) {
      resolve(new Instance(source, importObject));
    } else {
      const module = new Module(source);
      resolve({ module, instance: new Instance(module, importObject) });
    }
  });
}

const WebAssembly = {};
for (const [name, value] of Object.entries({
  Module, Instance, Memory, Table, Global, CompileError, LinkError, RuntimeError, validate, compile, instantiate,
})) {
  defineProperty(WebAssembly, name, { value, writable: true, configurable: true });
}
defineProperty(WebAssembly, Symbol.toStringTag, { value: 'WebAssembly', configurable: true });
return WebAssembly;
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "validate", 1, validate)?;
    scope.set_method(exports, "moduleCompile", 1, module_compile)?;
    scope.set_method(exports, "moduleInfo", 1, module_info)?;
    scope.set_method(exports, "instantiate", 2, instantiate)?;
    scope.set_method(exports, "funcCall", 2, func_call)?;
    scope.set_method(exports, "memoryNew", 2, memory_new)?;
    scope.set_method(exports, "memoryBuffer", 1, memory_buffer)?;
    scope.set_method(exports, "memoryGrow", 2, memory_grow)?;
    scope.set_method(exports, "tableNew", 2, table_new)?;
    scope.set_method(exports, "tableGet", 2, table_get)?;
    scope.set_method(exports, "tableSet", 3, table_set)?;
    scope.set_method(exports, "tableGrow", 2, table_grow)?;
    scope.set_method(exports, "tableLength", 1, table_length)?;
    scope.set_method(exports, "globalNew", 3, global_new)?;
    scope.set_method(exports, "globalGet", 1, global_get)?;
    scope.set_method(exports, "globalSet", 2, global_set)?;
    scope.set_method(exports, "globalType", 1, global_type)?;
    let page = scope.number(PAGE as f64);
    scope.set_named(exports, "PAGE_SIZE", page)?;
    let factory = scope.compile_function(
        &["native"],
        WEBASSEMBLY_SOURCE,
        &nurt_js::ScriptOptions::new("node:internal/nurt/webassembly").strict(),
    )?;
    let receiver = scope.undefined();
    let namespace = scope.call(factory, receiver, &[exports])?;
    scope.set_named(exports, "WebAssembly", namespace)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
