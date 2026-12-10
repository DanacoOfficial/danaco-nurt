// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/symbols.rs
// Responsibility:   The internalBinding('symbols') binding: the per-isolate symbols.
// Dependencies:     nurt_js, crate::bindings::builtins, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `symbols` binding.
//!
//! The binding exposes the per-isolate symbols of `src/env_properties.h`
//! (`async_id_symbol`, `owner_symbol`, `messaging_transfer_symbol`, ...). The
//! table is the one that [`builtins`] creates for the per-context scripts, so
//! that a symbol read here is identical to the symbol that
//! `internal/per_context/*` received.

use nurt_js::{JsResult, KeyFilter, PropertyKey, Scope, Value};

use crate::bindings::builtins;
use crate::environment::Environment;

/// Copies every symbol of the per-isolate table onto the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let table = builtins::per_isolate_symbols(scope)?;
    let keys = scope.own_keys(table, KeyFilter::OWN_ALL)?;
    for key in keys {
        let handles = scope.handle_scope_open();
        let outcome = scope
            .get(table, PropertyKey::Value(key))
            .and_then(|symbol| scope.set(exports, PropertyKey::Value(key), symbol));
        scope.handle_scope_close(handles);
        outcome?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
