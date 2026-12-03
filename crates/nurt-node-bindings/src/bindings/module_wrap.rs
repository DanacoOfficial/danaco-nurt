// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/module_wrap.rs
// Responsibility:   The internalBinding('module_wrap') binding: module status and phase constants, the loader callbacks and the ModuleWrap class surface.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `module_wrap` binding.
//!
//! `lib/internal/modules/esm/*` loads ES modules through the class `ModuleWrap`
//! of `src/module_wrap.cc`. The engine of this runtime loads modules through the
//! host interface [`ModuleHost`](nurt_js::ModuleHost) and does not expose the
//! declare, link and evaluate steps one by one, so the package W16.6 (the
//! loaders of the node personality) drives ES modules through the host and
//! `import()` hooks. This binding provides what the library needs in order to
//! load and to be configured:
//!
//! * the constants `kUninstantiated`, `kInstantiating`, `kInstantiated`,
//!   `kEvaluating`, `kEvaluated`, `kErrored` (module status) and
//!   `kSourcePhase`, `kEvaluationPhase`, `kDeferPhase` (import phase);
//! * `setImportModuleDynamicallyCallback(fn)`,
//!   `setInitializeImportMetaObjectCallback(fn)` and
//!   `setImportMetaResolveInitializer(fn)`: the functions are stored in
//!   [`ModuleCallbacks`], where the host reads them for `import()` and
//!   `import.meta`;
//! * `throwIfPromiseRejected(promise)`: throws the reason of a rejected
//!   promise;
//! * the class `ModuleWrap` and the function `createRequiredModuleFacade`: both
//!   fail with `ERR_METHOD_NOT_IMPLEMENTED` until the package W16.6 replaces
//!   them with the implementation on the module host.

use std::cell::Cell;
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, JsResult, Persistent, PromiseState, Scope, ScopeExt, Thrown, Value,
    ValueKind, native_fn,
};

use crate::environment::Environment;
use crate::errors;

/// Key of the host data that holds the [`ModuleCallbacks`] of a runtime.
pub const CALLBACKS_HOST_KEY: &str = "nurt.node.module_callbacks";

/// The functions that `lib/internal/modules/esm/utils.js` registers.
#[derive(Default)]
pub struct ModuleCallbacks {
    import_dynamically: Cell<Option<Persistent>>,
    initialize_import_meta: Cell<Option<Persistent>>,
    import_meta_resolve: Cell<Option<Persistent>>,
}

impl ModuleCallbacks {
    /// The callbacks of the runtime of `scope`; `None` before the binding is
    /// registered.
    pub fn from_scope(scope: &mut dyn Scope) -> Option<Rc<ModuleCallbacks>> {
        scope.host_data_as::<ModuleCallbacks>(CALLBACKS_HOST_KEY)
    }

    /// The function of `setImportModuleDynamicallyCallback`:
    /// `(referrerSymbol, specifier, attributes, phase)` returning a promise.
    pub fn import_dynamically(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.import_dynamically
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The function of `setInitializeImportMetaObjectCallback`:
    /// `(symbol, meta, wrap)`.
    pub fn initialize_import_meta(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.initialize_import_meta
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The function of `setImportMetaResolveInitializer`.
    pub fn import_meta_resolve(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.import_meta_resolve
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.store_host_data(CALLBACKS_HOST_KEY, ModuleCallbacks::default());
    for (name, value) in [
        ("kUninstantiated", 0.0),
        ("kInstantiating", 1.0),
        ("kInstantiated", 2.0),
        ("kEvaluating", 3.0),
        ("kEvaluated", 4.0),
        ("kErrored", 5.0),
        ("kSourcePhase", 1.0),
        ("kEvaluationPhase", 2.0),
        ("kDeferPhase", 3.0),
    ] {
        scope.set_number(exports, name, value)?;
    }
    scope.set_method(
        exports,
        "setImportModuleDynamicallyCallback",
        1,
        set_import_dynamically,
    )?;
    scope.set_method(
        exports,
        "setInitializeImportMetaObjectCallback",
        1,
        set_initialize_import_meta,
    )?;
    scope.set_method(
        exports,
        "setImportMetaResolveInitializer",
        1,
        set_import_meta_resolve,
    )?;
    scope.set_method(
        exports,
        "throwIfPromiseRejected",
        1,
        throw_if_promise_rejected,
    )?;
    scope.set_method(
        exports,
        "createRequiredModuleFacade",
        1,
        create_required_module_facade,
    )?;
    let constructor = native_fn(|_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::method_not_implemented("ModuleWrap"))
    });
    let class = scope.new_class(ClassSpec::new("ModuleWrap", 0, constructor))?;
    scope.set_named(exports, "ModuleWrap", class)
}

fn store(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    slot: fn(&ModuleCallbacks) -> &Cell<Option<Persistent>>,
) -> JsResult<Value> {
    let function = call.arg(scope, 0);
    if scope.kind(function) != ValueKind::Function {
        return Err(errors::invalid_arg_type(
            scope,
            "fn",
            &["function"],
            function,
        ));
    }
    let record = ModuleCallbacks::from_scope(scope)
        .ok_or_else(|| errors::invalid_state("the module_wrap binding is not registered"))?;
    let handle = scope.persist(function, 1)?;
    if let Some(previous) = slot(&record).replace(Some(handle)) {
        scope.persistent_delete(previous);
    }
    Ok(scope.undefined())
}

fn set_import_dynamically(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.import_dynamically)
}

fn set_initialize_import_meta(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.initialize_import_meta)
}

fn set_import_meta_resolve(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.import_meta_resolve)
}

fn throw_if_promise_rejected(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let promise = call.arg(scope, 0);
    if scope.promise_state(promise) == Some(PromiseState::Rejected) {
        if let Some(reason) = scope.promise_result(promise) {
            return Err(Thrown::Value(reason));
        }
    }
    Ok(scope.undefined())
}

fn create_required_module_facade(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Err(errors::method_not_implemented("createRequiredModuleFacade"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
