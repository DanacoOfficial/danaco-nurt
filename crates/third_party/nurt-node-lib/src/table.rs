// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-lib/src/table.rs
// Responsibility:   The table of built-in modules that build.rs generates and the lookups over it.
// Dependencies:     crate::kind, crate::policy
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The table of built-in modules and the lookups over it.
//!
//! `build.rs` writes `OUT_DIR/builtins.rs`: the pinned version, the bytecode
//! version of the engine and a static slice of [`Builtin`] sorted by id. The
//! functions of this module search the slice by binary search and apply the
//! exposure policy of `lib/internal/bootstrap/realm.js`.

use crate::kind::BuiltinKind;
use crate::policy;

/// Content of an embedded file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Payload {
    /// Bytecode of a script whose completion value is the function that wraps
    /// the file; the engine runs it with `eval_bytecode`.
    Bytecode(&'static [u8]),
    /// Text of the file; the loader wraps it with
    /// `Scope::compile_function` and the parameters of the kind.
    Source(&'static str),
}

/// One embedded file of `lib/`: a built-in module of Node.
#[derive(Clone, Copy, Debug)]
pub struct Builtin {
    pub(crate) id: &'static str,
    pub(crate) payload: Payload,
}

impl Builtin {
    /// Id of the module: the path below `lib/` without the extension, for
    /// example `"fs"` or `"internal/util/inspect"`.
    pub const fn id(&self) -> &'static str {
        self.id
    }

    /// Kind of the module; it decides the parameters of the wrapping function.
    pub fn kind(&self) -> BuiltinKind {
        BuiltinKind::from_id(self.id)
    }

    /// The embedded content.
    pub const fn payload(&self) -> Payload {
        self.payload
    }

    /// File name that stack traces show: `node:<id>`.
    pub fn file_name(&self) -> String {
        format!("node:{}", self.id)
    }

    /// `true` for an id that user code can require with the default options:
    /// a public module that no option gates. This is
    /// `BuiltinModule.canBeRequiredByUsers` before an option is on.
    pub fn can_be_required_by_users(&self) -> bool {
        is_public_by_default(self.id)
    }
}

include!(concat!(env!("OUT_DIR"), "/builtins.rs"));

/// Version of Node.js whose `lib/` the crate embeds, without the `v` prefix,
/// for example `"26.14.0"`; the content of the file `NODE_VERSION`.
pub const fn node_version() -> &'static str {
    NODE_VERSION
}

/// Version of Node.js with the `v` prefix, the value of `process.version`.
pub fn version_tag() -> String {
    format!("v{NODE_VERSION}")
}

/// `true` when the crate embeds bytecode, `false` when it embeds the text of
/// the files (the feature `source`).
pub const fn has_bytecode() -> bool {
    BYTECODE_VERSION.is_some()
}

/// Bytecode version of the engine that compiled the embedded bytecode; `None`
/// with the feature `source`. The host compares it with
/// `EngineInfo::bytecode_version` of its runtime before it runs any bytecode.
pub const fn bytecode_version() -> Option<u32> {
    BYTECODE_VERSION
}

/// Every embedded module, sorted by id.
pub fn builtins() -> &'static [Builtin] {
    ENTRIES
}

/// The ids of every embedded module, sorted.
pub fn builtin_ids() -> impl Iterator<Item = &'static str> {
    ENTRIES.iter().map(Builtin::id)
}

/// Number of embedded modules.
pub fn builtin_count() -> usize {
    ENTRIES.len()
}

/// The module with the given id; `None` when the library holds no such file.
pub fn find(id: &str) -> Option<&'static Builtin> {
    ENTRIES
        .binary_search_by(|entry| entry.id.as_bytes().cmp(id.as_bytes()))
        .ok()
        .and_then(|index| ENTRIES.get(index))
}

/// `true` when the library holds a module with the id.
pub fn exists(id: &str) -> bool {
    find(id).is_some()
}

fn is_public_by_default(id: &str) -> bool {
    if id.starts_with("internal/") || find(id).is_none() {
        return false;
    }
    match policy::policy(id) {
        Some(entry) => entry.option.is_none(),
        None => true,
    }
}

/// `true` for an id that user code can require with the prefix `node:`
/// (`BuiltinModule.canBeRequiredByUsers` with the default options).
pub fn can_be_required_by_users(id: &str) -> bool {
    is_public_by_default(id)
}

/// `true` for an id that user code can require without the prefix
/// (`BuiltinModule.canBeRequiredWithoutScheme` with the default options).
pub fn can_be_required_without_scheme(id: &str) -> bool {
    is_public_by_default(id) && !policy::policy(id).is_some_and(|entry| entry.scheme_only)
}

/// The id that a `require` or `import` specifier names, or `None` when it is
/// not a built-in module (`BuiltinModule.normalizeRequirableId`).
pub fn normalize_requirable_id(specifier: &str) -> Option<&str> {
    if let Some(id) = specifier.strip_prefix("node:") {
        can_be_required_by_users(id).then_some(id)
    } else if can_be_required_without_scheme(specifier) {
        Some(specifier)
    } else {
        None
    }
}

/// `true` for a specifier that names a built-in module, with or without the
/// prefix (`BuiltinModule.isBuiltin`).
pub fn is_builtin(specifier: &str) -> bool {
    normalize_requirable_id(specifier).is_some()
}

/// Ids that user code can reach only with the prefix `node:`, and that exist
/// in the library and are not gated by an option.
pub fn scheme_only_ids() -> Vec<&'static str> {
    ENTRIES
        .iter()
        .filter(|entry| {
            is_public_by_default(entry.id)
                && policy::policy(entry.id).is_some_and(|item| item.scheme_only)
        })
        .map(Builtin::id)
        .collect()
}

/// The list that `require('module').builtinModules` returns with the default
/// options: the public ids that need no prefix, sorted, followed by the
/// scheme-only ids with the prefix `node:`, sorted
/// (`BuiltinModule.getAllBuiltinModuleIds`).
pub fn builtin_modules() -> Vec<String> {
    let mut list: Vec<String> = ENTRIES
        .iter()
        .filter(|entry| can_be_required_without_scheme(entry.id))
        .map(|entry| entry.id.to_owned())
        .collect();
    list.extend(scheme_only_ids().into_iter().map(|id| format!("node:{id}")));
    list
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
