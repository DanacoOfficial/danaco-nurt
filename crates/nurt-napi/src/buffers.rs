// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/buffers.rs
// Responsibility:   Node-API functions of binary data: ArrayBuffer, typed arrays, DataView and the Buffer class of Node.
// Dependencies:     std, nurt_js, crate::env, crate::types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binary data.

use std::cell::Cell;
use std::ffi::{c_int, c_void};
use std::rc::Rc;

use nurt_js::{ExternalBytes, ObjectClass, PropertyKey, Scope, Thrown, TypedArrayKind, Value};

use crate::env::{Env, arg, entry, entry_js, out, out_opt, to_napi};
use crate::types::{napi_env, napi_finalize, napi_status, napi_value, status};

/// Memory of an add-on behind an external `ArrayBuffer`.
struct AddonMemory {
    pointer: *mut u8,
    length: usize,
}

#[allow(
    unsafe_code,
    reason = "the add-on owns the memory and keeps it at a fixed address"
)]
// SAFETY: the add-on guarantees that the memory stays valid and fixed until
// its finalizer runs, which happens after the buffer was collected.
unsafe impl ExternalBytes for AddonMemory {
    /// Returns the bytes the add-on passed, or an empty slice when there are none.
    fn bytes(&mut self) -> &mut [u8] {
        if self.length == 0 || self.pointer.is_null() {
            return &mut [];
        }
        // SAFETY: the add-on passed `length` bytes at `pointer`.
        unsafe { std::slice::from_raw_parts_mut(self.pointer, self.length) }
    }
}

/// Address of the bytes of a buffer or a view; null for an empty one.
fn data_pointer(scope: &mut dyn Scope, value: Value) -> *mut c_void {
    scope
        .raw_bytes(value)
        .map_or(std::ptr::null_mut(), |raw| raw.ptr.cast::<c_void>())
}

/// Maps the Node-API code of a typed array to its kind, or `None` for an unknown code.
fn typed_kind(code: c_int) -> Option<TypedArrayKind> {
    Some(match code {
        0 => TypedArrayKind::Int8,
        1 => TypedArrayKind::Uint8,
        2 => TypedArrayKind::Uint8Clamped,
        3 => TypedArrayKind::Int16,
        4 => TypedArrayKind::Uint16,
        5 => TypedArrayKind::Int32,
        6 => TypedArrayKind::Uint32,
        7 => TypedArrayKind::Float32,
        8 => TypedArrayKind::Float64,
        9 => TypedArrayKind::BigInt64,
        10 => TypedArrayKind::BigUint64,
        11 => TypedArrayKind::Float16,
        _ => return None,
    })
}

/// Maps the kind of a typed array to its Node-API code.
fn typed_code(kind: TypedArrayKind) -> c_int {
    match kind {
        TypedArrayKind::Int8 => 0,
        TypedArrayKind::Uint8 => 1,
        TypedArrayKind::Uint8Clamped => 2,
        TypedArrayKind::Int16 => 3,
        TypedArrayKind::Uint16 => 4,
        TypedArrayKind::Int32 => 5,
        TypedArrayKind::Uint32 => 6,
        TypedArrayKind::Float32 => 7,
        TypedArrayKind::Float64 => 8,
        TypedArrayKind::BigInt64 => 9,
        TypedArrayKind::BigUint64 => 10,
        TypedArrayKind::Float16 => 11,
    }
}

/// Creates an `ArrayBuffer` over add-on memory and registers the finalizer.
fn external_array_buffer(
    env: napi_env,
    env_ref: &Env,
    scope: &mut dyn Scope,
    data: *mut c_void,
    length: usize,
    finalize: napi_finalize,
    hint: *mut c_void,
) -> Result<Value, napi_status> {
    let memory = AddonMemory {
        pointer: data.cast::<u8>(),
        length,
    };
    let buffer = env_ref.js(scope.new_external_array_buffer(Box::new(memory)))?;
    if finalize.is_some() {
        let (env_address, data_address, hint_address) =
            (env as usize, data as usize, hint as usize);
        let live = Rc::new(Cell::new(true));
        env_ref.js(scope.add_finalizer(
            buffer,
            Box::new(move |scope: &mut dyn Scope| {
                if live.get() {
                    Env::run_finalizer(
                        env_address as napi_env,
                        scope,
                        finalize,
                        data_address as *mut c_void,
                        hint_address as *mut c_void,
                    );
                }
            }),
        ))?;
    }
    Ok(buffer)
}

// The section holds the ArrayBuffer functions.

/// `napi_create_arraybuffer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_arraybuffer(
    env: napi_env,
    length: usize,
    data: *mut *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let buffer = env_ref.js(scope.new_array_buffer(length))?;
        out_opt(data, data_pointer(scope, buffer));
        out(result, to_napi(buffer))
    })
}

/// `napi_create_external_arraybuffer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_external_arraybuffer(
    env: napi_env,
    data: *mut c_void,
    length: usize,
    finalize: napi_finalize,
    hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let buffer = external_array_buffer(env, env_ref, scope, data, length, finalize, hint)?;
        out(result, to_napi(buffer))
    })
}

/// `napi_get_arraybuffer_info`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_arraybuffer_info(
    env: napi_env,
    value: napi_value,
    data: *mut *mut c_void,
    length: *mut usize,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        if !matches!(
            scope.object_class(value),
            Some(ObjectClass::ArrayBuffer | ObjectClass::SharedArrayBuffer)
        ) {
            return Err(status::INVALID_ARG);
        }
        let size = scope.buffer_length(value).unwrap_or(0);
        out_opt(data, data_pointer(scope, value));
        out_opt(length, size);
        Ok(())
    })
}

/// `napi_detach_arraybuffer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_detach_arraybuffer(env: napi_env, value: napi_value) -> napi_status {
    entry(env, |env_ref, scope| {
        let value = arg(value)?;
        if scope.object_class(value) != Some(ObjectClass::ArrayBuffer) {
            return Err(status::ARRAYBUFFER_EXPECTED);
        }
        env_ref
            .js(scope.detach_array_buffer(value))
            .map_err(|_| status::DETACHABLE_ARRAYBUFFER_EXPECTED)
    })
}

/// `napi_is_detached_arraybuffer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_detached_arraybuffer(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let detached =
            scope.object_class(value) == Some(ObjectClass::ArrayBuffer) && scope.is_detached(value);
        out(result, detached)
    })
}

// The section holds the typed arrays and DataView.

/// `napi_create_typedarray`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_typedarray(
    env: napi_env,
    kind: c_int,
    length: usize,
    buffer: napi_value,
    byte_offset: usize,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let buffer = arg(buffer)?;
        if !matches!(
            scope.object_class(buffer),
            Some(ObjectClass::ArrayBuffer | ObjectClass::SharedArrayBuffer)
        ) {
            return Err(status::INVALID_ARG);
        }
        let kind = typed_kind(kind).ok_or(status::INVALID_ARG)?;
        let size = kind.element_size();
        if !byte_offset.is_multiple_of(size) {
            env_ref.throw(Thrown::range_error_with_code(
                "ERR_NAPI_INVALID_TYPEDARRAY_ALIGNMENT",
                format!(
                    "start offset of {} should be a multiple of {size}",
                    kind.constructor_name()
                ),
            ));
            return Err(status::PENDING_EXCEPTION);
        }
        let total = scope.buffer_length(buffer).unwrap_or(0);
        if length
            .checked_mul(size)
            .and_then(|bytes| bytes.checked_add(byte_offset))
            .is_none_or(|end| end > total)
        {
            env_ref.throw(Thrown::range_error_with_code(
                "ERR_NAPI_INVALID_TYPEDARRAY_LENGTH",
                "Invalid typed array length",
            ));
            return Err(status::PENDING_EXCEPTION);
        }
        let array = env_ref.js(scope.new_typed_array(kind, buffer, byte_offset, length))?;
        out(result, to_napi(array))
    })
}

/// `napi_get_typedarray_info`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_typedarray_info(
    env: napi_env,
    value: napi_value,
    kind: *mut c_int,
    length: *mut usize,
    data: *mut *mut c_void,
    buffer: *mut napi_value,
    byte_offset: *mut usize,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let info = scope.view_info(value).ok_or(status::INVALID_ARG)?;
        let element = info.kind.ok_or(status::INVALID_ARG)?;
        out_opt(kind, typed_code(element));
        out_opt(length, info.length);
        out_opt(data, data_pointer(scope, value));
        out_opt(buffer, to_napi(info.buffer));
        out_opt(byte_offset, info.byte_offset);
        Ok(())
    })
}

/// `napi_create_dataview`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_dataview(
    env: napi_env,
    byte_length: usize,
    buffer: napi_value,
    byte_offset: usize,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let buffer = arg(buffer)?;
        if !matches!(
            scope.object_class(buffer),
            Some(ObjectClass::ArrayBuffer | ObjectClass::SharedArrayBuffer)
        ) {
            return Err(status::INVALID_ARG);
        }
        let total = scope.buffer_length(buffer).unwrap_or(0);
        if byte_offset
            .checked_add(byte_length)
            .is_none_or(|end| end > total)
        {
            env_ref.throw(Thrown::range_error_with_code(
                "ERR_NAPI_INVALID_DATAVIEW_ARGS",
                "byte_offset + byte_length should be less than or equal to the size in bytes of the array passed in",
            ));
            return Err(status::PENDING_EXCEPTION);
        }
        let view = env_ref.js(scope.new_data_view(buffer, byte_offset, byte_length))?;
        out(result, to_napi(view))
    })
}

/// `napi_get_dataview_info`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_dataview_info(
    env: napi_env,
    value: napi_value,
    byte_length: *mut usize,
    data: *mut *mut c_void,
    buffer: *mut napi_value,
    byte_offset: *mut usize,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        if scope.object_class(value) != Some(ObjectClass::DataView) {
            return Err(status::INVALID_ARG);
        }
        let info = scope.view_info(value).ok_or(status::INVALID_ARG)?;
        out_opt(byte_length, info.byte_length);
        out_opt(data, data_pointer(scope, value));
        out_opt(buffer, to_napi(info.buffer));
        out_opt(byte_offset, info.byte_offset);
        Ok(())
    })
}

// The section holds the Buffer class of Node.

/// A `Buffer` over the whole of `array_buffer`: `Buffer.from(arrayBuffer, 0, length)`,
/// or a `Uint8Array` before the `Buffer` global exists.
fn buffer_over(
    env_ref: &Env,
    scope: &mut dyn Scope,
    array_buffer: Value,
    length: usize,
) -> Result<Value, napi_status> {
    let global = scope.global();
    let constructor = env_ref.js(scope.get(global, PropertyKey::Name("Buffer")))?;
    if scope.is_callable(constructor) {
        let from = env_ref.js(scope.get(constructor, PropertyKey::Name("from")))?;
        if scope.is_callable(from) {
            let offset = scope.number(0.0);
            let size = scope.number(length as f64);
            return env_ref.js(scope.call(from, constructor, &[array_buffer, offset, size]));
        }
    }
    env_ref.js(scope.new_typed_array(TypedArrayKind::Uint8, array_buffer, 0, length))
}

/// `napi_create_buffer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_buffer(
    env: napi_env,
    length: usize,
    data: *mut *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let array_buffer = env_ref.js(scope.new_array_buffer(length))?;
        let buffer = buffer_over(env_ref, scope, array_buffer, length)?;
        out_opt(data, data_pointer(scope, buffer));
        out(result, to_napi(buffer))
    })
}

/// `napi_create_buffer_copy`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_buffer_copy(
    env: napi_env,
    length: usize,
    source: *const c_void,
    data: *mut *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let bytes = if length == 0 {
            Vec::new()
        } else {
            if source.is_null() {
                return Err(status::INVALID_ARG);
            }
            // SAFETY: the add-on passed `length` readable bytes.
            unsafe { std::slice::from_raw_parts(source.cast::<u8>(), length) }.to_vec()
        };
        let array_buffer = env_ref.js(scope.new_array_buffer_from_vec(bytes))?;
        let buffer = buffer_over(env_ref, scope, array_buffer, length)?;
        out_opt(data, data_pointer(scope, buffer));
        out(result, to_napi(buffer))
    })
}

/// `napi_create_external_buffer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_external_buffer(
    env: napi_env,
    length: usize,
    data: *mut c_void,
    finalize: napi_finalize,
    hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let array_buffer =
            external_array_buffer(env, env_ref, scope, data, length, finalize, hint)?;
        let buffer = buffer_over(env_ref, scope, array_buffer, length)?;
        out(result, to_napi(buffer))
    })
}

/// `node_api_create_buffer_from_arraybuffer`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_create_buffer_from_arraybuffer(
    env: napi_env,
    array_buffer: napi_value,
    byte_offset: usize,
    byte_length: usize,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let array_buffer = arg(array_buffer)?;
        if scope.object_class(array_buffer) != Some(ObjectClass::ArrayBuffer) {
            return Err(status::ARRAYBUFFER_EXPECTED);
        }
        let total = scope.buffer_length(array_buffer).unwrap_or(0);
        if byte_offset
            .checked_add(byte_length)
            .is_none_or(|end| end > total)
        {
            env_ref.throw(Thrown::range_error_with_code(
                "ERR_OUT_OF_RANGE",
                "The byte offset + length is out of range",
            ));
            return Err(status::PENDING_EXCEPTION);
        }
        let view = env_ref.js(scope.new_typed_array(
            TypedArrayKind::Uint8,
            array_buffer,
            byte_offset,
            byte_length,
        ))?;
        let global = scope.global();
        let constructor = env_ref.js(scope.get(global, PropertyKey::Name("Buffer")))?;
        let result_value = if scope.is_callable(constructor) {
            let prototype = env_ref.js(scope.get(constructor, PropertyKey::Name("prototype")))?;
            env_ref.js(scope.set_prototype(view, prototype))?;
            view
        } else {
            view
        };
        out(result, to_napi(result_value))
    })
}

/// `napi_get_buffer_info`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_buffer_info(
    env: napi_env,
    value: napi_value,
    data: *mut *mut c_void,
    length: *mut usize,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let info = scope.view_info(value).ok_or(status::INVALID_ARG)?;
        out_opt(data, data_pointer(scope, value));
        out_opt(length, info.byte_length);
        Ok(())
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
