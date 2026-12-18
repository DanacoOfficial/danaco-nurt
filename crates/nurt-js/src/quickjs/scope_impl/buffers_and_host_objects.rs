// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js::quickjs::scope_impl::buffers_and_host_objects
// Responsibility:   Methods of the scope that read typed array and buffer views and attach host objects.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl QjsScope {
    /// Address and size of the memory that a typed array covers.
    /// The bytes of a typed array of any element type: its window of the
    /// buffer, from the byte offset over the byte length.
    pub(super) fn view_base(&self, view: JSValue) -> Option<RawBytes> {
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

    /// Returns the raw bytes of the value.
    pub(super) fn raw_bytes_of(&self, val: JSValue) -> Option<RawBytes> {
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

    /// Reports whether the attributes of the property pass the check.
    pub(super) fn attributes_pass(
        &self,
        object: JSValue,
        atom: JSAtom,
        filter: &KeyFilter,
    ) -> bool {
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

    /// Converts the property attributes into engine flags.
    pub(super) fn attribute_flags(
        attributes: crate::PropertyAttributes,
        include_writable: bool,
    ) -> c_int {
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

    /// Returns the atom of the member name.
    pub(super) fn member_atom(&self, name: &MemberName) -> JsResult<AtomGuard> {
        match name {
            MemberName::Name(text) => self.atom(PropertyKey::Name(text)),
            MemberName::Symbol(handle) => self.atom(PropertyKey::Value(*handle)),
        }
    }

    /// Attaches the host object to the property of the object.
    pub(super) fn attach_host_object(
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

    /// Returns the host object stored at the property of the object.
    pub(super) fn host_object_of(&self, object: JSValue, atom: JSAtom) -> Option<*mut HostPayload> {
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

    /// Returns the information about the view.
    pub(super) fn view_of(&self, val: JSValue) -> Option<crate::ViewInfo> {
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

    /// Creates an array buffer that holds the bytes of the vector.
    pub(super) fn make_vec_buffer(&self, bytes: Vec<u8>) -> JsResult<JSValue> {
        struct Owner {
            capacity: usize,
        }
        /// Reallocates or frees the buffer of the vector for the engine.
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
