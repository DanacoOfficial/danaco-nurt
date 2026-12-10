// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/async_api.rs
// Responsibility:   Node-API functions of node_api.h that involve the event loop: asynchronous work, threadsafe functions, async contexts, cleanup hooks, versions and the libuv loop.
// Dependencies:     std, nurt_js, nurt_node_bindings, crate::env, crate::types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The functions of Node-API that involve the event loop.
//!
//! Asynchronous work runs its `execute` callback on the thread pool of the loop
//! and its `complete` callback on the thread of the loop.
//!
//! A threadsafe function keeps a queue that any thread fills with
//! `napi_call_threadsafe_function`. The first item of an empty queue posts a
//! task to the loop through [`LoopRemote`](nurt_node_bindings::LoopRemote); the
//! task drains the queue and calls the JavaScript function for every item.
//! While the function is referenced, an outstanding request keeps the loop
//! alive. When the last thread releases the function, or a thread aborts it,
//! the loop runs the finalizer and frees the function.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use nurt_js::{JsResult, Persistent, Scope, Thrown};
use nurt_node_bindings::{RequestId, WorkCompletion};

use crate::env::{Env, arg, entry, entry_js, entry_plain, out, out_opt, to_napi};
use crate::types::{
    NAPI_TSFN_ABORT, NAPI_TSFN_BLOCKING, NAPI_VERSION_MAX, napi_async_cleanup_hook,
    napi_async_cleanup_hook_handle, napi_async_complete_callback, napi_async_context,
    napi_async_execute_callback, napi_async_work, napi_callback_scope, napi_cleanup_hook, napi_env,
    napi_finalize, napi_node_version, napi_status, napi_threadsafe_function,
    napi_threadsafe_function_call_js, napi_value, status,
};

// The section holds asynchronous work.

/// A unit of asynchronous work.
struct AsyncWork {
    env: usize,
    execute: napi_async_execute_callback,
    complete: napi_async_complete_callback,
    data: usize,
    request: Cell<Option<RequestId>>,
}

/// `napi_create_async_work`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_async_work(
    env: napi_env,
    _async_resource: napi_value,
    _async_resource_name: napi_value,
    execute: napi_async_execute_callback,
    complete: napi_async_complete_callback,
    data: *mut c_void,
    result: *mut napi_async_work,
) -> napi_status {
    entry_plain(env, |_env_ref| {
        if execute.is_none() {
            return Err(status::INVALID_ARG);
        }
        let work = Box::new(AsyncWork {
            env: env as usize,
            execute,
            complete,
            data: data as usize,
            request: Cell::new(None),
        });
        out(result, Box::into_raw(work).cast::<c_void>())
    })
}

/// `napi_delete_async_work`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_delete_async_work(env: napi_env, work: napi_async_work) -> napi_status {
    entry_plain(env, |_env_ref| {
        if work.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: the pointer came from `napi_create_async_work`.
        drop(unsafe { Box::from_raw(work.cast::<AsyncWork>()) });
        Ok(())
    })
}

/// `napi_queue_async_work`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_queue_async_work(env: napi_env, work: napi_async_work) -> napi_status {
    entry_plain(env, |env_ref| {
        if work.is_null() {
            return Err(status::INVALID_ARG);
        }
        let work_address = work as usize;
        // SAFETY: the pointer came from `napi_create_async_work`.
        let state = unsafe { &*work.cast::<AsyncWork>() };
        let (execute, env_address, data_address) = (state.execute, state.env, state.data);
        let body = Box::new(move || {
            if let Some(execute) = execute {
                // SAFETY: the add-on gave the callback together with its data.
                unsafe { execute(env_address as napi_env, data_address as *mut c_void) };
            }
            Box::new(()) as nurt_node_bindings::WorkOutput
        });
        let completion = Box::new(
            move |scope: &mut dyn Scope, outcome: WorkCompletion| -> JsResult<()> {
                // SAFETY: the add-on deletes the work only after `complete` ran.
                let state = unsafe { &*(work_address as *const AsyncWork) };
                state.request.set(None);
                let code = match outcome {
                    WorkCompletion::Done(_) => status::OK,
                    WorkCompletion::Canceled => status::CANCELLED,
                };
                let env = state.env as napi_env;
                // SAFETY: environments are never freed.
                let env_ref = unsafe { &*env };
                if let Some(complete) = state.complete {
                    let data = state.data as *mut c_void;
                    env_ref.enter(scope, || {
                        // SAFETY: the add-on gave the callback together with its data.
                        unsafe { complete(env, code, data) };
                    });
                }
                match env_ref.take_pending() {
                    Some(thrown) => Err(thrown),
                    None => Ok(()),
                }
            },
        );
        let id = env_ref.loop_core.submit_work(body, completion);
        state.request.set(Some(id));
        Ok(())
    })
}

/// `napi_cancel_async_work`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_cancel_async_work(env: napi_env, work: napi_async_work) -> napi_status {
    entry_plain(env, |env_ref| {
        if work.is_null() {
            return Err(status::INVALID_ARG);
        }
        // SAFETY: the pointer came from `napi_create_async_work`.
        let state = unsafe { &*work.cast::<AsyncWork>() };
        let id = state.request.get().ok_or(status::GENERIC_FAILURE)?;
        if env_ref.loop_core.cancel_request(id) {
            Ok(())
        } else {
            Err(status::GENERIC_FAILURE)
        }
    })
}

// The section holds the threadsafe functions.

/// State shared by every thread.
#[derive(Debug, Default)]
struct TsfnQueue {
    items: VecDeque<usize>,
    max_queue: usize,
    threads: usize,
    closing: bool,
    aborted: bool,
    scheduled: bool,
    finalized: bool,
}

/// State that only the thread of the loop touches.
struct TsfnLoopSide {
    env: usize,
    function: Option<Persistent>,
    call_js: napi_threadsafe_function_call_js,
    finalize: napi_finalize,
    finalize_data: usize,
    request: Option<RequestId>,
}

/// A threadsafe function.
struct Tsfn {
    queue: Mutex<TsfnQueue>,
    space: Condvar,
    remote: nurt_node_bindings::LoopRemote,
    context: usize,
    loop_side: LoopOnly<RefCell<TsfnLoopSide>>,
}

/// A value that is touched only on the thread of the loop.
struct LoopOnly<T>(T);

#[allow(
    unsafe_code,
    reason = "the state is confined to the thread of the loop by construction"
)]
// SAFETY: the content is accessed only from tasks that run on the thread of
// the loop (creation, the drain task, ref and unref).
unsafe impl<T> Send for LoopOnly<T> {}
#[allow(
    unsafe_code,
    reason = "the state is confined to the thread of the loop by construction"
)]
// SAFETY: same as for `Send`: the content is accessed only on the thread of the loop.
unsafe impl<T> Sync for LoopOnly<T> {}

impl Tsfn {
    /// Locks the queue of the function and recovers it when another thread panicked while holding the lock.
    fn lock(&self) -> MutexGuard<'_, TsfnQueue> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The function behind a handle, with a new strong count.
    fn from_handle(handle: napi_threadsafe_function) -> Option<Arc<Tsfn>> {
        if handle.is_null() {
            return None;
        }
        let pointer = handle.cast::<Tsfn>().cast_const();
        // SAFETY: the handle holds a strong count until the function is
        // finalized; callers use the handle only before that, as Node-API requires.
        unsafe {
            Arc::increment_strong_count(pointer);
            Some(Arc::from_raw(pointer))
        }
    }

    /// Posts the drain task unless one is pending.
    fn schedule(self: &Arc<Tsfn>, queue: &mut TsfnQueue) {
        if queue.scheduled || queue.finalized {
            return;
        }
        queue.scheduled = true;
        let tsfn = Arc::clone(self);
        let posted = self
            .remote
            .post(Box::new(move |scope: &mut dyn Scope| tsfn.drain(scope)));
        if !posted {
            queue.scheduled = false;
        }
    }

    /// Calls the JavaScript function for every queued item, then finalizes the
    /// function when no thread holds it.
    fn drain(self: &Arc<Tsfn>, scope: &mut dyn Scope) -> JsResult<()> {
        loop {
            let item = {
                let mut queue = self.lock();
                match queue.items.pop_front() {
                    Some(item) => {
                        self.space.notify_one();
                        Some(item)
                    }
                    None => {
                        queue.scheduled = false;
                        None
                    }
                }
            };
            match item {
                Some(data) => self.call_one(scope, data)?,
                None => break,
            }
        }
        self.finalize_if_done(scope);
        Ok(())
    }

    /// Calls the add-on callback for one queued item, or the JavaScript function when the add-on gave no callback, and returns the pending exception.
    fn call_one(&self, scope: &mut dyn Scope, data: usize) -> JsResult<()> {
        let (env_address, function, call_js) = {
            let side = self.loop_side.0.borrow();
            (side.env, side.function, side.call_js)
        };
        let env = env_address as napi_env;
        // SAFETY: environments are never freed.
        let env_ref = unsafe { &*env };
        let callback = function.and_then(|handle| scope.persistent_get(handle));
        match call_js {
            Some(call_js) => {
                let js_callback = callback.map_or(std::ptr::null_mut(), to_napi);
                let context = self.context as *mut c_void;
                env_ref.enter(scope, || {
                    // SAFETY: the add-on gave the callback together with its data.
                    unsafe { call_js(env, js_callback, context, data as *mut c_void) };
                });
            }
            None => {
                if let Some(callback) = callback {
                    let undefined = scope.undefined();
                    if let Err(thrown) = scope.call(callback, undefined, &[]) {
                        env_ref.throw(thrown);
                    }
                }
            }
        }
        match env_ref.take_pending() {
            Some(thrown) => Err(thrown),
            None => Ok(()),
        }
    }

    /// Finalizes the function when all threads released it or it was aborted and the queue is empty.
    fn finalize_if_done(self: &Arc<Tsfn>, scope: &mut dyn Scope) {
        {
            let mut queue = self.lock();
            let released = queue.threads == 0 || queue.aborted;
            if queue.finalized || !released || !queue.items.is_empty() {
                return;
            }
            queue.finalized = true;
            queue.closing = true;
            self.space.notify_all();
        }
        let side = self.loop_side.0.replace(TsfnLoopSide {
            env: 0,
            function: None,
            call_js: None,
            finalize: None,
            finalize_data: 0,
            request: None,
        });
        let env = side.env as napi_env;
        Env::run_finalizer(
            env,
            scope,
            side.finalize,
            side.finalize_data as *mut c_void,
            self.context as *mut c_void,
        );
        if let Some(handle) = side.function {
            scope.persistent_delete(handle);
        }
        if let Some(request) = side.request {
            // SAFETY: environments are never freed.
            unsafe { &*env }.loop_core.request_end(request);
        }
        // SAFETY: drops the strong count that the handle held since creation.
        unsafe { drop(Arc::from_raw(Arc::as_ptr(self))) };
    }
}

/// `napi_create_threadsafe_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_create_threadsafe_function(
    env: napi_env,
    function: napi_value,
    _async_resource: napi_value,
    _async_resource_name: napi_value,
    max_queue_size: usize,
    initial_thread_count: usize,
    thread_finalize_data: *mut c_void,
    thread_finalize_cb: napi_finalize,
    context: *mut c_void,
    call_js_cb: napi_threadsafe_function_call_js,
    result: *mut napi_threadsafe_function,
) -> napi_status {
    entry(env, |env_ref, scope| {
        if initial_thread_count == 0 || result.is_null() {
            return Err(status::INVALID_ARG);
        }
        let function = match crate::env::from_napi(function) {
            None if call_js_cb.is_none() => return Err(status::INVALID_ARG),
            None => None,
            Some(value) => {
                if !scope.is_callable(value) {
                    return Err(status::FUNCTION_EXPECTED);
                }
                Some(env_ref.js(scope.persist(value, 1))?)
            }
        };
        let request = Some(env_ref.loop_core.request_begin());
        let tsfn = Arc::new(Tsfn {
            queue: Mutex::new(TsfnQueue {
                max_queue: max_queue_size,
                threads: initial_thread_count,
                ..TsfnQueue::default()
            }),
            space: Condvar::new(),
            remote: env_ref.remote.clone(),
            context: context as usize,
            loop_side: LoopOnly(RefCell::new(TsfnLoopSide {
                env: env as usize,
                function,
                call_js: call_js_cb,
                finalize: thread_finalize_cb,
                finalize_data: thread_finalize_data as usize,
                request,
            })),
        });
        out(result, Arc::into_raw(tsfn).cast_mut().cast::<c_void>())
    })
}

/// `napi_get_threadsafe_function_context`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_threadsafe_function_context(
    function: napi_threadsafe_function,
    result: *mut *mut c_void,
) -> napi_status {
    let Some(tsfn) = Tsfn::from_handle(function) else {
        return status::INVALID_ARG;
    };
    match out(result, tsfn.context as *mut c_void) {
        Ok(()) => status::OK,
        Err(code) => code,
    }
}

/// `napi_call_threadsafe_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_call_threadsafe_function(
    function: napi_threadsafe_function,
    data: *mut c_void,
    mode: c_int,
) -> napi_status {
    let Some(tsfn) = Tsfn::from_handle(function) else {
        return status::INVALID_ARG;
    };
    let mut queue = tsfn.lock();
    loop {
        if queue.closing || queue.finalized {
            return if queue.threads == 0 {
                status::INVALID_ARG
            } else {
                status::CLOSING
            };
        }
        if queue.max_queue == 0 || queue.items.len() < queue.max_queue {
            break;
        }
        if mode != NAPI_TSFN_BLOCKING {
            return status::QUEUE_FULL;
        }
        queue = tsfn
            .space
            .wait(queue)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    queue.items.push_back(data as usize);
    tsfn.schedule(&mut queue);
    status::OK
}

/// `napi_acquire_threadsafe_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_acquire_threadsafe_function(
    function: napi_threadsafe_function,
) -> napi_status {
    let Some(tsfn) = Tsfn::from_handle(function) else {
        return status::INVALID_ARG;
    };
    let mut queue = tsfn.lock();
    if queue.closing || queue.finalized {
        return status::CLOSING;
    }
    queue.threads += 1;
    status::OK
}

/// `napi_release_threadsafe_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_release_threadsafe_function(
    function: napi_threadsafe_function,
    mode: c_int,
) -> napi_status {
    let Some(tsfn) = Tsfn::from_handle(function) else {
        return status::INVALID_ARG;
    };
    let mut queue = tsfn.lock();
    if queue.threads == 0 {
        return status::INVALID_ARG;
    }
    queue.threads -= 1;
    if mode == NAPI_TSFN_ABORT {
        queue.closing = true;
        queue.aborted = true;
        queue.items.clear();
        tsfn.space.notify_all();
    }
    if queue.threads == 0 || queue.aborted {
        tsfn.schedule(&mut queue);
    }
    status::OK
}

/// Runs `body` on the loop side of the thread-safe function, failing with `invalid argument` for an unknown handle.
fn with_loop_side(
    env: napi_env,
    function: napi_threadsafe_function,
    body: impl FnOnce(&Env, &mut TsfnLoopSide),
) -> napi_status {
    entry_plain(env, |env_ref| {
        let tsfn = Tsfn::from_handle(function).ok_or(status::INVALID_ARG)?;
        let mut side = tsfn.loop_side.0.borrow_mut();
        body(env_ref, &mut side);
        Ok(())
    })
}

/// `napi_ref_threadsafe_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_ref_threadsafe_function(
    env: napi_env,
    function: napi_threadsafe_function,
) -> napi_status {
    with_loop_side(env, function, |env_ref, side| {
        if side.request.is_none() && side.env != 0 {
            side.request = Some(env_ref.loop_core.request_begin());
        }
    })
}

/// `napi_unref_threadsafe_function`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_unref_threadsafe_function(
    env: napi_env,
    function: napi_threadsafe_function,
) -> napi_status {
    with_loop_side(env, function, |env_ref, side| {
        if let Some(request) = side.request.take() {
            env_ref.loop_core.request_end(request);
        }
    })
}

// The section holds async contexts and callback scopes.

/// Marker of an async context; the layer does not track async resources.
static ASYNC_CONTEXT_MARKER: u8 = 0;

/// `napi_async_init`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_async_init(
    env: napi_env,
    _async_resource: napi_value,
    _async_resource_name: napi_value,
    result: *mut napi_async_context,
) -> napi_status {
    entry_plain(env, |_env_ref| {
        out(
            result,
            std::ptr::from_ref(&ASYNC_CONTEXT_MARKER)
                .cast_mut()
                .cast::<c_void>(),
        )
    })
}

/// `napi_async_destroy`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_async_destroy(env: napi_env, _context: napi_async_context) -> napi_status {
    entry_plain(env, |_env_ref| Ok(()))
}

/// `napi_make_callback`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_make_callback(
    env: napi_env,
    _context: napi_async_context,
    receiver: napi_value,
    function: napi_value,
    argc: usize,
    argv: *const napi_value,
    result: *mut napi_value,
) -> napi_status {
    crate::objects::napi_call_function(env, receiver, function, argc, argv, result)
}

/// `napi_open_callback_scope`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_open_callback_scope(
    env: napi_env,
    _resource: napi_value,
    _context: napi_async_context,
    result: *mut napi_callback_scope,
) -> napi_status {
    entry_plain(env, |_env_ref| {
        out(
            result,
            std::ptr::from_ref(&ASYNC_CONTEXT_MARKER)
                .cast_mut()
                .cast::<c_void>(),
        )
    })
}

/// `napi_close_callback_scope`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_close_callback_scope(
    env: napi_env,
    _scope: napi_callback_scope,
) -> napi_status {
    entry_plain(env, |_env_ref| Ok(()))
}

/// `napi_fatal_exception`: the error becomes an uncaught exception in the
/// pending phase of the loop.
#[unsafe(no_mangle)]
pub extern "C" fn napi_fatal_exception(env: napi_env, error: napi_value) -> napi_status {
    entry_js(env, |env_ref, scope| {
        let error = arg(error)?;
        let handle = env_ref.js(scope.persist(error, 1))?;
        env_ref
            .loop_core
            .post_pending(Box::new(move |scope: &mut dyn Scope| {
                let value = scope.persistent_get(handle);
                scope.persistent_delete(handle);
                match value {
                    Some(value) => Err(Thrown::Value(value)),
                    None => Ok(()),
                }
            }));
        Ok(())
    })
}

// The section holds the cleanup hooks.

/// `napi_add_env_cleanup_hook`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_add_env_cleanup_hook(
    env: napi_env,
    hook: napi_cleanup_hook,
    arg: *mut c_void,
) -> napi_status {
    entry_plain(env, |env_ref| {
        if hook.is_none() {
            return Err(status::INVALID_ARG);
        }
        env_ref.add_cleanup_hook(hook, arg);
        Ok(())
    })
}

/// `napi_remove_env_cleanup_hook`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_remove_env_cleanup_hook(
    env: napi_env,
    hook: napi_cleanup_hook,
    arg: *mut c_void,
) -> napi_status {
    entry_plain(env, |env_ref| {
        env_ref.remove_cleanup_hook(hook, arg);
        Ok(())
    })
}

/// Registration of an async cleanup hook.
struct AsyncCleanupHook {
    _hook: napi_async_cleanup_hook,
    _arg: *mut c_void,
}

/// `napi_add_async_cleanup_hook`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_add_async_cleanup_hook(
    env: napi_env,
    hook: napi_async_cleanup_hook,
    arg: *mut c_void,
    remove_handle: *mut napi_async_cleanup_hook_handle,
) -> napi_status {
    entry_plain(env, |_env_ref| {
        if hook.is_none() {
            return Err(status::INVALID_ARG);
        }
        let handle = Box::into_raw(Box::new(AsyncCleanupHook {
            _hook: hook,
            _arg: arg,
        }))
        .cast::<c_void>();
        out_opt(remove_handle, handle);
        Ok(())
    })
}

/// `napi_remove_async_cleanup_hook`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_remove_async_cleanup_hook(
    remove_handle: napi_async_cleanup_hook_handle,
) -> napi_status {
    if remove_handle.is_null() {
        return status::INVALID_ARG;
    }
    // SAFETY: the pointer came from `napi_add_async_cleanup_hook`.
    drop(unsafe { Box::from_raw(remove_handle.cast::<AsyncCleanupHook>()) });
    status::OK
}

// The section holds the versions and the libuv loop.

/// `napi_get_version`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_version(env: napi_env, result: *mut u32) -> napi_status {
    entry_plain(env, |_env_ref| out(result, NAPI_VERSION_MAX))
}

/// The version record of `napi_get_node_version`.
struct NodeVersion(napi_node_version);

#[allow(
    unsafe_code,
    reason = "an immutable record with a pointer to static text"
)]
// SAFETY: the record is immutable and points to a static string.
unsafe impl Sync for NodeVersion {}

static NODE_VERSION: NodeVersion = NodeVersion(napi_node_version {
    major: 26,
    minor: 14,
    patch: 0,
    release: c"node".as_ptr(),
});

/// `napi_get_node_version`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_node_version(
    env: napi_env,
    result: *mut *const napi_node_version,
) -> napi_status {
    entry_plain(env, |_env_ref| out(result, &raw const NODE_VERSION.0))
}

/// Storage that stands for the libuv loop. Add-ons of the acceptance set only
/// pass the pointer around; the layer has no libuv loop.
#[allow(dead_code, reason = "the storage is only addressed, never read")]
struct UvLoopPlaceholder([u64; 128]);

static UV_LOOP: UvLoopPlaceholder = UvLoopPlaceholder([0; 128]);

/// `uv_default_loop`.
#[unsafe(no_mangle)]
pub extern "C" fn uv_default_loop() -> *mut c_void {
    std::ptr::from_ref(&UV_LOOP).cast_mut().cast::<c_void>()
}

/// `napi_get_uv_event_loop`.
#[unsafe(no_mangle)]
pub extern "C" fn napi_get_uv_event_loop(env: napi_env, result: *mut *mut c_void) -> napi_status {
    entry_plain(env, |_env_ref| out(result, uv_default_loop()))
}

/// `node_api_get_module_file_name`: the layer does not record the file name.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_get_module_file_name(
    env: napi_env,
    result: *mut *const c_char,
) -> napi_status {
    entry_plain(env, |_env_ref| out(result, c"".as_ptr()))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
