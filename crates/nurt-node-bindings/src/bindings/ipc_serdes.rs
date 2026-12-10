// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/ipc_serdes.rs
// Responsibility:   The internalBinding('ipc_serdes') binding: the advanced serialization of child process messages over the serdes binding.
// Dependencies:     nurt_js, crate::environment, crate::registry
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `ipc_serdes` binding.
//!
//! `internal/child_process/serialization` calls `serialize(message, Buffer)`
//! and `deserialize(buffer)` for the `advanced` serialization of the IPC
//! channel. Both use the `Serializer` and `Deserializer` of the `serdes`
//! binding: a message is its length as a 32-bit big-endian number, then the
//! V8 header and the value. `deserialize` receives the message without the
//! length. Array buffer views are host objects written as `DefaultSerializer`
//! of `lib/v8.js` writes them: the index of the type (10 for a `Buffer`), the
//! byte length and the bytes, so a `Buffer` arrives as a `Buffer` and a typed
//! array as a typed array of the same type.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

const IPC_SERDES_SOURCE: &str = r##"
'use strict';
const TYPES = [
  Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array,
  Float32Array, Float64Array, DataView, undefined, BigInt64Array, BigUint64Array,
  typeof Float16Array === 'function' ? Float16Array : undefined,
];
const TAGS = TYPES.map((type) => (type === undefined ? undefined : `[object ${type.name}]`));
const toTag = Object.prototype.toString;
const kBufferIndex = 10;
class IpcSerializer extends Serializer {
  constructor(BufferClass) {
    super();
    this.bufferClass = BufferClass;
    this._setTreatArrayBufferViewsAsHostObjects(true);
  }
  _writeHostObject(view) {
    let index = kBufferIndex;
    if (view.constructor !== this.bufferClass) {
      index = TAGS.indexOf(toTag.call(view));
      if (index === -1 || index === kBufferIndex) {
        const DataCloneError = this._getDataCloneError;
        const message = `Unserializable host object: ${toTag.call(view)}`;
        throw typeof DataCloneError === 'function' ? new DataCloneError(message) : new Error(message);
      }
    }
    this.writeUint32(index);
    this.writeUint32(view.byteLength);
    this.writeRawBytes(new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
  }
}
class IpcDeserializer extends Deserializer {
  _readHostObject() {
    const index = this.readUint32();
    const BufferClass = globalThis.Buffer;
    const type = index === kBufferIndex ? BufferClass : TYPES[index];
    if (type === undefined) throw new Error('Unable to deserialize cloned data.');
    const byteLength = this.readUint32();
    const position = this._readRawBytes(byteLength);
    const size = type.BYTES_PER_ELEMENT || 1;
    const offset = this.buffer.byteOffset + position;
    let source = this.buffer.buffer;
    let start = offset;
    if (offset % size !== 0) {
      source = source.slice(offset, offset + byteLength);
      start = 0;
    }
    if (type === BufferClass) return BufferClass.from(source, start, byteLength);
    if (type === DataView) return new DataView(source, start, byteLength);
    return new type(source, start, byteLength / size);
  }
}
const serialize = (message, BufferClass) => {
  const serializer = new IpcSerializer(BufferClass);
  serializer.writeHeader();
  serializer.writeValue(message);
  const payload = serializer.releaseBuffer();
  const framed = BufferClass.allocUnsafe(payload.length + 4);
  framed.writeUInt32BE(payload.length, 0);
  framed.set(payload, 4);
  return framed;
};
const deserialize = (buffer) => {
  const deserializer = new IpcDeserializer(buffer);
  deserializer.readHeader();
  return deserializer.readValue();
};
return { serialize, deserialize };
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let serdes = crate::registry::internal_binding(scope, environment, "serdes")?;
    let serializer = scope.get_named(serdes, "Serializer")?;
    let deserializer = scope.get_named(serdes, "Deserializer")?;
    let factory = scope.compile_function(
        &["Serializer", "Deserializer"],
        IPC_SERDES_SOURCE,
        &ScriptOptions::new("node:internal/nurt/ipc_serdes").strict(),
    )?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[serializer, deserializer])?;
    for name in ["serialize", "deserialize"] {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
