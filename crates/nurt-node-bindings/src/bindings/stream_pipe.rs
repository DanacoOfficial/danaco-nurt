// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/stream_pipe.rs
// Responsibility:   The internalBinding('stream_pipe') binding: the StreamPipe class that connects two stream handles without JavaScript in the data path.
// Dependencies:     nurt_js, crate::bindings::js_stream, crate::environment
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `stream_pipe` binding.
//!
//! `internal/http2/core` constructs `new StreamPipe(source, sink)` for
//! `respondWithFD` and `respondWithFile` of an HTTP/2 stream. The class is
//! written in JavaScript over the interface of a stream handle (see
//! [`STREAM_PIPE_SOURCE`]):
//!
//! * the constructor takes over `source.onread`; the previous callback keeps
//!   receiving the end of the stream and the errors, as the previous listener
//!   of a stream does in Node;
//! * `start()` starts reading from the source; every chunk is written to the
//!   sink with `writeBuffer(null, chunk)`;
//! * a write that the sink completes later (it returns a request) stops the
//!   source until `request.oncomplete` is called, so a slow sink applies back
//!   pressure; `pendingWrites()` counts the writes that are not complete;
//! * at the end of the source, once no write is pending, and at the first write
//!   error, the pipe unpipes: it restores `source.onread`, `isClosed()` becomes
//!   true, and in the next iteration of the loop `onunpipe()` is called and
//!   the properties `source` and `sink` are cleared;
//! * `unpipe()` ends the pipe on request.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::bindings::js_stream::host_object;
use crate::environment::Environment;

/// The `StreamPipe` class. It is the body of a function with the parameter
/// `host` (see [`host_object`]) that returns the members of the binding.
pub const STREAM_PIPE_SOURCE: &str = r##"
'use strict';
const state = host.state;
const { kReadBytesOrError, kArrayBufferOffset, kLastWriteErr } = host;

class StreamPipe {
  #previous;
  #closed = false;
  #reading = false;
  #eof = false;
  #pending = 0;

  constructor(source, sink) {
    if (source === null || typeof source !== 'object' || typeof source.readStart !== 'function') {
      throw new TypeError('The "source" argument must be a stream handle');
    }
    if (sink === null || typeof sink !== 'object' || typeof sink.writeBuffer !== 'function') {
      throw new TypeError('The "sink" argument must be a stream handle');
    }
    this.source = source;
    this.sink = sink;
    this.onunpipe = undefined;
    this.#previous = source.onread;
    source.onread = (arrayBuffer) => this.#read(arrayBuffer);
  }

  start() {
    if (this.#closed) return;
    this.#reading = true;
    this.#eof = false;
    this.source.readStart();
  }

  unpipe() {
    if (this.#closed) return;
    this.#closed = true;
    this.#reading = false;
    const source = this.source;
    if (source !== undefined) source.onread = this.#previous;
    globalThis.setImmediate(() => {
      if (typeof this.onunpipe === 'function') this.onunpipe();
      this.source = undefined;
      this.sink = undefined;
    });
  }

  isClosed() {
    return this.#closed;
  }

  pendingWrites() {
    return this.#pending;
  }

  #read(arrayBuffer) {
    const count = state[kReadBytesOrError];
    if (this.#closed) return undefined;
    if (count < 0) {
      this.#eof = true;
      this.source.readStop();
      if (typeof this.#previous === 'function') {
        state[kReadBytesOrError] = count;
        this.#previous.call(this.source, undefined);
      }
      if (this.#pending === 0) this.unpipe();
      return undefined;
    }
    if (count === 0) return undefined;
    this.#write(new Uint8Array(arrayBuffer, state[kArrayBufferOffset], count));
    return undefined;
  }

  #write(chunk) {
    this.#pending++;
    const result = this.sink.writeBuffer(null, chunk);
    if (typeof result === 'number') {
      this.#complete(result);
      return;
    }
    this.#reading = false;
    this.source.readStop();
    const failed = state[kLastWriteErr];
    if (failed !== 0) {
      this.#complete(failed);
      return;
    }
    result.oncomplete = (status) => this.#complete(status);
    const status = result.writeStatus;
    if (status !== null && status !== undefined) {
      result.writeStatus = null;
      this.#complete(status);
    }
  }

  #complete(status) {
    this.#pending--;
    if (this.#closed) return;
    if (status !== 0) {
      this.unpipe();
      return;
    }
    if (!this.#reading && !this.#eof) {
      this.#reading = true;
      this.source.readStart();
    }
    if (this.#eof && this.#pending === 0) this.unpipe();
  }
}

return { StreamPipe };
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let host = host_object(scope)?;
    let factory = scope.compile_function(
        &["host"],
        STREAM_PIPE_SOURCE,
        &ScriptOptions::new("node:internal/nurt/stream_pipe").strict(),
    )?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[host])?;
    let class = scope.get_named(members, "StreamPipe")?;
    scope.set_named(exports, "StreamPipe", class)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
