// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/objects.rs
// Responsibility:   Node-API functions of objects: properties, arrays, functions, classes, wrapping, external values, references, handle scopes, promises, dates and scripts.
// Dependencies:     std, nurt_js, crate::env, crate::types, crate::values
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Objects, functions, classes and the lifetime of values.

use std::any::Any;
use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::rc::Rc;

use nurt_js::{
    ClassSpec, FunctionSpec, KeyFilter, MemberKind, MemberName, MemberSpec, PropertyAttributes,
    PropertyDescriptor, PropertyKey, Scope, ScriptOptions, Value, ValueKind,
};

use crate::env::{
    CallbackInfo, Env, Outcome, arg, entry, entry_js, entry_plain, native_callback, out, out_opt,
    ref_arg, ref_to_napi, text_arg, to_napi,
};
use crate::types::{
    NAPI_CONFIGURABLE, NAPI_ENUMERABLE, NAPI_KEY_CONFIGURABLE, NAPI_KEY_ENUMERABLE,
    NAPI_KEY_NUMBERS_TO_STRINGS, NAPI_KEY_SKIP_STRINGS, NAPI_KEY_SKIP_SYMBOLS, NAPI_KEY_WRITABLE,
    NAPI_STATIC, NAPI_WRITABLE, napi_callback, napi_callback_info, napi_deferred, napi_env,
    napi_escapable_handle_scope, napi_finalize, napi_handle_scope, napi_property_descriptor,
    napi_ref, napi_status, napi_type_tag, napi_value, status,
};
use crate::values::expect_object;

// The section holds objects and properties.

/// `napi_create_object`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_object(env: napi_env, result: *mut napi_value) -> napi_status {
    entry(env, |env_ref, scope| {
        let object = env_ref.js(scope.new_object())?;
        out(result, to_napi(object))
    })
}

/// `napi_create_array`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_array(env: napi_env, result: *mut napi_value) -> napi_status {
    entry(env, |env_ref, scope| {
        let array = env_ref.js(scope.new_array())?;
        out(result, to_napi(array))
    })
}

/// `napi_create_array_with_length`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_array_with_length(
    env: napi_env,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let array = env_ref.js(scope.new_array())?;
        let length = u32::try_from(length).unwrap_or(0);
        let length_value = scope.number(f64::from(length));
        env_ref.js(scope.set(array, PropertyKey::Name("length"), length_value))?;
        out(result, to_napi(array))
    })
}

/// `napi_get_array_length`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_array_length(
    env: napi_env,
    value: napi_value,
    result: *mut u32,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let value = arg(value)?;
        if !scope.is_array(value) {
            return Err(status::ARRAY_EXPECTED);
        }
        let length = env_ref.js(scope.array_length(value))?;
        out(result, length)
    })
}

/// Reads the argument and checks that it is an object.
fn object_arg(scope: &mut dyn Scope, value: napi_value) -> Result<Value, napi_status> {
    let value = arg(value)?;
    expect_object(scope, value)?;
    Ok(value)
}

/// `napi_set_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_set_property(
    env: napi_env,
    object: napi_value,
    key: napi_value,
    value: napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let (key, value) = (arg(key)?, arg(value)?);
        env_ref.js(scope.set(object, PropertyKey::Value(key), value))
    })
}

/// `napi_get_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_property(
    env: napi_env,
    object: napi_value,
    key: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let key = arg(key)?;
        let value = env_ref.js(scope.get(object, PropertyKey::Value(key)))?;
        out(result, to_napi(value))
    })
}

/// `napi_has_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_has_property(
    env: napi_env,
    object: napi_value,
    key: napi_value,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let key = arg(key)?;
        let found = env_ref.js(scope.has(object, PropertyKey::Value(key)))?;
        out(result, found)
    })
}

/// `napi_has_own_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_has_own_property(
    env: napi_env,
    object: napi_value,
    key: napi_value,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let key = arg(key)?;
        if !matches!(scope.kind(key), ValueKind::String | ValueKind::Symbol) {
            return Err(status::NAME_EXPECTED);
        }
        let found = env_ref.js(scope.has_own(object, PropertyKey::Value(key)))?;
        out(result, found)
    })
}

/// `napi_delete_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_delete_property(
    env: napi_env,
    object: napi_value,
    key: napi_value,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let key = arg(key)?;
        let deleted = env_ref.js(scope.delete(object, PropertyKey::Value(key)))?;
        out_opt(result, deleted);
        Ok(())
    })
}

/// Reads the name that the add-on passed as a NUL-terminated UTF-8 string.
fn name_arg<'a>(name: *const c_char) -> Result<&'a str, napi_status> {
    if name.is_null() {
        return Err(status::INVALID_ARG);
    }
    // SAFETY: the add-on passed a NUL-terminated string.
    unsafe { CStr::from_ptr(name) }
        .to_str()
        .map_err(|_| status::INVALID_ARG)
}

/// `napi_set_named_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_set_named_property(
    env: napi_env,
    object: napi_value,
    name: *const c_char,
    value: napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let name = name_arg(name)?;
        let value = arg(value)?;
        env_ref.js(scope.set(object, PropertyKey::Name(name), value))
    })
}

/// `napi_get_named_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_named_property(
    env: napi_env,
    object: napi_value,
    name: *const c_char,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let name = name_arg(name)?;
        let value = env_ref.js(scope.get(object, PropertyKey::Name(name)))?;
        out(result, to_napi(value))
    })
}

/// `napi_has_named_property`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_has_named_property(
    env: napi_env,
    object: napi_value,
    name: *const c_char,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let name = name_arg(name)?;
        let found = env_ref.js(scope.has(object, PropertyKey::Name(name)))?;
        out(result, found)
    })
}

/// `napi_set_element`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_set_element(
    env: napi_env,
    object: napi_value,
    index: u32,
    value: napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let value = arg(value)?;
        env_ref.js(scope.set(object, PropertyKey::Index(index), value))
    })
}

/// `napi_get_element`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_element(
    env: napi_env,
    object: napi_value,
    index: u32,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let value = env_ref.js(scope.get(object, PropertyKey::Index(index)))?;
        out(result, to_napi(value))
    })
}

/// `napi_has_element`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_has_element(
    env: napi_env,
    object: napi_value,
    index: u32,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let found = env_ref.js(scope.has(object, PropertyKey::Index(index)))?;
        out(result, found)
    })
}

/// `napi_delete_element`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_delete_element(
    env: napi_env,
    object: napi_value,
    index: u32,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let deleted = env_ref.js(scope.delete(object, PropertyKey::Index(index)))?;
        out_opt(result, deleted);
        Ok(())
    })
}

/// Writes the own keys of the object that pass the filter as a new array.
fn keys_array(
    env_ref: &Env,
    scope: &mut dyn Scope,
    object: Value,
    filter: KeyFilter,
    result: *mut napi_value,
) -> Outcome {
    let keys = env_ref.js(scope.own_keys(object, filter))?;
    let array = env_ref.js(scope.new_array_from(&keys))?;
    out(result, to_napi(array))
}

/// `napi_get_property_names`: enumerable string keys along the prototype
/// chain, numbers as strings.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_property_names(
    env: napi_env,
    object: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        keys_array(env_ref, scope, object, KeyFilter::FOR_IN, result)
    })
}

/// `napi_get_all_property_names`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_all_property_names(
    env: napi_env,
    object: napi_value,
    key_mode: c_int,
    key_filter: c_int,
    key_conversion: c_int,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let filter = KeyFilter {
            own_only: key_mode != crate::types::NAPI_KEY_INCLUDE_PROTOTYPES,
            strings: key_filter & NAPI_KEY_SKIP_STRINGS == 0,
            symbols: key_filter & NAPI_KEY_SKIP_SYMBOLS == 0,
            only_enumerable: key_filter & NAPI_KEY_ENUMERABLE != 0,
            only_writable: key_filter & NAPI_KEY_WRITABLE != 0,
            only_configurable: key_filter & NAPI_KEY_CONFIGURABLE != 0,
            index_keys_as_numbers: key_conversion != NAPI_KEY_NUMBERS_TO_STRINGS,
        };
        keys_array(env_ref, scope, object, filter, result)
    })
}

/// `napi_get_prototype`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_prototype(
    env: napi_env,
    object: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let prototype = env_ref.js(scope.get_prototype(object))?;
        out(result, to_napi(prototype))
    })
}

/// `napi_object_freeze`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_object_freeze(env: napi_env, object: napi_value) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        env_ref.js(scope.freeze(object))
    })
}

/// `napi_object_seal`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_object_seal(env: napi_env, object: napi_value) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        env_ref.js(scope.seal(object))
    })
}

/// Converts the Node-API property flags to the attributes of a property.
fn attributes_of(flags: c_int) -> PropertyAttributes {
    PropertyAttributes::new(
        flags & NAPI_WRITABLE != 0,
        flags & NAPI_ENUMERABLE != 0,
        flags & NAPI_CONFIGURABLE != 0,
    )
}

/// Returns the property descriptors that the add-on passed.
fn descriptors<'a>(
    count: usize,
    properties: *const napi_property_descriptor,
) -> Result<&'a [napi_property_descriptor], napi_status> {
    if count == 0 {
        return Ok(&[]);
    }
    if properties.is_null() {
        return Err(status::INVALID_ARG);
    }
    // SAFETY: the add-on passed `count` descriptors.
    Ok(unsafe { std::slice::from_raw_parts(properties, count) })
}

/// The key of a descriptor: the UTF-8 name, or the name value.
fn descriptor_key(
    scope: &mut dyn Scope,
    descriptor: &napi_property_descriptor,
) -> Result<Value, napi_status> {
    if !descriptor.utf8name.is_null() {
        let name = name_arg(descriptor.utf8name)?;
        return scope.string(name).map_err(|_| status::GENERIC_FAILURE);
    }
    let name = arg(descriptor.name).map_err(|_| status::NAME_EXPECTED)?;
    if matches!(scope.kind(name), ValueKind::String | ValueKind::Symbol) {
        Ok(name)
    } else {
        Err(status::NAME_EXPECTED)
    }
}

/// Creates the function that calls the native callback, or `None` when there is no callback.
fn function_value(
    env: napi_env,
    env_ref: &Env,
    scope: &mut dyn Scope,
    name: &str,
    callback: napi_callback,
    data: *mut c_void,
) -> Result<Option<Value>, napi_status> {
    let Some(callback) = callback else {
        return Ok(None);
    };
    let spec = FunctionSpec::new(name, 0, native_callback(env, callback, data));
    env_ref.js(scope.new_function(spec)).map(Some)
}

/// `napi_define_properties`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_define_properties(
    env: napi_env,
    object: napi_value,
    count: usize,
    properties: *const napi_property_descriptor,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        for descriptor in descriptors(count, properties)? {
            let key = descriptor_key(scope, descriptor)?;
            let label = scope.as_string(key).unwrap_or_default();
            let attributes = attributes_of(descriptor.attributes);
            let property = if descriptor.getter.is_some() || descriptor.setter.is_some() {
                let get = function_value(
                    env,
                    env_ref,
                    scope,
                    &label,
                    descriptor.getter,
                    descriptor.data,
                )?;
                let set = function_value(
                    env,
                    env_ref,
                    scope,
                    &label,
                    descriptor.setter,
                    descriptor.data,
                )?;
                PropertyDescriptor::accessor(
                    get,
                    set,
                    attributes.enumerable,
                    attributes.configurable,
                )
            } else if descriptor.method.is_some() {
                let method = function_value(
                    env,
                    env_ref,
                    scope,
                    &label,
                    descriptor.method,
                    descriptor.data,
                )?;
                let method = method.ok_or(status::INVALID_ARG)?;
                PropertyDescriptor::data(method, attributes)
            } else {
                let value = arg(descriptor.value)?;
                PropertyDescriptor::data(value, attributes)
            };
            env_ref.js(scope.define_property(object, PropertyKey::Value(key), &property))?;
        }
        Ok(())
    })
}

// The section holds functions and classes.

/// `napi_create_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_function(
    env: napi_env,
    name: *const c_char,
    length: usize,
    callback: napi_callback,
    data: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let callback = callback.ok_or(status::INVALID_ARG)?;
        let name = text_arg(name, length)?;
        let spec = FunctionSpec::new(name.as_ref(), 0, native_callback(env, callback, data));
        let function = env_ref.js(scope.new_function(spec))?;
        out(result, to_napi(function))
    })
}

/// `napi_get_cb_info`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_cb_info(
    env: napi_env,
    info: napi_callback_info,
    argc: *mut usize,
    argv: *mut napi_value,
    this_arg: *mut napi_value,
    data: *mut *mut c_void,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        if info.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: `info` is a `CallbackInfo` of a running call of this layer.
        let info = unsafe { &*info.cast::<CallbackInfo>() };
        if !argc.is_null() {
            // SAFETY: checked for null.
            let capacity = unsafe { argc.read() };
            if capacity > 0 {
                if argv.is_null() {
                    return Err(status::INVALID_ARG);
                }
                let undefined = scope.undefined();
                for index in 0..capacity {
                    let value = info.args.get(index).copied().unwrap_or(undefined);
                    // SAFETY: the add-on passed room for `capacity` values.
                    unsafe { argv.add(index).write(to_napi(value)) };
                }
            }
            out(argc, info.args.len())?;
        }
        out_opt(this_arg, to_napi(info.this));
        out_opt(data, info.data);
        Ok(())
    })
}

/// `napi_get_new_target`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_new_target(
    env: napi_env,
    info: napi_callback_info,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |_env_ref, _scope| {
        if info.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: `info` is a `CallbackInfo` of a running call of this layer.
        let info = unsafe { &*info.cast::<CallbackInfo>() };
        out(
            result,
            info.new_target.map_or(std::ptr::null_mut(), to_napi),
        )
    })
}

/// Reads the arguments that the add-on passed.
fn args_slice(argc: usize, argv: *const napi_value) -> Result<Vec<Value>, napi_status> {
    if argc == 0 {
        return Ok(Vec::new());
    }
    if argv.is_null() {
        return Err(status::INVALID_ARG);
    }
    // SAFETY: the add-on passed `argc` values.
    let raw = unsafe { std::slice::from_raw_parts(argv, argc) };
    raw.iter().map(|value| arg(*value)).collect()
}

/// `napi_call_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_call_function(
    env: napi_env,
    receiver: napi_value,
    function: napi_value,
    argc: usize,
    argv: *const napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let receiver = arg(receiver)?;
        let function = arg(function)?;
        if !scope.is_callable(function) {
            return Err(status::FUNCTION_EXPECTED);
        }
        let args = args_slice(argc, argv)?;
        let value = env_ref.js(scope.call(function, receiver, &args))?;
        out_opt(result, to_napi(value));
        Ok(())
    })
}

/// `napi_new_instance`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_new_instance(
    env: napi_env,
    constructor: napi_value,
    argc: usize,
    argv: *const napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let constructor = arg(constructor)?;
        if !scope.is_callable(constructor) {
            return Err(status::FUNCTION_EXPECTED);
        }
        let args = args_slice(argc, argv)?;
        let value = env_ref.js(scope.construct(constructor, &args))?;
        out(result, to_napi(value))
    })
}

/// `napi_instanceof`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_instanceof(
    env: napi_env,
    object: napi_value,
    constructor: napi_value,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = arg(object)?;
        let constructor = arg(constructor)?;
        if !scope.is_callable(constructor) {
            env_ref.throw(nurt_js::Thrown::type_error(
                "Constructor must be a function",
            ));
            return Err(status::FUNCTION_EXPECTED);
        }
        let flag = env_ref.js(scope.instance_of(object, constructor))?;
        out(result, flag)
    })
}

/// `napi_define_class`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_define_class(
    env: napi_env,
    name: *const c_char,
    length: usize,
    constructor: napi_callback,
    data: *mut c_void,
    property_count: usize,
    properties: *const napi_property_descriptor,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let constructor = constructor.ok_or(status::INVALID_ARG)?;
        let class_name = text_arg(name, length)?.into_owned();
        let mut spec = ClassSpec::new(class_name, 0, native_callback(env, constructor, data));
        for descriptor in descriptors(property_count, properties)? {
            let key = descriptor_key(scope, descriptor)?;
            let member_name = match scope.kind(key) {
                ValueKind::Symbol => MemberName::Symbol(key),
                _ => MemberName::Name(scope.as_string(key).unwrap_or_default()),
            };
            let kind = if descriptor.getter.is_some() || descriptor.setter.is_some() {
                MemberKind::Accessor {
                    get: descriptor
                        .getter
                        .map(|getter| native_callback(env, getter, descriptor.data)),
                    set: descriptor
                        .setter
                        .map(|setter| native_callback(env, setter, descriptor.data)),
                }
            } else if let Some(method) = descriptor.method {
                MemberKind::Method(native_callback(env, method, descriptor.data))
            } else {
                MemberKind::Value(arg(descriptor.value)?)
            };
            spec = spec.with_member(MemberSpec {
                name: member_name,
                is_static: descriptor.attributes & NAPI_STATIC != 0,
                attributes: attributes_of(descriptor.attributes),
                kind,
            });
        }
        let class = env_ref.js(scope.new_class(spec))?;
        out(result, to_napi(class))
    })
}

// The section holds wrapping, external values and finalizers.

/// Native data attached by `napi_wrap`.
struct WrapData {
    data: *mut c_void,
    /// Cleared by `napi_remove_wrap`, so that the finalizer does not run.
    live: Rc<Cell<bool>>,
}

/// Native data of an external value.
struct ExternalData {
    data: *mut c_void,
}

/// A finalizer of the add-on: the callback with its data and hint.
struct Finalizer {
    callback: napi_finalize,
    data: *mut c_void,
    hint: *mut c_void,
}

/// Registers the finalizer of the add-on on `object`; it runs while `live`
/// stays `true`.
fn register_finalizer(
    env: napi_env,
    env_ref: &Env,
    scope: &mut dyn Scope,
    object: Value,
    finalizer: Finalizer,
    live: Rc<Cell<bool>>,
) -> Outcome {
    let Finalizer {
        callback: finalize,
        data,
        hint,
    } = finalizer;
    if finalize.is_none() {
        return Ok(());
    }
    let (env_address, data_address, hint_address) = (env as usize, data as usize, hint as usize);
    env_ref.js(scope.add_finalizer(
        object,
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
    ))
}

/// `napi_wrap`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_wrap(
    env: napi_env,
    object: napi_value,
    native: *mut c_void,
    finalize: napi_finalize,
    hint: *mut c_void,
    result: *mut napi_ref,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        if env_ref.js(scope.wrapped(object))?.is_some() {
            return Err(status::INVALID_ARG);
        }
        let live = Rc::new(Cell::new(true));
        let data: Rc<dyn Any> = Rc::new(WrapData {
            data: native,
            live: live.clone(),
        });
        env_ref.js(scope.wrap(object, data))?;
        register_finalizer(
            env,
            env_ref,
            scope,
            object,
            Finalizer {
                callback: finalize,
                data: native,
                hint,
            },
            live,
        )?;
        if !result.is_null() {
            let handle = env_ref.js(scope.persist(object, 0))?;
            out(result, ref_to_napi(handle))?;
        }
        Ok(())
    })
}

/// Returns the native data wrapped in the object and removes the wrapping when `remove` is set.
fn wrapped_data(
    env_ref: &Env,
    scope: &mut dyn Scope,
    object: Value,
    remove: bool,
) -> Result<*mut c_void, napi_status> {
    let found = if remove {
        env_ref.js(scope.remove_wrap(object))?
    } else {
        env_ref.js(scope.wrapped(object))?
    };
    let found = found.ok_or(status::INVALID_ARG)?;
    let wrap = found
        .downcast_ref::<WrapData>()
        .ok_or(status::INVALID_ARG)?;
    if remove {
        wrap.live.set(false);
    }
    Ok(wrap.data)
}

/// `napi_unwrap`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_unwrap(
    env: napi_env,
    object: napi_value,
    result: *mut *mut c_void,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let data = wrapped_data(env_ref, scope, object, false)?;
        out(result, data)
    })
}

/// `napi_remove_wrap`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_remove_wrap(
    env: napi_env,
    object: napi_value,
    result: *mut *mut c_void,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        let data = wrapped_data(env_ref, scope, object, true)?;
        out_opt(result, data);
        Ok(())
    })
}

/// `napi_create_external`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_external(
    env: napi_env,
    data: *mut c_void,
    finalize: napi_finalize,
    hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let holder: Rc<dyn Any> = Rc::new(ExternalData { data });
        let external = env_ref.js(scope.new_external(holder))?;
        register_finalizer(
            env,
            env_ref,
            scope,
            external,
            Finalizer {
                callback: finalize,
                data,
                hint,
            },
            Rc::new(Cell::new(true)),
        )?;
        out(result, to_napi(external))
    })
}

/// `napi_get_value_external`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_value_external(
    env: napi_env,
    value: napi_value,
    result: *mut *mut c_void,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let holder = scope.external_data(value).ok_or(status::INVALID_ARG)?;
        let external = holder
            .downcast_ref::<ExternalData>()
            .ok_or(status::INVALID_ARG)?;
        out(result, external.data)
    })
}

/// `napi_add_finalizer`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_add_finalizer(
    env: napi_env,
    object: napi_value,
    data: *mut c_void,
    finalize: napi_finalize,
    hint: *mut c_void,
    result: *mut napi_ref,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        if finalize.is_none() {
            return Err(status::INVALID_ARG);
        }
        register_finalizer(
            env,
            env_ref,
            scope,
            object,
            Finalizer {
                callback: finalize,
                data,
                hint,
            },
            Rc::new(Cell::new(true)),
        )?;
        if !result.is_null() {
            let handle = env_ref.js(scope.persist(object, 0))?;
            out(result, ref_to_napi(handle))?;
        }
        Ok(())
    })
}

/// `node_api_post_finalizer`: the finalizer runs at once, the engine already
/// runs finalizers outside the collector.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_post_finalizer(
    env: napi_env,
    finalize: napi_finalize,
    data: *mut c_void,
    hint: *mut c_void,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        Env::run_finalizer(env, scope, finalize, data, hint);
        Ok(())
    })
}

/// `napi_type_tag_object`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_type_tag_object(
    env: napi_env,
    object: napi_value,
    tag: *const napi_type_tag,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        if tag.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: checked for null.
        let tag = unsafe { tag.read() };
        if env_ref.js(scope.type_tag(object, [tag.lower, tag.upper]))? {
            Ok(())
        } else {
            Err(status::INVALID_ARG)
        }
    })
}

/// `napi_check_object_type_tag`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_check_object_type_tag(
    env: napi_env,
    object: napi_value,
    tag: *const napi_type_tag,
    result: *mut bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let object = object_arg(scope, object)?;
        if tag.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: checked for null.
        let tag = unsafe { tag.read() };
        let matches = env_ref.js(scope.check_type_tag(object, [tag.lower, tag.upper]))?;
        out(result, matches)
    })
}

// The section holds references and handle scopes.

/// `napi_create_reference`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_reference(
    env: napi_env,
    value: napi_value,
    initial_refcount: u32,
    result: *mut napi_ref,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let value = arg(value)?;
        let handle = env_ref.js(scope.persist(value, initial_refcount))?;
        out(result, ref_to_napi(handle))
    })
}

/// `napi_delete_reference`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_delete_reference(env: napi_env, reference: napi_ref) -> napi_status {
    entry(env, |_env_ref, scope| {
        let handle = ref_arg(reference)?;
        scope.persistent_delete(handle);
        Ok(())
    })
}

/// `napi_reference_ref`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_reference_ref(
    env: napi_env,
    reference: napi_ref,
    result: *mut u32,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let handle = ref_arg(reference)?;
        let count = scope.persistent_ref(handle).ok_or(status::INVALID_ARG)?;
        out_opt(result, count);
        Ok(())
    })
}

/// `napi_reference_unref`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_reference_unref(
    env: napi_env,
    reference: napi_ref,
    result: *mut u32,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let handle = ref_arg(reference)?;
        let count = scope
            .persistent_unref(handle)
            .ok_or(status::GENERIC_FAILURE)?;
        out_opt(result, count);
        Ok(())
    })
}

/// `napi_get_reference_value`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_reference_value(
    env: napi_env,
    reference: napi_ref,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let handle = ref_arg(reference)?;
        let value = scope.persistent_get(handle);
        out(result, value.map_or(std::ptr::null_mut(), to_napi))
    })
}

/// State of an escapable handle scope.
struct EscapableScope {
    mark: u32,
    escaped: Cell<bool>,
}

/// `napi_open_handle_scope`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_open_handle_scope(
    env: napi_env,
    result: *mut napi_handle_scope,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let handle_scope = scope.handle_scope_open();
        out(
            result,
            num_traits::AsPrimitive::<usize>::as_(u64::from(handle_scope.mark()) + 1)
                as napi_handle_scope,
        )
    })
}

/// `napi_close_handle_scope`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_close_handle_scope(
    env: napi_env,
    handle_scope: napi_handle_scope,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let mark = handle_scope as usize as u64;
        if mark == 0 {
            return Err(status::INVALID_ARG);
        }
        scope.handle_scope_close(nurt_js::HandleScope::from_raw(
            num_traits::AsPrimitive::<u32>::as_(mark - 1),
        ));
        Ok(())
    })
}

/// `napi_open_escapable_handle_scope`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_open_escapable_handle_scope(
    env: napi_env,
    result: *mut napi_escapable_handle_scope,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let handle_scope = scope.handle_scope_open();
        let state = Box::new(EscapableScope {
            mark: handle_scope.mark(),
            escaped: Cell::new(false),
        });
        out(result, Box::into_raw(state).cast::<c_void>())
    })
}

/// `napi_close_escapable_handle_scope`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_close_escapable_handle_scope(
    env: napi_env,
    handle_scope: napi_escapable_handle_scope,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        if handle_scope.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: the pointer came from `napi_open_escapable_handle_scope`.
        let state = unsafe { Box::from_raw(handle_scope.cast::<EscapableScope>()) };
        scope.handle_scope_close(nurt_js::HandleScope::from_raw(state.mark));
        Ok(())
    })
}

/// `napi_escape_handle`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_escape_handle(
    env: napi_env,
    handle_scope: napi_escapable_handle_scope,
    escapee: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        if handle_scope.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: the pointer came from `napi_open_escapable_handle_scope`.
        let state = unsafe { &*handle_scope.cast::<EscapableScope>() };
        if state.escaped.replace(true) {
            return Err(status::ESCAPE_CALLED_TWICE);
        }
        let value = arg(escapee)?;
        let escaped = env_ref
            .js(scope.handle_scope_escape(nurt_js::HandleScope::from_raw(state.mark), value))?;
        out(result, to_napi(escaped))
    })
}

// The section holds promises, dates and scripts.

/// The resolving functions of a deferred promise.
struct Deferred {
    resolve: nurt_js::Persistent,
    reject: nurt_js::Persistent,
}

/// `napi_create_promise`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_promise(
    env: napi_env,
    deferred: *mut napi_deferred,
    promise: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        if deferred.is_null() || promise.is_null() {
            return Err(status::INVALID_ARG);
        }
        let capability = env_ref.js(scope.new_promise())?;
        let resolve = env_ref.js(scope.persist(capability.resolve, 1))?;
        let reject = env_ref.js(scope.persist(capability.reject, 1))?;
        let state = Box::new(Deferred { resolve, reject });
        out(deferred, Box::into_raw(state).cast::<c_void>())?;
        out(promise, to_napi(capability.promise))
    })
}

/// Resolves or rejects the promise of the deferred with the value.
fn conclude(
    env: napi_env,
    deferred: napi_deferred,
    value: napi_value,
    fulfil: bool,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        if deferred.is_null() {
            return Err(status::INVALID_ARG);
        }
        let value = arg(value)?;
        // SAFETY: the pointer came from `napi_create_promise` and is used once.
        let state = unsafe { Box::from_raw(deferred.cast::<Deferred>()) };
        let function = scope.persistent_get(if fulfil { state.resolve } else { state.reject });
        scope.persistent_delete(state.resolve);
        scope.persistent_delete(state.reject);
        let function = function.ok_or(status::GENERIC_FAILURE)?;
        let undefined = scope.undefined();
        env_ref.js(scope.call(function, undefined, &[value]))?;
        Ok(())
    })
}

/// `napi_resolve_deferred`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_resolve_deferred(
    env: napi_env,
    deferred: napi_deferred,
    value: napi_value,
) -> napi_status {
    conclude(env, deferred, value, true)
}

/// `napi_reject_deferred`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_reject_deferred(
    env: napi_env,
    deferred: napi_deferred,
    value: napi_value,
) -> napi_status {
    conclude(env, deferred, value, false)
}

/// `napi_create_date`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_date(
    env: napi_env,
    time: f64,
    result: *mut napi_value,
) -> napi_status {
    entry(env, |env_ref, scope| {
        let date = env_ref.js(scope.new_date(time))?;
        out(result, to_napi(date))
    })
}

/// `napi_get_date_value`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_date_value(
    env: napi_env,
    value: napi_value,
    result: *mut f64,
) -> napi_status {
    entry(env, |_env_ref, scope| {
        let value = arg(value)?;
        let time = scope.date_value(value).ok_or(status::DATE_EXPECTED)?;
        out(result, time)
    })
}

/// `napi_run_script`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_run_script(
    env: napi_env,
    script: napi_value,
    result: *mut napi_value,
) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let script = arg(script)?;
        let source = scope.as_string(script).ok_or(status::STRING_EXPECTED)?;
        let value =
            env_ref.js(scope.eval_script(&source, &ScriptOptions::new("napi_run_script")))?;
        out(result, to_napi(value))
    })
}

// The section holds the instance data and the external memory.

/// `napi_set_instance_data`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_set_instance_data(
    env: napi_env,
    data: *mut c_void,
    finalize: napi_finalize,
    hint: *mut c_void,
) -> napi_status {
    entry_plain(env, |env_ref| {
        env_ref.set_instance(data, finalize, hint);
        Ok(())
    })
}

/// `napi_get_instance_data`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_instance_data(env: napi_env, data: *mut *mut c_void) -> napi_status {
    entry_plain(env, |env_ref| out(data, env_ref.instance_data()))
}

/// `napi_adjust_external_memory`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_adjust_external_memory(
    env: napi_env,
    change: i64,
    result: *mut i64,
) -> napi_status {
    entry_plain(env, |env_ref| {
        let total = env_ref.adjust_external_memory(change);
        out_opt(result, total);
        Ok(())
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
