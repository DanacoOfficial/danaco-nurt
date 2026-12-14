// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-napi/src/lib.rs
// Responsibility:   The Node-API layer: the exported napi_* functions and the loader of native add-ons.
// Dependencies:     nurt_js, nurt_node_bindings, libloading
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Node-API layer of Danaco Nurt.
//!
//! The crate exports the functions `napi_*` and `node_api_*` of the stable
//! Node-API surface up to version 10, and `uv_default_loop`, under their C
//! names. The executable `nurt` exports them dynamically, so that an add-on
//! opened with `dlopen` resolves them from the running program.
//!
//! [`install`] makes `process.dlopen` load add-ons through [`load_addon`].
//! The functions run on the engine adapter of `nurt-js`: a `napi_value` is a
//! value handle of the calling frame, a `napi_ref` is a persistent handle, and
//! a handle scope is a handle scope of the engine.

#![allow(
    unsafe_code,
    reason = "the crate implements a C ABI: exported functions, raw pointers from add-ons and dynamic loading"
)]
#![allow(
    unreachable_pub,
    reason = "the exported functions are reached by add-ons through their C names, not through Rust paths"
)]

mod async_api;
mod buffers;
mod env;
mod loader;
mod objects;
mod types;
mod values;

pub use env::Env;
pub use loader::load_addon;

/// Registers the loader of add-ons with the Node bindings, so that
/// `process.dlopen` and `require` of a `.node` file load add-ons.
pub fn install() {
    nurt_node_bindings::addons::set_addon_loader(load_addon);
}

/// Glob patterns of the symbols that the executable exports for add-ons.
pub const EXPORTED_SYMBOL_PATTERNS: [&str; 3] = ["napi_*", "node_api_*", "uv_*"];

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
