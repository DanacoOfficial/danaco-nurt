// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/quickjs/classes.rs
// Responsibility:   Engine classes of the backend: native functions and host data objects.
// Dependencies:     std, rquickjs (qjs), crate, crate::quickjs::state, crate::quickjs::scope
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Engine classes of the backend.
//!
//! Two classes are registered in every runtime:
//!
//! * `NurtFunction`: a callable object that owns a [`NativePayload`]. The class
//!   `call` hook receives the call flags, which is how a construct call and
//!   `new.target` are told apart from an ordinary call.
//! * `NurtHost`: an object that owns a [`HostPayload`]: the data of an
//!   external value, of `napi_wrap`, a type tag, or the finalizers of an
//!   object. The payload is dropped, and queued finalizers are handed to the
//!   runtime, when the engine collects the object.

use std::any::Any;
use std::ffi::c_int;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use rquickjs::qjs::*;

use super::scope::QjsScope;
use super::state::{Globals, globals_of_rt, shared_of_ctx};
use crate::{Finalizer, NativeFn, Thrown};

/// Payload of a `NurtFunction` object.
pub(crate) struct NativePayload {
    pub(crate) cb: NativeFn,
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    pub(crate) ctor: bool,
}

/// Payload of a `NurtHost` object.
pub(crate) enum HostPayload {
    External(Rc<dyn Any>),
    Wrap(Option<Rc<dyn Any>>),
    Tag([u64; 2]),
    Finalizers(Vec<Finalizer>),
}

const FUNCTION_CLASS_NAME: &std::ffi::CStr = c"NurtFunction";
const HOST_CLASS_NAME: &std::ffi::CStr = c"NurtHost";

/// Registers both classes in a new runtime and records their identifiers.
///
/// # Safety
///
/// `rt` has to be a valid runtime whose opaque pointer names `globals`.
pub(crate) unsafe fn register_classes(rt: *mut JSRuntime, globals: &Globals) -> bool {
    // SAFETY: `rt` is valid by the contract; the class definitions are copied
    // by the engine and refer to `'static` data only.
    unsafe {
        let mut function_id: JSClassID = 0;
        JS_NewClassID(rt, &mut function_id);
        let function_def = JSClassDef {
            class_name: FUNCTION_CLASS_NAME.as_ptr(),
            finalizer: Some(function_finalizer),
            gc_mark: None,
            call: Some(native_call),
            exotic: std::ptr::null_mut(),
        };
        if JS_NewClass(rt, function_id, &function_def) < 0 {
            return false;
        }
        let mut host_id: JSClassID = 0;
        JS_NewClassID(rt, &mut host_id);
        let host_def = JSClassDef {
            class_name: HOST_CLASS_NAME.as_ptr(),
            finalizer: Some(host_finalizer),
            gc_mark: None,
            call: None,
            exotic: std::ptr::null_mut(),
        };
        if JS_NewClass(rt, host_id, &host_def) < 0 {
            return false;
        }
        globals.fn_class.set(function_id);
        globals.host_class.set(host_id);
    }
    true
}

/// Releases the host data of a function object when the engine finalises it.
unsafe extern "C" fn function_finalizer(rt: *mut JSRuntime, val: JSValue) {
    // SAFETY: the engine passes a runtime created by this backend and an
    // object of the class; the payload was stored with `Box::into_raw`.
    unsafe {
        let globals = globals_of_rt(rt);
        let payload = JS_GetOpaque(val, globals.fn_class.get());
        if !payload.is_null() {
            drop(Box::from_raw(payload as *mut NativePayload));
        }
    }
}

/// Releases the host data of a host object when the engine finalises it.
unsafe extern "C" fn host_finalizer(rt: *mut JSRuntime, val: JSValue) {
    // SAFETY: as for `function_finalizer`.
    unsafe {
        let globals = globals_of_rt(rt);
        let payload = JS_GetOpaque(val, globals.host_class.get());
        if payload.is_null() {
            return;
        }
        let payload = Box::from_raw(payload as *mut HostPayload);
        if let HostPayload::Finalizers(finalizers) = *payload
            && !globals.shutting_down.get()
        {
            globals.finalizer_queue.borrow_mut().extend(finalizers);
        }
    }
}

/// Calls the native function of the object with the arguments from the engine.
unsafe extern "C" fn native_call(
    ctx: *mut JSContext,
    func_obj: JSValue,
    this_val: JSValue,
    argc: c_int,
    argv: *mut JSValue,
    flags: c_int,
) -> JSValue {
    // SAFETY: the engine passes a live context, the function object of the
    // class, and `argc` values at `argv`.
    unsafe {
        let Some(shared) = shared_of_ctx(ctx) else {
            return JS_ThrowInternalError(
                ctx,
                c"%s".as_ptr(),
                c"the runtime is shutting down".as_ptr(),
            );
        };
        let class = (*shared.globals).fn_class.get();
        let payload = JS_GetOpaque(func_obj, class) as *const NativePayload;
        if payload.is_null() {
            return JS_ThrowInternalError(
                ctx,
                c"%s".as_ptr(),
                c"the function has no native body".as_ptr(),
            );
        }
        let callback = (*payload).cb.clone();
        let is_construct =
            (flags & num_traits::AsPrimitive::<c_int>::as_(JS_CALL_FLAG_CONSTRUCTOR)) != 0;
        let mut scope = QjsScope::enter(shared, ctx);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            scope.run_native(callback, func_obj, this_val, argc, argv, is_construct)
        }));
        match outcome {
            Ok(value) => value,
            Err(_) => scope.raise(Thrown::error("a native function panicked")),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
