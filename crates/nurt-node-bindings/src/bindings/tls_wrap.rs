// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/tls_wrap.rs
// Responsibility:   The internalBinding('tls_wrap') binding: the TLSWrap stream that runs TLS over another stream with the rustls engine.
// Dependencies:     nurt_js, crate::environment, crate::tls::engine, crate::bindings::stream_wrap
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `tls_wrap` binding.
//!
//! `TLSWrap` is the stream that `lib/internal/tls/wrap.js` puts between a
//! socket and its transport: `wrap(handle, context, isServer)` returns a stream
//! that reads ciphertext from `handle` (a TCP or pipe handle), writes ciphertext
//! to it and presents plaintext to its own reader, with the methods of
//! `StreamBase` and the TLS methods of Node (`start`, `verifyError`,
//! `getPeerCertificate`, `getProtocol`, `getALPNNegotiatedProtocol`, ...).
//!
//! The class is written in JavaScript on top of the `TlsEngine` class of
//! `crate::tls::engine`, which holds the rustls session. The stream follows
//! the contract of `stream_base_commons`: it reports reads through
//! `streamBaseState` and `onread`, completes writes synchronously (a write
//! method returns 0 or a negative error code) and returns 1 from `shutdown`.
//! The handshake runs on the loop thread, inside the callbacks of the
//! transport; no thread is added.
//!
//! Not implemented: TLS session resumption and tickets (`getSession` returns
//! `undefined`), OCSP stapling, renegotiation and pre-shared keys.
//! The key log (`enableKeylogCallback`) gives every line of the NSS key log
//! format to `onkeylog`, from which the `tls` module emits the event `keylog`. Constructing `TLSWrap` directly fails with
//! `ERR_ILLEGAL_CONSTRUCTOR`.
//! The `ALPNCallback` of a server (`enableALPNCb`) stops the handshake at a
//! ClientHello that offers protocols, calls `ALPNCallback` with the offered
//! protocols in the wire form and accepts the protocol at the offset it
//! returns; `undefined` rejects them all with the alert `no_application_protocol`.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::bindings::stream_wrap::state_array;
use crate::environment::Environment;
use crate::tls::engine;

/// The `TLSWrap` class. It is the body of a function with the parameters
/// `Engine`, `state`, `UV_EOF`, `UV_EBADF` and the four flags of the engine,
/// and it returns `{ TLSWrap, wrap }`.
const TLS_WRAP_SOURCE: &str = r##"
'use strict';
const kReadBytesOrError = 0;
const kArrayBufferOffset = 1;
const kBytesWritten = 2;
const kLastWriteErr = 3;
const kConstruct = Symbol('nurt.tls.construct');

function makeError(problem) {
  const error = new Error(problem.message);
  error.code = problem.code;
  error.reason = problem.reason;
  error.library = 'SSL routines';
  return error;
}

function notImplemented(name) {
  const error = new Error('The ' + name + ' method is not implemented');
  error.code = 'ERR_METHOD_NOT_IMPLEMENTED';
  return error;
}

class TLSWrap {
  constructor(token, source, context, isServer) {
    if (token !== kConstruct) {
      const error = new TypeError('Illegal constructor');
      error.code = 'ERR_ILLEGAL_CONSTRUCTOR';
      throw error;
    }
    this._engine = new Engine(context, isServer);
    this._isServer = !!isServer;
    this._source = source;
    this._queue = [];
    this._eofCode = UV_EOF;
    this._wantRead = false;
    this._delivering = false;
    this._scheduled = false;
    this._started = false;
    this._closed = false;
    this.isStreamBase = true;
    this.onread = null;
    this.bytesRead = 0;
    this.bytesWritten = 0;
    this.sni_context = undefined;
    this._alpnCallback = false;
    source.onread = (buffer) => this._onSourceRead(buffer);
  }

  get fd() {
    return this._source.fd === undefined ? -1 : this._source.fd;
  }

  get writeQueueSize() {
    return 0;
  }

  // `net.Socket` copies the flag of the transport (true for an accepted
  // socket that already reads) and sets it with every readStart and readStop.
  get reading() {
    return this._wantRead;
  }

  set reading(value) {
    this._wantRead = !!value;
    if (this._wantRead) this._schedule();
  }

  getAsyncId() {
    return typeof this._source.getAsyncId === 'function' ? this._source.getAsyncId() : 0;
  }

  getProviderType() {
    return typeof this._source.getProviderType === 'function' ? this._source.getProviderType() : 0;
  }

  hasRef() {
    return typeof this._source.hasRef === 'function' ? this._source.hasRef() : true;
  }

  useUserBuffer() {}

  readStart() {
    this._wantRead = true;
    const code = this._source.readStart();
    this._schedule();
    return typeof code === 'number' ? code : 0;
  }

  readStop() {
    this._wantRead = false;
    return 0;
  }

  close(callback) {
    this.destroySSL();
    return this._source.close(callback);
  }

  destroySSL() {
    this._closed = true;
    this._queue.length = 0;
    if (this._engine !== null) {
      this._engine.close();
      this._engine = null;
    }
  }

  // Data from the transport.
  _onSourceRead(buffer) {
    const count = state[kReadBytesOrError];
    if (this._closed || this._engine === null) return;
    if (count > 0) {
      this._process(this._engine.feed(new Uint8Array(buffer, 0, count)));
    } else if (count < 0) {
      this._eofCode = count;
      this._queue.push(null);
      this._deliver();
    }
  }

  receive(buffer) {
    if (this._engine !== null) this._process(this._engine.feed(buffer));
  }

  // Sends the bytes that the engine produced to the transport.
  _send() {
    const engine = this._engine;
    if (engine === null) return UV_EBADF;
    const output = engine.output();
    if (output === null) return 0;
    const code = this._source.writeBuffer({}, output);
    return typeof code === 'number' ? code : 0;
  }

  _process(flags) {
    const engine = this._engine;
    if (engine === null) return;
    this._send();
    this._emitKeylog();
    if ((flags & FLAG_HELLO) !== 0) {
      this._clientHello();
      if (this._engine === null) return;
    }
    if ((flags & FLAG_HANDSHAKE) !== 0) {
      if (typeof this.onhandshakedone === 'function') this.onhandshakedone();
      if (this._engine === null) return;
    }
    this._collect();
    if (this._engine === null) return;
    if ((flags & FLAG_FAILED) !== 0) {
      const problem = this._engine.failure();
      if (problem !== null && typeof this.onerror === 'function') this.onerror(makeError(problem));
      return;
    }
    if ((flags & FLAG_CLOSED) !== 0) {
      this._eofCode = UV_EOF;
      this._queue.push(null);
      this._deliver();
    }
  }

  // The lines of the key log to the handler that the tls module sets.
  _emitKeylog() {
    const lines = this._engine.keylog();
    if (lines === null || typeof this.onkeylog !== 'function') return;
    for (const line of lines) this.onkeylog(line);
  }

  // The `ALPNCallback` of the server chooses among the protocols of the
  // ClientHello: it returns the offset of the chosen protocol in the wire form
  // of the list, or `undefined` to reject them all.
  _chooseAlpn() {
    const offered = this._engine.clientAlpn();
    if (offered === null || typeof this.ALPNCallback !== 'function') return;
    const offset = this.ALPNCallback(offered);
    if (this._engine !== null) this._engine.selectAlpn(offset === undefined ? -1 : offset);
  }

  _clientHello() {
    if (this._alpnCallback) {
      this._chooseAlpn();
      if (this._engine === null) return;
    }
    const name = this._engine.servername();
    if (typeof this.oncertcb === 'function') {
      this.oncertcb({ servername: name === null ? undefined : name, OCSPRequest: undefined });
    } else {
      this.certCbDone();
    }
  }

  _collect() {
    for (;;) {
      const engine = this._engine;
      if (engine === null) return;
      const chunk = engine.plain();
      if (chunk === null) break;
      this._queue.push(chunk);
    }
    this._deliver();
  }

  _schedule() {
    if (this._scheduled || this._queue.length === 0) return;
    this._scheduled = true;
    Promise.resolve().then(() => {
      this._scheduled = false;
      this._deliver();
    });
  }

  _deliver() {
    if (this._delivering) return;
    this._delivering = true;
    try {
      while (this._wantRead && !this._closed && this._queue.length > 0) {
        const chunk = this._queue.shift();
        if (chunk === null) {
          state[kReadBytesOrError] = this._eofCode;
          this.onread(undefined);
          break;
        }
        state[kReadBytesOrError] = chunk.byteLength;
        state[kArrayBufferOffset] = 0;
        this.bytesRead += chunk.byteLength;
        this.onread(chunk);
      }
    } finally {
      this._delivering = false;
    }
  }

  // Writes.
  _write(bytes) {
    const engine = this._engine;
    if (engine === null) {
      state[kBytesWritten] = 0;
      state[kLastWriteErr] = UV_EBADF;
      return UV_EBADF;
    }
    engine.write(bytes);
    const code = this._send();
    this.bytesWritten += bytes.byteLength;
    state[kBytesWritten] = bytes.byteLength;
    state[kLastWriteErr] = code;
    return code;
  }

  writeBuffer(req, buffer) {
    return this._write(buffer);
  }

  writeUtf8String(req, text) {
    return this._write(globalThis.Buffer.from(text, 'utf8'));
  }

  writeAsciiString(req, text) {
    return this._write(globalThis.Buffer.from(text, 'latin1'));
  }

  writeLatin1String(req, text) {
    return this._write(globalThis.Buffer.from(text, 'latin1'));
  }

  writeUcs2String(req, text) {
    return this._write(globalThis.Buffer.from(text, 'utf16le'));
  }

  writev(req, chunks, allBuffers) {
    const parts = [];
    if (allBuffers) {
      for (let index = 0; index < chunks.length; index++) parts.push(chunks[index]);
    } else {
      for (let index = 0; index < chunks.length; index += 2) {
        const chunk = chunks[index];
        parts.push(typeof chunk === 'string' ? globalThis.Buffer.from(chunk, chunks[index + 1]) : chunk);
      }
    }
    return this._write(globalThis.Buffer.concat(parts));
  }

  shutdown(req) {
    if (this._engine !== null) {
      this._engine.shutdown();
      this._send();
    }
    return this._source.shutdown(req);
  }

  // The TLS methods.
  start() {
    if (this._started || this._engine === null) return;
    this._started = true;
    this._process(this._engine.start());
  }

  setVerifyMode(requestCert, rejectUnauthorized) {
    this._engine.setVerifyMode(requestCert, rejectUnauthorized);
  }

  setALPNProtocols(protocols) {
    this._engine.setAlpn(protocols);
  }

  setServername(name) {
    this._engine.setServername(name);
  }

  getServername() {
    if (this._engine === null) return false;
    const name = this._engine.servername();
    return name === null ? false : name;
  }

  enableCertCb() {
    this._engine.enableCertCb();
  }

  certCbDone() {
    const engine = this._engine;
    if (engine === null) return;
    if (this.sni_context) engine.setSniContext(this.sni_context);
    this._process(engine.helloDone());
  }

  clientHelloDone() {
    if (this._engine !== null) this._process(this._engine.helloDone());
  }

  enableTrace() {}
  enableKeylogCallback() {
    if (this._engine !== null) this._engine.enableKeylog();
  }
  enableSessionCallbacks() {}
  enableALPNCb() {
    this._alpnCallback = true;
    if (this._engine !== null) this._engine.enableAlpnCb();
  }
  loadSession() {}
  newSessionDone() {}
  setOCSPResponse() {}
  requestOCSP() {}
  writesIssuedByPrevListenerDone() {}
  setKeyCert() {}

  setMaxSendFragment() {
    return 0;
  }

  // The TLS library of the host never renegotiates, as OpenSSL does not for
  // TLS 1.3 or when the peer does not allow it.
  renegotiate() {
    throw makeError({
      message: 'error:0A000153:SSL routines::no renegotiation',
      code: 'ERR_SSL_NO_RENEGOTIATION',
      reason: 'no renegotiation',
    });
  }

  exportKeyingMaterial(length, label, context) {
    const material = this._engine.exportKeyingMaterial(length, label, context);
    if (material === null) {
      const error = new Error('TLS socket connection must be securely established');
      error.code = 'ERR_TLS_INVALID_STATE';
      throw error;
    }
    return material;
  }

  getALPNNegotiatedProtocol() {
    return this._engine === null ? false : this._engine.alpn();
  }

  getProtocol() {
    return this._engine === null ? null : this._engine.protocol();
  }

  getCipher() {
    return this._engine === null ? null : this._engine.cipher();
  }

  // Node.js describes the ephemeral key on a client socket only.
  getEphemeralKeyInfo() {
    if (this._engine === null || this._isServer) return null;
    return this._engine.ephemeralKeyInfo();
  }

  getSharedSigalgs() {
    return [];
  }

  getFinished() {
    return undefined;
  }

  getPeerFinished() {
    return undefined;
  }

  getSession() {
    return undefined;
  }

  setSession() {}

  getTLSTicket() {
    return undefined;
  }

  isSessionReused() {
    return false;
  }

  verifyError() {
    if (this._engine === null) return null;
    const problem = this._engine.verifyError();
    if (problem === null) return null;
    const error = new Error(problem.message);
    error.code = problem.code;
    error.reason = problem.reason;
    return error;
  }

  hasPeerCertificate() {
    return this._engine !== null && this._engine.hasPeerCertificate();
  }

  getPeerCertificate(detailed) {
    return this._engine === null ? undefined : this._engine.peerCertificate(!!detailed);
  }

  getCertificate() {
    return undefined;
  }

  getPeerX509Certificate() {
    return undefined;
  }

  getX509Certificate() {
    return undefined;
  }
}

function wrap(handle, context, isServer) {
  return new TLSWrap(kConstruct, handle, context, isServer);
}

return { TLSWrap, wrap };
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let engine_exports = scope.new_object()?;
    engine::register(scope, engine_exports)?;
    let engine_class = scope.get_named(engine_exports, "TlsEngine")?;
    let state = state_array(scope)?;
    let factory = scope.compile_function(
        &[
            "Engine",
            "state",
            "UV_EOF",
            "UV_EBADF",
            "FLAG_HANDSHAKE",
            "FLAG_CLOSED",
            "FLAG_HELLO",
            "FLAG_FAILED",
        ],
        TLS_WRAP_SOURCE,
        &ScriptOptions::new("node:internal/nurt/tls_wrap").strict(),
    )?;
    let receiver = scope.undefined();
    let eof = scope.number(f64::from(crate::uv::UV_EOF));
    let badf = scope.number(f64::from(
        crate::uv::code_of_name("EBADF").unwrap_or(crate::uv::UV_UNKNOWN),
    ));
    let handshake = scope.get_named(engine_exports, "TLS_HANDSHAKE_DONE")?;
    let closed = scope.get_named(engine_exports, "TLS_PEER_CLOSED")?;
    let hello = scope.get_named(engine_exports, "TLS_CLIENT_HELLO")?;
    let failed = scope.get_named(engine_exports, "TLS_FAILED")?;
    let members = scope.call(
        factory,
        receiver,
        &[
            engine_class,
            state,
            eof,
            badf,
            handshake,
            closed,
            hello,
            failed,
        ],
    )?;
    let class = scope.get_named(members, "TLSWrap")?;
    let wrap = scope.get_named(members, "wrap")?;
    scope.set_named(exports, "TLSWrap", class)?;
    scope.set_named(exports, "wrap", wrap)?;
    let no_trace = scope.boolean(false);
    scope.set_named(exports, "HAVE_SSL_TRACE", no_trace)?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
