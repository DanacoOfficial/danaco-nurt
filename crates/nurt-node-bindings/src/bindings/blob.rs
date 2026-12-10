// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/blob.rs
// Responsibility:   The internalBinding('blob') binding: in-memory blob handles, readers and the object URL store.
// Dependencies:     nurt_js, crate::environment, crate::errors, crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `blob` binding.
//!
//! `lib/internal/blob.js` keeps the bytes of a `Blob` in a native handle. Here a
//! handle is an object that owns the bytes in memory:
//!
//! * `createBlob(sources, length)`: copies `ArrayBuffer`s, views and other
//!   handles into one handle;
//! * `handle.slice(start, end)`: a handle over the range, sharing the bytes;
//! * `handle.getReader()`: a reader whose `pull(callback)` calls
//!   `callback(status, buffer)` synchronously: status `1` with an `ArrayBuffer`
//!   holding all the remaining bytes, then status `0` (end of stream);
//!   `setWakeup(fn)` is accepted and never called, because a reader never blocks;
//! * `concat(views)`: one `ArrayBuffer` from many views;
//! * `storeDataObject(id, handle, size, type)`, `getDataObject(id)` and
//!   `revokeObjectURL(url)`: the store behind `URL.createObjectURL`;
//! * `createBlobFromFilePath(path)`: reads the file and returns
//!   `[handle, length]`, or `undefined` when the file cannot be read.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use nurt_js::{CallInfo, JsResult, Persistent, Scope, ScopeExt, Value, ValueKind};

use crate::environment::Environment;
use crate::errors;

const STORE_KEY: &str = "nurt.node.blob_store";
const URL_PREFIX: &str = "blob:nodedata:";

const STATUS_EOS: f64 = 0.0;
const STATUS_CONTINUE: f64 = 1.0;

struct BlobData {
    bytes: Rc<Vec<u8>>,
    start: usize,
    end: usize,
}

impl BlobData {
    /// Returns the bytes of the range of the blob.
    fn range(&self) -> &[u8] {
        self.bytes.get(self.start..self.end).unwrap_or_default()
    }
}

struct ReaderState {
    data: Rc<BlobData>,
    done: Cell<bool>,
}

struct StoredObject {
    handle: Persistent,
    size: f64,
    kind: String,
}

#[derive(Default)]
struct ObjectStore {
    objects: RefCell<HashMap<String, StoredObject>>,
}

/// Defines the functions of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.store_host_data(STORE_KEY, ObjectStore::default());
    scope.set_method(exports, "createBlob", 2, create_blob)?;
    scope.set_method(exports, "createBlobFromFilePath", 1, create_blob_from_file)?;
    scope.set_method(exports, "concat", 1, concat)?;
    scope.set_method(exports, "storeDataObject", 4, store_data_object)?;
    scope.set_method(exports, "getDataObject", 1, get_data_object)?;
    scope.set_method(exports, "revokeObjectURL", 1, revoke_object_url)?;
    Ok(())
}

/// Returns the data of the blob of the value, if it is one.
fn blob_data(scope: &mut dyn Scope, value: Value) -> JsResult<Option<Rc<BlobData>>> {
    if !matches!(scope.kind(value), ValueKind::Object) {
        return Ok(None);
    }
    Ok(scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<BlobData>().ok()))
}

/// Creates the handle of the blob data.
fn make_handle(scope: &mut dyn Scope, data: Rc<BlobData>) -> JsResult<Value> {
    let handle = scope.new_object()?;
    scope.wrap(handle, data)?;
    scope.set_method(handle, "getReader", 0, get_reader)?;
    scope.set_method(handle, "slice", 2, slice)?;
    Ok(handle)
}

/// Creates the handle of a blob of the bytes.
fn handle_of_bytes(scope: &mut dyn Scope, bytes: Vec<u8>) -> JsResult<Value> {
    let end = bytes.len();
    make_handle(
        scope,
        Rc::new(BlobData {
            bytes: Rc::new(bytes),
            start: 0,
            end,
        }),
    )
}

/// The bytes of an `ArrayBuffer`, a `SharedArrayBuffer` or a view.
fn view_bytes(scope: &mut dyn Scope, value: Value) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let found = scope.with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes));
    found.then_some(out)
}

/// Creates a blob from the parts.
fn create_blob(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let sources = call.arg(scope, 0);
    if !scope.is_array(sources) {
        return Err(errors::invalid_arg_type(
            scope,
            "sources",
            &["Array"],
            sources,
        ));
    }
    let count = scope.array_length(sources)?;
    let mut bytes = Vec::new();
    for index in 0..count {
        let source = scope.get(sources, nurt_js::PropertyKey::Index(index))?;
        if let Some(part) = blob_data(scope, source)? {
            bytes.extend_from_slice(part.range());
        } else if let Some(part) = view_bytes(scope, source) {
            bytes.extend_from_slice(&part);
        } else {
            return Err(errors::invalid_arg_type(
                scope,
                "sources",
                &["ArrayBuffer", "ArrayBufferView", "Blob"],
                source,
            ));
        }
    }
    handle_of_bytes(scope, bytes)
}

/// Creates a blob from a file.
fn create_blob_from_file(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let path = call.arg(scope, 0);
    let path = scope.to_rust_string(path)?;
    let Ok(bytes) = std::fs::read(&path) else {
        return Ok(scope.undefined());
    };
    let length = scope.number(bytes.len() as f64);
    let handle = handle_of_bytes(scope, bytes)?;
    scope.new_array_from(&[handle, length])
}

/// Returns a slice of the blob.
fn slice(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(data) = blob_data(scope, call.this)? else {
        return Err(errors::invalid_this("Blob handle"));
    };
    let start = call.arg(scope, 0);
    let end = call.arg(scope, 1);
    let length = data.range().len();
    let start = num_traits::AsPrimitive::<usize>::as_(scope.as_number(start).unwrap_or(0.0).max(0.0)).min(length);
    let end =
        num_traits::AsPrimitive::<usize>::as_(scope.as_number(end).unwrap_or(length as f64).max(0.0)).clamp(start, length);
    make_handle(
        scope,
        Rc::new(BlobData {
            bytes: data.bytes.clone(),
            start: data.start + start,
            end: data.start + end,
        }),
    )
}

/// Returns a reader of the blob.
fn get_reader(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(data) = blob_data(scope, call.this)? else {
        return Err(errors::invalid_this("Blob handle"));
    };
    let reader = scope.new_object()?;
    scope.wrap(
        reader,
        Rc::new(ReaderState {
            data,
            done: Cell::new(false),
        }),
    )?;
    scope.set_method(reader, "pull", 1, pull)?;
    scope.set_method(reader, "setWakeup", 1, set_wakeup)?;
    Ok(reader)
}

/// Pulls the next chunk from the reader.
fn pull(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = scope
        .wrapped(call.this)?
        .and_then(|data| data.downcast::<ReaderState>().ok())
        .ok_or_else(|| errors::invalid_this("Blob reader"))?;
    let callback = call.arg(scope, 0);
    if scope.kind(callback) != ValueKind::Function {
        return Err(errors::invalid_arg_type(
            scope,
            "callback",
            &["function"],
            callback,
        ));
    }
    let receiver = scope.undefined();
    let remaining = state.data.range();
    if state.done.get() || remaining.is_empty() {
        state.done.set(true);
        let status = scope.number(STATUS_EOS);
        let nothing = scope.undefined();
        scope.call(callback, receiver, &[status, nothing])?;
        return Ok(scope.undefined());
    }
    state.done.set(true);
    let buffer = scope.new_array_buffer_from_vec(remaining.to_vec())?;
    let status = scope.number(STATUS_CONTINUE);
    scope.call(callback, receiver, &[status, buffer])?;
    Ok(scope.undefined())
}

/// Sets the wakeup function of the reader.
fn set_wakeup(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Concatenates the blobs.
fn concat(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let views = call.arg(scope, 0);
    if !scope.is_array(views) {
        return Err(errors::invalid_arg_type(scope, "views", &["Array"], views));
    }
    let count = scope.array_length(views)?;
    let mut bytes = Vec::new();
    for index in 0..count {
        let view = scope.get(views, nurt_js::PropertyKey::Index(index))?;
        match view_bytes(scope, view) {
            Some(part) => bytes.extend_from_slice(&part),
            None => {
                return Err(errors::invalid_arg_type(
                    scope,
                    "views",
                    &["ArrayBuffer", "ArrayBufferView"],
                    view,
                ));
            }
        }
    }
    scope.new_array_buffer_from_vec(bytes)
}

/// Returns the store of the data objects of the scope.
fn store(scope: &mut dyn Scope) -> JsResult<Rc<ObjectStore>> {
    scope
        .host_data_as::<ObjectStore>(STORE_KEY)
        .ok_or_else(|| errors::invalid_state("the blob binding is not registered"))
}

/// Stores a data object under the URL.
fn store_data_object(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let id = call.arg(scope, 0);
    let id = scope.to_rust_string(id)?;
    let handle = call.arg(scope, 1);
    let size = call.arg(scope, 2);
    let size = scope.as_number(size).unwrap_or(0.0);
    let kind = call.arg(scope, 3);
    let kind = scope.to_rust_string(kind)?;
    let objects = store(scope)?;
    let persistent = scope.persist(handle, 1)?;
    let previous = objects.objects.borrow_mut().insert(
        id,
        StoredObject {
            handle: persistent,
            size,
            kind,
        },
    );
    if let Some(previous) = previous {
        scope.persistent_delete(previous.handle);
    }
    Ok(scope.undefined())
}

/// Returns the data object stored under the URL.
fn get_data_object(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let id = call.arg(scope, 0);
    let id = scope.to_rust_string(id)?;
    let objects = store(scope)?;
    let found = objects
        .objects
        .borrow()
        .get(&id)
        .map(|stored| (stored.handle, stored.size, stored.kind.clone()));
    let Some((handle, size, kind)) = found else {
        return Ok(scope.undefined());
    };
    let Some(handle) = scope.persistent_get(handle) else {
        return Ok(scope.undefined());
    };
    let size = scope.number(size);
    let kind = scope.string(&kind)?;
    scope.new_array_from(&[handle, size, kind])
}

/// Revokes the URL of a data object.
fn revoke_object_url(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let url = call.arg(scope, 0);
    let url = scope.to_rust_string(url)?;
    let Some(id) = url.strip_prefix(URL_PREFIX) else {
        return Ok(scope.undefined());
    };
    let id = id.split(['#', '?']).next().unwrap_or(id);
    let objects = store(scope)?;
    let removed = objects.objects.borrow_mut().remove(id);
    if let Some(removed) = removed {
        scope.persistent_delete(removed.handle);
    }
    Ok(scope.undefined())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
