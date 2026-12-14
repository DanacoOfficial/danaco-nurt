// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/quickjs/scope.rs
// Responsibility:   The QuickJS scope: frame, handle table access, exceptions and helpers.
// Dependencies:     std, rquickjs (qjs), crate, crate::quickjs::state, crate::quickjs::classes
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The QuickJS scope: one execution frame with access to the handle table.
//!
//! The trait implementation is in `scope_impl.rs`; this module holds the frame
//! itself and the helpers that the trait methods share.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::rc::Rc;

use rquickjs::qjs::*;

use super::classes::{HostPayload, NativePayload};
use super::state::{Globals, HiddenAtoms, RtShared};
use crate::{
    CallInfo, ErrorSpec, JsException, JsResult, NativeFn, ObjectClass, PlainValue, Scope,
    Termination, Thrown, TypedArrayKind, Value,
};

/// A value reference that the helper owns and releases at the end of its life.
pub(crate) struct Owned {
    ctx: *mut JSContext,
    val: JSValue,
}

impl Owned {
    /// Creates the guard that owns the value in the context.
    pub(crate) fn new(ctx: *mut JSContext, val: JSValue) -> Owned {
        Owned { ctx, val }
    }

    /// Returns the raw value of the guard.
    pub(crate) fn raw(&self) -> JSValue {
        self.val
    }

    /// Reports whether the value is an exception.
    pub(crate) fn is_exception(&self) -> bool {
        // SAFETY: pure tag inspection of a value.
        unsafe { JS_IsException(self.val) }
    }

    /// Gives up ownership: the caller has to release the value.
    pub(crate) fn into_raw(self) -> JSValue {
        let val = self.val;
        std::mem::forget(self);
        val
    }
}

impl Drop for Owned {
    /// Releases the value held by the guard.
    fn drop(&mut self) {
        // SAFETY: the value is owned by this guard; the context is alive for
        // the whole frame that created the guard.
        unsafe { JS_FreeValue(self.ctx, self.val) }
    }
}

/// An atom reference released at the end of its life.
pub(crate) struct AtomGuard {
    ctx: *mut JSContext,
    pub(crate) atom: JSAtom,
}

impl AtomGuard {
    /// Creates the guard that owns the atom in the context.
    pub(crate) fn new(ctx: *mut JSContext, atom: JSAtom) -> AtomGuard {
        AtomGuard { ctx, atom }
    }
}

impl Drop for AtomGuard {
    /// Releases the atom held by the guard.
    fn drop(&mut self) {
        // SAFETY: the guard owns one reference to the atom.
        unsafe { JS_FreeAtom(self.ctx, self.atom) }
    }
}

/// One execution frame of a context.
pub(crate) struct QjsScope {
    pub(crate) sh: Rc<RtShared>,
    pub(crate) ctx: *mut JSContext,
    mark: usize,
}

impl Drop for QjsScope {
    /// Truncates the handle stack to the saved mark.
    fn drop(&mut self) {
        self.sh.truncate(self.mark);
    }
}

/// Converts the text into a C string or throws a type error.
pub(crate) fn cstring(text: &str) -> Result<CString, Thrown> {
    CString::new(text).map_err(|_| Thrown::type_error("the string contains a NUL character"))
}

/// Converts the engine code into a typed array kind.
pub(crate) fn typed_kind_from_enum(code: i32) -> Option<TypedArrayKind> {
    Some(match code {
        0 => TypedArrayKind::Uint8Clamped,
        1 => TypedArrayKind::Int8,
        2 => TypedArrayKind::Uint8,
        3 => TypedArrayKind::Int16,
        4 => TypedArrayKind::Uint16,
        5 => TypedArrayKind::Int32,
        6 => TypedArrayKind::Uint32,
        7 => TypedArrayKind::BigInt64,
        8 => TypedArrayKind::BigUint64,
        9 => TypedArrayKind::Float16,
        10 => TypedArrayKind::Float32,
        11 => TypedArrayKind::Float64,
        _ => return None,
    })
}

/// Converts the typed array kind into the engine code.
pub(crate) fn typed_kind_to_enum(kind: TypedArrayKind) -> JSTypedArrayEnum {
    match kind {
        TypedArrayKind::Uint8Clamped => 0,
        TypedArrayKind::Int8 => 1,
        TypedArrayKind::Uint8 => 2,
        TypedArrayKind::Int16 => 3,
        TypedArrayKind::Uint16 => 4,
        TypedArrayKind::Int32 => 5,
        TypedArrayKind::Uint32 => 6,
        TypedArrayKind::BigInt64 => 7,
        TypedArrayKind::BigUint64 => 8,
        TypedArrayKind::Float16 => 9,
        TypedArrayKind::Float32 => 10,
        TypedArrayKind::Float64 => 11,
    }
}

impl QjsScope {
    /// Opens a frame on the handle table of `sh`.
    pub(crate) fn enter(sh: Rc<RtShared>, ctx: *mut JSContext) -> QjsScope {
        let mark = sh.table_len();
        QjsScope { sh, ctx, mark }
    }

    /// Returns the globals of the runtime.
    pub(crate) fn globals(&self) -> &Globals {
        // SAFETY: the pointer is valid while `sh` is alive.
        unsafe { &*self.sh.globals }
    }

    /// Pushes the value onto the handle stack.
    pub(crate) fn push(&self, val: JSValue) -> Value {
        self.sh.push_slot(val)
    }

    /// Pushes a duplicate of the value onto the handle stack.
    pub(crate) fn push_dup(&self, val: JSValue) -> Value {
        // SAFETY: duplicating a value of this runtime.
        let dup = unsafe { JS_DupValue(self.ctx, val) };
        self.push(dup)
    }

    /// Returns a duplicate reference of the value.
    pub(crate) fn dup(&self, val: JSValue) -> JSValue {
        // SAFETY: duplicating a value of this runtime.
        unsafe { JS_DupValue(self.ctx, val) }
    }

    /// Wraps the value in an owning guard.
    pub(crate) fn owned(&self, val: JSValue) -> Owned {
        Owned::new(self.ctx, val)
    }

    /// Returns the raw value of the handle or throws an error when it is invalid.
    pub(crate) fn raw(&self, handle: Value) -> JsResult<JSValue> {
        self.sh.lookup(handle).ok_or_else(|| {
            Thrown::error_with_code(
                "ERR_INVALID_HANDLE",
                "the value handle is not valid in this frame",
            )
        })
    }

    /// Returns the raw value of the handle, or undefined when it is invalid.
    pub(crate) fn raw_or_undefined(&self, handle: Value) -> JSValue {
        self.sh.lookup(handle).unwrap_or(JS_UNDEFINED)
    }

    /// Reports whether the value is an exception.
    pub(crate) fn is_exception(val: JSValue) -> bool {
        // SAFETY: pure tag inspection.
        unsafe { JS_IsException(val) }
    }

    /// Wraps an owned result: an exception becomes the `Err`, any other value
    /// is stored in the handle table.
    pub(crate) fn adopt(&self, val: JSValue) -> JsResult<Value> {
        if Self::is_exception(val) {
            Err(self.take_exception())
        } else {
            Ok(self.push(val))
        }
    }

    /// Clears the pending exception.
    pub(crate) fn clear_exception(&self) {
        // SAFETY: reads and releases the pending exception.
        unsafe {
            let pending = JS_GetException(self.ctx);
            JS_FreeValue(self.ctx, pending);
        }
    }

    /// Takes the pending exception and classifies it.
    pub(crate) fn take_exception(&self) -> Thrown {
        // SAFETY: reads the pending exception of the context.
        unsafe {
            let pending = JS_GetException(self.ctx);
            if JS_IsUncatchableError(pending) {
                JS_FreeValue(self.ctx, pending);
                return if self.sh.exit_pending.get() {
                    Thrown::Terminated(Termination::Exit)
                } else {
                    Thrown::Terminated(Termination::Interrupted)
                };
            }
            Thrown::Value(self.push(pending))
        }
    }

    /// Checks the result code and takes the pending exception when it is negative.
    pub(crate) fn check(&self, code: c_int) -> JsResult<c_int> {
        if code < 0 {
            Err(self.take_exception())
        } else {
            Ok(code)
        }
    }

    /// Creates a string value from the text.
    pub(crate) fn new_string_value(&self, text: &str) -> JSValue {
        // SAFETY: the pointer and the length describe the UTF-8 text.
        unsafe {
            JS_NewStringLen(
                self.ctx,
                text.as_ptr() as *const c_char,
                text.len() as size_t,
            )
        }
    }

    /// Converts the plain value into an engine value.
    pub(crate) fn plain_to_js(&self, value: &PlainValue) -> JSValue {
        match value {
            PlainValue::Undefined => JS_UNDEFINED,
            PlainValue::Null => JS_NULL,
            PlainValue::Bool(flag) => {
                if *flag {
                    JS_TRUE
                } else {
                    JS_FALSE
                }
            }
            PlainValue::Int(number) => JS_NewFloat64(*number as f64),
            PlainValue::Number(number) => JS_NewFloat64(*number),
            PlainValue::Str(text) => self.new_string_value(text),
        }
    }

    /// Returns the text of the string value.
    pub(crate) fn string_of(&self, val: JSValue) -> Option<String> {
        // SAFETY: the value is checked to be a string; the returned buffer is
        // released after the copy.
        unsafe {
            if !JS_IsString(val) {
                return None;
            }
            let mut len: size_t = 0;
            let ptr = JS_ToCStringLen2(self.ctx, &mut len, val, false);
            if ptr.is_null() {
                self.clear_exception();
                return None;
            }
            let bytes = std::slice::from_raw_parts(
                ptr as *const u8,
                num_traits::AsPrimitive::<usize>::as_(len),
            );
            let text = String::from_utf8_lossy(bytes).into_owned();
            JS_FreeCString(self.ctx, ptr);
            Some(text)
        }
    }

    /// Returns the string property of the value by name.
    pub(crate) fn prop_string(&self, val: JSValue, name: &CStr) -> Option<String> {
        // SAFETY: reads a property of a value of this context.
        let prop = unsafe { self.owned(JS_GetPropertyStr(self.ctx, val, name.as_ptr())) };
        if prop.is_exception() {
            self.clear_exception();
            return None;
        }
        self.string_of(prop.raw())
    }

    /// Returns the number property of the value by name.
    pub(crate) fn prop_number(&self, val: JSValue, name: &CStr) -> Option<f64> {
        // SAFETY: reads a property of a value of this context.
        let prop = unsafe { self.owned(JS_GetPropertyStr(self.ctx, val, name.as_ptr())) };
        if prop.is_exception() {
            self.clear_exception();
            return None;
        }
        self.number_of(prop.raw())
    }

    /// Returns the number held by the value.
    pub(crate) fn number_of(&self, val: JSValue) -> Option<f64> {
        // SAFETY: pure tag inspection.
        unsafe {
            let tag = JS_VALUE_GET_TAG(val);
            if tag == JS_TAG_INT {
                Some(f64::from(JS_VALUE_GET_INT(val)))
            } else if tag == JS_TAG_FLOAT64 {
                Some(JS_VALUE_GET_FLOAT64(val))
            } else {
                None
            }
        }
    }

    /// Returns the global object.
    pub(crate) fn global_object(&self) -> Owned {
        // SAFETY: returns a new reference to the global object.
        self.owned(unsafe { JS_GetGlobalObject(self.ctx) })
    }

    /// The global `name`, as an owned reference.
    pub(crate) fn global_prop(&self, name: &CStr) -> JsResult<Owned> {
        let global = self.global_object();
        // SAFETY: reads a property of the global object.
        let prop = self.owned(unsafe { JS_GetPropertyStr(self.ctx, global.raw(), name.as_ptr()) });
        if prop.is_exception() {
            Err(self.take_exception())
        } else {
            Ok(prop)
        }
    }

    /// Calls the method `name` of `object` and returns the owned result.
    pub(crate) fn call_method(
        &self,
        object: JSValue,
        name: &CStr,
        args: &[JSValue],
    ) -> JsResult<Owned> {
        // SAFETY: the calls use values of this context.
        unsafe {
            let function = self.owned(JS_GetPropertyStr(self.ctx, object, name.as_ptr()));
            if function.is_exception() {
                return Err(self.take_exception());
            }
            let mut argv = args.to_vec();
            let result = self.owned(JS_Call(
                self.ctx,
                function.raw(),
                object,
                num_traits::AsPrimitive::<c_int>::as_(argv.len()),
                argv.as_mut_ptr(),
            ));
            if result.is_exception() {
                Err(self.take_exception())
            } else {
                Ok(result)
            }
        }
    }

    /// Calls `Object.prototype.toString` on the value and returns the name in
    /// `[object Name]`.
    pub(crate) fn class_tag(&self, val: JSValue) -> Option<String> {
        let object = self.global_prop(c"Object").ok()?;
        // SAFETY: reads and calls properties of values of this context.
        let proto =
            self.owned(unsafe { JS_GetPropertyStr(self.ctx, object.raw(), c"prototype".as_ptr()) });
        if proto.is_exception() {
            self.clear_exception();
            return None;
        }
        // SAFETY: as above.
        let function =
            self.owned(unsafe { JS_GetPropertyStr(self.ctx, proto.raw(), c"toString".as_ptr()) });
        if function.is_exception() {
            self.clear_exception();
            return None;
        }
        // SAFETY: calls a function of this context with no arguments.
        let text =
            self.owned(unsafe { JS_Call(self.ctx, function.raw(), val, 0, std::ptr::null_mut()) });
        if text.is_exception() {
            self.clear_exception();
            return None;
        }
        let text = self.string_of(text.raw())?;
        text.strip_prefix("[object ")
            .and_then(|rest| rest.strip_suffix(']'))
            .map(str::to_owned)
    }

    /// Creates an error object from a description; the result is an exception
    /// value when the construction failed.
    pub(crate) fn build_error(&self, spec: &ErrorSpec) -> JSValue {
        let name = CString::new(spec.kind.name()).unwrap_or_default();
        let constructor = match self.global_prop(&name) {
            Ok(constructor) => constructor,
            Err(_) => return JS_EXCEPTION,
        };
        let message = self.owned(self.new_string_value(&spec.message));
        if message.is_exception() {
            return JS_EXCEPTION;
        }
        let mut argv = [message.raw()];
        // SAFETY: constructs an error with one string argument.
        let error =
            unsafe { JS_CallConstructor(self.ctx, constructor.raw(), 1, argv.as_mut_ptr()) };
        if Self::is_exception(error) {
            return error;
        }
        if let Some(code) = &spec.code
            && !self.set_prop(error, "code", self.new_string_value(code))
        {
            return self.fail_build(error);
        }
        for (key, value) in &spec.properties {
            if !self.set_prop(error, key, self.plain_to_js(value)) {
                return self.fail_build(error);
            }
        }
        error
    }

    /// Frees the half built error and returns an exception.
    fn fail_build(&self, error: JSValue) -> JSValue {
        // SAFETY: releases the half-built error.
        unsafe { JS_FreeValue(self.ctx, error) };
        JS_EXCEPTION
    }

    /// Sets `object[name] = value`; consumes `value`.
    pub(crate) fn set_prop(&self, object: JSValue, name: &str, value: JSValue) -> bool {
        let Ok(cname) = CString::new(name) else {
            // SAFETY: releases the value that would have been consumed.
            unsafe { JS_FreeValue(self.ctx, value) };
            return false;
        };
        // SAFETY: the call consumes `value`.
        unsafe { JS_SetPropertyStr(self.ctx, object, cname.as_ptr(), value) >= 0 }
    }

    /// Throws `thrown` in the engine and returns the exception marker.
    pub(crate) fn raise(&self, thrown: Thrown) -> JSValue {
        match thrown {
            Thrown::Value(handle) => match self.raw(handle) {
                // SAFETY: the throw consumes the duplicated value.
                Ok(val) => unsafe { JS_Throw(self.ctx, self.dup(val)) },
                Err(other) => self.raise(other),
            },
            Thrown::Error(spec) => {
                let error = self.build_error(&spec);
                if Self::is_exception(error) {
                    error
                } else {
                    // SAFETY: the throw consumes the error object.
                    unsafe { JS_Throw(self.ctx, error) }
                }
            }
            Thrown::Terminated(kind) => {
                if kind == Termination::Exit {
                    self.sh.exit_pending.set(true);
                }
                let error = self.build_error(&ErrorSpec::error("execution terminated"));
                if Self::is_exception(error) {
                    return error;
                }
                // SAFETY: marks the error as uncatchable and throws it.
                unsafe {
                    JS_SetUncatchableError(self.ctx, error);
                    JS_Throw(self.ctx, error)
                }
            }
        }
    }

    /// Returns the host payload of the value, if it has one.
    pub(crate) fn host_payload(&self, val: JSValue) -> Option<*mut HostPayload> {
        // SAFETY: the class check returns null for objects of other classes.
        let ptr = unsafe { JS_GetOpaque(val, self.globals().host_class.get()) };
        if ptr.is_null() {
            None
        } else {
            Some(ptr as *mut HostPayload)
        }
    }

    /// Creates a host object that holds the payload.
    pub(crate) fn new_host_object(&self, payload: HostPayload) -> JsResult<JSValue> {
        // SAFETY: the new object owns the boxed payload until its finalizer.
        unsafe {
            let object = JS_NewObjectClass(self.ctx, self.globals().host_class.get());
            if Self::is_exception(object) {
                return Err(self.take_exception());
            }
            JS_SetOpaque(object, Box::into_raw(Box::new(payload)) as *mut c_void);
            Ok(object)
        }
    }

    /// Returns the hidden atoms, creating them on first use.
    pub(crate) fn hidden_atoms(&self) -> JsResult<HiddenAtoms> {
        if let Some(atoms) = self.sh.atoms.get() {
            return Ok(atoms);
        }
        let make = |name: &CStr| -> JsResult<JSAtom> {
            // SAFETY: creates a private symbol and converts it to an atom.
            unsafe {
                let symbol = self.owned(JS_NewPrivateSymbol(self.ctx, name.as_ptr()));
                if symbol.is_exception() {
                    return Err(self.take_exception());
                }
                let atom = JS_ValueToAtom(self.ctx, symbol.raw());
                if atom == JS_ATOM_NULL {
                    return Err(self.take_exception());
                }
                Ok(atom)
            }
        };
        let atoms = HiddenAtoms {
            wrap: make(c"nurt.wrap")?,
            tag: make(c"nurt.tag")?,
            fin: make(c"nurt.fin")?,
        };
        self.sh.atoms.set(Some(atoms));
        Ok(atoms)
    }

    /// Creates a function object that runs `callback`.
    pub(crate) fn make_native(
        &self,
        name: &str,
        length: u32,
        constructor: bool,
        callback: NativeFn,
    ) -> JsResult<JSValue> {
        // SAFETY: the object owns the boxed payload until its finalizer; the
        // property definitions consume the values that they receive.
        unsafe {
            let proto = self.owned(JS_GetFunctionProto(self.ctx));
            let object =
                JS_NewObjectProtoClass(self.ctx, proto.raw(), self.globals().fn_class.get());
            if Self::is_exception(object) {
                return Err(self.take_exception());
            }
            let payload = Box::new(NativePayload {
                cb: callback,
                ctor: constructor,
            });
            JS_SetOpaque(object, Box::into_raw(payload) as *mut c_void);
            let flags = num_traits::AsPrimitive::<c_int>::as_(JS_PROP_CONFIGURABLE);
            let name_atom = AtomGuard {
                ctx: self.ctx,
                atom: JS_NewAtom(self.ctx, c"name".as_ptr()),
            };
            let length_atom = AtomGuard {
                ctx: self.ctx,
                atom: JS_NewAtom(self.ctx, c"length".as_ptr()),
            };
            let name_value = self.new_string_value(name);
            let ok = JS_DefinePropertyValue(self.ctx, object, name_atom.atom, name_value, flags)
                >= 0
                && JS_DefinePropertyValue(
                    self.ctx,
                    object,
                    length_atom.atom,
                    JS_NewFloat64(f64::from(length)),
                    flags,
                ) >= 0;
            if !ok {
                JS_FreeValue(self.ctx, object);
                return Err(self.take_exception());
            }
            if constructor {
                JS_SetConstructorBit(self.ctx, object, true);
            }
            Ok(object)
        }
    }

    /// Body of the class call hook: runs the native function.
    pub(crate) fn run_native(
        &mut self,
        callback: NativeFn,
        func_obj: JSValue,
        this_val: JSValue,
        argc: c_int,
        argv: *mut JSValue,
        is_construct: bool,
    ) -> JSValue {
        let callee = self.push_dup(func_obj);
        let mut args = Vec::with_capacity(num_traits::AsPrimitive::<usize>::as_(argc.max(0)));
        for index in 0..num_traits::AsPrimitive::<usize>::as_(argc.max(0)) {
            // SAFETY: the engine passes `argc` valid values at `argv`.
            let value = unsafe { *argv.add(index) };
            args.push(self.push_dup(value));
        }
        let (this_handle, new_target) = if is_construct {
            let target = self.push_dup(this_val);
            // SAFETY: reads `prototype` of the constructor and creates the
            // receiver object from it.
            let receiver = unsafe {
                let proto =
                    self.owned(JS_GetPropertyStr(self.ctx, this_val, c"prototype".as_ptr()));
                if proto.is_exception() {
                    return JS_EXCEPTION;
                }
                let proto_value = if JS_IsObject(proto.raw()) {
                    proto.raw()
                } else {
                    JS_NULL
                };
                JS_NewObjectProto(self.ctx, proto_value)
            };
            if Self::is_exception(receiver) {
                return receiver;
            }
            (self.push(receiver), Some(target))
        } else {
            (self.push_dup(this_val), None)
        };
        let info = CallInfo {
            callee,
            this: this_handle,
            args: &args,
            new_target,
        };
        let scope: &mut dyn Scope = &mut *self;
        let outcome = callback(scope, &info);
        match outcome {
            Ok(result) => {
                let chosen = if is_construct {
                    let candidate = self.raw_or_undefined(result);
                    // SAFETY: pure tag inspection.
                    if unsafe { JS_IsObject(candidate) } {
                        result
                    } else {
                        this_handle
                    }
                } else {
                    result
                };
                match self.raw(chosen) {
                    Ok(value) => self.dup(value),
                    Err(thrown) => self.raise(thrown),
                }
            }
            Err(thrown) => self.raise(thrown),
        }
    }

    /// Describes the exception value.
    pub(crate) fn describe_value(&self, val: JSValue) -> JsException {
        // SAFETY: pure checks on a value of this context.
        let is_error = unsafe { JS_IsError(val) };
        if is_error {
            let name = self
                .prop_string(val, c"name")
                .unwrap_or_else(|| "Error".to_owned());
            let message = self.prop_string(val, c"message").unwrap_or_default();
            let stack = self.prop_string(val, c"stack");
            let code = self.prop_string(val, c"code");
            return JsException {
                name,
                message,
                stack,
                code,
                is_error_object: true,
            };
        }
        // SAFETY: converts the value to a string.
        let text = self.owned(unsafe { JS_ToString(self.ctx, val) });
        let message = if text.is_exception() {
            self.clear_exception();
            "[unprintable thrown value]".to_owned()
        } else {
            self.string_of(text.raw()).unwrap_or_default()
        };
        JsException {
            name: "Error".to_owned(),
            message,
            stack: None,
            code: None,
            is_error_object: false,
        }
    }

    /// Returns the class of the object, if known.
    pub(crate) fn object_class_of(&self, val: JSValue) -> Option<ObjectClass> {
        // SAFETY: pure checks and calls on a value of this context.
        unsafe {
            if !JS_IsObject(val) {
                return None;
            }
            let typed = JS_GetTypedArrayType(val);
            if typed >= 0 {
                return typed_kind_from_enum(typed).map(ObjectClass::TypedArray);
            }
            if JS_IsFunction(self.ctx, val) {
                return Some(match self.class_tag(val).as_deref() {
                    Some("AsyncFunction") => ObjectClass::AsyncFunction,
                    Some("GeneratorFunction") => ObjectClass::GeneratorFunction,
                    Some("AsyncGeneratorFunction") => ObjectClass::AsyncGeneratorFunction,
                    _ => ObjectClass::Function,
                });
            }
            if JS_IsArray(val) {
                return Some(ObjectClass::Array);
            }
            if JS_IsError(val) {
                return Some(ObjectClass::Error);
            }
            if JS_IsDate(val) {
                return Some(ObjectClass::Date);
            }
            if JS_IsRegExp(val) {
                return Some(ObjectClass::RegExp);
            }
            if JS_IsPromise(val) {
                return Some(ObjectClass::Promise);
            }
            if JS_IsMap(val) {
                return Some(ObjectClass::Map);
            }
            if JS_IsSet(val) {
                return Some(ObjectClass::Set);
            }
            if JS_IsWeakMap(val) {
                return Some(ObjectClass::WeakMap);
            }
            if JS_IsDataView(val) {
                return Some(ObjectClass::DataView);
            }
            if JS_IsProxy(val) {
                return Some(ObjectClass::Proxy);
            }
        }
        Some(match self.class_tag(val).as_deref() {
            Some("ArrayBuffer") => ObjectClass::ArrayBuffer,
            Some("SharedArrayBuffer") => ObjectClass::SharedArrayBuffer,
            Some("WeakSet") => ObjectClass::WeakSet,
            Some("WeakRef") => ObjectClass::WeakRef,
            Some("Arguments") => ObjectClass::Arguments,
            Some("Boolean") => ObjectClass::BooleanObject,
            Some("Number") => ObjectClass::NumberObject,
            Some("String") => ObjectClass::StringObject,
            Some("Symbol") => ObjectClass::SymbolObject,
            Some("BigInt") => ObjectClass::BigIntObject,
            Some("Map Iterator") => ObjectClass::MapIterator,
            Some("Set Iterator") => ObjectClass::SetIterator,
            Some("Generator") => ObjectClass::GeneratorObject,
            Some("Module") => ObjectClass::ModuleNamespace,
            _ => ObjectClass::Plain,
        })
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
