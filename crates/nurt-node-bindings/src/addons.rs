// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/addons.rs
// Responsibility:   The registration point of the loader of native add-ons that process.dlopen calls.
// Dependencies:     std, nurt_js
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The loader of native add-ons.
//!
//! The Node-API layer depends on this crate, so the binding of
//! `process.dlopen` reaches it through a function that the host registers at
//! start-up with [`set_addon_loader`]. Without a registered loader,
//! `process.dlopen` fails with `ERR_DLOPEN_FAILED`.

use std::sync::OnceLock;

use nurt_js::{JsResult, Scope, Value};

/// Loads the add-on at `filename` into the module object `module`; `flags` are
/// the `dlopen` flags of the caller.
pub type AddonLoader =
    fn(scope: &mut dyn Scope, module: Value, filename: &str, flags: i32) -> JsResult<()>;

static LOADER: OnceLock<AddonLoader> = OnceLock::new();

/// Registers the loader; the first registration counts.
pub fn set_addon_loader(loader: AddonLoader) {
    let _ = LOADER.set(loader);
}

/// The registered loader.
pub fn addon_loader() -> Option<AddonLoader> {
    LOADER.get().copied()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
