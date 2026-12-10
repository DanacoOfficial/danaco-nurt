// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js::quickjs::scope_impl::modules_and_weak_references
// Responsibility:   Methods of the scope that declare synthetic modules, fill import.meta and create weak references.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl QjsScope {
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
        let record = super::super::state::SynthRec {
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

    /// Creates a weak reference to the object.
    pub(super) fn make_weakref(&self, object: JSValue) -> JsResult<JSValue> {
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

    /// Returns the target of the weak reference.
    pub(super) fn deref_weak(&self, weak: JSValue) -> JsResult<Owned> {
        self.call_method(weak, c"deref", &[])
    }

    /// Address and size of the memory of an `ArrayBuffer` or `SharedArrayBuffer`.
    pub(super) fn buffer_base(&self, buffer: JSValue) -> Option<RawBytes> {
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
