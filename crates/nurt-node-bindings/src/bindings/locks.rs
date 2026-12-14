// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/locks.rs
// Responsibility:   The internalBinding('locks') binding: the lock manager of the Web Locks API inside one process.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `locks` binding.
//!
//! `internal/locks` (the `navigator.locks` object) calls `request` and
//! `query`. The manager keeps, for every lock name, the held locks and the
//! queue of requests in the order of arrival:
//!
//! * an `exclusive` request is granted when no lock of the name is held;
//! * a `shared` request is granted when every held lock of the name is shared
//!   and no request waits before it;
//! * `ifAvailable` calls the callback with `null` when the lock cannot be
//!   granted at once;
//! * `steal` releases every held lock of the name, whose requests then reject
//!   with the error `LOCK_STOLEN`, and grants the lock at once.
//!
//! `request` returns a promise of the value of the callback; the lock is
//! released when that value (or the promise it is) settles. Worker threads do
//! not share locks with the main thread.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

/// The lock manager. It is the body of a function without parameters that
/// returns the exports of the binding.
pub const LOCKS_SOURCE: &str = r##"
'use strict';
const SHARED = 'shared';
const EXCLUSIVE = 'exclusive';
const STOLEN = 'LOCK_STOLEN';
const states = new Map();
const stateOf = (name) => {
  let state = states.get(name);
  if (state === undefined) {
    state = { held: [], pending: [] };
    states.set(name, state);
  }
  return state;
};
const grantable = (state, request, index) => {
  if (request.mode === EXCLUSIVE) return state.held.length === 0 && index === 0;
  if (state.held.some((lock) => lock.mode === EXCLUSIVE)) return false;
  for (let i = 0; i < index; i++) {
    if (state.pending[i].mode === EXCLUSIVE) return false;
  }
  return true;
};
const release = (name, lock) => {
  const state = states.get(name);
  if (state === undefined) return;
  const index = state.held.indexOf(lock);
  if (index !== -1) state.held.splice(index, 1);
  process(name);
};
const grant = (name, request) => {
  const state = stateOf(name);
  const lock = { name, mode: request.mode, clientId: request.clientId, stolen: false, reject: request.reject };
  state.held.push(lock);
  let result;
  try {
    result = request.callback({ name, mode: request.mode, clientId: request.clientId });
  } catch (error) {
    if (!lock.stolen) {
      release(name, lock);
      request.reject(error);
    }
    return;
  }
  Promise.resolve(result).then(
    (value) => {
      if (lock.stolen) return;
      release(name, lock);
      request.resolve(value);
    },
    (error) => {
      if (lock.stolen) return;
      release(name, lock);
      request.reject(error);
    },
  );
};
const process = (name) => {
  const state = states.get(name);
  if (state === undefined) return;
  while (state.pending.length > 0 && grantable(state, state.pending[0], 0)) {
    const request = state.pending.shift();
    grant(name, request);
    if (request.mode === EXCLUSIVE) break;
  }
  if (state.held.length === 0 && state.pending.length === 0) states.delete(name);
};
const request = (name, clientId, mode, steal, ifAvailable, callback) => {
  name = String(name);
  return new Promise((resolve, reject) => {
    const entry = { mode: mode === SHARED ? SHARED : EXCLUSIVE, clientId: String(clientId), callback, resolve, reject };
    const state = stateOf(name);
    if (steal === true) {
      for (const lock of state.held) {
        lock.stolen = true;
        lock.reject(new Error(STOLEN));
      }
      state.held.length = 0;
      grant(name, entry);
      return;
    }
    if (ifAvailable === true && !(state.pending.length === 0 && grantable(state, entry, 0))) {
      let result;
      try {
        result = callback(null);
      } catch (error) {
        reject(error);
        return;
      }
      Promise.resolve(result).then(resolve, reject);
      if (state.held.length === 0 && state.pending.length === 0) states.delete(name);
      return;
    }
    state.pending.push(entry);
    process(name);
  });
};
const query = async () => {
  const held = [];
  const pending = [];
  for (const [name, state] of states) {
    for (const lock of state.held) held.push({ name, mode: lock.mode, clientId: lock.clientId });
    for (const entry of state.pending) pending.push({ name, mode: entry.mode, clientId: entry.clientId });
  }
  return { held, pending };
};
return {
  request,
  query,
  LOCK_MODE_SHARED: SHARED,
  LOCK_MODE_EXCLUSIVE: EXCLUSIVE,
  LOCK_STOLEN_ERROR: STOLEN,
};
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(
        &[],
        LOCKS_SOURCE,
        &ScriptOptions::new("node:internal/nurt/locks").strict(),
    )?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[])?;
    for name in [
        "request",
        "query",
        "LOCK_MODE_SHARED",
        "LOCK_MODE_EXCLUSIVE",
        "LOCK_STOLEN_ERROR",
    ] {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
