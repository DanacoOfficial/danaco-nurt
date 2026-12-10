// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/values.rs
// Responsibility:   Node-API functions of primitive values: creation, reading, type checks, coercion, errors and exceptions.
// Dependencies:     std, nurt_js, crate::env, crate::types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Primitive values, type checks, coercion, errors and exceptions.

use std::ffi::{c_char, c_int, c_void};

use nurt_js::{ErrorKind, ErrorSpec, ObjectClass, PropertyKey, Scope, Thrown, Value, ValueKind};

use crate::env::{
    Outcome, arg, bytes_arg, entry, entry_js, entry_plain, out, out_opt, text_arg, to_napi,
};
use crate::types::{
    napi_env, napi_extended_error_info, napi_status, napi_value, status, valuetype,
};

/// Fails with `expected` unless `value` has the kind `kind`.
pub(crate) fn expect_kind(
    scope: &mut dyn Scope,
    value: Value,
    kind: ValueKind,
    expected: napi_status,
) -> Outcome {
    if scope.kind(value) == kind {
        Ok(())
    } else {
        Err(expected)
    }
}

/// Fails with `napi_object_expected` unless `value` is an object or a function.
pub(crate) fn expect_object(scope: &mut dyn Scope, value: Value) -> Outcome {
    match scope.kind(value) {
        ValueKind::Object | ValueKind::Function | ValueKind::External => Ok(()),
        _ => Err(status::OBJECT_EXPECTED),
    }
}

/// Creates a value and writes it to the result.
fn create(
    env: napi_env,
    result: *mut napi_value,
    make: impl FnOnce(&mut dyn Scope) -> nurt_js::JsResult<Value>,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let value = env_ref.js(make(scope))?;
        out(result, to_napi(value))
    })
}

// The section holds the singleton values.

/// `napi_get_undefined`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_undefined(env: napi_env, result: *mut napi_value) -> napi_status {
    create(env, result, |scope| Ok(scope.undefined()))
}

/// `napi_get_null`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_null(env: napi_env, result: *mut napi_value) -> napi_status {
    create(env, result, |scope| Ok(scope.null()))
}

/// `napi_get_global`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_global(env: napi_env, result: *mut napi_value) -> napi_status {
    create(env, result, |scope| Ok(scope.global()))
}

/// `napi_get_boolean`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_boolean(
    env: napi_env,
    value: bool,
    result: *mut napi_value,
) -> napi_status {
    create(env, result, |scope| Ok(scope.boolean(value)))
}

// The section holds the numbers.

/// `napi_create_int32`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_int32(
    env: napi_env,
    value: i32,
    result: *mut napi_value,
) -> napi_status {
    create(env, result, |scope| Ok(scope.number(f64::from(value))))
}

/// `napi_create_uint32`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_uint32(
    env: napi_env,
    value: u32,
    result: *mut napi_value,
) -> napi_status {
    create(env, result, |scope| Ok(scope.number(f64::from(value))))
}

/// `napi_create_int64`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_int64(
    env: napi_env,
    value: i64,
    result: *mut napi_value,
) -> napi_status {
    create(env, result, |scope| Ok(scope.number(value as f64)))
}

/// `napi_create_double`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_double(
    env: napi_env,
    value: f64,
    result: *mut napi_value,
) -> napi_status {
    create(env, result, |scope| Ok(scope.number(value)))
}

/// Reads the number of the value and passes it to `write`.
fn number_of(env: napi_env, value: napi_value, write: impl FnOnce(f64) -> Outcome) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let number = scope.as_number(value).ok_or(status::NUMBER_EXPECTED)?;
        write(number)
    })
}

/// ECMAScript `ToInt32` of a number; non-finite values are zero.
fn to_int32(number: f64) -> i32 {
    num_traits::AsPrimitive::<i32>::as_(to_uint32(number))
}

/// ECMAScript `ToUint32` of a number; non-finite values are zero.
fn to_uint32(number: f64) -> u32 {
    if !number.is_finite() {
        return 0;
    }
    let truncated = number.trunc();
    let modulus = 4_294_967_296.0_f64;
    let wrapped = truncated.rem_euclid(modulus);
    num_traits::AsPrimitive::<u32>::as_(wrapped)
}

/// `napi_get_value_double`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_double(
    env: napi_env,
    value: napi_value,
    result: *mut f64,
) -> napi_status {
    number_of(env, value, |number| out(result, number))
}

/// `napi_get_value_int32`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_int32(
    env: napi_env,
    value: napi_value,
    result: *mut i32,
) -> napi_status {
    number_of(env, value, |number| out(result, to_int32(number)))
}

/// `napi_get_value_uint32`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_uint32(
    env: napi_env,
    value: napi_value,
    result: *mut u32,
) -> napi_status {
    number_of(env, value, |number| out(result, to_uint32(number)))
}

/// `napi_get_value_int64`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_int64(
    env: napi_env,
    value: napi_value,
    result: *mut i64,
) -> napi_status {
    number_of(env, value, |number| {
        out(
            result,
            if number.is_finite() {
                num_traits::AsPrimitive::<i64>::as_(number)
            } else {
                0
            },
        )
    })
}

/// `napi_get_value_bool`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_bool(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let flag = scope.as_bool(value).ok_or(status::BOOLEAN_EXPECTED)?;
        out(result, flag)
    })
}

// The section holds the bigints.

/// `napi_create_bigint_int64`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_bigint_int64(
    env: napi_env,
    value: i64,
    result: *mut napi_value,
) -> napi_status {
    create(env, result, |scope| scope.bigint_from_i64(value))
}

/// `napi_create_bigint_uint64`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_bigint_uint64(
    env: napi_env,
    value: u64,
    result: *mut napi_value,
) -> napi_status {
    create(env, result, |scope| scope.bigint_from_u64(value))
}

/// `napi_create_bigint_words`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_bigint_words(
    env: napi_env,
    sign_bit: c_int,
    word_count: usize,
    words: *const u64,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        if word_count > i32::MAX as usize {
            return Err(status::INVALID_ARG);
        }
        let slice: &[u64] = if word_count == 0 {
            &[]
        } else {
            if words.is_null() {
                return Err(status::INVALID_ARG);
            }
            // SAFETY: the add-on passed `word_count` words.
            unsafe { std::slice::from_raw_parts(words, word_count) }
        };
        let value = env_ref.js(scope.bigint_from_words(sign_bit != 0, slice))?;
        out(result, to_napi(value))
    })
}

/// Returns the sign and the words of the big integer of the value.
fn bigint_parts(scope: &mut dyn Scope, value: napi_value) -> Result<(bool, Vec<u64>), napi_status> {
    let value = arg(value)?;
    scope.bigint_words(value).ok_or(status::BIGINT_EXPECTED)
}

/// `napi_get_value_bigint_int64`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_bigint_int64(
    env: napi_env,
    value: napi_value,
    result: *mut i64,
    lossless: *mut bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let (number, exact) = scope.as_bigint_i64(value).ok_or(status::BIGINT_EXPECTED)?;
        out(lossless, exact)?;
        out(result, number)
    })
}

/// `napi_get_value_bigint_uint64`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_bigint_uint64(
    env: napi_env,
    value: napi_value,
    result: *mut u64,
    lossless: *mut bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let (negative, words) = bigint_parts(scope, value)?;
        let low = words.first().copied().unwrap_or(0);
        let number = if negative { low.wrapping_neg() } else { low };
        let exact = !negative && words.len() <= 1 || words.iter().all(|word| *word == 0);
        out(lossless, exact)?;
        out(result, number)
    })
}

/// `napi_get_value_bigint_words`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_bigint_words(
    env: napi_env,
    value: napi_value,
    sign_bit: *mut c_int,
    word_count: *mut usize,
    words: *mut u64,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let (negative, digits) = bigint_parts(scope, value)?;
        if word_count.is_null() {
            return Err(status::INVALID_ARG);
        }
        if words.is_null() {
            return out(word_count, digits.len());
        }
        // SAFETY: checked for null above.
        let capacity = unsafe { word_count.read() };
        let copied = capacity.min(digits.len());
        // SAFETY: the add-on passed room for `capacity` words.
        unsafe { std::ptr::copy_nonoverlapping(digits.as_ptr(), words, copied) };
        out_opt(sign_bit, c_int::from(negative));
        out(word_count, digits.len())
    })
}

// The section holds the strings.

/// `napi_create_string_utf8`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_string_utf8(
    env: napi_env,
    text: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let text = text_arg(text, length)?;
        let value = env_ref.js(scope.string(&text))?;
        out(result, to_napi(value))
    })
}

/// `node_api_create_property_key_utf8`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_create_property_key_utf8(
    env: napi_env,
    text: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_create_string_utf8(env, text, length, result)
}

/// `napi_create_string_latin1`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_string_latin1(
    env: napi_env,
    text: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let bytes = bytes_arg(text, length)?;
        let value = env_ref.js(scope.string_from_latin1(bytes))?;
        out(result, to_napi(value))
    })
}

/// `node_api_create_property_key_latin1`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_create_property_key_latin1(
    env: napi_env,
    text: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_create_string_latin1(env, text, length, result)
}

/// Reads the UTF-16 code units that the add-on passed, measuring a NUL-terminated string when the length is automatic.
fn units_arg<'a>(text: *const u16, length: usize) -> Result<&'a [u16], napi_status> {
    if text.is_null() {
        return if length == 0 || length == crate::types::NAPI_AUTO_LENGTH {
            Ok(&[])
        } else {
            Err(status::INVALID_ARG)
        };
    }
    let count = if length == crate::types::NAPI_AUTO_LENGTH {
        let mut count = 0;
        // SAFETY: the add-on passed a NUL-terminated UTF-16 string.
        while unsafe { text.add(count).read() } != 0 {
            count += 1;
        }
        count
    } else {
        length
    };
    // SAFETY: the add-on passed `count` readable units.
    Ok(unsafe { std::slice::from_raw_parts(text, count) })
}

/// `napi_create_string_utf16`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_string_utf16(
    env: napi_env,
    text: *const u16,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let units = units_arg(text, length)?;
        let value = env_ref.js(scope.string_from_utf16(units))?;
        out(result, to_napi(value))
    })
}

/// `node_api_create_property_key_utf16`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_create_property_key_utf16(
    env: napi_env,
    text: *const u16,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_create_string_utf16(env, text, length, result)
}

/// `node_api_create_external_string_latin1`: the text is copied.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_create_external_string_latin1(
    env: napi_env,
    text: *mut c_char,
    length: usize,
    _finalize: crate::types::napi_finalize,
    _hint: *mut c_void,
    result: *mut napi_value,
    copied: *mut bool,
) -> napi_status {
    out_opt(copied, true);
    napi_create_string_latin1(env, text, length, result)
}

/// `node_api_create_external_string_utf16`: the text is copied.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_create_external_string_utf16(
    env: napi_env,
    text: *mut u16,
    length: usize,
    _finalize: crate::types::napi_finalize,
    _hint: *mut c_void,
    result: *mut napi_value,
    copied: *mut bool,
) -> napi_status {
    out_opt(copied, true);
    napi_create_string_utf16(env, text, length, result)
}

/// Copies `units` into a buffer of `capacity` units with a terminating zero
/// and reports the count; the protocol of the `napi_get_value_string_*`
/// functions.
fn copy_out<T: Copy + Default>(
    units: &[T],
    buffer: *mut T,
    capacity: usize,
    result: *mut usize,
) -> Outcome {
    if buffer.is_null() {
        return out(result, units.len());
    }
    if capacity == 0 {
        out_opt(result, 0);
        return Ok(());
    }
    let count = units.len().min(capacity - 1);
    // SAFETY: the add-on passed room for `capacity` units.
    unsafe {
        std::ptr::copy_nonoverlapping(units.as_ptr(), buffer, count);
        buffer.add(count).write(T::default());
    }
    out_opt(result, count);
    Ok(())
}

/// `napi_get_value_string_utf8`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_string_utf8(
    env: napi_env,
    value: napi_value,
    buffer: *mut c_char,
    capacity: usize,
    result: *mut usize,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let text = scope.as_string(value).ok_or(status::STRING_EXPECTED)?;
        let bytes = text.as_bytes();
        if buffer.is_null() || capacity == 0 {
            return copy_out(bytes, buffer.cast::<u8>(), capacity, result);
        }
        // Never split a character: stop at the last boundary that fits.
        let mut end = bytes.len().min(capacity - 1);
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        copy_out(
            bytes.get(..end).unwrap_or_default(),
            buffer.cast::<u8>(),
            end + 1,
            result,
        )
    })
}

/// `napi_get_value_string_latin1`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_string_latin1(
    env: napi_env,
    value: napi_value,
    buffer: *mut c_char,
    capacity: usize,
    result: *mut usize,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let units = scope.as_utf16(value).ok_or(status::STRING_EXPECTED)?;
        let bytes: Vec<u8> = units
            .iter()
            .map(|unit| num_traits::AsPrimitive::<u8>::as_(*unit))
            .collect();
        copy_out(&bytes, buffer.cast::<u8>(), capacity, result)
    })
}

/// `napi_get_value_string_utf16`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_string_utf16(
    env: napi_env,
    value: napi_value,
    buffer: *mut u16,
    capacity: usize,
    result: *mut usize,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let units = scope.as_utf16(value).ok_or(status::STRING_EXPECTED)?;
        copy_out(&units, buffer, capacity, result)
    })
}

// The section holds the symbols.

/// `napi_create_symbol`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_symbol(
    env: napi_env,
    description: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let text = match crate::env::from_napi(description) {
            None => None,
            Some(value) => Some(scope.as_string(value).ok_or(status::STRING_EXPECTED)?),
        };
        let symbol = env_ref.js(scope.symbol(text.as_deref()))?;
        out(result, to_napi(symbol))
    })
}

/// `node_api_symbol_for`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_symbol_for(
    env: napi_env,
    text: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let key = text_arg(text, length)?;
        let symbol = env_ref.js(scope.symbol_for(&key))?;
        out(result, to_napi(symbol))
    })
}

// The section holds the type checks.

/// `napi_typeof`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_typeof(env: napi_env, value: napi_value, result: *mut c_int) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let kind = match scope.kind(value) {
            ValueKind::Undefined => valuetype::UNDEFINED,
            ValueKind::Null => valuetype::NULL,
            ValueKind::Boolean => valuetype::BOOLEAN,
            ValueKind::Number => valuetype::NUMBER,
            ValueKind::String => valuetype::STRING,
            ValueKind::Symbol => valuetype::SYMBOL,
            ValueKind::BigInt => valuetype::BIGINT,
            ValueKind::Object => valuetype::OBJECT,
            ValueKind::Function => valuetype::FUNCTION,
            ValueKind::External => valuetype::EXTERNAL,
        };
        out(result, kind)
    })
}

/// Checks the class of the object of the value with `test` and writes the verdict.
fn class_check(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
    test: impl FnOnce(Option<ObjectClass>) -> bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let class = scope.object_class(value);
        out(result, test(class))
    })
}

/// `napi_is_array`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_array(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let flag = scope.is_array(value);
        out(result, flag)
    })
}

/// `napi_is_error`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_error(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let flag = scope.is_error(value);
        out(result, flag)
    })
}

/// `napi_is_date`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_date(env: napi_env, value: napi_value, result: *mut bool) -> napi_status {
    class_check(env, value, result, |class| class == Some(ObjectClass::Date))
}

/// `napi_is_promise`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_promise(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    class_check(env, value, result, |class| {
        class == Some(ObjectClass::Promise)
    })
}

/// `napi_is_arraybuffer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_arraybuffer(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    class_check(env, value, result, |class| {
        class == Some(ObjectClass::ArrayBuffer)
    })
}

/// `node_api_is_sharedarraybuffer`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_is_sharedarraybuffer(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    class_check(env, value, result, |class| {
        class == Some(ObjectClass::SharedArrayBuffer)
    })
}

/// `napi_is_typedarray`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_typedarray(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    class_check(env, value, result, |class| {
        matches!(class, Some(ObjectClass::TypedArray(_)))
    })
}

/// `napi_is_dataview`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_dataview(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    class_check(env, value, result, |class| {
        class == Some(ObjectClass::DataView)
    })
}

/// `napi_is_buffer`: every `ArrayBuffer` view counts, as in Node.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_buffer(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    class_check(env, value, result, |class| {
        matches!(
            class,
            Some(ObjectClass::TypedArray(_) | ObjectClass::DataView)
        )
    })
}

/// `napi_strict_equals`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_strict_equals(
    env: napi_env,
    a: napi_value,
    b: napi_value,
    result: *mut bool,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let (a, b) = (arg(a)?, arg(b)?);
        let flag = scope.strict_equals(a, b);
        out(result, flag)
    })
}

// The section holds the coercions.

/// `napi_coerce_to_bool`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_coerce_to_bool(
    env: napi_env,
    value: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |_env_ref, scope| {
        let value = arg(value)?;
        let flag = scope.to_boolean(value);
        out(result, to_napi(scope.boolean(flag)))
    })
}

/// `napi_coerce_to_number`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_coerce_to_number(
    env: napi_env,
    value: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let value = arg(value)?;
        let number = env_ref.js(scope.to_number(value))?;
        out(result, to_napi(scope.number(number)))
    })
}

/// `napi_coerce_to_string`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_coerce_to_string(
    env: napi_env,
    value: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let value = arg(value)?;
        let text = env_ref.js(scope.to_string(value))?;
        out(result, to_napi(text))
    })
}

/// `napi_coerce_to_object`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_coerce_to_object(
    env: napi_env,
    value: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let value = arg(value)?;
        let object = env_ref.js(scope.to_object(value))?;
        out(result, to_napi(object))
    })
}

// The section holds the errors and the exceptions.

/// Creates an error of the kind with the message and the optional code and writes it to the result.
fn create_error(
    env: napi_env,
    kind: ErrorKind,
    code: napi_value,
    message: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let message = arg(message)?;
        let text = scope.as_string(message).ok_or(status::STRING_EXPECTED)?;
        let error = env_ref.js(scope.new_error(&ErrorSpec::new(kind, text)))?;
        if let Some(code) = crate::env::from_napi(code) {
            expect_kind(scope, code, ValueKind::String, status::STRING_EXPECTED)?;
            env_ref.js(scope.set(error, PropertyKey::Name("code"), code))?;
        }
        out(result, to_napi(error))
    })
}

/// `napi_create_error`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_error(
    env: napi_env,
    code: napi_value,
    msg: napi_value,
    result: *mut napi_value,
) -> napi_status {
    create_error(env, ErrorKind::Error, code, msg, result)
}

/// `napi_create_type_error`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_type_error(
    env: napi_env,
    code: napi_value,
    msg: napi_value,
    result: *mut napi_value,
) -> napi_status {
    create_error(env, ErrorKind::TypeError, code, msg, result)
}

/// `napi_create_range_error`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_range_error(
    env: napi_env,
    code: napi_value,
    msg: napi_value,
    result: *mut napi_value,
) -> napi_status {
    create_error(env, ErrorKind::RangeError, code, msg, result)
}

/// `node_api_create_syntax_error`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_create_syntax_error(
    env: napi_env,
    code: napi_value,
    msg: napi_value,
    result: *mut napi_value,
) -> napi_status {
    create_error(env, ErrorKind::SyntaxError, code, msg, result)
}

/// Throws an error of the kind with the message and the optional code.
fn throw_error(
    env: napi_env,
    kind: ErrorKind,
    code: *const c_char,
    message: *const c_char,
) -> napi_status {
    entry_plain(env, |env_ref| {
        let text = text_arg(message, crate::types::NAPI_AUTO_LENGTH)?.into_owned();
        let mut spec = ErrorSpec::new(kind, text);
        if !code.is_null() {
            spec = spec.with_code(text_arg(code, crate::types::NAPI_AUTO_LENGTH)?.into_owned());
        }
        env_ref.throw(Thrown::Error(spec));
        Ok(())
    })
}

/// `napi_throw`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_throw(env: napi_env, error: napi_value) -> napi_status {
    entry_plain(env, |env_ref| {
        let error = arg(error)?;
        env_ref.throw(Thrown::Value(error));
        Ok(())
    })
}

/// `napi_throw_error`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_throw_error(
    env: napi_env,
    code: *const c_char,
    msg: *const c_char,
) -> napi_status {
    throw_error(env, ErrorKind::Error, code, msg)
}

/// `napi_throw_type_error`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_throw_type_error(
    env: napi_env,
    code: *const c_char,
    msg: *const c_char,
) -> napi_status {
    throw_error(env, ErrorKind::TypeError, code, msg)
}

/// `napi_throw_range_error`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_throw_range_error(
    env: napi_env,
    code: *const c_char,
    msg: *const c_char,
) -> napi_status {
    throw_error(env, ErrorKind::RangeError, code, msg)
}

/// `node_api_throw_syntax_error`.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_throw_syntax_error(
    env: napi_env,
    code: *const c_char,
    msg: *const c_char,
) -> napi_status {
    throw_error(env, ErrorKind::SyntaxError, code, msg)
}

/// `napi_is_exception_pending`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_is_exception_pending(env: napi_env, result: *mut bool) -> napi_status {
    entry_plain(env, |env_ref| out(result, env_ref.has_pending()))
}

/// `napi_get_and_clear_last_exception`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_and_clear_last_exception(
    env: napi_env,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let value = env_ref
            .take_pending_value(scope)
            .unwrap_or_else(|| scope.undefined());
        out(result, to_napi(value))
    })
}

/// `napi_get_last_error_info`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_last_error_info(
    env: napi_env,
    result: *mut *const napi_extended_error_info,
) -> napi_status {
    // SAFETY: a non-null `napi_env` is an environment of this layer.
    let Some(env_ref) = (unsafe { env.as_ref() }) else {
        return status::INVALID_ARG;
    };
    match out(result, env_ref.last_error_info()) {
        Ok(()) => status::OK,
        Err(code) => code,
    }
}

/// `napi_fatal_error`: prints the message and aborts the process.
#[unsafe(no_mangle)]
pub extern "C" fn napi_fatal_error(
    location: *const c_char,
    location_len: usize,
    message: *const c_char,
    message_len: usize,
) -> ! {
    let location = text_arg(location, location_len).unwrap_or_default();
    let message = text_arg(message, message_len).unwrap_or_default();
    #[allow(
        clippy::print_stderr,
        reason = "a fatal error of an add-on is reported on the standard error before the abort"
    )]
    {
        eprintln!("FATAL ERROR: {location} {message}");
    }
    std::process::abort()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
