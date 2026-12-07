// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/ipc_serdes.rs
// Responsibility:   The internalBinding('ipc_serdes') binding: the advanced serialization of child process messages over the serdes binding.
// Dependencies:     nurt_js, crate::environment, crate::registry
// Author:           Danaco Official
// Version:          0.1.8
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `ipc_serdes` binding.
//!
//! `internal/child_process/serialization` calls `serialize(message, Buffer)`
//! and `deserialize(buffer)` for the `advanced` serialization of the IPC
//! channel. Both use the `Serializer` and `Deserializer` of the `serdes`
//! binding: a message is its length as a 32-bit big-endian number, then the
//! V8 header and the value. `deserialize` receives the message without the
//! length. A `Buffer` arrives as a `Uint8Array`.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

const IPC_SERDES_SOURCE: &str = r##"
'use strict';
const serialize = (message, BufferClass) => {
  const serializer = new Serializer();
  serializer.writeHeader();
  serializer.writeValue(message);
  const payload = serializer.releaseBuffer();
  const framed = BufferClass.allocUnsafe(payload.length + 4);
  framed.writeUInt32BE(payload.length, 0);
  framed.set(payload, 4);
  return framed;
};
const deserialize = (buffer) => {
  const deserializer = new Deserializer(buffer);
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
