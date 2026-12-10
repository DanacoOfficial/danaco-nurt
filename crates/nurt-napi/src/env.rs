// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/env.rs
// Responsibility:   The environment of an add-on (napi_env), the encoding of handles, the pending exception and the entry of every exported function.
// Dependencies:     std, nurt_js, nurt_node_bindings, crate::types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The environment of an add-on.
//!
//! Every loaded add-on gets one [`Env`], which lives until the process ends.
//! An exported function reaches the engine through the scope of the frame
//! that called into the add-on: [`Env::enter`] records the scope before native
//! code runs and restores the previous one afterwards, so nested calls see
//! their own frame.
//!
//! A `napi_value` encodes the slot and the epoch of a [`Value`] handle:
//! `(slot + 1) << 32 | epoch`. The `+ 1` keeps every valid handle different
//! from `NULL`. A `napi_ref` encodes the identifier of a [`Persistent`] plus one.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_void};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use nurt_js::{CallInfo, JsResult, NativeFn, Persistent, Scope, Thrown, Value, native_fn};
use nurt_node_bindings::{LoopCore, LoopRemote};

use crate::types::{
    NAPI_AUTO_LENGTH, STATUS_MESSAGES, napi_callback_info, napi_env, napi_extended_error_info,
    napi_finalize, napi_ref, napi_status, napi_value, status,
};

#[cfg(not(target_pointer_width = "64"))]
compile_error!("the encoding of napi_value needs 64-bit pointers");

/// Result of the body of an exported function: `Err` carries the status.
pub(crate) type Outcome = Result<(), napi_status>;

/// Native callback as the C headers declare it, without the `Option`.
pub(crate) type RawCallback = unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value;

/// Data of `napi_set_instance_data`. The finalizer and the hint are kept for
/// the teardown of the environment, which happens only at the end of the process.
#[derive(Clone, Copy)]
#[allow(
    dead_code,
    reason = "environments live until the process ends, so the finalizer is never called"
)]
struct InstanceData {
    data: *mut c_void,
    finalize: napi_finalize,
    hint: *mut c_void,
}

/// The environment of one add-on.
pub struct Env {
    scope: Cell<Option<NonNull<dyn Scope>>>,
    pending: RefCell<Option<Thrown>>,
    last_error: RefCell<napi_extended_error_info>,
    /// Node-API version that the add-on declared.
    pub(crate) module_version: i32,
    /// The event loop of the runtime.
    pub(crate) loop_core: Rc<dyn LoopCore>,
    /// Handle for other threads.
    pub(crate) remote: LoopRemote,
    instance: Cell<InstanceData>,
    external_memory: Cell<i64>,
    cleanup_hooks: RefCell<Vec<(crate::types::napi_cleanup_hook, *mut c_void)>>,
}

impl std::fmt::Debug for Env {
    /// Writes the module version of the environment.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Env")
            .field("module_version", &self.module_version)
            .finish()
    }
}

impl Env {
    /// Creates the environment of an add-on. The environment is leaked: an
    /// add-on keeps its `napi_env` until the process ends.
    pub(crate) fn create(module_version: i32, loop_core: Rc<dyn LoopCore>) -> napi_env {
        let remote = loop_core.remote();
        let env = Env {
            scope: Cell::new(None),
            pending: RefCell::new(None),
            last_error: RefCell::new(napi_extended_error_info {
                error_message: ptr::null(),
                engine_reserved: ptr::null_mut(),
                engine_error_code: 0,
                error_code: status::OK,
            }),
            module_version,
            loop_core,
            remote,
            instance: Cell::new(InstanceData {
                data: ptr::null_mut(),
                finalize: None,
                hint: ptr::null_mut(),
            }),
            external_memory: Cell::new(0),
            cleanup_hooks: RefCell::new(Vec::new()),
        };
        Box::into_raw(Box::new(env))
    }

    /// Runs `body` with `scope` as the current scope of the environment.
    pub(crate) fn enter<R>(&self, scope: &mut dyn Scope, body: impl FnOnce() -> R) -> R {
        let raw: *mut (dyn Scope + '_) = scope;
        // SAFETY: the pointer is stored only while `body` runs, during which
        // the frame of `scope` is alive; the previous value is restored after.
        let erased: *mut (dyn Scope + 'static) = unsafe { std::mem::transmute(raw) };
        let previous = self.scope.replace(NonNull::new(erased));
        let result = body();
        self.scope.set(previous);
        result
    }

    /// The scope of the frame that called into the add-on.
    #[allow(
        clippy::mut_from_ref,
        reason = "the scope belongs to the calling frame, not to the environment"
    )]
    /// Returns the scope of the frame that is running, if native code was entered from one.
    pub(crate) fn current_scope(&self) -> Option<&mut dyn Scope> {
        self.scope
            .get()
            // SAFETY: the pointer was set by `enter` for a frame that is still
            // running; native code calls back only from inside that frame.
            .map(|pointer| unsafe { &mut *pointer.as_ptr() })
    }

    /// Records the status of the last call and returns it.
    pub(crate) fn set_last(&self, code: napi_status) -> napi_status {
        self.last_error.borrow_mut().error_code = code;
        code
    }

    /// The structure of `napi_get_last_error_info`.
    pub(crate) fn last_error_info(&self) -> *const napi_extended_error_info {
        let mut info = self.last_error.borrow_mut();
        let index = usize::try_from(info.error_code).unwrap_or(0);
        let message = STATUS_MESSAGES.get(index).copied().unwrap_or(b"\0");
        info.error_message = if index == 0 {
            ptr::null()
        } else {
            message.as_ptr().cast()
        };
        &*info
    }

    /// Converts the result of an engine call: an exception becomes the pending
    /// exception and the status `napi_pending_exception`.
    pub(crate) fn js<T>(&self, result: JsResult<T>) -> Result<T, napi_status> {
        result.map_err(|thrown| {
            *self.pending.borrow_mut() = Some(thrown);
            status::PENDING_EXCEPTION
        })
    }

    /// Fails with `napi_pending_exception` while an exception is pending.
    pub(crate) fn check_pending(&self) -> Outcome {
        if self.pending.borrow().is_some() {
            Err(status::PENDING_EXCEPTION)
        } else {
            Ok(())
        }
    }

    /// Sets the pending exception.
    pub(crate) fn throw(&self, thrown: Thrown) {
        *self.pending.borrow_mut() = Some(thrown);
    }

    /// `true` while an exception is pending.
    pub(crate) fn has_pending(&self) -> bool {
        self.pending.borrow().is_some()
    }

    /// Takes the pending exception.
    pub(crate) fn take_pending(&self) -> Option<Thrown> {
        self.pending.borrow_mut().take()
    }

    /// The pending exception as a value; builds the error object of a
    /// description.
    pub(crate) fn take_pending_value(&self, scope: &mut dyn Scope) -> Option<Value> {
        match self.take_pending()? {
            Thrown::Value(value) => Some(value),
            Thrown::Error(spec) => scope.new_error(&spec).ok(),
            Thrown::Terminated(_) => None,
        }
    }

    /// The result of a native callback after it returned: the pending
    /// exception is thrown, a null result is `undefined`.
    pub(crate) fn finish_call(&self, scope: &mut dyn Scope, raw: napi_value) -> JsResult<Value> {
        if let Some(thrown) = self.take_pending() {
            return Err(thrown);
        }
        Ok(from_napi(raw).unwrap_or_else(|| scope.undefined()))
    }

    /// Runs a finalizer of the add-on; an exception that it leaves is dropped.
    pub(crate) fn run_finalizer(
        env: napi_env,
        scope: &mut dyn Scope,
        finalize: napi_finalize,
        data: *mut c_void,
        hint: *mut c_void,
    ) {
        let Some(callback) = finalize else { return };
        // SAFETY: environments are never freed.
        let env_ref = unsafe { &*env };
        env_ref.enter(scope, || {
            // SAFETY: the add-on gave the finalizer together with its data.
            unsafe { callback(env, data, hint) };
        });
        let _ = env_ref.take_pending();
    }

    /// Stores the instance data and returns the previous one.
    pub(crate) fn set_instance(
        &self,
        data: *mut c_void,
        finalize: napi_finalize,
        hint: *mut c_void,
    ) {
        self.instance.set(InstanceData {
            data,
            finalize,
            hint,
        });
    }

    /// The instance data.
    pub(crate) fn instance_data(&self) -> *mut c_void {
        self.instance.get().data
    }

    /// Adds `change` to the external memory figure and returns the total.
    pub(crate) fn adjust_external_memory(&self, change: i64) -> i64 {
        let total = self.external_memory.get().saturating_add(change);
        self.external_memory.set(total);
        total
    }

    /// Registers a cleanup hook.
    pub(crate) fn add_cleanup_hook(&self, hook: crate::types::napi_cleanup_hook, arg: *mut c_void) {
        self.cleanup_hooks.borrow_mut().push((hook, arg));
    }

    /// Removes a cleanup hook; `false` when it was not registered.
    pub(crate) fn remove_cleanup_hook(
        &self,
        hook: crate::types::napi_cleanup_hook,
        arg: *mut c_void,
    ) -> bool {
        let mut hooks = self.cleanup_hooks.borrow_mut();
        let position = hooks.iter().position(|(known, known_arg)| {
            known.map(|f| f as usize) == hook.map(|f| f as usize) && *known_arg == arg
        });
        match position {
            Some(index) => {
                hooks.remove(index);
                true
            }
            None => false,
        }
    }
}

/// Arguments of one native call, behind a `napi_callback_info`.
#[derive(Debug)]
pub(crate) struct CallbackInfo {
    /// The receiver.
    pub(crate) this: Value,
    /// The arguments.
    pub(crate) args: Vec<Value>,
    /// `new.target`, for a construct call.
    pub(crate) new_target: Option<Value>,
    /// Data given when the function was created.
    pub(crate) data: *mut c_void,
}

/// A native function of the engine that runs the callback of an add-on.
pub(crate) fn native_callback(env: napi_env, callback: RawCallback, data: *mut c_void) -> NativeFn {
    let env_address = env as usize;
    let data_address = data as usize;
    native_fn(move |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let env = env_address as napi_env;
        // SAFETY: environments are never freed.
        let env_ref = unsafe { &*env };
        let info = CallbackInfo {
            this: call.this,
            args: call.args.to_vec(),
            new_target: call.new_target,
            data: data_address as *mut c_void,
        };
        let raw = env_ref.enter(scope, || {
            let info_pointer = ptr::from_ref(&info).cast_mut().cast::<c_void>();
            // SAFETY: the add-on gave the callback; the info lives for the call.
            unsafe { callback(env, info_pointer) }
        });
        env_ref.finish_call(scope, raw)
    })
}

/// Encodes a value handle.
pub(crate) fn to_napi(value: Value) -> napi_value {
    let bits = ((u64::from(value.slot()) + 1) << 32) | u64::from(value.epoch());
    num_traits::AsPrimitive::<usize>::as_(bits) as napi_value
}

/// Decodes a value handle; `None` for `NULL`.
pub(crate) fn from_napi(raw: napi_value) -> Option<Value> {
    let bits = raw as usize as u64;
    let slot = (bits >> 32) as u32;
    if slot == 0 {
        return None;
    }
    Some(Value::from_raw(
        slot - 1,
        num_traits::AsPrimitive::<u32>::as_(bits),
    ))
}

/// Decodes a value argument; `napi_invalid_arg` for `NULL`.
pub(crate) fn arg(raw: napi_value) -> Result<Value, napi_status> {
    from_napi(raw).ok_or(status::INVALID_ARG)
}

/// Encodes a persistent handle.
pub(crate) fn ref_to_napi(handle: Persistent) -> napi_ref {
    num_traits::AsPrimitive::<usize>::as_(handle.id() + 1) as napi_ref
}

/// Decodes a persistent handle; `napi_invalid_arg` for `NULL`.
pub(crate) fn ref_arg(raw: napi_ref) -> Result<Persistent, napi_status> {
    let id = raw as usize as u64;
    if id == 0 {
        Err(status::INVALID_ARG)
    } else {
        Ok(Persistent::from_raw(id - 1))
    }
}

/// Writes an output parameter; `napi_invalid_arg` for a null pointer.
pub(crate) fn out<T>(pointer: *mut T, value: T) -> Outcome {
    if pointer.is_null() {
        return Err(status::INVALID_ARG);
    }
    // SAFETY: the add-on passed a pointer to storage of type T.
    unsafe { pointer.write(value) };
    Ok(())
}

/// Writes an optional output parameter.
pub(crate) fn out_opt<T>(pointer: *mut T, value: T) {
    if !pointer.is_null() {
        // SAFETY: the add-on passed a pointer to storage of type T.
        unsafe { pointer.write(value) };
    }
}

/// Reads a text argument of the given length in bytes, or up to the NUL when
/// the length is `NAPI_AUTO_LENGTH`.
pub(crate) fn text_arg<'a>(
    pointer: *const c_char,
    length: usize,
) -> Result<Cow<'a, str>, napi_status> {
    Ok(String::from_utf8_lossy(bytes_arg(pointer, length)?))
}

/// Reads bytes of the given length, or up to the NUL when the length is
/// `NAPI_AUTO_LENGTH`. A null pointer with length zero is the empty text.
pub(crate) fn bytes_arg<'a>(
    pointer: *const c_char,
    length: usize,
) -> Result<&'a [u8], napi_status> {
    if pointer.is_null() {
        return if length == 0 || length == NAPI_AUTO_LENGTH {
            Ok(&[])
        } else {
            Err(status::INVALID_ARG)
        };
    }
    if length == NAPI_AUTO_LENGTH {
        // SAFETY: the add-on passed a NUL-terminated string.
        return Ok(unsafe { CStr::from_ptr(pointer) }.to_bytes());
    }
    if length > isize::MAX as usize {
        return Err(status::INVALID_ARG);
    }
    // SAFETY: the add-on passed `length` readable bytes.
    Ok(unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), length) })
}

/// The body of every exported function: resolves the environment and the
/// scope, runs `body` and records the status.
pub(crate) fn entry(
    env: napi_env,
    body: impl FnOnce(&Env, &mut dyn Scope) -> Outcome,
) -> napi_status {
    // SAFETY: a non-null `napi_env` is an environment of this layer.
    let Some(env_ref) = (unsafe { env.as_ref() }) else {
        return status::INVALID_ARG;
    };
    let Some(scope) = env_ref.current_scope() else {
        return env_ref.set_last(status::CANNOT_RUN_JS);
    };
    let code = match body(env_ref, scope) {
        Ok(()) => status::OK,
        Err(code) => code,
    };
    env_ref.set_last(code)
}

/// The body of an exported function that may run JavaScript: fails while an
/// exception is pending.
pub(crate) fn entry_js(
    env: napi_env,
    body: impl FnOnce(&Env, &mut dyn Scope) -> Outcome,
) -> napi_status {
    entry(env, |env_ref, scope| {
        env_ref.check_pending()?;
        body(env_ref, scope)
    })
}

/// The body of an exported function that needs no scope.
pub(crate) fn entry_plain(env: napi_env, body: impl FnOnce(&Env) -> Outcome) -> napi_status {
    // SAFETY: a non-null `napi_env` is an environment of this layer.
    let Some(env_ref) = (unsafe { env.as_ref() }) else {
        return status::INVALID_ARG;
    };
    let code = match body(env_ref) {
        Ok(()) => status::OK,
        Err(code) => code,
    };
    env_ref.set_last(code)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
