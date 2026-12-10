// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/quickjs/hooks.rs
// Responsibility:   C callbacks of the engine: interruption, promise tracking and module loading.
// Dependencies:     std, rquickjs (qjs), crate, crate::quickjs::scope, crate::quickjs::state
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! C callbacks that connect the engine to the hooks of the facade.
//!
//! Every callback recovers the runtime state from the opaque pointer or from
//! the context, opens a [`QjsScope`] frame, calls the Rust hook and converts
//! the outcome back to the C convention. A panic in a hook is caught at the
//! boundary and reported to the engine as an exception.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;

use rquickjs::qjs::*;

use super::scope::QjsScope;
use super::state::{Globals, shared_of_ctx};
use crate::{
    ErrorSpec, ImportAttributes, ModuleSource, PromiseEvent, RejectionEvent, Scope, Thrown,
};

/// Tells the engine whether execution must be interrupted.
pub(crate) unsafe extern "C" fn interrupt_callback(
    _ctx: *mut JSContext,
    opaque: *mut c_void,
) -> c_int {
    // SAFETY: `opaque` is the globals pointer that the runtime constructor registered.
    let globals = unsafe { &*(opaque as *const Globals) };
    if globals.interrupt_flag.load(Ordering::SeqCst) {
        return 1;
    }
    let shared = globals.shared.borrow().upgrade();
    let Some(shared) = shared else {
        return 0;
    };
    let stop = match shared.interrupt_handler.try_borrow_mut() {
        Ok(mut slot) => match slot.as_mut() {
            Some(handler) => catch_unwind(AssertUnwindSafe(handler)).unwrap_or(false),
            None => false,
        },
        Err(_) => false,
    };
    c_int::from(stop)
}

/// Reports a promise rejection that nothing handled to the host.
pub(crate) unsafe extern "C" fn rejection_callback(
    ctx: *mut JSContext,
    promise: JSValue,
    reason: JSValue,
    is_handled: bool,
    _opaque: *mut c_void,
) {
    // SAFETY: the engine passes a live context of a runtime of this backend.
    let Some(shared) = (unsafe { shared_of_ctx(ctx) }) else {
        return;
    };
    let mut scope = QjsScope::enter(shared.clone(), ctx);
    let event = RejectionEvent {
        promise: scope.push_dup(promise),
        reason: scope.push_dup(reason),
        handled: is_handled,
    };
    let Ok(mut slot) = shared.rejection_hook.try_borrow_mut() else {
        return;
    };
    if let Some(hook) = slot.as_mut() {
        let dyn_scope: &mut dyn Scope = &mut scope;
        catch_unwind(AssertUnwindSafe(|| hook(dyn_scope, &event))).ok();
    }
}

/// Reports a promise lifecycle event to the host.
pub(crate) unsafe extern "C" fn promise_hook_callback(
    ctx: *mut JSContext,
    kind: JSPromiseHookType,
    promise: JSValue,
    parent: JSValue,
    _opaque: *mut c_void,
) {
    // SAFETY: the engine passes a live context of a runtime of this backend.
    let Some(shared) = (unsafe { shared_of_ctx(ctx) }) else {
        return;
    };
    let event = match kind {
        0 => PromiseEvent::Init,
        1 => PromiseEvent::Before,
        2 => PromiseEvent::After,
        _ => PromiseEvent::Resolve,
    };
    let mut scope = QjsScope::enter(shared.clone(), ctx);
    let promise_handle = scope.push_dup(promise);
    // SAFETY: pure tag inspection.
    let parent_handle = if unsafe { JS_IsObject(parent) } {
        Some(scope.push_dup(parent))
    } else {
        None
    };
    let Ok(mut slot) = shared.promise_hook.try_borrow_mut() else {
        return;
    };
    if let Some(hook) = slot.as_mut() {
        let dyn_scope: &mut dyn Scope = &mut scope;
        catch_unwind(AssertUnwindSafe(|| {
            hook(dyn_scope, event, promise_handle, parent_handle)
        }))
        .ok();
    }
}

/// Reads the attributes of an import: the own enumerable string properties of
/// the object that the engine passes, as strings.
fn read_attributes(scope: &QjsScope, attributes: JSValue) -> ImportAttributes {
    let mut result = ImportAttributes::default();
    // SAFETY: lists and reads the properties of a value of this context.
    unsafe {
        if !JS_IsObject(attributes) {
            return result;
        }
        let mut table: *mut JSPropertyEnum = std::ptr::null_mut();
        let mut count: u32 = 0;
        let flags = num_traits::AsPrimitive::<c_int>::as_(JS_GPN_STRING_MASK | JS_GPN_ENUM_ONLY);
        if JS_GetOwnPropertyNames(scope.ctx, &mut table, &mut count, attributes, flags) < 0 {
            scope.clear_exception();
            return result;
        }
        for index in 0..count as usize {
            let entry = *table.add(index);
            let key = scope.owned(JS_AtomToString(scope.ctx, entry.atom));
            let value = scope.owned(JS_GetProperty(scope.ctx, attributes, entry.atom));
            if key.is_exception() || value.is_exception() {
                scope.clear_exception();
                continue;
            }
            if let (Some(key), Some(value)) =
                (scope.string_of(key.raw()), scope.string_of(value.raw()))
            {
                result.entries.push((key, value));
            }
        }
        JS_FreePropertyEnum(scope.ctx, table, count);
    }
    result
}

/// Prefix of the module names a syntax check gives to the requests of the
/// checked module.
const SYNTAX_CHECK_PREFIX: &str = "nurt-syntax-check:";

/// Initializer of a placeholder module: it has no exports and no effect.
unsafe extern "C" fn placeholder_init(_ctx: *mut JSContext, _module: *mut JSModuleDef) -> c_int {
    0
}

/// Raises an error because the host is not available.
fn raise_missing_host(scope: &QjsScope, name: &str) {
    scope.raise(Thrown::Error(
        ErrorSpec::error(format!(
            "Cannot find module '{name}': no module host is installed"
        ))
        .with_code("ERR_MODULE_NOT_FOUND"),
    ));
}

/// Normalises the name of a module for the engine through the host.
pub(crate) unsafe extern "C" fn normalize_callback(
    ctx: *mut JSContext,
    base: *const c_char,
    name: *const c_char,
    attributes: JSValue,
    _opaque: *mut c_void,
) -> *mut c_char {
    // SAFETY: the engine passes NUL terminated names and a live context.
    unsafe {
        let Some(shared) = shared_of_ctx(ctx) else {
            return std::ptr::null_mut();
        };
        let base_text = CStr::from_ptr(base).to_string_lossy().into_owned();
        let name_text = CStr::from_ptr(name).to_string_lossy().into_owned();
        // A syntax check compiles the module, and the engine loads every
        // request while compiling; the requests then resolve to placeholder
        // names that never meet a real module of the context.
        if shared.syntax_only.get() {
            let placeholder = format!("{SYNTAX_CHECK_PREFIX}{name_text}");
            return js_strndup(
                ctx,
                placeholder.as_ptr() as *const c_char,
                placeholder.len() as size_t,
            );
        }
        let host = shared.module_host.borrow().clone();
        // Without a host the name stays as written: compiling a module only
        // records its requests, and loading one reports the missing host.
        let Some(host) = host else {
            return js_strndup(ctx, name, name_text.len() as size_t);
        };
        let mut scope = QjsScope::enter(shared, ctx);
        let attribute_set = read_attributes(&scope, attributes);
        let dyn_scope: &mut dyn Scope = &mut scope;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            host.resolve(dyn_scope, &name_text, &base_text, &attribute_set)
        }));
        match outcome {
            Ok(Ok(resolved)) => js_strndup(
                ctx,
                resolved.as_ptr() as *const c_char,
                resolved.len() as size_t,
            ),
            Ok(Err(spec)) => {
                scope.raise(Thrown::Error(spec));
                std::ptr::null_mut()
            }
            Err(_) => {
                scope.raise(Thrown::error("the module resolver panicked"));
                std::ptr::null_mut()
            }
        }
    }
}

/// Loads the module for the engine through the host.
pub(crate) unsafe extern "C" fn loader_callback(
    ctx: *mut JSContext,
    name: *const c_char,
    _opaque: *mut c_void,
    attributes: JSValue,
) -> *mut JSModuleDef {
    // SAFETY: the engine passes a NUL terminated name and a live context.
    unsafe {
        let Some(shared) = shared_of_ctx(ctx) else {
            return std::ptr::null_mut();
        };
        let name_text = CStr::from_ptr(name).to_string_lossy().into_owned();
        if shared.syntax_only.get() && name_text.starts_with(SYNTAX_CHECK_PREFIX) {
            return JS_NewCModule(ctx, name, Some(placeholder_init));
        }
        let host = shared.module_host.borrow().clone();
        let mut scope = QjsScope::enter(shared, ctx);
        let Some(host) = host else {
            raise_missing_host(&scope, &name_text);
            return std::ptr::null_mut();
        };
        let attribute_set = read_attributes(&scope, attributes);
        let dyn_scope: &mut dyn Scope = &mut scope;
        let loaded = catch_unwind(AssertUnwindSafe(|| {
            host.load(dyn_scope, &name_text, &attribute_set)
        }));
        let source = match loaded {
            Ok(Ok(source)) => source,
            Ok(Err(spec)) => {
                scope.raise(Thrown::Error(spec));
                return std::ptr::null_mut();
            }
            Err(_) => {
                scope.raise(Thrown::error("the module loader panicked"));
                return std::ptr::null_mut();
            }
        };
        let declared = match &source {
            ModuleSource::Text(text) => scope.declare_module_source(text, &name_text).map(Some),
            ModuleSource::Bytecode(bytes) => {
                scope.declare_module_bytecode(bytes, &name_text).map(Some)
            }
            ModuleSource::Synthetic(_) => Ok(None),
        };
        let module = match (declared, &source) {
            (Ok(Some(value)), _) => {
                let module = JS_VALUE_GET_PTR(value) as *mut JSModuleDef;
                JS_FreeValue(ctx, value);
                module
            }
            (Ok(None), ModuleSource::Synthetic(synthetic)) => {
                match scope.declare_synthetic(&name_text, synthetic) {
                    Ok(module) => return module,
                    Err(thrown) => {
                        scope.raise(thrown);
                        return std::ptr::null_mut();
                    }
                }
            }
            (Ok(None), _) => return std::ptr::null_mut(),
            (Err(thrown), _) => {
                scope.raise(thrown);
                return std::ptr::null_mut();
            }
        };
        if let Err(thrown) = scope.init_meta(module, &name_text) {
            scope.raise(thrown);
            return std::ptr::null_mut();
        }
        module
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
