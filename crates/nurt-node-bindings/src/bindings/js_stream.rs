// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/js_stream.rs
// Responsibility:   The internalBinding('js_stream') binding: the JSStream handle that a stream written in JavaScript drives.
// Dependencies:     nurt_js, crate::bindings::async_wrap, crate::bindings::stream_wrap, crate::environment, crate::uv
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `js_stream` binding.
//!
//! `internal/js_stream_socket` wraps a JavaScript `Duplex` in a `net.Socket`
//! whose handle is a `JSStream`; `tls` and `http2` use it when they receive a
//! stream that is not a socket. The handle is a stream handle in the sense of
//! `lib/internal/stream_base_commons.js` whose transport is JavaScript, and it
//! is written in JavaScript (see [`JS_STREAM_SOURCE`]):
//!
//! * the owner sets the callbacks `onreadstart`, `onreadstop`, `onshutdown`,
//!   `onwrite` and `isClosing` on the handle, and the handle calls them from
//!   `readStart`, `readStop`, `shutdown` and the write methods;
//! * `readBuffer(buffer)` delivers a chunk to `onread` (copied, so that the
//!   owner may reuse the buffer), `emitEOF()` delivers the end of the stream;
//! * a write method (`writeBuffer`, `writev` and the four `write*String`
//!   methods) fills `streamBaseState`, passes an array of buffers to `onwrite`
//!   together with a request object, and returns the request when `onwrite`
//!   returns 0; the owner completes it with `finishWrite(request, status)`,
//!   which calls `request.oncomplete(status, handle, undefined)` (or stores
//!   the status in `request.writeStatus` when the callback is not attached
//!   yet). A non-zero result of `onwrite` is returned as the error code. The
//!   owner handles one write at a time, so a write that arrives while another
//!   is pending waits and reaches `onwrite` when the pending one is finished;
//! * `shutdown(request)` calls `onshutdown(request)` and `finishShutdown(request,
//!   status)` completes it;
//! * `useUserBuffer(buffer)` makes `readBuffer` fill the given buffer in
//!   pieces, as a socket does with the option `onread`;
//! * `bytesRead`, `bytesWritten`, `writeQueueSize`, `fd` (always -1),
//!   `isStreamBase`, `getAsyncId()` and `getProviderType()` complete the
//!   interface of a stream handle.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::bindings::async_wrap::PROVIDERS;
use crate::bindings::stream_wrap::{
    ARRAY_BUFFER_OFFSET, BYTES_WRITTEN, LAST_WRITE_ERROR, READ_BYTES_OR_ERROR, state_array,
};
use crate::environment::Environment;
use crate::uv;

/// The `JSStream` class. It is the body of a function with the parameter
/// `host` (see [`host_object`]) that returns the members of the binding.
pub const JS_STREAM_SOURCE: &str = r##"
'use strict';
const state = host.state;
const { kReadBytesOrError, kArrayBufferOffset, kBytesWritten, kLastWriteErr, UV_EOF, UV_ENOBUFS } = host;
let nextAsyncId = 1;

const toBuffer = (bytes) => {
  const Buffer = globalThis.Buffer;
  return Buffer === undefined ? bytes : Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
};
const encode = (text, encoding) => {
  const Buffer = globalThis.Buffer;
  if (Buffer === undefined) {
    if (encoding === 'utf8') return new TextEncoder().encode(text);
    throw new TypeError('Buffer is not available');
  }
  return Buffer.from(text, encoding);
};

class JSStream {
  #asyncId = nextAsyncId++;
  #bytesRead = 0;
  #bytesWritten = 0;
  #queued = 0;
  #active = null;
  #waiting = [];
  #userBuffer;

  get isStreamBase() {
    return true;
  }

  get fd() {
    return -1;
  }

  get bytesRead() {
    return this.#bytesRead;
  }

  get bytesWritten() {
    return this.#bytesWritten;
  }

  get writeQueueSize() {
    return this.#queued;
  }

  getAsyncId() {
    return this.#asyncId;
  }

  getProviderType() {
    return host.providerType;
  }

  asyncReset() {
    this.#asyncId = nextAsyncId++;
  }

  useUserBuffer(buffer) {
    this.#userBuffer = ArrayBuffer.isView(buffer) ?
      new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength) : undefined;
  }

  readStart() {
    return typeof this.onreadstart === 'function' ? this.onreadstart() | 0 : 0;
  }

  readStop() {
    return typeof this.onreadstop === 'function' ? this.onreadstop() | 0 : 0;
  }

  readBuffer(buffer) {
    if (!ArrayBuffer.isView(buffer)) throw new TypeError('The "buffer" argument must be a Buffer or a TypedArray');
    const source = new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    let position = 0;
    while (position < source.length) {
      let chunk;
      if (this.#userBuffer !== undefined && this.#userBuffer.length > 0) {
        const length = Math.min(this.#userBuffer.length, source.length - position);
        this.#userBuffer.set(source.subarray(position, position + length));
        chunk = this.#userBuffer.buffer;
        state[kReadBytesOrError] = length;
        state[kArrayBufferOffset] = this.#userBuffer.byteOffset;
        position += length;
        this.#bytesRead += length;
        const next = this.#emit(chunk);
        if (ArrayBuffer.isView(next)) {
          this.#userBuffer = new Uint8Array(next.buffer, next.byteOffset, next.byteLength);
        }
        continue;
      }
      const length = source.length - position;
      const copy = new ArrayBuffer(length);
      new Uint8Array(copy).set(source.subarray(position));
      state[kReadBytesOrError] = length;
      state[kArrayBufferOffset] = 0;
      position += length;
      this.#bytesRead += length;
      this.#emit(copy);
    }
  }

  emitEOF() {
    state[kReadBytesOrError] = UV_EOF;
    this.#emit(undefined);
  }

  #emit(arrayBuffer) {
    return typeof this.onread === 'function' ? this.onread(arrayBuffer) : undefined;
  }

  #write(request, buffers, length) {
    if (request === null || request === undefined) request = {};
    request.writeStatus = null;
    request.bytes = length;
    this.#bytesWritten += length;
    state[kBytesWritten] = length;
    state[kLastWriteErr] = 0;
    if (typeof this.onwrite !== 'function') {
      state[kBytesWritten] = 0;
      state[kLastWriteErr] = UV_ENOBUFS;
      return UV_ENOBUFS;
    }
    this.#queued += length;
    if (this.#active !== null || this.#waiting.length > 0) {
      this.#waiting.push({ request, buffers });
      return request;
    }
    return this.#dispatch(request, buffers);
  }

  // Hands one write to `onwrite`. The owner of a JSStream handles one write at a time, so a write that arrives
  // while another is pending waits in the queue and is dispatched when the pending one is finished.
  #dispatch(request, buffers) {
    this.#active = request;
    const status = this.onwrite(request, buffers) | 0;
    if (status !== 0) {
      this.#active = null;
      this.#queued -= request.bytes;
      this.#bytesWritten -= request.bytes;
      state[kBytesWritten] = 0;
      state[kLastWriteErr] = status;
      return status;
    }
    return request;
  }

  #complete(request, status) {
    if (typeof request.oncomplete === 'function') request.oncomplete(status, this, undefined);
    else request.writeStatus = status;
  }

  #dispatchWaiting() {
    while (this.#active === null && this.#waiting.length > 0) {
      const { request, buffers } = this.#waiting.shift();
      const status = this.#dispatch(request, buffers);
      if (typeof status === 'number') this.#complete(request, status);
    }
  }

  writeBuffer(request, buffer) {
    if (!ArrayBuffer.isView(buffer)) throw new TypeError('The "buffer" argument must be a Buffer or a TypedArray');
    return this.#write(request, [toBuffer(new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength))],
      buffer.byteLength);
  }

  writev(request, chunks, allBuffers) {
    const buffers = [];
    let length = 0;
    if (allBuffers) {
      for (const chunk of chunks) {
        buffers.push(toBuffer(new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength)));
        length += chunk.byteLength;
      }
    } else {
      for (let index = 0; index < chunks.length; index += 2) {
        const chunk = chunks[index];
        const bytes = ArrayBuffer.isView(chunk) ?
          toBuffer(new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength)) :
          encode(String(chunk), chunks[index + 1] === 'buffer' ? 'utf8' : chunks[index + 1]);
        buffers.push(bytes);
        length += bytes.byteLength;
      }
    }
    return this.#write(request, buffers, length);
  }

  #writeString(request, text, encoding) {
    const bytes = encode(text, encoding);
    return this.#write(request, [bytes], bytes.byteLength);
  }

  writeUtf8String(request, text) {
    return this.#writeString(request, text, 'utf8');
  }

  writeAsciiString(request, text) {
    return this.#writeString(request, text, 'latin1');
  }

  writeLatin1String(request, text) {
    return this.#writeString(request, text, 'latin1');
  }

  writeUcs2String(request, text) {
    return this.#writeString(request, text, 'utf16le');
  }

  finishWrite(request, status) {
    if (this.#active === request) this.#active = null;
    this.#queued = Math.max(0, this.#queued - (request.bytes ?? 0));
    this.#complete(request, status);
    this.#dispatchWaiting();
  }

  shutdown(request) {
    return typeof this.onshutdown === 'function' ? this.onshutdown(request) | 0 : UV_ENOBUFS;
  }

  finishShutdown(request, status) {
    if (typeof request.oncomplete === 'function') request.oncomplete(status, this, undefined);
  }
}

return { JSStream };
"##;

/// The object that the stream binding sources receive as `host`: the shared
/// `streamBaseState` array, the indices of its fields and the error codes.
pub(crate) fn host_object(scope: &mut dyn Scope) -> JsResult<Value> {
    let host = scope.new_object()?;
    let state = state_array(scope)?;
    scope.set_named(host, "state", state)?;
    scope.set_number(host, "kReadBytesOrError", READ_BYTES_OR_ERROR as f64)?;
    scope.set_number(host, "kArrayBufferOffset", ARRAY_BUFFER_OFFSET as f64)?;
    scope.set_number(host, "kBytesWritten", BYTES_WRITTEN as f64)?;
    scope.set_number(host, "kLastWriteErr", LAST_WRITE_ERROR as f64)?;
    scope.set_number(host, "UV_EOF", f64::from(uv::UV_EOF))?;
    let no_buffer = uv::code_of_name("ENOBUFS").unwrap_or(uv::UV_UNKNOWN);
    scope.set_number(host, "UV_ENOBUFS", f64::from(no_buffer))?;
    Ok(host)
}

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let host = host_object(scope)?;
    let provider = PROVIDERS.iter().position(|name| *name == "JSSTREAM").unwrap_or(0);
    scope.set_number(host, "providerType", provider as f64)?;
    let factory = scope.compile_function(
        &["host"],
        JS_STREAM_SOURCE,
        &ScriptOptions::new("node:internal/nurt/js_stream").strict(),
    )?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[host])?;
    let class = scope.get_named(members, "JSStream")?;
    scope.set_named(exports, "JSStream", class)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
