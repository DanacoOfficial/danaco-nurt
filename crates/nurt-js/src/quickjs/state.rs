// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/quickjs/state.rs
// Responsibility:   Shared state of one QuickJS runtime: handle table, persistent handles, hooks.
// Dependencies:     std, rquickjs (qjs), crate
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Shared state of one QuickJS runtime.
//!
//! [`RtShared`] is owned by an `Rc` that the runtime and every context hold.
//! The C callbacks of the engine reach it through [`Globals`], which the
//! runtime opaque pointer names. `Globals` holds a weak reference, so a
//! callback that fires while the runtime is being destroyed finds no state and
//! does nothing.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rquickjs::qjs;

use crate::{Finalizer, InterruptHandler, ModuleHost, PromiseHook, RejectionHook, Value};

/// One entry of the handle table.
pub(crate) struct Slot {
    pub(crate) epoch: u32,
    pub(crate) val: qjs::JSValue,
}

/// Entry of the table of persistent handles.
pub(crate) struct PersistEntry {
    pub(crate) count: u32,
    pub(crate) is_object: bool,
    /// Strong reference; `JS_UNDEFINED` while the entry is weak.
    pub(crate) strong: qjs::JSValue,
    /// `WeakRef` object; `JS_UNDEFINED` while the entry is strong.
    pub(crate) weak: qjs::JSValue,
}

/// Exports of a synthetic module, kept for evaluation and re-synchronization.
pub(crate) struct SynthRec {
    pub(crate) names: Vec<String>,
    pub(crate) exports: qjs::JSValue,
    pub(crate) default_value: Option<qjs::JSValue>,
}

/// The three private symbols that mark host data on objects.
#[derive(Clone, Copy)]
pub(crate) struct HiddenAtoms {
    pub(crate) wrap: qjs::JSAtom,
    pub(crate) tag: qjs::JSAtom,
    pub(crate) fin: qjs::JSAtom,
}

/// State that the C callbacks reach through the runtime opaque pointer.
pub(crate) struct Globals {
    pub(crate) shared: RefCell<Weak<RtShared>>,
    pub(crate) finalizer_queue: RefCell<VecDeque<Finalizer>>,
    pub(crate) shutting_down: Cell<bool>,
    pub(crate) fn_class: Cell<qjs::JSClassID>,
    pub(crate) host_class: Cell<qjs::JSClassID>,
    pub(crate) interrupt_flag: Arc<AtomicBool>,
}

/// State of one runtime, shared by the runtime, its contexts and its scopes.
pub(crate) struct RtShared {
    pub(crate) rt: *mut qjs::JSRuntime,
    pub(crate) globals: *mut Globals,
    pub(crate) table: RefCell<Vec<Slot>>,
    pub(crate) epoch: Cell<u32>,
    pub(crate) host_data: RefCell<HashMap<&'static str, Rc<dyn Any>>>,
    pub(crate) module_host: RefCell<Option<Rc<dyn ModuleHost>>>,
    /// Set while a module is compiled only to check its syntax: the names of
    /// its imports are kept as written and nothing is resolved.
    pub(crate) syntax_only: Cell<bool>,
    pub(crate) rejection_hook: RefCell<Option<RejectionHook>>,
    pub(crate) promise_hook: RefCell<Option<PromiseHook>>,
    pub(crate) interrupt_handler: RefCell<Option<InterruptHandler>>,
    pub(crate) interrupt_flag: Arc<AtomicBool>,
    pub(crate) exit_pending: Cell<bool>,
    pub(crate) persist: RefCell<HashMap<u64, PersistEntry>>,
    pub(crate) next_persist: Cell<u64>,
    pub(crate) atoms: Cell<Option<HiddenAtoms>>,
    pub(crate) modules: RefCell<HashMap<String, usize>>,
    pub(crate) synthetic: RefCell<HashMap<String, SynthRec>>,
    pub(crate) job_ctx: Cell<*mut qjs::JSContext>,
}

impl RtShared {
    /// Appends an owned value to the handle table and returns its handle.
    pub(crate) fn push_slot(&self, val: qjs::JSValue) -> Value {
        let mut table = self.table.borrow_mut();
        let slot = table.len();
        let epoch = self.epoch.get();
        table.push(Slot { epoch, val });
        Value::from_raw(num_traits::AsPrimitive::<u32>::as_(slot), epoch)
    }

    /// The value behind a handle; `None` when the handle is stale.
    pub(crate) fn lookup(&self, handle: Value) -> Option<qjs::JSValue> {
        let table = self.table.borrow();
        match table.get(handle.slot() as usize) {
            Some(slot) if slot.epoch == handle.epoch() => Some(slot.val),
            _ => None,
        }
    }

    /// Number of slots in the handle table.
    pub(crate) fn table_len(&self) -> usize {
        self.table.borrow().len()
    }

    /// Frees every slot from `mark` upward and invalidates the handles of them.
    pub(crate) fn truncate(&self, mark: usize) {
        let drained: Vec<Slot> = {
            let mut table = self.table.borrow_mut();
            if mark >= table.len() {
                return;
            }
            table.drain(mark..).collect()
        };
        self.epoch.set(self.epoch.get().wrapping_add(1));
        for slot in drained {
            // SAFETY: the slot owned one reference to the value, and the
            // runtime is alive because `self` holds it.
            unsafe {
                qjs::JS_FreeValueRT(self.rt, slot.val);
            }
        }
    }
}

impl Drop for RtShared {
    /// Releases the globals of the runtime.
    fn drop(&mut self) {
        // SAFETY: `globals` was made by `Box::into_raw` in the runtime constructor and is
        // freed only here; every value freed here was duplicated for this runtime; the
        // contexts were freed before this state lost its last owner.
        unsafe {
            (*self.globals).shutting_down.set(true);
            let service = self.job_ctx.replace(std::ptr::null_mut());
            if !service.is_null() {
                qjs::JS_FreeContext(service);
            }
            for slot in self.table.get_mut().drain(..) {
                qjs::JS_FreeValueRT(self.rt, slot.val);
            }
            for (_, entry) in self.persist.get_mut().drain() {
                qjs::JS_FreeValueRT(self.rt, entry.strong);
                qjs::JS_FreeValueRT(self.rt, entry.weak);
            }
            for (_, record) in self.synthetic.get_mut().drain() {
                qjs::JS_FreeValueRT(self.rt, record.exports);
                if let Some(default_value) = record.default_value {
                    qjs::JS_FreeValueRT(self.rt, default_value);
                }
            }
            if let Some(atoms) = self.atoms.take() {
                qjs::JS_FreeAtomRT(self.rt, atoms.wrap);
                qjs::JS_FreeAtomRT(self.rt, atoms.tag);
                qjs::JS_FreeAtomRT(self.rt, atoms.fin);
            }
            qjs::JS_FreeRuntime(self.rt);
            drop(Box::from_raw(self.globals));
        }
    }
}

/// The globals of the runtime that owns `rt`.
///
/// # Safety
///
/// `rt` is a runtime created by this backend and the returned reference does not outlive it.
pub(crate) unsafe fn globals_of_rt<'a>(rt: *mut qjs::JSRuntime) -> &'a Globals {
    // SAFETY: guaranteed by the caller.
    unsafe { &*(qjs::JS_GetRuntimeOpaque(rt) as *const Globals) }
}

/// The shared state of the runtime of `ctx`; `None` while the runtime is being
/// destroyed.
///
/// # Safety
///
/// `ctx` has to be a context of a runtime created by this backend.
pub(crate) unsafe fn shared_of_ctx(ctx: *mut qjs::JSContext) -> Option<Rc<RtShared>> {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let rt = qjs::JS_GetRuntime(ctx);
        globals_of_rt(rt).shared.borrow().upgrade()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
