// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/quickjs/scope_impl.rs
// Responsibility:   Implementation of the Scope trait on the QuickJS engine.
// Dependencies:     std, rquickjs (qjs), crate, crate::quickjs::scope, crate::quickjs::sab
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Implementation of [`Scope`] on the QuickJS engine.

use std::any::Any;
use std::collections::HashSet;
use std::ffi::{c_char, c_int, c_void};
use std::rc::Rc;

use rquickjs::qjs::*;

use super::classes::HostPayload;
use super::sab;
use super::scope::{AtomGuard, Owned, QjsScope, cstring, typed_kind_from_enum, typed_kind_to_enum};
use super::state::PersistEntry;
use crate::{
    ClassSpec, CodeKind, EngineError, ErrorSpec, ExternalBytes, Finalizer, FunctionSpec,
    HandleScope, ImportAttributes, JsException, JsResult, KeyFilter, MemberKind, MemberName,
    NativeFn, ObjectClass, Persistent, PromiseCapability, PromiseState, PropertyDescriptor,
    PropertyKey, RawBytes, Scope, ScriptOptions, SharedBlock, Thrown, TypedArrayKind, Value,
    ValueKind, ViewInfo, WellKnownSymbol,
};

const FIXED_SIZE: size_t = 0;

/// The context of a realm, as the anchor object of the realm remembers it.
///
/// The pointer carries no reference: the anchor holds a function that was
/// compiled in the context, and that function keeps the context alive for as
/// long as the anchor lives.
struct RealmContext(*mut JSContext);

impl QjsScope {
    /// The context behind the anchor of a realm.
    fn realm_context(&mut self, anchor: Value) -> JsResult<*mut JSContext> {
        Scope::wrapped(self, anchor)?
            .and_then(|data| data.downcast::<RealmContext>().ok())
            .map(|realm| realm.0)
            .ok_or_else(|| Thrown::type_error("the value is not the anchor of a realm"))
    }

    /// Runs `body` with the frame switched to the context of a realm.
    fn in_realm<T>(&mut self, anchor: Value, body: impl FnOnce(&mut QjsScope) -> T) -> JsResult<T> {
        let ctx = self.realm_context(anchor)?;
        let saved = std::mem::replace(&mut self.ctx, ctx);
        let result = body(self);
        self.ctx = saved;
        Ok(result)
    }

    fn atom(&self, key: PropertyKey<'_>) -> JsResult<AtomGuard> {
        // SAFETY: creates an atom reference that the guard releases.
        let atom = unsafe {
            match key {
                PropertyKey::Name(name) => JS_NewAtomLen(
                    self.ctx,
                    name.as_ptr() as *const c_char,
                    name.len() as size_t,
                ),
                PropertyKey::Index(index) => JS_NewAtomUInt32(self.ctx, index),
                PropertyKey::Value(handle) => {
                    let value = self.raw(handle)?;
                    JS_ValueToAtom(self.ctx, value)
                }
            }
        };
        if atom == JS_ATOM_NULL {
            return Err(self.take_exception());
        }
        Ok(self.guard(atom))
    }

    fn guard(&self, atom: JSAtom) -> AtomGuard {
        AtomGuard::new(self.ctx, atom)
    }

    fn number_value(&self, number: f64) -> JSValue {
        JS_NewFloat64(number)
    }

    fn bigint_words_of(&self, val: JSValue) -> Option<(bool, Vec<u64>)> {
        // SAFETY: pure tag inspection.
        let is_bigint = unsafe { JS_IsBigInt(val) };
        if !is_bigint {
            return None;
        }
        let radix = self.number_value(16.0);
        let text = self.call_method(val, c"toString", &[radix]).ok()?;
        let text = self.string_of(text.raw())?;
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.as_str()),
        };
        let mut words = Vec::new();
        let bytes = digits.as_bytes();
        let mut end = bytes.len();
        while end > 0 {
            let start = end.saturating_sub(16);
            let chunk = std::str::from_utf8(bytes.get(start..end)?).ok()?;
            words.push(u64::from_str_radix(chunk, 16).ok()?);
            end = start;
        }
        while words.last() == Some(&0) {
            words.pop();
        }
        Some((negative && !words.is_empty(), words))
    }

    fn eval_raw(&self, source: &str, options: &ScriptOptions, flags: c_int) -> JSValue {
        let filename = cstring(&options.filename).unwrap_or_default();
        let mut text = Vec::with_capacity(source.len() + 1);
        text.extend_from_slice(source.as_bytes());
        text.push(0);
        let mut eval_options = JSEvalOptions {
            version: num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_OPTIONS_VERSION),
            eval_flags: flags,
            filename: filename.as_ptr(),
            line_num: num_traits::AsPrimitive::<c_int>::as_(options.first_line.max(1)),
        };
        // SAFETY: the text is NUL terminated and outlives the call.
        unsafe {
            JS_Eval2(
                self.ctx,
                text.as_ptr() as *const c_char,
                source.len() as size_t,
                &mut eval_options,
            )
        }
    }

    fn strict_flag(options: &ScriptOptions) -> c_int {
        if options.strict {
            num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_FLAG_STRICT)
        } else {
            0
        }
    }

    fn module_pointer(value: JSValue) -> *mut JSModuleDef {
        // SAFETY: the caller checked that the value is a module.
        unsafe { JS_VALUE_GET_PTR(value) as *mut JSModuleDef }
    }

    fn is_module_value(value: JSValue) -> bool {
        // SAFETY: pure tag inspection.
        unsafe { JS_VALUE_GET_TAG(value) == JS_TAG_MODULE }
    }

    /// Compiles module source; the result is an owned module value.
    pub(crate) fn declare_module_source(&self, source: &str, url: &str) -> JsResult<JSValue> {
        let options = ScriptOptions::new(url);
        let flags = num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_MODULE)
            | num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_FLAG_COMPILE_ONLY);
        let value = self.eval_raw(source, &options, flags);
        if Self::is_exception(value) {
            return Err(self.take_exception());
        }
        self.sh
            .modules
            .borrow_mut()
            .insert(url.to_owned(), Self::module_pointer(value) as usize);
        Ok(value)
    }

    /// Reads module bytecode; the result is an owned module value.
    pub(crate) fn declare_module_bytecode(&self, bytes: &[u8], url: &str) -> JsResult<JSValue> {
        // SAFETY: the buffer is valid for the call.
        let value = unsafe {
            JS_ReadObject(
                self.ctx,
                bytes.as_ptr(),
                bytes.len() as size_t,
                num_traits::AsPrimitive::<c_int>::as_(JS_READ_OBJ_BYTECODE),
            )
        };
        if Self::is_exception(value) {
            return Err(self.take_exception());
        }
        if !Self::is_module_value(value) {
            // SAFETY: releases the value that is not a module.
            unsafe { JS_FreeValue(self.ctx, value) };
            return Err(Thrown::type_error(
                "the bytecode is not the bytecode of a module",
            ));
        }
        self.sh
            .modules
            .borrow_mut()
            .insert(url.to_owned(), Self::module_pointer(value) as usize);
        Ok(value)
    }

    /// Fills `import.meta` of a declared module through the module host.
    pub(crate) fn init_meta(&mut self, module: *mut JSModuleDef, url: &str) -> JsResult<()> {
        let host = self.sh.module_host.borrow().clone();
        let Some(host) = host else {
            return Ok(());
        };
        // SAFETY: the module definition belongs to this context.
        let meta = unsafe { JS_GetImportMeta(self.ctx, module) };
        let meta = self.adopt(meta)?;
        let scope: &mut dyn Scope = &mut *self;
        host.init_meta(scope, url, meta)
    }

    /// Declares a module whose exports come from the host.
    pub(crate) fn declare_synthetic(
        &self,
        name: &str,
        synthetic: &crate::SyntheticModule,
    ) -> JsResult<*mut JSModuleDef> {
        let cname = cstring(name)?;
        let exports = self.raw(synthetic.exports)?;
        let default_value = match synthetic.default_value {
            Some(handle) => Some(self.dup(self.raw(handle)?)),
            None => None,
        };
        // SAFETY: creates a native module and declares its exports.
        let module = unsafe { JS_NewCModule(self.ctx, cname.as_ptr(), Some(synthetic_init)) };
        if module.is_null() {
            return Err(self.take_exception());
        }
        for export in &synthetic.export_names {
            let cexport = cstring(export)?;
            // SAFETY: `module` was created above in this context.
            unsafe { JS_AddModuleExport(self.ctx, module, cexport.as_ptr()) };
        }
        // SAFETY: as above.
        unsafe { JS_AddModuleExport(self.ctx, module, c"default".as_ptr()) };
        let record = super::state::SynthRec {
            names: synthetic.export_names.clone(),
            exports: self.dup(exports),
            default_value,
        };
        if let Some(old) = self
            .sh
            .synthetic
            .borrow_mut()
            .insert(name.to_owned(), record)
        {
            // SAFETY: releases the references of the replaced record.
            unsafe {
                JS_FreeValue(self.ctx, old.exports);
                if let Some(value) = old.default_value {
                    JS_FreeValue(self.ctx, value);
                }
            }
        }
        self.sh
            .modules
            .borrow_mut()
            .insert(name.to_owned(), module as usize);
        Ok(module)
    }

    /// Sets the exports of a synthetic module from its record.
    pub(crate) fn fill_synthetic(&self, name: &str, module: *mut JSModuleDef) -> JsResult<()> {
        let (names, exports, default_value) = {
            let records = self.sh.synthetic.borrow();
            let Some(record) = records.get(name) else {
                return Err(Thrown::error(format!("no synthetic module named {name}")));
            };
            (record.names.clone(), record.exports, record.default_value)
        };
        for export in &names {
            let cexport = cstring(export)?;
            // SAFETY: reads a property and hands the new reference to the module.
            unsafe {
                let value = JS_GetPropertyStr(self.ctx, exports, cexport.as_ptr());
                if Self::is_exception(value) {
                    return Err(self.take_exception());
                }
                if JS_SetModuleExport(self.ctx, module, cexport.as_ptr(), value) < 0 {
                    return Err(self.take_exception());
                }
            }
        }
        let default = default_value.unwrap_or(exports);
        // SAFETY: duplicates the value that the module takes over.
        let rc =
            unsafe { JS_SetModuleExport(self.ctx, module, c"default".as_ptr(), self.dup(default)) };
        self.check(rc).map(|_| ())
    }

    fn make_weakref(&self, object: JSValue) -> JsResult<JSValue> {
        let constructor = self.global_prop(c"WeakRef")?;
        let mut argv = [object];
        // SAFETY: constructs a WeakRef of an object of this context.
        let weak = unsafe { JS_CallConstructor(self.ctx, constructor.raw(), 1, argv.as_mut_ptr()) };
        if Self::is_exception(weak) {
            Err(self.take_exception())
        } else {
            Ok(weak)
        }
    }

    fn deref_weak(&self, weak: JSValue) -> JsResult<Owned> {
        self.call_method(weak, c"deref", &[])
    }

    /// Address and size of the memory of an `ArrayBuffer` or `SharedArrayBuffer`.
    fn buffer_base(&self, buffer: JSValue) -> Option<RawBytes> {
        let mut size: size_t = 0;
        // SAFETY: the engine validates the kind of the value.
        let ptr = unsafe { JS_GetArrayBuffer(self.ctx, &mut size, buffer) };
        if !ptr.is_null() {
            return Some(RawBytes {
                ptr,
                len: num_traits::AsPrimitive::<usize>::as_(size),
            });
        }
        // SAFETY: queries the pending exception flag of the context.
        if unsafe { JS_HasException(self.ctx) } {
            self.clear_exception();
        } else {
            return Some(RawBytes {
                ptr: std::ptr::NonNull::<u8>::dangling().as_ptr(),
                len: 0,
            });
        }
        // A shared buffer is not served by the call above: read its address
        // through a temporary byte view.
        let mut argv = [buffer];
        // SAFETY: constructs a byte view over a buffer of this context.
        let view = self.owned(unsafe {
            JS_NewTypedArray(
                self.ctx,
                1,
                argv.as_mut_ptr(),
                typed_kind_to_enum(TypedArrayKind::Uint8),
            )
        });
        if view.is_exception() {
            self.clear_exception();
            return None;
        }
        self.view_base(view.raw())
    }

    /// Address and size of the memory that a typed array covers.
    /// The bytes of a typed array of any element type: its window of the
    /// buffer, from the byte offset over the byte length.
    fn view_base(&self, view: JSValue) -> Option<RawBytes> {
        let (mut offset, mut length, mut per_element): (size_t, size_t, size_t) = (0, 0, 0);
        // SAFETY: the engine validates the kind of the value; the returned
        // buffer is owned and released by `owned`.
        let buffer = self.owned(unsafe {
            JS_GetTypedArrayBuffer(self.ctx, view, &mut offset, &mut length, &mut per_element)
        });
        if buffer.is_exception() {
            self.clear_exception();
            return None;
        }
        let base = self.buffer_base(buffer.raw())?;
        let (offset, length) = (
            num_traits::AsPrimitive::<usize>::as_(offset),
            num_traits::AsPrimitive::<usize>::as_(length),
        );
        if offset.checked_add(length)? > base.len {
            return None;
        }
        if length == 0 {
            return Some(RawBytes {
                ptr: std::ptr::NonNull::<u8>::dangling().as_ptr(),
                len: 0,
            });
        }
        Some(RawBytes {
            // SAFETY: the window lies inside the buffer, checked above.
            ptr: unsafe { base.ptr.add(offset) },
            len: length,
        })
    }

    fn raw_bytes_of(&self, val: JSValue) -> Option<RawBytes> {
        // SAFETY: the engine functions validate the object kind; the returned
        // address is only reported to the caller.
        unsafe {
            if !JS_IsObject(val) {
                return None;
            }
            if JS_GetTypedArrayType(val) >= 0 {
                return self.view_base(val);
            }
            if JS_IsDataView(val) {
                let buffer = self.owned(JS_GetPropertyStr(self.ctx, val, c"buffer".as_ptr()));
                if buffer.is_exception() {
                    self.clear_exception();
                    return None;
                }
                let offset =
                    num_traits::AsPrimitive::<usize>::as_(self.prop_number(val, c"byteOffset")?);
                let length =
                    num_traits::AsPrimitive::<usize>::as_(self.prop_number(val, c"byteLength")?);
                let base = self.buffer_base(buffer.raw())?;
                if offset.checked_add(length)? > base.len {
                    return None;
                }
                return Some(RawBytes {
                    ptr: base.ptr.add(offset),
                    len: length,
                });
            }
        }
        match self.class_tag(val).as_deref() {
            Some("ArrayBuffer") | Some("SharedArrayBuffer") => self.buffer_base(val),
            _ => None,
        }
    }

    fn attributes_pass(&self, object: JSValue, atom: JSAtom, filter: &KeyFilter) -> bool {
        // SAFETY: reads and releases the descriptor of an own property.
        unsafe {
            let mut desc: JSPropertyDescriptor = std::mem::zeroed();
            let found = JS_GetOwnProperty(self.ctx, &mut desc, object, atom);
            if found <= 0 {
                if found < 0 {
                    self.clear_exception();
                }
                return false;
            }
            let flags = num_traits::AsPrimitive::<u32>::as_(desc.flags);
            JS_FreeValue(self.ctx, desc.value);
            JS_FreeValue(self.ctx, desc.getter);
            JS_FreeValue(self.ctx, desc.setter);
            let accessor = (flags & JS_PROP_TMASK) == JS_PROP_GETSET;
            if filter.only_writable && (accessor || flags & JS_PROP_WRITABLE == 0) {
                return false;
            }
            if filter.only_configurable && flags & JS_PROP_CONFIGURABLE == 0 {
                return false;
            }
            true
        }
    }

    fn attribute_flags(attributes: crate::PropertyAttributes, include_writable: bool) -> c_int {
        let mut flags = 0u32;
        if include_writable && attributes.writable {
            flags |= JS_PROP_WRITABLE;
        }
        if attributes.enumerable {
            flags |= JS_PROP_ENUMERABLE;
        }
        if attributes.configurable {
            flags |= JS_PROP_CONFIGURABLE;
        }
        num_traits::AsPrimitive::<c_int>::as_(flags)
    }

    fn member_atom(&self, name: &MemberName) -> JsResult<AtomGuard> {
        match name {
            MemberName::Name(text) => self.atom(PropertyKey::Name(text)),
            MemberName::Symbol(handle) => self.atom(PropertyKey::Value(*handle)),
        }
    }

    fn attach_host_object(
        &self,
        object: JSValue,
        atom: JSAtom,
        payload: HostPayload,
    ) -> JsResult<()> {
        let sentinel = self.new_host_object(payload)?;
        // SAFETY: the definition consumes the sentinel on success and failure.
        let rc = unsafe {
            JS_DefinePropertyValue(
                self.ctx,
                object,
                atom,
                sentinel,
                num_traits::AsPrimitive::<c_int>::as_(JS_PROP_CONFIGURABLE | JS_PROP_WRITABLE),
            )
        };
        if rc < 0 {
            return Err(self.take_exception());
        }
        if rc == 0 {
            return Err(Thrown::type_error("the object does not accept host data"));
        }
        Ok(())
    }

    fn host_object_of(&self, object: JSValue, atom: JSAtom) -> Option<*mut HostPayload> {
        // SAFETY: reads the descriptor of an own property and releases the
        // references that it carries; the host object stays alive through the
        // property of `object`.
        unsafe {
            let mut desc: JSPropertyDescriptor = std::mem::zeroed();
            let found = JS_GetOwnProperty(self.ctx, &mut desc, object, atom);
            if found < 0 {
                self.clear_exception();
                return None;
            }
            if found == 0 {
                return None;
            }
            let payload = self.host_payload(desc.value);
            JS_FreeValue(self.ctx, desc.value);
            JS_FreeValue(self.ctx, desc.getter);
            JS_FreeValue(self.ctx, desc.setter);
            payload
        }
    }

    fn view_of(&self, val: JSValue) -> Option<crate::ViewInfo> {
        // SAFETY: the engine functions validate the object kind.
        unsafe {
            let typed = JS_GetTypedArrayType(val);
            if typed >= 0 {
                let kind = typed_kind_from_enum(typed)?;
                let (mut offset, mut length, mut per_element): (size_t, size_t, size_t) = (0, 0, 0);
                let buffer = JS_GetTypedArrayBuffer(
                    self.ctx,
                    val,
                    &mut offset,
                    &mut length,
                    &mut per_element,
                );
                if Self::is_exception(buffer) {
                    self.clear_exception();
                    return None;
                }
                let per_element = num_traits::AsPrimitive::<usize>::as_(per_element).max(1);
                return Some(ViewInfo {
                    kind: Some(kind),
                    buffer: self.push(buffer),
                    byte_offset: num_traits::AsPrimitive::<usize>::as_(offset),
                    byte_length: num_traits::AsPrimitive::<usize>::as_(length),
                    length: num_traits::AsPrimitive::<usize>::as_(length) / per_element,
                });
            }
            if JS_IsDataView(val) {
                let buffer = JS_GetPropertyStr(self.ctx, val, c"buffer".as_ptr());
                if Self::is_exception(buffer) {
                    self.clear_exception();
                    return None;
                }
                let buffer = self.push(buffer);
                let offset =
                    num_traits::AsPrimitive::<usize>::as_(self.prop_number(val, c"byteOffset")?);
                let length =
                    num_traits::AsPrimitive::<usize>::as_(self.prop_number(val, c"byteLength")?);
                return Some(ViewInfo {
                    kind: None,
                    buffer,
                    byte_offset: offset,
                    byte_length: length,
                    length,
                });
            }
        }
        None
    }

    fn make_vec_buffer(&self, bytes: Vec<u8>) -> JsResult<JSValue> {
        struct Owner {
            capacity: usize,
        }
        unsafe extern "C" fn realloc_vec(
            _rt: *mut JSRuntime,
            opaque: *mut c_void,
            ptr: *mut c_void,
            size: size_t,
        ) -> *mut c_void {
            // SAFETY: `opaque` is the boxed owner and `ptr` the data pointer
            // of the vector that was leaked when the buffer was created.
            unsafe {
                let owner = opaque as *mut Owner;
                let capacity = (*owner).capacity;
                let mut vec = std::mem::ManuallyDrop::new(Vec::from_raw_parts(
                    ptr as *mut u8,
                    capacity,
                    capacity,
                ));
                if size == 0 {
                    std::mem::ManuallyDrop::drop(&mut vec);
                    drop(Box::from_raw(owner));
                    return std::ptr::null_mut();
                }
                let new_len = num_traits::AsPrimitive::<usize>::as_(size);
                if new_len > capacity {
                    if vec.try_reserve_exact(new_len - capacity).is_err() {
                        return std::ptr::null_mut();
                    }
                } else if new_len < capacity {
                    vec.truncate(new_len);
                    vec.shrink_to(new_len);
                }
                (*owner).capacity = vec.capacity();
                vec.as_mut_ptr() as *mut c_void
            }
        }
        let mut bytes = std::mem::ManuallyDrop::new(bytes);
        let ptr = bytes.as_mut_ptr();
        let len = bytes.len();
        let capacity = bytes.capacity();
        let owner = Box::into_raw(Box::new(Owner { capacity }));
        // SAFETY: ownership of the vector memory passes to the buffer; the
        // callback above frees it.
        let value = unsafe {
            JS_NewArrayBuffer(
                self.ctx,
                ptr,
                len as size_t,
                FIXED_SIZE,
                Some(realloc_vec),
                owner as *mut c_void,
                false,
            )
        };
        if Self::is_exception(value) {
            // SAFETY: the engine did not take the memory; reclaim it.
            unsafe {
                drop(Vec::from_raw_parts(ptr, len, capacity));
                drop(Box::from_raw(owner));
            }
            return Err(self.take_exception());
        }
        Ok(value)
    }
}

unsafe extern "C" fn microtask_job(
    ctx: *mut JSContext,
    _argc: c_int,
    argv: *mut JSValue,
) -> JSValue {
    // SAFETY: the engine passes the function that `enqueue_microtask` queued.
    unsafe { JS_Call(ctx, *argv, JS_UNDEFINED, 0, std::ptr::null_mut()) }
}

unsafe extern "C" fn synthetic_init(ctx: *mut JSContext, module: *mut JSModuleDef) -> c_int {
    // SAFETY: the engine passes a live context and the module being evaluated.
    unsafe {
        let Some(shared) = super::state::shared_of_ctx(ctx) else {
            return -1;
        };
        let atom = JS_GetModuleName(ctx, module);
        let mut len: size_t = 0;
        let raw = JS_AtomToCStringLen(ctx, &mut len, atom);
        if raw.is_null() {
            JS_FreeAtom(ctx, atom);
            return -1;
        }
        let name = String::from_utf8_lossy(std::slice::from_raw_parts(
            raw as *const u8,
            num_traits::AsPrimitive::<usize>::as_(len),
        ))
        .into_owned();
        JS_FreeCString(ctx, raw);
        JS_FreeAtom(ctx, atom);
        let scope = QjsScope::enter(shared, ctx);
        match scope.fill_synthetic(&name, module) {
            Ok(()) => 0,
            Err(thrown) => {
                scope.raise(thrown);
                -1
            }
        }
    }
}

impl Scope for QjsScope {
    fn undefined(&mut self) -> Value {
        self.push(JS_UNDEFINED)
    }

    fn null(&mut self) -> Value {
        self.push(JS_NULL)
    }

    fn boolean(&mut self, value: bool) -> Value {
        self.push(if value { JS_TRUE } else { JS_FALSE })
    }

    fn number(&mut self, value: f64) -> Value {
        self.push(JS_NewFloat64(value))
    }

    fn string(&mut self, text: &str) -> JsResult<Value> {
        let value = self.new_string_value(text);
        self.adopt(value)
    }

    fn string_from_utf16(&mut self, units: &[u16]) -> JsResult<Value> {
        // SAFETY: the pointer and the length describe the slice.
        let value = unsafe { JS_NewStringUTF16(self.ctx, units.as_ptr(), units.len() as size_t) };
        self.adopt(value)
    }

    fn string_from_latin1(&mut self, bytes: &[u8]) -> JsResult<Value> {
        let units: Vec<u16> = bytes.iter().map(|byte| u16::from(*byte)).collect();
        self.string_from_utf16(&units)
    }

    fn symbol(&mut self, description: Option<&str>) -> JsResult<Value> {
        match description {
            Some(text) => {
                let cdesc = cstring(text)?;
                // SAFETY: creates a new symbol.
                let value = unsafe { JS_NewSymbol(self.ctx, cdesc.as_ptr(), false) };
                self.adopt(value)
            }
            None => {
                let constructor = self.global_prop(c"Symbol")?;
                // SAFETY: calls the global `Symbol` function with no arguments.
                let value = unsafe {
                    JS_Call(
                        self.ctx,
                        constructor.raw(),
                        JS_UNDEFINED,
                        0,
                        std::ptr::null_mut(),
                    )
                };
                self.adopt(value)
            }
        }
    }

    fn symbol_for(&mut self, key: &str) -> JsResult<Value> {
        let ckey = cstring(key)?;
        // SAFETY: creates or finds a registered symbol.
        let value = unsafe { JS_NewSymbol(self.ctx, ckey.as_ptr(), true) };
        self.adopt(value)
    }

    fn well_known_symbol(&mut self, symbol: WellKnownSymbol) -> JsResult<Value> {
        let constructor = self.global_prop(c"Symbol")?;
        let name = cstring(symbol.property_name())?;
        // SAFETY: reads a property of the `Symbol` function.
        let value = unsafe { JS_GetPropertyStr(self.ctx, constructor.raw(), name.as_ptr()) };
        self.adopt(value)
    }

    fn bigint_from_i64(&mut self, value: i64) -> JsResult<Value> {
        // SAFETY: creates a bigint.
        let value = unsafe { JS_NewBigInt64(self.ctx, value) };
        self.adopt(value)
    }

    fn bigint_from_u64(&mut self, value: u64) -> JsResult<Value> {
        // SAFETY: creates a bigint.
        let value = unsafe { JS_NewBigUint64(self.ctx, value) };
        self.adopt(value)
    }

    fn bigint_from_words(&mut self, negative: bool, words: &[u64]) -> JsResult<Value> {
        let trimmed = words
            .iter()
            .rposition(|&word| word != 0)
            .map_or(0, |last| last + 1);
        let Some((top, lower)) = words.get(..trimmed).and_then(<[u64]>::split_last) else {
            return self.bigint_from_i64(0);
        };
        let mut digits = format!("0x{top:x}");
        for word in lower.iter().rev() {
            digits.push_str(&format!("{word:016x}"));
        }
        let constructor = self.global_prop(c"BigInt")?;
        let text = self.owned(self.new_string_value(&digits));
        // SAFETY: calls the global `BigInt` function with one string.
        let magnitude = self.owned(unsafe {
            let mut argv = [text.raw()];
            JS_Call(
                self.ctx,
                constructor.raw(),
                JS_UNDEFINED,
                1,
                argv.as_mut_ptr(),
            )
        });
        if magnitude.is_exception() {
            return Err(self.take_exception());
        }
        if !negative {
            return Ok(self.push(magnitude.into_raw()));
        }
        let options = ScriptOptions::new("<nurt-negate>");
        let negate = self.owned(self.eval_raw("(function (x) { return -x; })", &options, 0));
        if negate.is_exception() {
            return Err(self.take_exception());
        }
        // SAFETY: calls the helper function with the magnitude.
        let result = unsafe {
            let mut argv = [magnitude.raw()];
            JS_Call(self.ctx, negate.raw(), JS_UNDEFINED, 1, argv.as_mut_ptr())
        };
        self.adopt(result)
    }

    fn global(&mut self) -> Value {
        // SAFETY: returns a new reference to the global object.
        let global = unsafe { JS_GetGlobalObject(self.ctx) };
        self.push(global)
    }

    fn kind(&mut self, value: Value) -> ValueKind {
        let val = self.raw_or_undefined(value);
        // SAFETY: pure checks on a value of this context.
        unsafe {
            let tag = JS_VALUE_GET_TAG(val);
            if tag == JS_TAG_NULL {
                ValueKind::Null
            } else if tag == JS_TAG_BOOL {
                ValueKind::Boolean
            } else if tag == JS_TAG_INT || tag == JS_TAG_FLOAT64 {
                ValueKind::Number
            } else if tag == JS_TAG_STRING || tag == JS_TAG_STRING_ROPE {
                ValueKind::String
            } else if tag == JS_TAG_SYMBOL {
                ValueKind::Symbol
            } else if tag == JS_TAG_BIG_INT || tag == JS_TAG_SHORT_BIG_INT {
                ValueKind::BigInt
            } else if tag == JS_TAG_OBJECT {
                if JS_IsFunction(self.ctx, val) {
                    ValueKind::Function
                } else if let Some(payload) = self.host_payload(val) {
                    if matches!(&*payload, HostPayload::External(_)) {
                        ValueKind::External
                    } else {
                        ValueKind::Object
                    }
                } else {
                    ValueKind::Object
                }
            } else {
                ValueKind::Undefined
            }
        }
    }

    fn object_class(&mut self, value: Value) -> Option<ObjectClass> {
        let val = self.sh.lookup(value)?;
        self.object_class_of(val)
    }

    fn is_callable(&mut self, value: Value) -> bool {
        let val = self.raw_or_undefined(value);
        // SAFETY: pure check on a value of this context.
        unsafe { JS_IsFunction(self.ctx, val) }
    }

    fn is_constructor(&mut self, value: Value) -> bool {
        let val = self.raw_or_undefined(value);
        // SAFETY: pure check on a value of this context.
        unsafe { JS_IsConstructor(self.ctx, val) }
    }

    fn is_array(&mut self, value: Value) -> bool {
        let val = self.raw_or_undefined(value);
        // SAFETY: pure check on a value.
        unsafe { JS_IsArray(val) }
    }

    fn is_error(&mut self, value: Value) -> bool {
        let val = self.raw_or_undefined(value);
        // SAFETY: pure check on a value.
        unsafe { JS_IsError(val) }
    }

    fn strict_equals(&mut self, a: Value, b: Value) -> bool {
        let (left, right) = (self.raw_or_undefined(a), self.raw_or_undefined(b));
        // SAFETY: pure comparison of values of this context.
        unsafe { JS_IsStrictEqual(self.ctx, left, right) }
    }

    fn same_value(&mut self, a: Value, b: Value) -> bool {
        let (left, right) = (self.raw_or_undefined(a), self.raw_or_undefined(b));
        // SAFETY: pure comparison of values of this context.
        unsafe { JS_IsSameValue(self.ctx, left, right) }
    }

    fn as_bool(&mut self, value: Value) -> Option<bool> {
        let val = self.sh.lookup(value)?;
        // SAFETY: pure tag inspection.
        unsafe {
            if JS_IsBool(val) {
                Some(JS_VALUE_GET_BOOL(val))
            } else {
                None
            }
        }
    }

    fn as_number(&mut self, value: Value) -> Option<f64> {
        let val = self.sh.lookup(value)?;
        self.number_of(val)
    }

    fn as_string(&mut self, value: Value) -> Option<String> {
        let val = self.sh.lookup(value)?;
        self.string_of(val)
    }

    fn as_utf16(&mut self, value: Value) -> Option<Vec<u16>> {
        let val = self.sh.lookup(value)?;
        // SAFETY: the value is checked to be a string; the buffer is released
        // after the copy.
        unsafe {
            if !JS_IsString(val) {
                return None;
            }
            let mut len: size_t = 0;
            let ptr = JS_ToCStringLenUTF16(self.ctx, &mut len, val);
            if ptr.is_null() {
                self.clear_exception();
                return None;
            }
            let units = std::slice::from_raw_parts(ptr, num_traits::AsPrimitive::<usize>::as_(len))
                .to_vec();
            JS_FreeCStringUTF16(self.ctx, ptr);
            Some(units)
        }
    }

    fn as_latin1(&mut self, value: Value) -> Option<Vec<u8>> {
        let units = self.as_utf16(value)?;
        units.iter().map(|unit| u8::try_from(*unit).ok()).collect()
    }

    fn string_length(&mut self, value: Value) -> Option<usize> {
        self.as_utf16(value).map(|units| units.len())
    }

    fn as_bigint_i64(&mut self, value: Value) -> Option<(i64, bool)> {
        let val = self.sh.lookup(value)?;
        let (negative, words) = self.bigint_words_of(val)?;
        let magnitude = words.first().copied().unwrap_or(0);
        let lossless = words.len() <= 1
            && if negative {
                magnitude <= (1u64 << 63)
            } else {
                magnitude < (1u64 << 63)
            };
        let bits = if negative {
            num_traits::AsPrimitive::<i64>::as_(magnitude).wrapping_neg()
        } else {
            num_traits::AsPrimitive::<i64>::as_(magnitude)
        };
        Some((bits, lossless))
    }

    fn bigint_words(&mut self, value: Value) -> Option<(bool, Vec<u64>)> {
        let val = self.sh.lookup(value)?;
        self.bigint_words_of(val)
    }

    fn symbol_description(&mut self, value: Value) -> Option<Option<String>> {
        let val = self.sh.lookup(value)?;
        // SAFETY: pure tag inspection.
        if !unsafe { JS_IsSymbol(val) } {
            return None;
        }
        // SAFETY: reads `description` of a symbol.
        let description =
            self.owned(unsafe { JS_GetPropertyStr(self.ctx, val, c"description".as_ptr()) });
        if description.is_exception() {
            self.clear_exception();
            return Some(None);
        }
        Some(self.string_of(description.raw()))
    }

    fn to_boolean(&mut self, value: Value) -> bool {
        let val = self.raw_or_undefined(value);
        // SAFETY: converts a value of this context.
        let rc = unsafe { JS_ToBool(self.ctx, val) };
        if rc < 0 {
            self.clear_exception();
            return false;
        }
        rc > 0
    }

    fn to_number(&mut self, value: Value) -> JsResult<f64> {
        let val = self.raw(value)?;
        let mut number = 0f64;
        // SAFETY: converts a value of this context.
        let rc = unsafe { JS_ToFloat64(self.ctx, &mut number, val) };
        self.check(rc)?;
        Ok(number)
    }

    fn to_string(&mut self, value: Value) -> JsResult<Value> {
        let val = self.raw(value)?;
        // SAFETY: converts a value of this context.
        let text = unsafe { JS_ToString(self.ctx, val) };
        self.adopt(text)
    }

    fn to_rust_string(&mut self, value: Value) -> JsResult<String> {
        let text = self.to_string(value)?;
        let val = self.raw(text)?;
        Ok(self.string_of(val).unwrap_or_default())
    }

    fn to_object(&mut self, value: Value) -> JsResult<Value> {
        let val = self.raw(value)?;
        // SAFETY: converts a value of this context.
        let object = unsafe { JS_ToObject(self.ctx, val) };
        self.adopt(object)
    }

    fn new_object(&mut self) -> JsResult<Value> {
        // SAFETY: creates an object.
        let object = unsafe { JS_NewObject(self.ctx) };
        self.adopt(object)
    }

    fn new_object_with_prototype(&mut self, prototype: Option<Value>) -> JsResult<Value> {
        let proto = match prototype {
            Some(handle) => self.raw(handle)?,
            None => JS_NULL,
        };
        // SAFETY: creates an object with the given prototype.
        let object = unsafe { JS_NewObjectProto(self.ctx, proto) };
        self.adopt(object)
    }

    fn new_array(&mut self) -> JsResult<Value> {
        // SAFETY: creates an array.
        let array = unsafe { JS_NewArray(self.ctx) };
        self.adopt(array)
    }

    fn new_array_from(&mut self, items: &[Value]) -> JsResult<Value> {
        let array = self.new_array()?;
        let target = self.raw(array)?;
        for (index, item) in items.iter().enumerate() {
            let val = self.raw(*item)?;
            // SAFETY: the call consumes the duplicated value.
            let rc = unsafe {
                JS_SetPropertyUint32(
                    self.ctx,
                    target,
                    num_traits::AsPrimitive::<u32>::as_(index),
                    self.dup(val),
                )
            };
            self.check(rc)?;
        }
        Ok(array)
    }

    fn array_length(&mut self, array: Value) -> JsResult<u32> {
        let val = self.raw(array)?;
        let mut length: i64 = 0;
        // SAFETY: reads the length of an array-like value.
        let rc = unsafe { JS_GetLength(self.ctx, val, &mut length) };
        self.check(rc)?;
        Ok(u32::try_from(length.max(0)).unwrap_or(u32::MAX))
    }

    fn get(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<Value> {
        let target = self.raw(object)?;
        let atom = self.atom(key)?;
        // SAFETY: reads a property of a value of this context.
        let value = unsafe { JS_GetProperty(self.ctx, target, atom.atom) };
        self.adopt(value)
    }

    fn set(&mut self, object: Value, key: PropertyKey<'_>, value: Value) -> JsResult<()> {
        let target = self.raw(object)?;
        let val = self.raw(value)?;
        let atom = self.atom(key)?;
        // SAFETY: the call consumes the duplicated value.
        let rc = unsafe { JS_SetProperty(self.ctx, target, atom.atom, self.dup(val)) };
        self.check(rc).map(|_| ())
    }

    fn has(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<bool> {
        let target = self.raw(object)?;
        let atom = self.atom(key)?;
        // SAFETY: queries a property of a value of this context.
        let rc = unsafe { JS_HasProperty(self.ctx, target, atom.atom) };
        Ok(self.check(rc)? > 0)
    }

    fn has_own(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<bool> {
        let target = self.raw(object)?;
        let atom = self.atom(key)?;
        // SAFETY: reads and releases the descriptor of an own property.
        unsafe {
            let mut desc: JSPropertyDescriptor = std::mem::zeroed();
            let found = JS_GetOwnProperty(self.ctx, &mut desc, target, atom.atom);
            self.check(found)?;
            if found > 0 {
                JS_FreeValue(self.ctx, desc.value);
                JS_FreeValue(self.ctx, desc.getter);
                JS_FreeValue(self.ctx, desc.setter);
            }
            Ok(found > 0)
        }
    }

    fn delete(&mut self, object: Value, key: PropertyKey<'_>) -> JsResult<bool> {
        let target = self.raw(object)?;
        let atom = self.atom(key)?;
        // SAFETY: deletes a property of a value of this context.
        let rc = unsafe { JS_DeleteProperty(self.ctx, target, atom.atom, 0) };
        Ok(self.check(rc)? > 0)
    }

    fn define_property(
        &mut self,
        object: Value,
        key: PropertyKey<'_>,
        descriptor: &PropertyDescriptor,
    ) -> JsResult<bool> {
        let target = self.raw(object)?;
        let atom = self.atom(key)?;
        let value = descriptor
            .value
            .map(|handle| self.raw(handle))
            .transpose()?;
        let getter = descriptor.get.map(|handle| self.raw(handle)).transpose()?;
        let setter = descriptor.set.map(|handle| self.raw(handle)).transpose()?;
        let mut flags = 0u32;
        if value.is_some() {
            flags |= JS_PROP_HAS_VALUE;
        }
        if getter.is_some() {
            flags |= JS_PROP_HAS_GET;
        }
        if setter.is_some() {
            flags |= JS_PROP_HAS_SET;
        }
        if let Some(writable) = descriptor.writable {
            flags |= JS_PROP_HAS_WRITABLE | if writable { JS_PROP_WRITABLE } else { 0 };
        }
        if let Some(enumerable) = descriptor.enumerable {
            flags |= JS_PROP_HAS_ENUMERABLE | if enumerable { JS_PROP_ENUMERABLE } else { 0 };
        }
        if let Some(configurable) = descriptor.configurable {
            flags |= JS_PROP_HAS_CONFIGURABLE
                | if configurable {
                    JS_PROP_CONFIGURABLE
                } else {
                    0
                };
        }
        // SAFETY: the call does not consume its value arguments.
        let rc = unsafe {
            JS_DefineProperty(
                self.ctx,
                target,
                atom.atom,
                value.unwrap_or(JS_UNDEFINED),
                getter.unwrap_or(JS_UNDEFINED),
                setter.unwrap_or(JS_UNDEFINED),
                num_traits::AsPrimitive::<c_int>::as_(flags),
            )
        };
        Ok(self.check(rc)? > 0)
    }

    fn get_own_property_descriptor(
        &mut self,
        object: Value,
        key: PropertyKey<'_>,
    ) -> JsResult<Option<PropertyDescriptor>> {
        let target = self.raw(object)?;
        let atom = self.atom(key)?;
        // SAFETY: reads the descriptor of an own property and takes over its
        // value references.
        unsafe {
            let mut desc: JSPropertyDescriptor = std::mem::zeroed();
            let found = JS_GetOwnProperty(self.ctx, &mut desc, target, atom.atom);
            self.check(found)?;
            if found == 0 {
                return Ok(None);
            }
            let flags = num_traits::AsPrimitive::<u32>::as_(desc.flags);
            let value = self.push(desc.value);
            let getter = self.push(desc.getter);
            let setter = self.push(desc.setter);
            let enumerable = Some(flags & JS_PROP_ENUMERABLE != 0);
            let configurable = Some(flags & JS_PROP_CONFIGURABLE != 0);
            if (flags & JS_PROP_TMASK) == JS_PROP_GETSET {
                Ok(Some(PropertyDescriptor {
                    value: None,
                    get: Some(getter),
                    set: Some(setter),
                    writable: None,
                    enumerable,
                    configurable,
                }))
            } else {
                Ok(Some(PropertyDescriptor {
                    value: Some(value),
                    get: None,
                    set: None,
                    writable: Some(flags & JS_PROP_WRITABLE != 0),
                    enumerable,
                    configurable,
                }))
            }
        }
    }

    fn own_keys(&mut self, object: Value, filter: KeyFilter) -> JsResult<Vec<Value>> {
        let mut current = self.dup(self.raw(object)?);
        let mut flags = 0u32;
        if filter.strings {
            flags |= JS_GPN_STRING_MASK;
        }
        if filter.symbols {
            flags |= JS_GPN_SYMBOL_MASK;
        }
        if filter.only_enumerable {
            flags |= JS_GPN_ENUM_ONLY;
        }
        let mut seen: HashSet<u32> = HashSet::new();
        let mut keys = Vec::new();
        loop {
            let holder = self.owned(current);
            let mut table: *mut JSPropertyEnum = std::ptr::null_mut();
            let mut count: u32 = 0;
            // SAFETY: lists the own property names of a value of this context.
            let rc = unsafe {
                JS_GetOwnPropertyNames(
                    self.ctx,
                    &mut table,
                    &mut count,
                    holder.raw(),
                    num_traits::AsPrimitive::<c_int>::as_(flags),
                )
            };
            self.check(rc)?;
            for index in 0..count as usize {
                // SAFETY: `index` is below the count that the engine returned.
                let entry = unsafe { *table.add(index) };
                if !seen.insert(entry.atom) {
                    continue;
                }
                if (filter.only_writable || filter.only_configurable)
                    && !self.attributes_pass(holder.raw(), entry.atom, &filter)
                {
                    continue;
                }
                // SAFETY: converts an atom of the listing to a value.
                let key = unsafe {
                    let value = JS_AtomToValue(self.ctx, entry.atom);
                    if JS_VALUE_GET_TAG(value) == JS_TAG_INT && !filter.index_keys_as_numbers {
                        JS_FreeValue(self.ctx, value);
                        JS_AtomToString(self.ctx, entry.atom)
                    } else {
                        value
                    }
                };
                keys.push(self.push(key));
            }
            // SAFETY: releases the listing.
            unsafe { JS_FreePropertyEnum(self.ctx, table, count) };
            if filter.own_only {
                break;
            }
            // SAFETY: reads the prototype of a value of this context.
            let proto = unsafe { JS_GetPrototype(self.ctx, holder.raw()) };
            if Self::is_exception(proto) {
                return Err(self.take_exception());
            }
            // SAFETY: pure tag inspection.
            if unsafe { JS_IsNull(proto) || !JS_IsObject(proto) } {
                // SAFETY: releases the prototype reference.
                unsafe { JS_FreeValue(self.ctx, proto) };
                break;
            }
            current = proto;
        }
        Ok(keys)
    }

    fn get_prototype(&mut self, object: Value) -> JsResult<Value> {
        let val = self.raw(object)?;
        // SAFETY: reads the prototype of a value of this context.
        let proto = unsafe { JS_GetPrototype(self.ctx, val) };
        self.adopt(proto)
    }

    fn set_prototype(&mut self, object: Value, prototype: Value) -> JsResult<()> {
        let (target, proto) = (self.raw(object)?, self.raw(prototype)?);
        // SAFETY: changes the prototype of a value of this context.
        let rc = unsafe { JS_SetPrototype(self.ctx, target, proto) };
        if self.check(rc)? == 0 {
            return Err(Thrown::type_error("cannot set the prototype of the object"));
        }
        Ok(())
    }

    fn freeze(&mut self, object: Value) -> JsResult<()> {
        let val = self.raw(object)?;
        // SAFETY: freezes a value of this context.
        let rc = unsafe { JS_FreezeObject(self.ctx, val) };
        self.check(rc).map(|_| ())
    }

    fn seal(&mut self, object: Value) -> JsResult<()> {
        let val = self.raw(object)?;
        // SAFETY: seals a value of this context.
        let rc = unsafe { JS_SealObject(self.ctx, val) };
        self.check(rc).map(|_| ())
    }

    fn instance_of(&mut self, value: Value, constructor: Value) -> JsResult<bool> {
        let (val, ctor) = (self.raw(value)?, self.raw(constructor)?);
        // SAFETY: evaluates `instanceof` on values of this context.
        let rc = unsafe { JS_IsInstanceOf(self.ctx, val, ctor) };
        Ok(self.check(rc)? > 0)
    }

    fn new_function(&mut self, spec: FunctionSpec) -> JsResult<Value> {
        let function =
            self.make_native(&spec.name, spec.length, spec.constructor, spec.callback)?;
        if spec.constructor {
            // SAFETY: gives the constructor its prototype object.
            unsafe {
                let proto = self.owned(JS_NewObject(self.ctx));
                if proto.is_exception() {
                    JS_FreeValue(self.ctx, function);
                    return Err(self.take_exception());
                }
                JS_SetConstructor(self.ctx, function, proto.raw());
            }
        }
        Ok(self.push(function))
    }

    fn new_class(&mut self, spec: ClassSpec) -> JsResult<Value> {
        let parent = match spec.parent {
            Some(handle) => Some(self.raw(handle)?),
            None => None,
        };
        // SAFETY: builds the prototype object and the constructor.
        let (proto, constructor) = unsafe {
            let parent_proto = match parent {
                Some(parent) => {
                    let value =
                        self.owned(JS_GetPropertyStr(self.ctx, parent, c"prototype".as_ptr()));
                    if value.is_exception() {
                        return Err(self.take_exception());
                    }
                    Some(value)
                }
                None => None,
            };
            let proto = match &parent_proto {
                Some(value) => JS_NewObjectProto(self.ctx, value.raw()),
                None => JS_NewObject(self.ctx),
            };
            if Self::is_exception(proto) {
                return Err(self.take_exception());
            }
            (
                self.owned(proto),
                self.make_native(&spec.name, spec.length, true, spec.constructor.clone()),
            )
        };
        let constructor = self.owned(constructor?);
        // SAFETY: links the constructor and the prototype object.
        unsafe {
            JS_SetConstructor(self.ctx, constructor.raw(), proto.raw());
            if let Some(parent) = parent
                && JS_SetPrototype(self.ctx, constructor.raw(), parent) < 0
            {
                return Err(self.take_exception());
            }
        }
        for member in &spec.members {
            let target = if member.is_static {
                constructor.raw()
            } else {
                proto.raw()
            };
            let atom = self.member_atom(&member.name)?;
            let name = match &member.name {
                MemberName::Name(text) => text.clone(),
                MemberName::Symbol(_) => String::new(),
            };
            match &member.kind {
                MemberKind::Value(handle) => {
                    let val = self.raw(*handle)?;
                    // SAFETY: the definition consumes the duplicated value.
                    let rc = unsafe {
                        JS_DefinePropertyValue(
                            self.ctx,
                            target,
                            atom.atom,
                            self.dup(val),
                            Self::attribute_flags(member.attributes, true),
                        )
                    };
                    self.check(rc)?;
                }
                MemberKind::Method(callback) => {
                    let function = self.make_native(&name, 0, false, callback.clone())?;
                    // SAFETY: the definition consumes the function.
                    let rc = unsafe {
                        JS_DefinePropertyValue(
                            self.ctx,
                            target,
                            atom.atom,
                            function,
                            Self::attribute_flags(member.attributes, true),
                        )
                    };
                    self.check(rc)?;
                }
                MemberKind::Accessor { get, set } => {
                    let getter = match get {
                        Some(callback) => self.make_native(&name, 0, false, callback.clone())?,
                        None => JS_UNDEFINED,
                    };
                    let setter = match set {
                        Some(callback) => self.make_native(&name, 1, false, callback.clone())?,
                        None => JS_UNDEFINED,
                    };
                    // SAFETY: the definition consumes the getter and the setter.
                    let rc = unsafe {
                        JS_DefinePropertyGetSet(
                            self.ctx,
                            target,
                            atom.atom,
                            getter,
                            setter,
                            Self::attribute_flags(member.attributes, false),
                        )
                    };
                    self.check(rc)?;
                }
            }
        }
        Ok(self.push(constructor.into_raw()))
    }

    fn call(&mut self, function: Value, this: Value, args: &[Value]) -> JsResult<Value> {
        let (func, receiver) = (self.raw(function)?, self.raw(this)?);
        let mut argv = args
            .iter()
            .map(|arg| self.raw(*arg))
            .collect::<JsResult<Vec<_>>>()?;
        // SAFETY: calls a value of this context with values of this context.
        let result = unsafe {
            JS_Call(
                self.ctx,
                func,
                receiver,
                num_traits::AsPrimitive::<c_int>::as_(argv.len()),
                argv.as_mut_ptr(),
            )
        };
        self.adopt(result)
    }

    fn construct(&mut self, function: Value, args: &[Value]) -> JsResult<Value> {
        let func = self.raw(function)?;
        let mut argv = args
            .iter()
            .map(|arg| self.raw(*arg))
            .collect::<JsResult<Vec<_>>>()?;
        // SAFETY: constructs with values of this context.
        let result = unsafe {
            JS_CallConstructor(
                self.ctx,
                func,
                num_traits::AsPrimitive::<c_int>::as_(argv.len()),
                argv.as_mut_ptr(),
            )
        };
        self.adopt(result)
    }

    fn new_error(&mut self, spec: &ErrorSpec) -> JsResult<Value> {
        let error = self.build_error(spec);
        self.adopt(error)
    }

    fn describe_exception(&mut self, value: Value) -> JsException {
        let val = self.raw_or_undefined(value);
        self.describe_value(val)
    }

    fn describe_thrown(&mut self, thrown: &Thrown) -> EngineError {
        match thrown {
            Thrown::Value(handle) => {
                let val = self.raw_or_undefined(*handle);
                let description = self.describe_value(val);
                if description.name == "InternalError"
                    && description.message.contains("out of memory")
                {
                    EngineError::OutOfMemory
                } else {
                    EngineError::Exception(description)
                }
            }
            Thrown::Error(spec) => EngineError::Exception(JsException {
                name: spec.kind.name().to_owned(),
                message: spec.message.clone(),
                stack: None,
                code: spec.code.clone(),
                is_error_object: true,
            }),
            Thrown::Terminated(kind) => EngineError::Terminated(*kind),
        }
    }

    fn new_date(&mut self, milliseconds: f64) -> JsResult<Value> {
        // SAFETY: creates a date.
        let date = unsafe { JS_NewDate(self.ctx, milliseconds) };
        self.adopt(date)
    }

    fn date_value(&mut self, value: Value) -> Option<f64> {
        let val = self.sh.lookup(value)?;
        // SAFETY: checks the value and converts it to its time value.
        unsafe {
            if !JS_IsDate(val) {
                return None;
            }
            let mut time = 0f64;
            if JS_ToFloat64(self.ctx, &mut time, val) < 0 {
                self.clear_exception();
                return None;
            }
            Some(time)
        }
    }

    fn json_parse(&mut self, text: &str) -> JsResult<Value> {
        let mut buffer = Vec::with_capacity(text.len() + 1);
        buffer.extend_from_slice(text.as_bytes());
        buffer.push(0);
        // SAFETY: the buffer is NUL terminated and outlives the call.
        let value = unsafe {
            JS_ParseJSON(
                self.ctx,
                buffer.as_ptr() as *const c_char,
                text.len() as size_t,
                c"<json>".as_ptr(),
            )
        };
        self.adopt(value)
    }

    fn json_stringify(&mut self, value: Value) -> JsResult<Option<String>> {
        let val = self.raw(value)?;
        // SAFETY: serializes a value of this context.
        let text =
            self.owned(unsafe { JS_JSONStringify(self.ctx, val, JS_UNDEFINED, JS_UNDEFINED) });
        if text.is_exception() {
            return Err(self.take_exception());
        }
        Ok(self.string_of(text.raw()))
    }

    fn new_array_buffer(&mut self, len: usize) -> JsResult<Value> {
        self.new_array_buffer_from_vec(vec![0u8; len])
    }

    fn new_array_buffer_from_vec(&mut self, bytes: Vec<u8>) -> JsResult<Value> {
        let buffer = self.make_vec_buffer(bytes)?;
        Ok(self.push(buffer))
    }

    fn new_external_array_buffer(&mut self, owner: Box<dyn ExternalBytes>) -> JsResult<Value> {
        unsafe extern "C" fn release_owner(
            _rt: *mut JSRuntime,
            opaque: *mut c_void,
            _ptr: *mut c_void,
            size: size_t,
        ) -> *mut c_void {
            if size == 0 {
                // SAFETY: `opaque` is the box that `new_external_array_buffer` leaked.
                drop(unsafe { Box::from_raw(opaque as *mut Box<dyn ExternalBytes>) });
            }
            std::ptr::null_mut()
        }
        let mut holder: Box<Box<dyn ExternalBytes>> = Box::new(owner);
        let (ptr, len) = {
            let bytes = holder.bytes();
            (bytes.as_mut_ptr(), bytes.len())
        };
        let raw = Box::into_raw(holder);
        // SAFETY: the buffer owns the leaked box until it is released.
        let value = unsafe {
            JS_NewArrayBuffer(
                self.ctx,
                ptr,
                len as size_t,
                FIXED_SIZE,
                Some(release_owner),
                raw as *mut c_void,
                false,
            )
        };
        if Self::is_exception(value) {
            // SAFETY: the engine did not take the box; reclaim it.
            drop(unsafe { Box::from_raw(raw) });
            return Err(self.take_exception());
        }
        Ok(self.push(value))
    }

    fn new_shared_array_buffer(&mut self, block: &SharedBlock) -> JsResult<Value> {
        let ptr = sab::register(block);
        // SAFETY: the buffer references memory that the registry keeps alive.
        let value = unsafe {
            JS_NewArrayBuffer(
                self.ctx,
                ptr,
                block.len() as size_t,
                FIXED_SIZE,
                Some(sab::release_callback),
                std::ptr::null_mut(),
                true,
            )
        };
        if Self::is_exception(value) {
            sab::release(ptr);
            return Err(self.take_exception());
        }
        Ok(self.push(value))
    }

    fn shared_block(&mut self, value: Value) -> Option<SharedBlock> {
        let val = self.sh.lookup(value)?;
        if self.class_tag(val).as_deref() != Some("SharedArrayBuffer") {
            return None;
        }
        let bytes = self.raw_bytes_of(val)?;
        sab::lookup(bytes.ptr)
    }

    fn detach_array_buffer(&mut self, buffer: Value) -> JsResult<()> {
        let val = self.raw(buffer)?;
        // SAFETY: detaches a value of this context.
        unsafe { JS_DetachArrayBuffer(self.ctx, val) };
        Ok(())
    }

    fn is_detached(&mut self, buffer: Value) -> bool {
        let Some(val) = self.sh.lookup(buffer) else {
            return false;
        };
        // SAFETY: reads `detached` of a value of this context.
        let flag = self.owned(unsafe { JS_GetPropertyStr(self.ctx, val, c"detached".as_ptr()) });
        if flag.is_exception() {
            self.clear_exception();
            return false;
        }
        // SAFETY: pure tag inspection.
        unsafe { JS_IsBool(flag.raw()) && JS_VALUE_GET_BOOL(flag.raw()) }
    }

    fn new_typed_array(
        &mut self,
        kind: TypedArrayKind,
        buffer: Value,
        byte_offset: usize,
        length: usize,
    ) -> JsResult<Value> {
        let buf = self.raw(buffer)?;
        let mut argv = [
            buf,
            JS_NewFloat64(byte_offset as f64),
            JS_NewFloat64(length as f64),
        ];
        // SAFETY: constructs a view over a buffer of this context.
        let view =
            unsafe { JS_NewTypedArray(self.ctx, 3, argv.as_mut_ptr(), typed_kind_to_enum(kind)) };
        self.adopt(view)
    }

    fn new_data_view(
        &mut self,
        buffer: Value,
        byte_offset: usize,
        byte_length: usize,
    ) -> JsResult<Value> {
        let buf = self.raw(buffer)?;
        let constructor = self.global_prop(c"DataView")?;
        let mut argv = [
            buf,
            JS_NewFloat64(byte_offset as f64),
            JS_NewFloat64(byte_length as f64),
        ];
        // SAFETY: constructs a view over a buffer of this context.
        let view = unsafe { JS_CallConstructor(self.ctx, constructor.raw(), 3, argv.as_mut_ptr()) };
        self.adopt(view)
    }

    fn view_info(&mut self, value: Value) -> Option<ViewInfo> {
        let val = self.sh.lookup(value)?;
        self.view_of(val)
    }

    fn buffer_length(&mut self, value: Value) -> Option<usize> {
        let val = self.sh.lookup(value)?;
        match self.class_tag(val).as_deref() {
            Some("ArrayBuffer") | Some("SharedArrayBuffer") => self
                .prop_number(val, c"byteLength")
                .map(num_traits::AsPrimitive::<usize>::as_),
            _ => None,
        }
    }

    fn raw_bytes(&mut self, value: Value) -> Option<RawBytes> {
        let val = self.sh.lookup(value)?;
        self.raw_bytes_of(val)
    }

    fn with_bytes(&mut self, value: Value, access: &mut dyn FnMut(&mut [u8])) -> bool {
        match self.raw_bytes(value) {
            Some(bytes) => {
                // SAFETY: the engine reported the address and the length of
                // live memory; the caller must not re-enter the scope.
                let slice = unsafe { std::slice::from_raw_parts_mut(bytes.ptr, bytes.len) };
                access(slice);
                true
            }
            None => false,
        }
    }

    fn new_promise(&mut self) -> JsResult<PromiseCapability> {
        let mut functions = [JS_UNDEFINED; 2];
        // SAFETY: creates a promise and its resolving functions.
        let promise = unsafe { JS_NewPromiseCapability(self.ctx, functions.as_mut_ptr()) };
        if Self::is_exception(promise) {
            return Err(self.take_exception());
        }
        Ok(PromiseCapability {
            promise: self.push(promise),
            resolve: self.push(functions[0]),
            reject: self.push(functions[1]),
        })
    }

    fn promise_resolve(&mut self, value: Value) -> JsResult<Value> {
        let val = self.raw(value)?;
        let promise = self.global_prop(c"Promise")?;
        let result = self.call_method(promise.raw(), c"resolve", &[val])?;
        Ok(self.push(result.into_raw()))
    }

    fn promise_reject(&mut self, reason: Value) -> JsResult<Value> {
        let val = self.raw(reason)?;
        let promise = self.global_prop(c"Promise")?;
        let result = self.call_method(promise.raw(), c"reject", &[val])?;
        Ok(self.push(result.into_raw()))
    }

    fn promise_state(&mut self, promise: Value) -> Option<PromiseState> {
        let val = self.sh.lookup(promise)?;
        // SAFETY: reads the state of a value of this context.
        match unsafe { JS_PromiseState(self.ctx, val) } {
            0 => Some(PromiseState::Pending),
            1 => Some(PromiseState::Fulfilled),
            2 => Some(PromiseState::Rejected),
            _ => None,
        }
    }

    fn promise_result(&mut self, promise: Value) -> Option<Value> {
        let val = self.sh.lookup(promise)?;
        match self.promise_state(promise)? {
            PromiseState::Pending => None,
            _ => {
                // SAFETY: reads the result of a settled promise.
                let result = unsafe { JS_PromiseResult(self.ctx, val) };
                Some(self.push(result))
            }
        }
    }

    fn promise_then(
        &mut self,
        promise: Value,
        on_fulfilled: Option<NativeFn>,
        on_rejected: Option<NativeFn>,
    ) -> JsResult<Value> {
        let target = self.raw(promise)?;
        let fulfilled = match on_fulfilled {
            Some(callback) => self.owned(self.make_native("", 1, false, callback)?),
            None => self.owned(JS_UNDEFINED),
        };
        let rejected = match on_rejected {
            Some(callback) => self.owned(self.make_native("", 1, false, callback)?),
            None => self.owned(JS_UNDEFINED),
        };
        let derived = self.call_method(target, c"then", &[fulfilled.raw(), rejected.raw()])?;
        Ok(self.push(derived.into_raw()))
    }

    fn promise_mark_handled(&mut self, promise: Value) -> JsResult<()> {
        let val = self.raw(promise)?;
        // SAFETY: marks a promise of this context.
        unsafe { JS_PromiseMarkAsHandled(self.ctx, val) };
        Ok(())
    }

    fn enqueue_microtask(&mut self, callback: NativeFn) -> JsResult<()> {
        let function = self.owned(self.make_native("", 0, false, callback)?);
        let mut argv = [function.raw()];
        // SAFETY: the job queue duplicates the function value.
        let rc = unsafe { JS_EnqueueJob(self.ctx, Some(microtask_job), 1, argv.as_mut_ptr()) };
        self.check(rc).map(|_| ())
    }

    fn eval_script(&mut self, source: &str, options: &ScriptOptions) -> JsResult<Value> {
        let flags =
            num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_GLOBAL) | Self::strict_flag(options);
        let value = self.eval_raw(source, options, flags);
        self.adopt(value)
    }

    fn compile_function(
        &mut self,
        parameters: &[&str],
        body: &str,
        options: &ScriptOptions,
    ) -> JsResult<Value> {
        let source = format!("(function ({}) {{{}\n}})", parameters.join(", "), body);
        let flags =
            num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_GLOBAL) | Self::strict_flag(options);
        let value = self.eval_raw(&source, options, flags);
        self.adopt(value)
    }

    fn check_syntax(
        &mut self,
        source: &str,
        kind: CodeKind,
        options: &ScriptOptions,
    ) -> JsResult<()> {
        let base = match kind {
            CodeKind::Script => num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_GLOBAL),
            CodeKind::Module => num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_MODULE),
        };
        let flags = base
            | num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_FLAG_COMPILE_ONLY)
            | Self::strict_flag(options);
        let previous = self.sh.syntax_only.replace(true);
        let value = self.eval_raw(source, options, flags);
        self.sh.syntax_only.set(previous);
        if Self::is_exception(value) {
            return Err(self.take_exception());
        }
        // SAFETY: releases the compiled function or module.
        unsafe { JS_FreeValue(self.ctx, value) };
        Ok(())
    }

    fn compile_bytecode(
        &mut self,
        source: &str,
        kind: CodeKind,
        options: &ScriptOptions,
    ) -> JsResult<Vec<u8>> {
        let base = match kind {
            CodeKind::Script => num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_GLOBAL),
            CodeKind::Module => num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_MODULE),
        };
        let flags = base
            | num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_FLAG_COMPILE_ONLY)
            | Self::strict_flag(options);
        let value = self.owned(self.eval_raw(source, options, flags));
        if value.is_exception() {
            return Err(self.take_exception());
        }
        let mut size: size_t = 0;
        // SAFETY: serializes the compiled value; the engine allocates the buffer.
        let buffer = unsafe {
            JS_WriteObject(
                self.ctx,
                &mut size,
                value.raw(),
                num_traits::AsPrimitive::<c_int>::as_(JS_WRITE_OBJ_BYTECODE),
            )
        };
        if buffer.is_null() {
            return Err(self.take_exception());
        }
        // SAFETY: copies and releases the buffer of the engine.
        unsafe {
            let bytes =
                std::slice::from_raw_parts(buffer, num_traits::AsPrimitive::<usize>::as_(size))
                    .to_vec();
            js_free(self.ctx, buffer as *mut c_void);
            Ok(bytes)
        }
    }

    fn eval_bytecode(&mut self, bytecode: &[u8]) -> JsResult<Value> {
        // SAFETY: the buffer is valid for the call.
        let value = unsafe {
            JS_ReadObject(
                self.ctx,
                bytecode.as_ptr(),
                bytecode.len() as size_t,
                num_traits::AsPrimitive::<c_int>::as_(JS_READ_OBJ_BYTECODE),
            )
        };
        if Self::is_exception(value) {
            return Err(self.take_exception());
        }
        if Self::is_module_value(value) {
            // SAFETY: releases the module value.
            unsafe { JS_FreeValue(self.ctx, value) };
            return Err(Thrown::type_error(
                "the bytecode is the bytecode of a module",
            ));
        }
        // SAFETY: the evaluation consumes the function value.
        let result = unsafe { JS_EvalFunction(self.ctx, value) };
        self.adopt(result)
    }

    fn new_realm(&mut self) -> JsResult<Value> {
        // SAFETY: creates a context of this runtime and compiles one function
        // in it. The function holds its own reference to the context, so the
        // reference of this block is released before the block ends.
        let (ctx, function) = unsafe {
            let ctx = JS_NewContext(self.sh.rt);
            if ctx.is_null() {
                return Err(Thrown::error_with_code(
                    "ERR_OUT_OF_MEMORY",
                    "the realm could not be created",
                ));
            }
            let saved = std::mem::replace(&mut self.ctx, ctx);
            let options = ScriptOptions::new("nurt:realm");
            let value = self.eval_raw(
                "(function () {})",
                &options,
                num_traits::AsPrimitive::<c_int>::as_(JS_EVAL_TYPE_GLOBAL),
            );
            self.ctx = saved;
            JS_FreeContext(ctx);
            (ctx, value)
        };
        let function = self.adopt(function)?;
        let anchor = self.new_object()?;
        self.set(anchor, PropertyKey::Name("realm"), function)?;
        self.wrap(anchor, Rc::new(RealmContext(ctx)))?;
        Ok(anchor)
    }

    fn realm_global(&mut self, anchor: Value) -> JsResult<Value> {
        let ctx = self.realm_context(anchor)?;
        // SAFETY: returns a new reference to the global object of a live realm.
        let global = unsafe { JS_GetGlobalObject(ctx) };
        Ok(self.push(global))
    }

    fn eval_script_in_realm(
        &mut self,
        anchor: Value,
        source: &str,
        options: &ScriptOptions,
    ) -> JsResult<Value> {
        self.in_realm(anchor, |scope| Scope::eval_script(scope, source, options))?
    }

    fn compile_function_in_realm(
        &mut self,
        anchor: Value,
        parameters: &[&str],
        body: &str,
        options: &ScriptOptions,
    ) -> JsResult<Value> {
        self.in_realm(anchor, |scope| {
            Scope::compile_function(scope, parameters, body, options)
        })?
    }

    fn interrupt_flag(&mut self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.sh.interrupt_flag.clone()
    }

    fn memory_usage(&mut self) -> crate::MemoryUsage {
        // SAFETY: fills a plain counter structure; zero is a valid initial state.
        let usage = unsafe {
            let mut usage: JSMemoryUsage = std::mem::zeroed();
            JS_ComputeMemoryUsage(self.sh.rt, &mut usage);
            usage
        };
        let count = |value: i64| u64::try_from(value).unwrap_or(0);
        crate::MemoryUsage {
            allocated_bytes: count(usage.malloc_size),
            allocation_count: count(usage.malloc_count),
            object_count: count(usage.obj_count),
            string_count: count(usage.str_count),
            function_count: count(usage.js_func_count),
            atom_count: count(usage.atom_count),
        }
    }

    fn eval_module(&mut self, source: &str, url: &str) -> JsResult<Value> {
        let module = self.declare_module_source(source, url)?;
        if let Err(thrown) = self.init_meta(Self::module_pointer(module), url) {
            // SAFETY: releases the module value that will not be evaluated.
            unsafe { JS_FreeValue(self.ctx, module) };
            return Err(thrown);
        }
        // SAFETY: the evaluation consumes the module value.
        let promise = unsafe { JS_EvalFunction(self.ctx, module) };
        self.adopt(promise)
    }

    fn eval_module_bytecode(&mut self, bytecode: &[u8], url: &str) -> JsResult<Value> {
        let module = self.declare_module_bytecode(bytecode, url)?;
        if let Err(thrown) = self.init_meta(Self::module_pointer(module), url) {
            // SAFETY: releases the module value that will not be evaluated.
            unsafe { JS_FreeValue(self.ctx, module) };
            return Err(thrown);
        }
        // SAFETY: the evaluation consumes the module value.
        let promise = unsafe { JS_EvalFunction(self.ctx, module) };
        self.adopt(promise)
    }

    fn import_module(
        &mut self,
        specifier: &str,
        referrer: &str,
        attributes: &ImportAttributes,
    ) -> JsResult<Value> {
        let (cspecifier, creferrer) = (cstring(specifier)?, cstring(referrer)?);
        let attribute_object = if attributes.is_empty() {
            self.owned(JS_UNDEFINED)
        } else {
            // SAFETY: creates the attribute object.
            let object = self.owned(unsafe { JS_NewObject(self.ctx) });
            if object.is_exception() {
                return Err(self.take_exception());
            }
            for (key, value) in &attributes.entries {
                if !self.set_prop(object.raw(), key, self.new_string_value(value)) {
                    return Err(self.take_exception());
                }
            }
            object
        };
        // SAFETY: starts the import of a module through the installed host.
        let promise = unsafe {
            JS_LoadModule(
                self.ctx,
                creferrer.as_ptr(),
                cspecifier.as_ptr(),
                attribute_object.raw(),
            )
        };
        self.adopt(promise)
    }

    fn module_namespace(&mut self, url: &str) -> JsResult<Option<Value>> {
        let pointer = self.sh.modules.borrow().get(url).copied();
        let Some(pointer) = pointer else {
            return Ok(None);
        };
        // SAFETY: the pointer names a module of this context.
        let namespace = unsafe { JS_GetModuleNamespace(self.ctx, pointer as *mut JSModuleDef) };
        if Self::is_exception(namespace) {
            self.clear_exception();
            return Ok(None);
        }
        Ok(Some(self.push(namespace)))
    }

    fn sync_synthetic_exports(&mut self, url: &str) -> JsResult<()> {
        let pointer = self.sh.modules.borrow().get(url).copied();
        let Some(pointer) = pointer else {
            return Err(Thrown::error(format!("no module named {url}")));
        };
        self.fill_synthetic(url, pointer as *mut JSModuleDef)
    }

    fn new_external(&mut self, data: Rc<dyn Any>) -> JsResult<Value> {
        let object = self.new_host_object(HostPayload::External(data))?;
        Ok(self.push(object))
    }

    fn external_data(&mut self, value: Value) -> Option<Rc<dyn Any>> {
        let val = self.sh.lookup(value)?;
        let payload = self.host_payload(val)?;
        // SAFETY: the payload lives as long as the object.
        match unsafe { &*payload } {
            HostPayload::External(data) => Some(data.clone()),
            _ => None,
        }
    }

    fn wrap(&mut self, object: Value, data: Rc<dyn Any>) -> JsResult<()> {
        let target = self.raw(object)?;
        // SAFETY: pure tag inspection.
        if !unsafe { JS_IsObject(target) } {
            return Err(Thrown::type_error("only objects can be wrapped"));
        }
        let atoms = self.hidden_atoms()?;
        if self.host_object_of(target, atoms.wrap).is_some() {
            return Err(Thrown::error("the object is already wrapped"));
        }
        self.attach_host_object(target, atoms.wrap, HostPayload::Wrap(Some(data)))
    }

    fn wrapped(&mut self, object: Value) -> JsResult<Option<Rc<dyn Any>>> {
        let target = self.raw(object)?;
        let atoms = self.hidden_atoms()?;
        Ok(self.host_object_of(target, atoms.wrap).and_then(|payload| {
            // SAFETY: the payload lives as long as its object.
            match unsafe { &*payload } {
                HostPayload::Wrap(data) => data.clone(),
                _ => None,
            }
        }))
    }

    fn remove_wrap(&mut self, object: Value) -> JsResult<Option<Rc<dyn Any>>> {
        let target = self.raw(object)?;
        let atoms = self.hidden_atoms()?;
        let Some(payload) = self.host_object_of(target, atoms.wrap) else {
            return Ok(None);
        };
        // SAFETY: the payload lives as long as its object.
        let data = match unsafe { &mut *payload } {
            HostPayload::Wrap(slot) => slot.take(),
            _ => None,
        };
        // SAFETY: removes the hidden property of an object of this context.
        unsafe { JS_DeleteProperty(self.ctx, target, atoms.wrap, 0) };
        Ok(data)
    }

    fn type_tag(&mut self, object: Value, tag: [u64; 2]) -> JsResult<bool> {
        let target = self.raw(object)?;
        let atoms = self.hidden_atoms()?;
        if self.host_object_of(target, atoms.tag).is_some() {
            return Ok(false);
        }
        self.attach_host_object(target, atoms.tag, HostPayload::Tag(tag))?;
        Ok(true)
    }

    fn check_type_tag(&mut self, object: Value, tag: [u64; 2]) -> JsResult<bool> {
        let target = self.raw(object)?;
        let atoms = self.hidden_atoms()?;
        Ok(match self.host_object_of(target, atoms.tag) {
            Some(payload) => {
                // SAFETY: the payload lives as long as its object.
                let held = unsafe { &*payload };
                matches!(held, HostPayload::Tag(stored) if *stored == tag)
            }
            None => false,
        })
    }

    fn add_finalizer(&mut self, object: Value, finalizer: Finalizer) -> JsResult<()> {
        let target = self.raw(object)?;
        let atoms = self.hidden_atoms()?;
        if let Some(payload) = self.host_object_of(target, atoms.fin) {
            // SAFETY: the payload lives as long as its object.
            if let HostPayload::Finalizers(list) = unsafe { &mut *payload } {
                list.push(finalizer);
                return Ok(());
            }
        }
        self.attach_host_object(target, atoms.fin, HostPayload::Finalizers(vec![finalizer]))
    }

    fn persist(&mut self, value: Value, initial_count: u32) -> JsResult<Persistent> {
        let val = self.raw(value)?;
        // SAFETY: pure tag inspection.
        let is_object = unsafe { JS_IsObject(val) };
        let (strong, weak) = if initial_count == 0 && is_object {
            (JS_UNDEFINED, self.make_weakref(val)?)
        } else {
            (self.dup(val), JS_UNDEFINED)
        };
        let id = self.sh.next_persist.get();
        self.sh.next_persist.set(id + 1);
        self.sh.persist.borrow_mut().insert(
            id,
            PersistEntry {
                count: initial_count,
                is_object,
                strong,
                weak,
            },
        );
        Ok(Persistent::from_raw(id))
    }

    fn persistent_get(&mut self, handle: Persistent) -> Option<Value> {
        let (count, is_object, strong, weak) = {
            let table = self.sh.persist.borrow();
            let entry = table.get(&handle.id())?;
            (entry.count, entry.is_object, entry.strong, entry.weak)
        };
        if count > 0 || !is_object {
            return Some(self.push_dup(strong));
        }
        let target = self.deref_weak(weak).ok()?;
        // SAFETY: pure tag inspection.
        if unsafe { JS_IsUndefined(target.raw()) } {
            return None;
        }
        Some(self.push(target.into_raw()))
    }

    fn persistent_ref(&mut self, handle: Persistent) -> Option<u32> {
        let (count, is_object, weak) = {
            let table = self.sh.persist.borrow();
            let entry = table.get(&handle.id())?;
            (entry.count, entry.is_object, entry.weak)
        };
        if count == 0 && is_object {
            let target = self.deref_weak(weak).ok()?;
            // SAFETY: pure tag inspection.
            if unsafe { JS_IsUndefined(target.raw()) } {
                return None;
            }
            let mut table = self.sh.persist.borrow_mut();
            let entry = table.get_mut(&handle.id())?;
            entry.strong = target.into_raw();
            let released = std::mem::replace(&mut entry.weak, JS_UNDEFINED);
            entry.count = 1;
            drop(table);
            // SAFETY: releases the WeakRef that the entry owned.
            unsafe { JS_FreeValue(self.ctx, released) };
            return Some(1);
        }
        let mut table = self.sh.persist.borrow_mut();
        let entry = table.get_mut(&handle.id())?;
        entry.count += 1;
        Some(entry.count)
    }

    fn persistent_unref(&mut self, handle: Persistent) -> Option<u32> {
        let (count, is_object, strong) = {
            let table = self.sh.persist.borrow();
            let entry = table.get(&handle.id())?;
            (entry.count, entry.is_object, entry.strong)
        };
        if count == 0 {
            return None;
        }
        if count == 1 && is_object {
            let weak = self.make_weakref(strong).ok()?;
            let mut table = self.sh.persist.borrow_mut();
            let entry = table.get_mut(&handle.id())?;
            entry.weak = weak;
            let released = std::mem::replace(&mut entry.strong, JS_UNDEFINED);
            entry.count = 0;
            drop(table);
            // SAFETY: releases the strong reference that the entry owned.
            unsafe { JS_FreeValue(self.ctx, released) };
            return Some(0);
        }
        let mut table = self.sh.persist.borrow_mut();
        let entry = table.get_mut(&handle.id())?;
        entry.count -= 1;
        Some(entry.count)
    }

    fn persistent_delete(&mut self, handle: Persistent) {
        let removed = self.sh.persist.borrow_mut().remove(&handle.id());
        if let Some(entry) = removed {
            // SAFETY: releases the references that the entry owned.
            unsafe {
                JS_FreeValue(self.ctx, entry.strong);
                JS_FreeValue(self.ctx, entry.weak);
            }
        }
    }

    fn handle_scope_open(&mut self) -> HandleScope {
        let reserved = self.push(JS_UNINITIALIZED);
        HandleScope::from_raw(reserved.slot())
    }

    fn handle_scope_close(&mut self, scope: HandleScope) {
        let mark = scope.mark() as usize;
        let escaped = {
            let table = self.sh.table.borrow();
            // SAFETY: pure tag inspection.
            table
                .get(mark)
                .is_some_and(|slot| !unsafe { JS_IsUninitialized(slot.val) })
        };
        self.sh.truncate(if escaped { mark + 1 } else { mark });
    }

    fn handle_scope_escape(&mut self, scope: HandleScope, value: Value) -> JsResult<Value> {
        let index = scope.mark() as usize;
        let val = self.raw(value)?;
        let duplicate = self.dup(val);
        let outcome: Result<u32, &'static str> = {
            let mut table = self.sh.table.borrow_mut();
            match table.get_mut(index) {
                Some(slot) => {
                    // SAFETY: pure tag inspection.
                    if unsafe { JS_IsUninitialized(slot.val) } {
                        slot.val = duplicate;
                        Ok(slot.epoch)
                    } else {
                        Err("ERR_ESCAPE_TWICE")
                    }
                }
                None => Err("ERR_INVALID_HANDLE"),
            }
        };
        match outcome {
            Ok(epoch) => Ok(Value::from_raw(
                num_traits::AsPrimitive::<u32>::as_(index),
                epoch,
            )),
            Err(code) => {
                // SAFETY: releases the duplicate that was not stored.
                unsafe { JS_FreeValue(self.ctx, duplicate) };
                Err(Thrown::error_with_code(
                    code,
                    "the handle scope cannot escape the value",
                ))
            }
        }
    }

    fn host_data(&mut self, key: &'static str) -> Option<Rc<dyn Any>> {
        self.sh.host_data.borrow().get(key).cloned()
    }

    fn set_host_data(&mut self, key: &'static str, data: Rc<dyn Any>) -> Option<Rc<dyn Any>> {
        self.sh.host_data.borrow_mut().insert(key, data)
    }

    fn collect_garbage(&mut self) {
        // SAFETY: runs the collector of the runtime of this scope.
        unsafe { JS_RunGC(self.sh.rt) };
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
