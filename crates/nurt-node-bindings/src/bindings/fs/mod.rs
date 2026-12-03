// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/mod.rs
// Responsibility:   The internalBinding('fs') binding: functions, classes, stat arrays and constants of the file system layer of Node.
// Dependencies:     nurt_js, nurt_fs, nurt_contracts, crate::loop_api, crate::errors, crate::uv
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `fs` binding.
//!
//! `lib/fs.js` and `lib/internal/fs/*.js` of Node call the functions defined
//! here through `internalBinding('fs')`. The binding reproduces the interface
//! of `src/node_file.cc` of Node v26: the functions (`open`, `read`,
//! `writeBuffer`, `stat`, `mkdir`, `readdir`, `rename`, `copyFile`, `symlink`,
//! `chmod`, `utimes`, `cpSyncCheckPaths` and the others), the arrays
//! `statValues`, `bigintStatValues`, `statFsValues` and `bigintStatFsValues`,
//! the symbol `kUsePromises`, the classes `FSReqCallback`, `FileHandle`,
//! `ReadFileJob`, `WriteFileJob`, `CpDirJob` and `StatWatcher`, and the
//! number `kFsStatsFieldsNumber`.
//!
//! # Modes
//!
//! Every function that takes a request as its last argument runs in one of
//! three modes: inline (the argument is missing or `undefined`; failures are
//! thrown as errors with `errno`, `code`, `syscall`, `path` and `dest`), on
//! the thread pool with the result delivered to `req.oncomplete` on the thread
//! of the loop (the argument is an `FSReqCallback`), or as a promise (the
//! argument is `kUsePromises`).
//!
//! # Changes and the journal
//!
//! Operations that change files go through `nurt-fs` ([`plan`]). With
//! `NURT_NODE_JOURNAL=on` and a journal store installed by the host with
//! [`install_journal_store`], each call becomes one journal entry that
//! `nurt undo` reverts. The default is off: the same code runs on `nurt-fs`
//! without a journal. A journal that is missing or in trouble never refuses
//! an operation.
//!
//! # Platforms
//!
//! Unix descriptors are the descriptors of the operating system. Windows
//! descriptors are numbers of a table, and `fs.chmod` changes only the
//! read-only attribute, as in libuv. Long paths (`\\?\`) are accepted and the
//! standard library adds the prefix where Windows needs it. `symlink` honours
//! the `dir` and `junction` flags. `statfs` and the birth time are provided
//! on macOS.

pub mod codec;
pub mod constants;
pub mod cp;
pub mod errmap;
pub(crate) mod fdio;
pub mod ops;
pub mod plan;
pub(crate) mod request;
pub mod stat;

mod classes;
mod functions;
mod watch;

pub use errmap::{FsFailure, OpResult};
pub use plan::{
    JOURNAL_COMMAND, JOURNAL_VARIABLE, JournalState, Step, finish_all_open_writes,
    install_journal_store, journal_state, override_journal_request,
};

use std::cell::Cell;
use std::rc::Rc;

use nurt_js::{JsResult, Scope, ScopeExt, TypedArrayKind, Value};

use crate::bindings::fs::request::FsState;
use crate::environment::Environment;
use stat::{STAT_FIELDS, STATFS_FIELDS};

fn shared_array(
    scope: &mut dyn Scope,
    exports: Option<Value>,
    name: &str,
    kind: TypedArrayKind,
    length: usize,
) -> JsResult<nurt_js::Persistent> {
    let buffer = scope.new_array_buffer(length * 8)?;
    let array = scope.new_typed_array(kind, buffer, 0, length)?;
    if let Some(exports) = exports {
        scope.set_named(exports, name, array)?;
    }
    scope.persist(array, 1)
}

/// Creates the state that the functions of a binding share: the symbol
/// `kUsePromises` and the four stat arrays. With `exports` the symbol and the
/// arrays are defined on it, as the `fs` binding exports them.
pub(crate) fn make_state(
    scope: &mut dyn Scope,
    environment: &Environment,
    exports: Option<Value>,
) -> JsResult<Rc<FsState>> {
    let use_promises_symbol = scope.symbol(Some("fs_use_promises_symbol"))?;
    if let Some(exports) = exports {
        scope.set_named(exports, "kUsePromises", use_promises_symbol)?;
        scope.set_number(exports, "kFsStatsFieldsNumber", STAT_FIELDS as f64)?;
    }
    let use_promises = scope.persist(use_promises_symbol, 1)?;
    let stat_values = shared_array(
        scope,
        exports,
        "statValues",
        TypedArrayKind::Float64,
        STAT_FIELDS * 2,
    )?;
    let bigint_stat_values = shared_array(
        scope,
        exports,
        "bigintStatValues",
        TypedArrayKind::BigInt64,
        STAT_FIELDS * 2,
    )?;
    let statfs_values = shared_array(
        scope,
        exports,
        "statFsValues",
        TypedArrayKind::Float64,
        STATFS_FIELDS,
    )?;
    let bigint_statfs_values = shared_array(
        scope,
        exports,
        "bigintStatFsValues",
        TypedArrayKind::BigInt64,
        STATFS_FIELDS,
    )?;
    Ok(Rc::new(FsState {
        loop_core: environment.loop_core().clone(),
        use_promises,
        stat_values,
        bigint_stat_values,
        statfs_values,
        bigint_statfs_values,
        file_handle_class: Cell::new(None),
    }))
}

/// Fills the exports object of the `fs` binding.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let state = make_state(scope, environment, Some(exports))?;
    functions::register_functions(scope, &state, exports)?;
    classes::register_classes(scope, &state, exports)?;
    watch::register_stat_watcher(scope, &state, exports)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
