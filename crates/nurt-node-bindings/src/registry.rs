// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/registry.rs
// Responsibility:   Registry of internal bindings and the internalBinding lookup.
// Dependencies:     nurt_js, crate::bindings, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Registry of internal bindings.
//!
//! A binding is a module of this crate with a function `register` of the
//! type [`RegisterFn`]. The list of bindings is the invocation of the macro
//! `declare_bindings!` in `src/bindings.rs`: one line per binding. The
//! function [`internal_binding`] is the native side of Node's
//! `internalBinding(name)`: it creates the exports object of a binding on the
//! first request, fills it by calling `register`, and returns the same object
//! on every later request of the same runtime.

use nurt_js::{JsResult, Scope, Value};

use crate::bindings;
use crate::environment::Environment;
use crate::errors;

/// Signature of the function that fills the exports object of a binding.
///
/// `exports` is a new ordinary object. The function defines the functions,
/// constants and classes of the binding on it. It runs once per runtime.
pub type RegisterFn = fn(&mut dyn Scope, &Environment, Value) -> JsResult<()>;

/// Entry of the list of bindings.
#[derive(Clone, Copy, Debug)]
pub struct BindingDef {
    /// Name that `internalBinding` takes, for example `"fs"`.
    pub name: &'static str,
    /// Function that fills the exports object.
    pub register: RegisterFn,
}

/// Entry of the binding with the given name.
pub fn find_binding(name: &str) -> Option<&'static BindingDef> {
    bindings::ALL
        .iter()
        .find(|definition| definition.name == name)
}

/// Names of every registered binding, in the order of the list.
pub fn binding_names() -> Vec<&'static str> {
    bindings::ALL
        .iter()
        .map(|definition| definition.name)
        .collect()
}

/// Exports object of the binding `name` for the runtime of `scope`.
///
/// The first call creates the object, runs `register` and keeps the object
/// alive for the life of the runtime; later calls return the same object. An
/// unknown name fails with `Error [ERR_INVALID_MODULE]: No such binding`.
pub fn internal_binding(
    scope: &mut dyn Scope,
    environment: &Environment,
    name: &str,
) -> JsResult<Value> {
    let Some(definition) = find_binding(name) else {
        return Err(errors::no_such_binding(name));
    };
    if let Some(cached) = environment.cached_binding(definition.name)
        && let Some(exports) = scope.persistent_get(cached)
    {
        return Ok(exports);
    }
    let exports = scope.new_object()?;
    (definition.register)(scope, environment, exports)?;
    bindings::permission_guard::guard(scope, environment, definition.name, exports)?;
    let kept = scope.persist(exports, 1)?;
    environment.cache_binding(definition.name, kept);
    Ok(exports)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
