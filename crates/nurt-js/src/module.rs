// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js/src/module.rs
// Responsibility:   Host interface of ES modules, import attributes and synthetic modules.
// Dependencies:     std, crate::scope, crate::value, crate::error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Host interface of ES modules.
//!
//! The engine parses and links modules; the host decides what a specifier
//! means and where the text comes from. Both calls are synchronous, as the
//! engines require. The Node layer implements [`ModuleHost`] on top of its
//! resolver and loaders and installs it with
//! [`Runtime::set_module_host`](crate::Runtime::set_module_host).

use crate::error::{ErrorSpec, JsResult};
use crate::scope::Scope;
use crate::value::Value;

/// Import attributes of one import: the pairs of the `with { ... }` clause,
/// for example `type` = `json`. The pairs keep the order of the source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportAttributes {
    /// Key and value pairs.
    pub entries: Vec<(String, String)>,
}

impl ImportAttributes {
    /// Value of the attribute `key`, if present.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// `true` when the import has no attributes.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Module whose exports come from the host and not from source text, such as a
/// built-in module or a CommonJS module imported from ESM.
///
/// The module exports every name of `export_names` as a live binding and the
/// name `default`. At evaluation the engine reads each name from the
/// `exports` object; `default` is the `exports` object itself unless
/// `default_value` is set. After the values change, the host calls
/// [`Scope::sync_synthetic_exports`](crate::Scope::sync_synthetic_exports),
/// the operation behind `module.syncBuiltinESMExports()`.
#[derive(Clone, Debug)]
pub struct SyntheticModule {
    /// Names of the named exports, in export order. The name `default` is not
    /// listed.
    pub export_names: Vec<String>,
    /// Object whose properties supply the values of the named exports.
    pub exports: Value,
    /// Value of the `default` export; `None` uses `exports`.
    pub default_value: Option<Value>,
}

/// Content of a module returned by [`ModuleHost::load`].
#[derive(Clone, Debug)]
pub enum ModuleSource {
    /// Source text of an ES module.
    Text(String),
    /// Bytecode produced by
    /// [`Scope::compile_bytecode`](crate::Scope::compile_bytecode) with
    /// [`CodeKind::Module`](crate::CodeKind::Module).
    Bytecode(Vec<u8>),
    /// A module with host-supplied exports.
    Synthetic(SyntheticModule),
}

/// Host of the module system of a runtime.
///
/// The methods run on the thread of the runtime, possibly while a script
/// runs, and receive the scope of the call. `base` and `url` are the names that
/// the host itself returned from [`resolve`](ModuleHost::resolve) or passed to
/// the compile functions as file names; the engine treats them as opaque
/// strings (Node uses `file:` URLs and `node:` names).
pub trait ModuleHost {
    /// Maps the specifier of an `import` to the canonical name of the module.
    /// `referrer` is the name of the importing module or script. Two specifiers
    /// that map to the same module return the same name, because the engine
    /// caches by name.
    fn resolve(
        &self,
        scope: &mut dyn Scope,
        specifier: &str,
        referrer: &str,
        attributes: &ImportAttributes,
    ) -> Result<String, ErrorSpec>;

    /// Returns the content of the module with the canonical name `url`. It runs
    /// once per name and runtime.
    fn load(
        &self,
        scope: &mut dyn Scope,
        url: &str,
        attributes: &ImportAttributes,
    ) -> Result<ModuleSource, ErrorSpec>;

    /// Fills the `import.meta` object of the module `url` when the engine
    /// creates it. Node sets `url`, `dirname`, `filename` and `resolve`.
    fn init_meta(&self, scope: &mut dyn Scope, url: &str, meta: Value) -> JsResult<()>;
}

/// Event of the rejection tracking of promises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RejectionEvent {
    /// The rejected promise.
    pub promise: Value,
    /// The reason of the rejection.
    pub reason: Value,
    /// `false` when the promise was rejected with no handler attached
    /// (`unhandledRejection`); `true` when a handler was attached later to a
    /// promise that was reported before (`rejectionHandled`).
    pub handled: bool,
}

/// Kind of a promise lifecycle event for [`PromiseHook`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PromiseEvent {
    /// A promise was created; the parent promise, if any, is the one whose
    /// `then` created it.
    Init,
    /// The promise was resolved or rejected.
    Resolve,
    /// A reaction job of the promise is about to run.
    Before,
    /// A reaction job of the promise finished.
    After,
}

/// Callback for the rejection tracking of promises.
pub type RejectionHook = Box<dyn FnMut(&mut dyn Scope, &RejectionEvent)>;

/// Callback for the lifecycle events of promises: the event, the promise and
/// the parent promise. The hook must not run script code that creates promises.
pub type PromiseHook = Box<dyn FnMut(&mut dyn Scope, PromiseEvent, Value, Option<Value>)>;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
