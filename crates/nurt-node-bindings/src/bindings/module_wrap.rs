// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/module_wrap.rs
// Responsibility:   The internalBinding('module_wrap') binding: module status and phase constants, the loader callbacks, the module registry and the ModuleWrap class on the module host of the engine.
// Dependencies:     nurt_js, crate::environment, crate::errors, crate::esm_scan
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `module_wrap` binding.
//!
//! `lib/internal/modules/esm/*` loads ES modules through the class `ModuleWrap`
//! of `src/module_wrap.cc`. The engine of this runtime links modules itself
//! through the host interface [`ModuleHost`](nurt_js::ModuleHost); it does not
//! expose the declare, link and evaluate steps one by one. `ModuleWrap` here is
//! therefore a record in the [`ModuleRegistry`] of the runtime:
//!
//! * a **source text** module (`new ModuleWrap(url, context, source, lineOffset,
//!   columnOffset, idSymbol)`): the constructor checks the syntax, `getModuleRequests()`
//!   lists the static requests that [`esm_scan`] finds,
//!   `link(modules)` records which URL answers each request, and `evaluate()`
//!   runs the source with the engine. While the engine links the module, its
//!   module host asks the registry for the URL of every request
//!   ([`WrapRecord::link_for`]) and for the text of every registered module
//!   ([`WrapRecord::source_text`]);
//! * a **synthetic** module (`new ModuleWrap(url, context, exportNames, steps)`):
//!   `setExport(name, value)` fills an exports object, and the module host
//!   returns it as a [`SyntheticModule`]. The evaluation steps run once, at the
//!   first of `evaluate()`, `evaluateSync()` or the load by the engine.
//!
//! The constants, `setImportModuleDynamicallyCallback(fn)`,
//! `setInitializeImportMetaObjectCallback(fn)` and
//! `setImportMetaResolveInitializer(fn)` store their functions in
//! [`ModuleCallbacks`], where the host reads them for `import()` and
//! `import.meta`. `createRequiredModuleFacade(wrap)` evaluates the facade module
//! of `require(esm)` and returns its namespace.
//!
//! Limits: the status `kInstantiating` is not observable (linking is one step of
//! the engine), the evaluation of a synthetic dependency runs when the engine
//! loads it, which is before the evaluation of its importer, and `timeout` and
//! `breakOnSigint` of `evaluate` are ignored.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, CodeKind, JsResult, MemberSpec, Persistent, PromiseState, PropertyKey,
    Scope, ScopeExt, ScriptOptions, SyntheticModule, Thrown, Value, ValueKind, native_fn,
};

use crate::environment::Environment;
use crate::errors;
use crate::esm_scan::{self, ModuleRequest};

/// Key of the host data that holds the [`ModuleCallbacks`] of a runtime.
pub const CALLBACKS_HOST_KEY: &str = "nurt.node.module_callbacks";

/// Key of the host data that holds the [`ModuleRegistry`] of a runtime.
pub const REGISTRY_HOST_KEY: &str = "nurt.node.module_registry";

/// Status `kUninstantiated`.
pub const STATUS_UNINSTANTIATED: i32 = 0;
/// Status `kInstantiated`.
pub const STATUS_INSTANTIATED: i32 = 2;
/// Status `kEvaluating`.
pub const STATUS_EVALUATING: i32 = 3;
/// Status `kEvaluated`.
pub const STATUS_EVALUATED: i32 = 4;
/// Status `kErrored`.
pub const STATUS_ERRORED: i32 = 5;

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

enum WrapSource {
    Text(String),
    Synthetic {
        names: Vec<String>,
        steps: Persistent,
        exports: Persistent,
    },
}

/// The record behind one `ModuleWrap` object.
pub struct WrapRecord {
    url: String,
    source: WrapSource,
    requests: Vec<ModuleRequest>,
    top_level_await: bool,
    status: Cell<i32>,
    object: Cell<Option<Persistent>>,
    host_defined: Cell<Option<Persistent>>,
    evaluation: Cell<Option<Persistent>>,
    links: RefCell<Vec<(String, String)>>,
    steps_done: Cell<bool>,
}

impl WrapRecord {
    /// The URL that names the module.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The source text of a source text module; `None` for a synthetic one.
    pub fn source_text(&self) -> Option<&str> {
        match &self.source {
            WrapSource::Text(text) => Some(text.as_str()),
            WrapSource::Synthetic { .. } => None,
        }
    }

    /// The URL that `link` assigned to the request `specifier`.
    pub fn link_for(&self, specifier: &str) -> Option<String> {
        self.links
            .borrow()
            .iter()
            .find(|(name, _)| name == specifier)
            .map(|(_, url)| url.clone())
    }

    /// The `ModuleWrap` object of the record.
    pub fn object(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.object
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The symbol that the constructor received as the host-defined option, the
    /// first argument of the callbacks of [`ModuleCallbacks`].
    pub fn host_defined(&self, scope: &mut dyn Scope) -> Option<Value> {
        self.host_defined
            .get()
            .and_then(|handle| scope.persistent_get(handle))
    }

    /// The content of a synthetic module for the module host of the engine. It
    /// runs the evaluation steps once. `Ok(None)` for a source text module.
    pub fn synthetic(&self, scope: &mut dyn Scope) -> JsResult<Option<SyntheticModule>> {
        let WrapSource::Synthetic { names, exports, .. } = &self.source else {
            return Ok(None);
        };
        self.run_steps(scope)?;
        let exports = scope
            .persistent_get(*exports)
            .ok_or_else(|| errors::invalid_state("the exports of a module were released"))?;
        let default_value = if scope.has_own(exports, PropertyKey::Name("default"))? {
            Some(scope.get_named(exports, "default")?)
        } else {
            None
        };
        Ok(Some(SyntheticModule {
            export_names: names
                .iter()
                .filter(|name| name.as_str() != "default")
                .cloned()
                .collect(),
            exports,
            default_value,
        }))
    }

    /// Runs the steps of the wrapped module.
    fn run_steps(&self, scope: &mut dyn Scope) -> JsResult<()> {
        let WrapSource::Synthetic { steps, .. } = &self.source else {
            return Ok(());
        };
        if self.steps_done.replace(true) {
            return Ok(());
        }
        let function = scope
            .persistent_get(*steps)
            .ok_or_else(|| errors::invalid_state("the evaluation steps were released"))?;
        let receiver = self
            .object(scope)
            .ok_or_else(|| errors::invalid_state("the ModuleWrap object was released"))?;
        scope.call(function, receiver, &[])?;
        Ok(())
    }
}

/// The `ModuleWrap` records of a runtime, by URL.
#[derive(Default)]
pub struct ModuleRegistry {
    records: RefCell<HashMap<String, Rc<WrapRecord>>>,
}

impl ModuleRegistry {
    /// The registry of the runtime of `scope`; `None` before the binding is
    /// registered.
    pub fn from_scope(scope: &mut dyn Scope) -> Option<Rc<ModuleRegistry>> {
        scope.host_data_as::<ModuleRegistry>(REGISTRY_HOST_KEY)
    }

    /// The record of the module `url`.
    pub fn get(&self, url: &str) -> Option<Rc<WrapRecord>> {
        self.records.borrow().get(url).cloned()
    }

    /// Inserts the record into the registry.
    fn insert(&self, record: Rc<WrapRecord>) {
        self.records.borrow_mut().insert(record.url.clone(), record);
    }

    /// Reports whether the graph of the module is asynchronous.
    fn graph_is_async(&self, record: &WrapRecord, seen: &mut HashSet<String>) -> bool {
        if !seen.insert(record.url.clone()) {
            return false;
        }
        if record.top_level_await {
            return true;
        }
        let targets: Vec<String> = record
            .links
            .borrow()
            .iter()
            .map(|(_, url)| url.clone())
            .collect();
        targets.iter().any(|url| {
            self.get(url)
                .is_some_and(|child| self.graph_is_async(&child, seen))
        })
    }
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.store_host_data(CALLBACKS_HOST_KEY, ModuleCallbacks::default());
    scope.store_host_data(REGISTRY_HOST_KEY, ModuleRegistry::default());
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
    let class = scope.new_class(
        ClassSpec::new("ModuleWrap", 6, native_fn(construct))
            .with_member(MemberSpec::method(
                "getModuleRequests",
                native_fn(get_requests),
            ))
            .with_member(MemberSpec::method("link", native_fn(link)))
            .with_member(MemberSpec::method("instantiate", native_fn(instantiate)))
            .with_member(MemberSpec::method(
                "instantiateSync",
                native_fn(instantiate),
            ))
            .with_member(MemberSpec::method("evaluate", native_fn(evaluate)))
            .with_member(MemberSpec::method("evaluateSync", native_fn(evaluate_sync)))
            .with_member(MemberSpec::method("getNamespace", native_fn(get_namespace)))
            .with_member(MemberSpec::method(
                "getNamespaceSync",
                native_fn(get_namespace),
            ))
            .with_member(MemberSpec::method("getStatus", native_fn(get_status)))
            .with_member(MemberSpec::method("getError", native_fn(get_error)))
            .with_member(MemberSpec::method(
                "isGraphAsync",
                native_fn(is_graph_async),
            ))
            .with_member(MemberSpec::method("setExport", native_fn(set_export))),
    )?;
    scope.set_named(exports, "ModuleWrap", class)
}

/// Stores the callback in the slot.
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

/// Sets the callback of the dynamic import.
fn set_import_dynamically(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.import_dynamically)
}

/// Sets the callback that initializes import.meta.
fn set_initialize_import_meta(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.initialize_import_meta)
}

/// Sets the callback that resolves import.meta.resolve.
fn set_import_meta_resolve(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    store(scope, call, |record| &record.import_meta_resolve)
}

/// Throws when the promise was rejected.
fn throw_if_promise_rejected(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let promise = call.arg(scope, 0);
    if scope.promise_state(promise) == Some(PromiseState::Rejected)
        && let Some(reason) = scope.promise_result(promise) {
            return Err(Thrown::Value(reason));
        }
    Ok(scope.undefined())
}

/// Returns the registry of modules of the scope.
fn registry(scope: &mut dyn Scope) -> JsResult<Rc<ModuleRegistry>> {
    ModuleRegistry::from_scope(scope)
        .ok_or_else(|| errors::invalid_state("the module_wrap binding is not registered"))
}

/// Returns the record of the wrapped module.
fn record_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<WrapRecord>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<WrapRecord>().ok())
        .ok_or_else(|| errors::invalid_this("ModuleWrap"))
}

/// Returns the value of the thrown error.
fn thrown_value(scope: &mut dyn Scope, thrown: Thrown) -> JsResult<Value> {
    match thrown {
        Thrown::Value(value) => Ok(value),
        Thrown::Error(spec) => scope.new_error(&spec),
        Thrown::Terminated(kind) => Err(Thrown::Terminated(kind)),
    }
}

/// Returns the string argument at the index.
fn string_argument(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    name: &str,
) -> JsResult<String> {
    let value = call.arg(scope, index);
    scope
        .as_string(value)
        .ok_or_else(|| errors::invalid_arg_type(scope, name, &["string"], value))
}

/// Constructs a module wrap.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    if !call.is_construct_call() {
        return Err(Thrown::type_error_with_code(
            "ERR_CONSTRUCT_CALL_REQUIRED",
            "Class constructor ModuleWrap cannot be invoked without 'new'",
        ));
    }
    let registry = registry(scope)?;
    let url = string_argument(scope, call, 0, "url")?;
    let third = call.arg(scope, 2);
    let (source, requests, top_level_await) = if scope.is_array(third) {
        let length = scope.array_length(third)?;
        let mut names = Vec::with_capacity(length as usize);
        for index in 0..length {
            let item = scope.get(third, PropertyKey::Index(index))?;
            let name = scope.as_string(item).ok_or_else(|| {
                errors::invalid_arg_type(scope, "exportNames", &["Array of strings"], third)
            })?;
            names.push(name);
        }
        let steps = call.arg(scope, 3);
        if scope.kind(steps) != ValueKind::Function {
            return Err(errors::invalid_arg_type(
                scope,
                "evaluationStepsCallback",
                &["function"],
                steps,
            ));
        }
        let exports = scope.new_object()?;
        (
            WrapSource::Synthetic {
                names,
                steps: scope.persist(steps, 1)?,
                exports: scope.persist(exports, 1)?,
            },
            Vec::new(),
            false,
        )
    } else if let Some(text) = scope.as_string(third) {
        scope.check_syntax(&text, CodeKind::Module, &ScriptOptions::new(url.clone()))?;
        let scanned = esm_scan::scan(&text);
        (
            WrapSource::Text(text),
            scanned.requests,
            scanned.top_level_await,
        )
    } else {
        return Err(errors::invalid_arg_type(
            scope,
            "source",
            &["string", "Array"],
            third,
        ));
    };
    let record = Rc::new(WrapRecord {
        url: url.clone(),
        source,
        requests,
        top_level_await,
        status: Cell::new(STATUS_UNINSTANTIATED),
        object: Cell::new(None),
        host_defined: Cell::new(None),
        evaluation: Cell::new(None),
        links: RefCell::new(Vec::new()),
        steps_done: Cell::new(false),
    });
    let defined = call.arg(scope, 5);
    if scope.kind(defined) == ValueKind::Symbol {
        record.host_defined.set(Some(scope.persist(defined, 1)?));
    }
    record.object.set(Some(scope.persist(call.this, 1)?));
    scope.wrap(call.this, record.clone())?;
    scope.set_string(call.this, "url", &url)?;
    scope.set_bool(call.this, "hasTopLevelAwait", top_level_await)?;
    let undefined = scope.undefined();
    scope.set_named(call.this, "sourceMapURL", undefined)?;
    scope.set_named(call.this, "sourceURL", undefined)?;
    registry.insert(record);
    Ok(call.this)
}

/// Returns the requests of the module.
fn get_requests(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    let mut items = Vec::with_capacity(record.requests.len());
    for request in &record.requests {
        let item = scope.new_object()?;
        scope.set_string(item, "specifier", &request.specifier)?;
        let attributes = scope.new_object_with_prototype(None)?;
        for (key, value) in &request.attributes {
            scope.set_string(attributes, key, value)?;
        }
        scope.set_named(item, "attributes", attributes)?;
        scope.set_number(item, "phase", 2.0)?;
        items.push(item);
    }
    scope.new_array_from(&items)
}

/// Links the module to its dependencies.
fn link(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    let first = call.arg(scope, 0);
    let second = call.arg(scope, 1);
    let list = if scope.is_array(second) {
        second
    } else {
        first
    };
    if !scope.is_array(list) {
        return Err(errors::invalid_arg_type(scope, "modules", &["Array"], list));
    }
    let length = scope.array_length(list)? as usize;
    if length != record.requests.len() {
        return Err(Thrown::error_with_code(
            "ERR_VM_MODULE_LINK_FAILURE",
            format!(
                "linking error, expected {} modules but received {length}",
                record.requests.len()
            ),
        ));
    }
    let mut links = Vec::with_capacity(length);
    for (index, request) in record.requests.iter().enumerate() {
        let item = scope.get(list, PropertyKey::Index(num_traits::AsPrimitive::<u32>::as_(index)))?;
        let target = record_of(scope, item)?;
        links.push((request.specifier.clone(), target.url.clone()));
    }
    *record.links.borrow_mut() = links;
    Ok(scope.undefined())
}

/// Instantiates the module.
fn instantiate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    if record.status.get() < STATUS_INSTANTIATED {
        record.status.set(STATUS_INSTANTIATED);
    }
    Ok(scope.undefined())
}

/// Starts the evaluation of the module.
fn start_evaluation(scope: &mut dyn Scope, record: &Rc<WrapRecord>) -> JsResult<Value> {
    if let Some(promise) = record
        .evaluation
        .get()
        .and_then(|handle| scope.persistent_get(handle))
    {
        return Ok(promise);
    }
    record.status.set(STATUS_EVALUATING);
    let outcome = match &record.source {
        WrapSource::Text(text) => scope.eval_module(text, &record.url),
        WrapSource::Synthetic { .. } => match record.run_steps(scope) {
            Ok(()) => {
                let undefined = scope.undefined();
                scope.promise_resolve(undefined)
            }
            Err(thrown) => Err(thrown),
        },
    };
    let promise = match outcome {
        Ok(promise) => promise,
        Err(thrown) => {
            let reason = thrown_value(scope, thrown)?;
            scope.promise_reject(reason)?
        }
    };
    record.evaluation.set(Some(scope.persist(promise, 1)?));
    Ok(promise)
}

/// Evaluates the module.
fn evaluate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    start_evaluation(scope, &record)
}

/// Returns the namespace of the module.
fn namespace_of(scope: &mut dyn Scope, record: &WrapRecord) -> JsResult<Value> {
    if let Some(namespace) = scope.module_namespace(&record.url)? {
        return Ok(namespace);
    }
    if let WrapSource::Synthetic { exports, .. } = &record.source
        && let Some(value) = scope.persistent_get(*exports) {
            return Ok(value);
        }
    Err(Thrown::error_with_code(
        "ERR_MODULE_NOT_INSTANTIATED",
        format!("the module '{}' is not instantiated", record.url),
    ))
}

/// Builds the error of a required module that is asynchronous.
fn require_async_failure() -> Thrown {
    Thrown::error_with_code(
        "ERR_REQUIRE_ASYNC_MODULE",
        "require() cannot be used on an ESM graph with top-level await. Use import() instead. \
         To see where the top-level await comes from, use --experimental-print-required-tla.",
    )
}

/// Returns the namespace of the module that has settled.
fn settled_namespace(scope: &mut dyn Scope, record: &Rc<WrapRecord>) -> JsResult<Value> {
    let promise = start_evaluation(scope, record)?;
    match scope.promise_state(promise) {
        Some(PromiseState::Fulfilled) => namespace_of(scope, record),
        Some(PromiseState::Rejected) => {
            scope.promise_mark_handled(promise)?;
            let reason = scope
                .promise_result(promise)
                .unwrap_or_else(|| scope.undefined());
            Err(Thrown::Value(reason))
        }
        _ => Err(require_async_failure()),
    }
}

/// Evaluates the module synchronously.
fn evaluate_sync(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    settled_namespace(scope, &record)
}

/// Returns the namespace of the module of the call.
fn get_namespace(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    namespace_of(scope, &record)
}

/// Returns the status number of the module.
fn current_status(scope: &mut dyn Scope, record: &WrapRecord) -> i32 {
    let Some(promise) = record
        .evaluation
        .get()
        .and_then(|handle| scope.persistent_get(handle))
    else {
        return record.status.get();
    };
    match scope.promise_state(promise) {
        Some(PromiseState::Fulfilled) => STATUS_EVALUATED,
        Some(PromiseState::Rejected) => STATUS_ERRORED,
        _ => STATUS_EVALUATING,
    }
}

/// Returns the status of the module of the call.
fn get_status(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    let status = current_status(scope, &record);
    Ok(scope.number(f64::from(status)))
}

/// Returns the error of the module.
fn get_error(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    let promise = record
        .evaluation
        .get()
        .and_then(|handle| scope.persistent_get(handle));
    if let Some(promise) = promise
        && scope.promise_state(promise) == Some(PromiseState::Rejected) {
            scope.promise_mark_handled(promise)?;
            if let Some(reason) = scope.promise_result(promise) {
                return Ok(reason);
            }
        }
    Ok(scope.undefined())
}

/// Reports whether the graph of the module is asynchronous.
fn is_graph_async(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    let registry = registry(scope)?;
    let mut seen = HashSet::new();
    let answer = registry.graph_is_async(&record, &mut seen);
    Ok(scope.boolean(answer))
}

/// Sets an export of the synthetic module.
fn set_export(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let record = record_of(scope, call.this)?;
    let WrapSource::Synthetic { exports, .. } = &record.source else {
        return Err(errors::invalid_this("a synthetic ModuleWrap"));
    };
    let name = string_argument(scope, call, 0, "name")?;
    let value = call.arg(scope, 1);
    let target = scope
        .persistent_get(*exports)
        .ok_or_else(|| errors::invalid_state("the exports of a module were released"))?;
    scope.set(target, PropertyKey::Name(&name), value)?;
    if record.steps_done.get() && scope.module_namespace(&record.url)?.is_some() {
        scope.sync_synthetic_exports(&record.url)?;
    }
    Ok(scope.undefined())
}

/// Creates the facade of a required module.
fn create_required_module_facade(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let wrapped = call.arg(scope, 0);
    let record = record_of(scope, wrapped)?;
    required_facade(scope, &record.url)
}

/// Evaluates the facade module of `require(esm)` for the loaded module `url`
/// and returns its namespace: every export of the module, `default` when the
/// module has one, and `__esModule` set to `true`. A module that suspends on
/// top-level await fails with `ERR_REQUIRE_ASYNC_MODULE`.
pub fn required_facade(scope: &mut dyn Scope, url: &str) -> JsResult<Value> {
    let has_default = match scope.module_namespace(url)? {
        Some(namespace) => scope.has_own(namespace, PropertyKey::Name("default"))?,
        None => false,
    };
    let text = scope.string(url)?;
    let quoted = scope.json_stringify(text)?.unwrap_or_default();
    let mut source = format!("export * from {quoted};\n");
    if has_default {
        source.push_str(&format!("export {{ default }} from {quoted};\n"));
    }
    source.push_str("export const __esModule = true;\n");
    let facade_url = format!("{url}#nurt-required-facade");
    let promise = scope.eval_module(&source, &facade_url)?;
    match scope.promise_state(promise) {
        Some(PromiseState::Fulfilled) => scope
            .module_namespace(&facade_url)?
            .ok_or_else(|| errors::invalid_state("the namespace of the facade is missing")),
        Some(PromiseState::Rejected) => {
            scope.promise_mark_handled(promise)?;
            let reason = scope
                .promise_result(promise)
                .unwrap_or_else(|| scope.undefined());
            Err(Thrown::Value(reason))
        }
        _ => Err(require_async_failure()),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
