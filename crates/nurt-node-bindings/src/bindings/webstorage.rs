// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/webstorage.rs
// Responsibility:   The internalBinding('webstorage') binding: the Storage class of localStorage and sessionStorage on SQLite, as in Node.
// Dependencies:     nurt_js, rusqlite, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `webstorage` binding.
//!
//! `internal/webstorage` creates `localStorage` and `sessionStorage` with
//! `new Storage(kConstructorKey, location)`. As in the file `node_webstorage.cc`
//! of the Node sources, every storage is an SQLite database: `:memory:` for `sessionStorage`
//! and the file of `--localstorage-file` for `localStorage`. The schema is the
//! one of Node (tables `nodejs_webstorage` and `nodejs_webstorage_state`, keys
//! and values as UTF-16LE blobs, a quota of 10 MiB kept by triggers, schema
//! version 1), so a file written by Node opens here and the other way round.
//!
//! Node reads and writes the items through property interceptors of V8. The
//! engine has no interceptors, so the constructor returns a `Proxy`: a string
//! property with a stored item reads that item, any string property assignment
//! stores an item, `delete` removes it, `Object.keys` lists the keys, and a
//! name without an item falls through to the prototype (`getItem`, `length`).
//! Symbol properties are kept in a map of the storage, as in Node. A write over
//! the quota throws `QuotaExceededError`; an SQLite failure throws
//! `ERR_INVALID_STATE`. A direct `new Storage()` fails with
//! `ERR_ILLEGAL_CONSTRUCTOR`.

use std::cell::RefCell;

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, ScriptOptions, Value};
use rusqlite::{Connection, OptionalExtension, params};

use crate::environment::Environment;
use crate::errors;

/// The statements of `Storage::Open` of Node, run on every opened database.
const INIT_SQL: &str = "PRAGMA encoding = 'UTF-16le';\
    PRAGMA busy_timeout = 3000;\
    PRAGMA journal_mode = WAL;\
    PRAGMA synchronous = NORMAL;\
    PRAGMA temp_store = memory;\
    PRAGMA optimize;\
    CREATE TABLE IF NOT EXISTS nodejs_webstorage(\
      key BLOB NOT NULL,\
      value BLOB NOT NULL,\
      PRIMARY KEY(key)\
    ) STRICT;\
    CREATE TABLE IF NOT EXISTS nodejs_webstorage_state(\
      max_size INTEGER NOT NULL DEFAULT 10485760,\
      total_size INTEGER NOT NULL,\
      schema_version INTEGER NOT NULL DEFAULT 0,\
      single_row_ INTEGER NOT NULL DEFAULT 1 CHECK(single_row_ = 1),\
      PRIMARY KEY(single_row_)\
    ) STRICT;\
    CREATE TRIGGER IF NOT EXISTS nodejs_quota_insert \
    AFTER INSERT ON nodejs_webstorage \
    FOR EACH ROW \
    BEGIN \
      UPDATE nodejs_webstorage_state \
        SET total_size = total_size + OCTET_LENGTH(NEW.key) + \
          OCTET_LENGTH(NEW.value); \
      SELECT RAISE(ABORT, 'QuotaExceeded') WHERE EXISTS (\
        SELECT 1 FROM nodejs_webstorage_state WHERE total_size > max_size\
      ); \
    END;\
    CREATE TRIGGER IF NOT EXISTS nodejs_quota_update \
    AFTER UPDATE ON nodejs_webstorage \
    FOR EACH ROW \
    BEGIN \
      UPDATE nodejs_webstorage_state \
        SET total_size = total_size + \
          ((OCTET_LENGTH(NEW.key) + OCTET_LENGTH(NEW.value)) - \
          (OCTET_LENGTH(OLD.key) + OCTET_LENGTH(OLD.value))); \
      SELECT RAISE(ABORT, 'QuotaExceeded') WHERE EXISTS (\
        SELECT 1 FROM nodejs_webstorage_state WHERE total_size > max_size\
      ); \
    END;\
    CREATE TRIGGER IF NOT EXISTS nodejs_quota_delete \
    AFTER DELETE ON nodejs_webstorage \
    FOR EACH ROW \
    BEGIN \
      UPDATE nodejs_webstorage_state \
        SET total_size = total_size - (OCTET_LENGTH(OLD.key) + \
          OCTET_LENGTH(OLD.value)); \
    END;\
    INSERT OR IGNORE INTO nodejs_webstorage_state (total_size) VALUES (0);";

/// The schema version that this binding writes.
const SCHEMA_VERSION: i64 = 1;

thread_local! {
    /// The open databases of the runtime of this thread, by the identifier
    /// that the JavaScript side keeps.
    static DATABASES: RefCell<Vec<Option<Connection>>> = const { RefCell::new(Vec::new()) };
}

const WEBSTORAGE_SOURCE: &str = r##"
'use strict';
const kConstructorKey = Symbol('kConstructorKey');
const handles = new WeakMap();
const symbolMaps = new WeakMap();
const ObjectPrototypeHasOwnProperty = Object.prototype.hasOwnProperty;
const own = (storage) => {
  const handle = handles.get(storage);
  if (handle === undefined) {
    const error = new TypeError('Illegal invocation');
    error.code = 'ERR_INVALID_THIS';
    throw error;
  }
  return handle;
};
const quotaExceeded = () => {
  const Constructor = globalThis.QuotaExceededError;
  if (typeof Constructor === 'function') return new Constructor('Setting the value exceeded the quota');
  return new DOMException('Setting the value exceeded the quota', 'QuotaExceededError');
};
const store = (handle, key, value) => {
  if (!native.set(handle, key, value)) throw quotaExceeded();
};
const required = (method, count, given) => {
  if (given < count) {
    const noun = count === 1 ? 'argument' : 'arguments';
    throw new TypeError(`Failed to execute '${method}' on 'Storage': ${count} ${noun} required, but only ${given} present.`);
  }
};
class Storage {
  constructor(key, location) {
    if (key !== kConstructorKey) {
      const error = new TypeError('Illegal constructor');
      error.code = 'ERR_ILLEGAL_CONSTRUCTOR';
      throw error;
    }
    const handle = native.open(String(location));
    const symbols = new Map();
    const proxy = new Proxy(this, {
      get(target, property, receiver) {
        if (typeof property === 'symbol') {
          return symbols.has(property) ? symbols.get(property) : Reflect.get(target, property, receiver);
        }
        const value = native.get(handle, property);
        return value !== null ? value : Reflect.get(target, property, receiver);
      },
      set(target, property, value) {
        if (typeof property === 'symbol') {
          symbols.set(property, value);
          return true;
        }
        store(handle, property, String(value));
        return true;
      },
      has(target, property) {
        if (typeof property === 'symbol') return symbols.has(property) || Reflect.has(target, property);
        return native.get(handle, property) !== null || Reflect.has(target, property);
      },
      deleteProperty(target, property) {
        if (typeof property === 'symbol') {
          symbols.delete(property);
          return true;
        }
        native.remove(handle, property);
        return true;
      },
      ownKeys() {
        return [...native.keys(handle), ...symbols.keys()];
      },
      getOwnPropertyDescriptor(target, property) {
        if (typeof property === 'symbol') {
          if (!symbols.has(property)) return undefined;
          return { value: symbols.get(property), writable: true, enumerable: true, configurable: true };
        }
        const value = native.get(handle, property);
        if (value === null) return undefined;
        return { value, writable: true, enumerable: true, configurable: true };
      },
      defineProperty(target, property, descriptor) {
        if (!ObjectPrototypeHasOwnProperty.call(descriptor, 'value')) return false;
        if (typeof property === 'symbol') {
          symbols.set(property, descriptor.value);
          return true;
        }
        store(handle, property, String(descriptor.value));
        return true;
      },
    });
    handles.set(proxy, handle);
    symbolMaps.set(proxy, symbols);
    return proxy;
  }
  get length() {
    return native.length(own(this));
  }
  key(index) {
    required('key', 1, arguments.length);
    return native.key(own(this), Number(index) >>> 0);
  }
  getItem(key) {
    required('getItem', 1, arguments.length);
    return native.get(own(this), String(key));
  }
  setItem(key, value) {
    required('setItem', 2, arguments.length);
    store(own(this), String(key), String(value));
  }
  removeItem(key) {
    required('removeItem', 1, arguments.length);
    native.remove(own(this), String(key));
  }
  clear() {
    native.clear(own(this));
  }
}
Object.defineProperty(Storage.prototype, Symbol.toStringTag, { value: 'Storage', configurable: true });
return { kConstructorKey, Storage };
"##;

/// Failure of SQLite as `ERR_INVALID_STATE`, as `THROW_SQLITE_ERROR` of Node.
fn sqlite_error(error: &rusqlite::Error) -> nurt_js::Thrown {
    errors::invalid_state(&error.to_string())
}

/// Opens the database at `location` with the schema of Node.
fn open_database(location: &str) -> Result<Connection, nurt_js::Thrown> {
    let connection = Connection::open(location).map_err(|error| sqlite_error(&error))?;
    connection.execute_batch(INIT_SQL).map_err(|error| sqlite_error(&error))?;
    let version: i64 = connection
        .query_row("SELECT schema_version FROM nodejs_webstorage_state", [], |row| row.get(0))
        .map_err(|_| errors::invalid_state("localStorage database is malformed: expected schema_version to be an integer"))?;
    if version > SCHEMA_VERSION {
        return Err(errors::invalid_state("localStorage was created with a newer version of Node.js"));
    }
    if version < SCHEMA_VERSION {
        connection
            .execute("UPDATE nodejs_webstorage_state SET schema_version = ?1", params![SCHEMA_VERSION])
            .map_err(|error| sqlite_error(&error))?;
    }
    Ok(connection)
}

/// Runs `body` with the database of the identifier `handle`.
fn with_database<T>(
    handle: usize,
    body: impl FnOnce(&Connection) -> Result<T, nurt_js::Thrown>,
) -> Result<T, nurt_js::Thrown> {
    DATABASES.with(|databases| {
        let databases = databases.borrow();
        let Some(Some(connection)) = databases.get(handle) else {
            return Err(errors::invalid_state("the storage is closed"));
        };
        body(connection)
    })
}

/// The UTF-16LE bytes of a string value, the form in which Node stores keys
/// and values.
fn utf16_bytes(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    let text = scope.to_string(value)?;
    let units = scope.as_utf16(text).unwrap_or_default();
    Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
}

/// A string value from UTF-16LE bytes.
fn utf16_string(scope: &mut dyn Scope, bytes: &[u8]) -> JsResult<Value> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    scope.string_from_utf16(&units)
}

/// The identifier of a storage given to a native function.
fn handle_arg(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<usize> {
    let value = call.arg(scope, 0);
    let number = scope.to_number(value)?;
    Ok(num_traits::AsPrimitive::<usize>::as_(number))
}

/// The native functions that the JavaScript class calls.
fn native_object(scope: &mut dyn Scope) -> JsResult<Value> {
    let native = scope.new_object()?;
    let open = scope.function_from("open", 1, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let location = call.arg(scope, 0);
        let location = scope.to_rust_string(location)?;
        let connection = open_database(&location)?;
        let handle = DATABASES.with(|databases| {
            let mut databases = databases.borrow_mut();
            databases.push(Some(connection));
            databases.len() - 1
        });
        Ok(scope.number(handle as f64))
    })?;
    scope.set_named(native, "open", open)?;
    let get = scope.function_from("get", 2, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let handle = handle_arg(scope, call)?;
        let key = call.arg(scope, 1);
        let key = utf16_bytes(scope, key)?;
        let value: Option<Vec<u8>> = with_database(handle, |connection| {
            connection
                .query_row("SELECT value FROM nodejs_webstorage WHERE key = ?1 LIMIT 1", params![key], |row| row.get(0))
                .optional()
                .map_err(|error| sqlite_error(&error))
        })?;
        match value {
            Some(bytes) => utf16_string(scope, &bytes),
            None => Ok(scope.null()),
        }
    })?;
    scope.set_named(native, "get", get)?;
    let set = scope.function_from("set", 3, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let handle = handle_arg(scope, call)?;
        let key = call.arg(scope, 1);
        let key = utf16_bytes(scope, key)?;
        let value = call.arg(scope, 2);
        let value = utf16_bytes(scope, value)?;
        let stored = with_database(handle, |connection| {
            let outcome = connection.execute(
                "INSERT INTO nodejs_webstorage (key, value) VALUES (?1, ?2) \
                 ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value \
                 WHERE EXCLUDED.key = key",
                params![key, value],
            );
            match outcome {
                Ok(_) => Ok(true),
                Err(rusqlite::Error::SqliteFailure(failure, _))
                    if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    Ok(false)
                }
                Err(error) => Err(sqlite_error(&error)),
            }
        })?;
        Ok(scope.boolean(stored))
    })?;
    scope.set_named(native, "set", set)?;
    let remove = scope.function_from("remove", 2, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let handle = handle_arg(scope, call)?;
        let key = call.arg(scope, 1);
        let key = utf16_bytes(scope, key)?;
        with_database(handle, |connection| {
            connection
                .execute("DELETE FROM nodejs_webstorage WHERE key = ?1", params![key])
                .map_err(|error| sqlite_error(&error))
        })?;
        Ok(scope.undefined())
    })?;
    scope.set_named(native, "remove", remove)?;
    let clear = scope.function_from("clear", 1, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let handle = handle_arg(scope, call)?;
        with_database(handle, |connection| {
            connection
                .execute("DELETE FROM nodejs_webstorage", [])
                .map_err(|error| sqlite_error(&error))
        })?;
        Ok(scope.undefined())
    })?;
    scope.set_named(native, "clear", clear)?;
    let length = scope.function_from("length", 1, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let handle = handle_arg(scope, call)?;
        let count: i64 = with_database(handle, |connection| {
            connection
                .query_row("SELECT count(*) FROM nodejs_webstorage", [], |row| row.get(0))
                .map_err(|error| sqlite_error(&error))
        })?;
        Ok(scope.number(count as f64))
    })?;
    scope.set_named(native, "length", length)?;
    let key = scope.function_from("key", 2, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let handle = handle_arg(scope, call)?;
        let index = call.arg(scope, 1);
        let index = num_traits::AsPrimitive::<i64>::as_(scope.to_number(index)?);
        let key: Option<Vec<u8>> = with_database(handle, |connection| {
            connection
                .query_row("SELECT key FROM nodejs_webstorage LIMIT 1 OFFSET ?1", params![index], |row| row.get(0))
                .optional()
                .map_err(|error| sqlite_error(&error))
        })?;
        match key {
            Some(bytes) => utf16_string(scope, &bytes),
            None => Ok(scope.null()),
        }
    })?;
    scope.set_named(native, "key", key)?;
    let keys = scope.function_from("keys", 1, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let handle = handle_arg(scope, call)?;
        let keys: Vec<Vec<u8>> = with_database(handle, |connection| {
            let mut statement = connection
                .prepare("SELECT key FROM nodejs_webstorage")
                .map_err(|error| sqlite_error(&error))?;
            let rows = statement
                .query_map([], |row| row.get::<_, Vec<u8>>(0))
                .map_err(|error| sqlite_error(&error))?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| sqlite_error(&error))
        })?;
        let mut values = Vec::with_capacity(keys.len());
        for bytes in &keys {
            values.push(utf16_string(scope, bytes)?);
        }
        scope.new_array_from(&values)
    })?;
    scope.set_named(native, "keys", keys)?;
    Ok(native)
}

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(
        &["native"],
        WEBSTORAGE_SOURCE,
        &ScriptOptions::new("node:internal/nurt/webstorage").strict(),
    )?;
    let native = native_object(scope)?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[native])?;
    for name in ["kConstructorKey", "Storage"] {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
