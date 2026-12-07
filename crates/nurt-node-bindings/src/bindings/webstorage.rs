// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/webstorage.rs
// Responsibility:   The internalBinding('webstorage') binding: the Storage class of localStorage and sessionStorage, kept in memory.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.8
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `webstorage` binding.
//!
//! `internal/webstorage` creates `localStorage` and `sessionStorage` with
//! `new Storage(kConstructorKey, location)`. The class implements the Web
//! Storage interface (`length`, `key`, `getItem`, `setItem`, `removeItem`,
//! `clear`) over a map in memory. The file named by `--localstorage-file` is
//! not read or written, so `localStorage` behaves as `sessionStorage`. A
//! direct `new Storage()` fails with `ERR_ILLEGAL_CONSTRUCTOR`.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

const WEBSTORAGE_SOURCE: &str = r##"
'use strict';
const kConstructorKey = Symbol('kConstructorKey');
const entries = new WeakMap();
const own = (storage) => {
  const map = entries.get(storage);
  if (map === undefined) {
    const error = new TypeError('Illegal invocation');
    error.code = 'ERR_INVALID_THIS';
    throw error;
  }
  return map;
};
class Storage {
  constructor(key) {
    if (key !== kConstructorKey) {
      const error = new TypeError('Illegal constructor');
      error.code = 'ERR_ILLEGAL_CONSTRUCTOR';
      throw error;
    }
    entries.set(this, new Map());
  }
  get length() {
    return own(this).size;
  }
  key(index) {
    if (arguments.length === 0) throw new TypeError('Failed to execute \'key\' on \'Storage\': 1 argument required');
    const keys = [...own(this).keys()];
    const position = Number(index) >>> 0;
    return position < keys.length ? keys[position] : null;
  }
  getItem(key) {
    if (arguments.length === 0) throw new TypeError('Failed to execute \'getItem\' on \'Storage\': 1 argument required');
    const map = own(this);
    const name = String(key);
    return map.has(name) ? map.get(name) : null;
  }
  setItem(key, value) {
    if (arguments.length < 2) throw new TypeError('Failed to execute \'setItem\' on \'Storage\': 2 arguments required');
    own(this).set(String(key), String(value));
  }
  removeItem(key) {
    if (arguments.length === 0) throw new TypeError('Failed to execute \'removeItem\' on \'Storage\': 1 argument required');
    own(this).delete(String(key));
  }
  clear() {
    own(this).clear();
  }
}
Object.defineProperty(Storage.prototype, Symbol.toStringTag, { value: 'Storage', configurable: true });
return { kConstructorKey, Storage };
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(&[], WEBSTORAGE_SOURCE, &ScriptOptions::new("node:internal/nurt/webstorage").strict())?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[])?;
    for name in ["kConstructorKey", "Storage"] {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
