// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/http2.rs
// Responsibility:   The internalBinding('http2') binding: the constants, settings buffers and helpers of node:http2, and the Http2Session and Http2Stream handles on the h2 engine.
// Dependencies:     nurt_js, crate::environment, crate::h2engine, crate::bindings::stream_wrap
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `http2` binding.
//!
//! `node:http2` and the modules of `internal/http2` read this binding when they
//! load; `undici` and build tools load `node:http2` without opening a session.
//! The binding provides:
//!
//! * `constants`: the header names (`HTTP2_HEADER_*`), the methods
//!   (`HTTP2_METHOD_*`), the status codes (`HTTP_STATUS_*`), the codes and
//!   identifiers of nghttp2 (`NGHTTP2_*`), the default settings and the padding
//!   strategies, with the values of Node;
//! * `nameForErrorCode`, `nghttp2ErrorString`;
//! * the shared arrays `settingsBuffer`, `optionsBuffer`, `sessionState` and
//!   `streamState`, `refreshDefaultSettings` and `packSettings`, so that
//!   `http2.getDefaultSettings()` and `http2.getPackedSettings()` work;
//! * the field indices `kBitfield` to `kSessionHasAltsvcListeners`.
//!
//! `Http2Session` and `Http2Stream` are written in JavaScript on the `H2Engine`
//! class of [`crate::h2engine`], which drives the `h2` crate over byte buffers.
//! A session takes over the stream handle of its socket (`consume`): the data
//! that the handle reads goes to the engine, and the bytes of the engine are
//! written to the handle, so the same code serves a plain TCP socket (`h2c`)
//! and a TLS socket (`h2` by ALPN). The engine reports what happens as a list
//! of events, and the session turns each event into the call of the callbacks
//! that `lib/internal/http2/core.js` registers with `setCallbackFunctions`.
//!
//! Not implemented: server push (`pushPromise` answers an error code),
//! priorities, `ALTSVC` and `ORIGIN` frames, sending a file with `respondWithFD`
//! and changing the settings of a running connection (`settings()` is
//! acknowledged at once and the settings that were given at the start apply).

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::bindings::stream_wrap::state_array;
use crate::environment::Environment;

/// The members of the binding. It is the body of a function with the
/// parameters `H2Engine`, `state` (the shared `streamBaseState`) and `UV_EOF`
/// that returns the exports.
pub const HTTP2_SOURCE: &str = r##"
'use strict';
const constants = { __proto__: null };
const headers = [
  ':status', ':method', ':authority', ':scheme', ':path', ':protocol',
  'accept-encoding', 'accept-language', 'accept-ranges', 'accept', 'access-control-allow-credentials',
  'access-control-allow-headers', 'access-control-allow-methods', 'access-control-allow-origin',
  'access-control-expose-headers', 'access-control-request-headers', 'access-control-request-method',
  'age', 'authorization', 'cache-control', 'connection', 'content-disposition', 'content-encoding',
  'content-length', 'content-type', 'cookie', 'date', 'etag', 'forwarded', 'host', 'if-modified-since',
  'if-none-match', 'if-range', 'last-modified', 'link', 'location', 'range', 'referer', 'server', 'set-cookie',
  'strict-transport-security', 'transfer-encoding', 'te', 'upgrade-insecure-requests', 'upgrade', 'user-agent',
  'vary', 'x-content-type-options', 'x-frame-options', 'keep-alive', 'proxy-connection', 'x-xss-protection',
  'alt-svc', 'content-security-policy', 'early-data', 'expect-ct', 'origin', 'purpose', 'timing-allow-origin',
  'x-forwarded-for', 'priority', 'accept-charset', 'access-control-max-age', 'allow', 'content-language',
  'content-location', 'content-md5', 'content-range', 'dnt', 'expect', 'expires', 'from', 'if-match',
  'if-unmodified-since', 'max-forwards', 'prefer', 'proxy-authenticate', 'proxy-authorization', 'refresh',
  'retry-after', 'trailer', 'tk', 'via', 'warning', 'www-authenticate', 'http2-settings',
];
for (const name of headers) {
  constants['HTTP2_HEADER_' + name.replace(/^:/, '').replace(/-/g, '_').toUpperCase()] = name;
}
const methods = [
  'ACL', 'BASELINE-CONTROL', 'BIND', 'CHECKIN', 'CHECKOUT', 'CONNECT', 'COPY', 'DELETE', 'GET', 'HEAD', 'LABEL',
  'LINK', 'LOCK', 'MERGE', 'MKACTIVITY', 'MKCALENDAR', 'MKCOL', 'MKREDIRECTREF', 'MKWORKSPACE', 'MOVE', 'OPTIONS',
  'ORDERPATCH', 'PATCH', 'POST', 'PRI', 'PROPFIND', 'PROPPATCH', 'PUT', 'REBIND', 'REPORT', 'SEARCH', 'TRACE',
  'UNBIND', 'UNCHECKOUT', 'UNLINK', 'UNLOCK', 'UPDATE', 'UPDATEREDIRECTREF', 'VERSION-CONTROL',
];
for (const name of methods) constants['HTTP2_METHOD_' + name.replace(/-/g, '_')] = name;
const statuses = {
  CONTINUE: 100, SWITCHING_PROTOCOLS: 101, PROCESSING: 102, EARLY_HINTS: 103, OK: 200, CREATED: 201,
  ACCEPTED: 202, NON_AUTHORITATIVE_INFORMATION: 203, NO_CONTENT: 204, RESET_CONTENT: 205, PARTIAL_CONTENT: 206,
  MULTI_STATUS: 207, ALREADY_REPORTED: 208, IM_USED: 226, MULTIPLE_CHOICES: 300, MOVED_PERMANENTLY: 301,
  FOUND: 302, SEE_OTHER: 303, NOT_MODIFIED: 304, USE_PROXY: 305, TEMPORARY_REDIRECT: 307,
  PERMANENT_REDIRECT: 308, BAD_REQUEST: 400, UNAUTHORIZED: 401, PAYMENT_REQUIRED: 402, FORBIDDEN: 403,
  NOT_FOUND: 404, METHOD_NOT_ALLOWED: 405, NOT_ACCEPTABLE: 406, PROXY_AUTHENTICATION_REQUIRED: 407,
  REQUEST_TIMEOUT: 408, CONFLICT: 409, GONE: 410, LENGTH_REQUIRED: 411, PRECONDITION_FAILED: 412,
  PAYLOAD_TOO_LARGE: 413, URI_TOO_LONG: 414, UNSUPPORTED_MEDIA_TYPE: 415, RANGE_NOT_SATISFIABLE: 416,
  EXPECTATION_FAILED: 417, TEAPOT: 418, MISDIRECTED_REQUEST: 421, UNPROCESSABLE_ENTITY: 422, LOCKED: 423,
  FAILED_DEPENDENCY: 424, TOO_EARLY: 425, UPGRADE_REQUIRED: 426, PRECONDITION_REQUIRED: 428,
  TOO_MANY_REQUESTS: 429, REQUEST_HEADER_FIELDS_TOO_LARGE: 431, UNAVAILABLE_FOR_LEGAL_REASONS: 451,
  INTERNAL_SERVER_ERROR: 500, NOT_IMPLEMENTED: 501, BAD_GATEWAY: 502, SERVICE_UNAVAILABLE: 503,
  GATEWAY_TIMEOUT: 504, HTTP_VERSION_NOT_SUPPORTED: 505, VARIANT_ALSO_NEGOTIATES: 506, INSUFFICIENT_STORAGE: 507,
  LOOP_DETECTED: 508, BANDWIDTH_LIMIT_EXCEEDED: 509, NOT_EXTENDED: 510, NETWORK_AUTHENTICATION_REQUIRED: 511,
};
for (const name of Object.keys(statuses)) constants['HTTP_STATUS_' + name] = statuses[name];
const errorNames = [
  'NGHTTP2_NO_ERROR', 'NGHTTP2_PROTOCOL_ERROR', 'NGHTTP2_INTERNAL_ERROR', 'NGHTTP2_FLOW_CONTROL_ERROR',
  'NGHTTP2_SETTINGS_TIMEOUT', 'NGHTTP2_STREAM_CLOSED', 'NGHTTP2_FRAME_SIZE_ERROR', 'NGHTTP2_REFUSED_STREAM',
  'NGHTTP2_CANCEL', 'NGHTTP2_COMPRESSION_ERROR', 'NGHTTP2_CONNECT_ERROR', 'NGHTTP2_ENHANCE_YOUR_CALM',
  'NGHTTP2_INADEQUATE_SECURITY', 'NGHTTP2_HTTP_1_1_REQUIRED',
];
errorNames.forEach((name, code) => { constants[name] = code; });
Object.assign(constants, {
  NGHTTP2_ERR_FRAME_SIZE_ERROR: -522,
  NGHTTP2_SESSION_SERVER: 0,
  NGHTTP2_SESSION_CLIENT: 1,
  NGHTTP2_STREAM_STATE_IDLE: 1,
  NGHTTP2_STREAM_STATE_OPEN: 2,
  NGHTTP2_STREAM_STATE_RESERVED_LOCAL: 3,
  NGHTTP2_STREAM_STATE_RESERVED_REMOTE: 4,
  NGHTTP2_STREAM_STATE_HALF_CLOSED_LOCAL: 5,
  NGHTTP2_STREAM_STATE_HALF_CLOSED_REMOTE: 6,
  NGHTTP2_STREAM_STATE_CLOSED: 7,
  NGHTTP2_FLAG_NONE: 0,
  NGHTTP2_FLAG_END_STREAM: 1,
  NGHTTP2_FLAG_END_HEADERS: 4,
  NGHTTP2_FLAG_ACK: 1,
  NGHTTP2_FLAG_PADDED: 8,
  NGHTTP2_FLAG_PRIORITY: 32,
  DEFAULT_SETTINGS_HEADER_TABLE_SIZE: 4096,
  DEFAULT_SETTINGS_ENABLE_PUSH: 1,
  DEFAULT_SETTINGS_MAX_CONCURRENT_STREAMS: 4294967295,
  DEFAULT_SETTINGS_INITIAL_WINDOW_SIZE: 65535,
  DEFAULT_SETTINGS_MAX_FRAME_SIZE: 16384,
  DEFAULT_SETTINGS_MAX_HEADER_LIST_SIZE: 65535,
  DEFAULT_SETTINGS_ENABLE_CONNECT_PROTOCOL: 0,
  MAX_MAX_FRAME_SIZE: 16777215,
  MIN_MAX_FRAME_SIZE: 16384,
  MAX_INITIAL_WINDOW_SIZE: 2147483647,
  NGHTTP2_SETTINGS_HEADER_TABLE_SIZE: 1,
  NGHTTP2_SETTINGS_ENABLE_PUSH: 2,
  NGHTTP2_SETTINGS_MAX_CONCURRENT_STREAMS: 3,
  NGHTTP2_SETTINGS_INITIAL_WINDOW_SIZE: 4,
  NGHTTP2_SETTINGS_MAX_FRAME_SIZE: 5,
  NGHTTP2_SETTINGS_MAX_HEADER_LIST_SIZE: 6,
  NGHTTP2_SETTINGS_ENABLE_CONNECT_PROTOCOL: 8,
  PADDING_STRATEGY_NONE: 0,
  PADDING_STRATEGY_ALIGNED: 1,
  PADDING_STRATEGY_MAX: 2,
  PADDING_STRATEGY_CALLBACK: 1,
  NGHTTP2_DEFAULT_WEIGHT: 16,
  NGHTTP2_HCAT_REQUEST: 0,
  NGHTTP2_HCAT_RESPONSE: 1,
  NGHTTP2_HCAT_PUSH_RESPONSE: 2,
  NGHTTP2_HCAT_HEADERS: 3,
  NGHTTP2_NV_FLAG_NONE: 0,
  NGHTTP2_NV_FLAG_NO_INDEX: 1,
  NGHTTP2_ERR_DEFERRED: -508,
  NGHTTP2_ERR_STREAM_ID_NOT_AVAILABLE: -509,
  NGHTTP2_ERR_INVALID_ARGUMENT: -501,
  NGHTTP2_ERR_STREAM_CLOSED: -510,
  NGHTTP2_ERR_NOMEM: -901,
  STREAM_OPTION_EMPTY_PAYLOAD: 1,
  STREAM_OPTION_GET_TRAILERS: 2,
});
const nameForErrorCode = errorNames.slice();
const errorStrings = {
  [-501]: 'Invalid argument',
  [-508]: 'Data transfer deferred',
  [-509]: 'No more Stream ID available',
  [-510]: 'Stream was already closed or invalid',
  [-522]: 'The length of the frame is invalid',
  [-901]: 'Out of memory',
};
const nghttp2ErrorString = (code) => errorStrings[code] || 'Unknown error code';
const settingsBuffer = new Uint32Array(64);
const optionsBuffer = new Uint32Array(32);
const sessionState = new Float64Array(16);
const streamState = new Float64Array(8);
const defaults = [
  [1, constants.DEFAULT_SETTINGS_HEADER_TABLE_SIZE],
  [2, constants.DEFAULT_SETTINGS_ENABLE_PUSH],
  [4, constants.DEFAULT_SETTINGS_INITIAL_WINDOW_SIZE],
  [5, constants.DEFAULT_SETTINGS_MAX_FRAME_SIZE],
  [3, constants.DEFAULT_SETTINGS_MAX_CONCURRENT_STREAMS],
  [6, constants.DEFAULT_SETTINGS_MAX_HEADER_LIST_SIZE],
  [8, constants.DEFAULT_SETTINGS_ENABLE_CONNECT_PROTOCOL],
];
const kFlagsIndex = 7;
const refreshDefaultSettings = () => {
  let flags = 0;
  defaults.forEach(([, value], index) => {
    settingsBuffer[index] = value;
    flags |= 1 << index;
  });
  settingsBuffer[kFlagsIndex] = flags;
};
const packSettings = () => {
  const flags = settingsBuffer[kFlagsIndex];
  const bytes = [];
  defaults.forEach(([id], index) => {
    if ((flags & (1 << index)) === 0) return;
    const value = settingsBuffer[index] >>> 0;
    bytes.push((id >> 8) & 0xff, id & 0xff, (value >>> 24) & 0xff, (value >>> 16) & 0xff, (value >>> 8) & 0xff, value & 0xff);
  });
  const extra = settingsBuffer[kFlagsIndex + 1] >>> 0;
  for (let i = 0; i < extra; i++) {
    const id = settingsBuffer[kFlagsIndex + 2 + i * 2] >>> 0;
    const value = settingsBuffer[kFlagsIndex + 3 + i * 2] >>> 0;
    bytes.push((id >> 8) & 0xff, id & 0xff, (value >>> 24) & 0xff, (value >>> 16) & 0xff, (value >>> 8) & 0xff, value & 0xff);
  }
  const B = globalThis.Buffer;
  return typeof B === 'function' ? B.from(bytes) : new Uint8Array(bytes);
};
let callbacks = {};
const kBytesWritten = 2;
const kLastWriteErr = 3;
const B = () => globalThis.Buffer;

// Parses the header list of `buildNgHeaderString`: `name NUL value NUL flag`.
function parseHeaders(list) {
  const text = list[0];
  const out = [];
  let position = 0;
  while (position < text.length) {
    const nameEnd = text.indexOf('\0', position);
    if (nameEnd < 0) break;
    const valueEnd = text.indexOf('\0', nameEnd + 1);
    if (valueEnd < 0) break;
    out.push(text.slice(position, nameEnd), text.slice(nameEnd + 1, valueEnd));
    position = valueEnd + 2;
  }
  return out;
}

class Http2Stream {
  constructor(session, id) {
    this.session_ = session;
    this.streamId_ = id;
    this.isStreamBase = true;
    this.onread = null;
    this.queue_ = [];
    this.reading_ = false;
    this.wantTrailers_ = false;
    this.bytesRead = 0;
    this.bytesWritten = 0;
  }

  id() { return this.streamId_; }
  getAsyncId() { return 0; }
  getProviderType() { return 0; }
  get fd() { return -1; }
  get writeQueueSize() { return 0; }
  useUserBuffer() {}
  priority() { return 0; }
  destroy() { this.session_.streams_.delete(this.streamId_); this.queue_.length = 0; }
  hasRef() { return true; }
  ref() {}
  unref() {}

  readStart() {
    this.reading_ = true;
    this.flush_();
    return 0;
  }

  readStop() {
    this.reading_ = false;
    return 0;
  }

  push_(chunk) {
    this.queue_.push(chunk);
    this.flush_();
  }

  flush_() {
    while (this.reading_ && this.queue_.length > 0 && typeof this.onread === 'function') {
      const chunk = this.queue_.shift();
      if (chunk === null) {
        state[0] = UV_EOF;
        this.onread(undefined);
      } else {
        state[0] = chunk.byteLength;
        state[1] = 0;
        this.bytesRead += chunk.byteLength;
        this.onread(chunk);
      }
    }
  }

  write_(bytes) {
    const code = this.session_.engine_.data(this.streamId_, bytes, false);
    state[kBytesWritten] = code < 0 ? 0 : bytes.byteLength;
    state[kLastWriteErr] = code < 0 ? code : 0;
    this.bytesWritten += bytes.byteLength;
    this.session_.drain_();
    return code < 0 ? code : 0;
  }

  writeBuffer(req, buffer) { return this.write_(buffer); }
  writeUtf8String(req, text) { return this.write_(B().from(text, 'utf8')); }
  writeAsciiString(req, text) { return this.write_(B().from(text, 'latin1')); }
  writeLatin1String(req, text) { return this.write_(B().from(text, 'latin1')); }
  writeUcs2String(req, text) { return this.write_(B().from(text, 'utf16le')); }

  writev(req, chunks, allBuffers) {
    const parts = [];
    if (allBuffers) {
      for (let i = 0; i < chunks.length; i++) parts.push(chunks[i]);
    } else {
      for (let i = 0; i < chunks.length; i += 2) {
        parts.push(typeof chunks[i] === 'string' ? B().from(chunks[i], chunks[i + 1]) : chunks[i]);
      }
    }
    return this.write_(B().concat(parts));
  }

  shutdown() {
    if (this.wantTrailers_) {
      Promise.resolve().then(() => {
        if (typeof callbacks.trailers === 'function') callbacks.trailers.call(this);
      });
    } else {
      this.session_.engine_.data(this.streamId_, B().alloc(0), true);
      this.session_.drain_();
    }
    return 1;
  }

  respond(list, options) {
    this.wantTrailers_ = (options & 2) !== 0;
    const code = this.session_.engine_.respond(this.streamId_, parseHeaders(list), (options & 1) !== 0);
    this.session_.drain_();
    return code;
  }

  info(list) {
    const code = this.session_.engine_.info(this.streamId_, parseHeaders(list));
    this.session_.drain_();
    return code;
  }

  trailers(list) {
    const code = this.session_.engine_.trailers(this.streamId_, parseHeaders(list));
    this.session_.drain_();
    return code;
  }

  pushPromise() { return -501; }

  rstStream(code) {
    this.session_.engine_.reset(this.streamId_, code);
    this.session_.drain_();
  }

  refreshState() {
    streamState[0] = 2;
    streamState[1] = 16;
    streamState[2] = 0;
    streamState[3] = 0;
    streamState[4] = 0;
    streamState[5] = 65535;
  }
}

class Http2Session {
  constructor(type) {
    this.type_ = type;
    this.fields = new Uint8Array(12);
    this.engine_ = null;
    this.socket_ = null;
    this.streams_ = new Map();
    this.pings_ = [];
    this.graceful_ = false;
    this.destroyed_ = false;
    this.chunksSentSinceLastWrite = 0;
  }

  getAsyncId() { return 0; }
  ref() {}
  unref() {}
  hasPendingData() { return false; }
  updateChunksSent() { return 0; }
  setNextStreamID() { return true; }
  setLocalWindowSize() { return 0; }
  origin() {}
  altsvc() {}
  setGracefulClose() { this.graceful_ = true; this.checkGraceful_(); }

  consume(handle) {
    this.socket_ = handle;
    this.previousRead_ = handle.onread;
    handle.onread = (buffer) => this.onSocketRead_(buffer);
    handle.readStart();
  }

  ensureEngine_() {
    if (this.engine_ !== null) return this.engine_;
    const flags = settingsBuffer[7];
    const options = {};
    const names = ['headerTableSize', 'enablePush', 'initialWindowSize', 'maxFrameSize', 'maxConcurrentStreams',
      'maxHeaderListSize', 'enableConnectProtocol'];
    names.forEach((name, index) => {
      if ((flags & (1 << index)) !== 0) options[name] = settingsBuffer[index];
    });
    this.engine_ = new H2Engine(this.type_ === 0, options);
    this.drain_();
    return this.engine_;
  }

  onSocketRead_(buffer) {
    const count = state[0];
    if (this.destroyed_) return;
    const engine = this.ensureEngine_();
    if (count > 0) {
      engine.feed(new Uint8Array(buffer, 0, count));
    } else if (count < 0) {
      engine.closeInput();
    }
    this.drain_();
    // The end of the stream also reaches the socket, which then ends and closes.
    if (count < 0 && typeof this.previousRead_ === 'function') {
      state[0] = count;
      this.previousRead_.call(this.socket_, undefined);
    }
  }

  receive(buffer) {
    this.ensureEngine_().feed(buffer);
    this.drain_();
  }

  // Writes what the engine produced and delivers its events, until both are empty.
  drain_() {
    if (this.engine_ === null || this.draining_) return;
    this.draining_ = true;
    try {
      for (let round = 0; round < 16; round++) {
        const output = this.engine_.output();
        if (output !== null && this.socket_ !== null) this.socket_.writeBuffer({}, output);
        const events = this.engine_.events();
        if (events.length === 0 && output === null) break;
        for (const event of events) this.dispatch_(event);
        if (this.destroyed_) break;
      }
    } finally {
      this.draining_ = false;
    }
    this.checkGraceful_();
  }

  checkGraceful_() {
    if (this.graceful_ && !this.destroyed_ && this.engine_ !== null && this.engine_.streamCount() === 0 &&
        typeof this.ongracefulclosecomplete === 'function') {
      this.graceful_ = false;
      this.ongracefulclosecomplete();
    }
  }

  dispatch_(event) {
    switch (event.type) {
      case 'headers': {
        let stream = this.streams_.get(event.id);
        if (stream === undefined) {
          stream = new Http2Stream(this, event.id);
          this.streams_.set(event.id, stream);
        }
        callbacks.headers.call(this, stream, event.id, event.category, event.end ? 1 : 0, event.headers, []);
        break;
      }
      case 'data': {
        const stream = this.streams_.get(event.id);
        if (stream !== undefined) stream.push_(event.data);
        break;
      }
      case 'end': {
        const stream = this.streams_.get(event.id);
        if (stream !== undefined) stream.push_(null);
        break;
      }
      case 'trailers': {
        const stream = this.streams_.get(event.id);
        if (stream !== undefined) callbacks.headers.call(this, stream, event.id, 3, 1, event.headers, []);
        break;
      }
      case 'close': {
        const stream = this.streams_.get(event.id);
        if (stream !== undefined) {
          this.streams_.delete(event.id);
          callbacks.streamClose.call(stream, event.code, event.peer);
        }
        break;
      }
      case 'ping': {
        const pending = this.pings_.shift();
        if (pending !== undefined) pending.callback(true, Date.now() - pending.start, event.payload);
        break;
      }
      case 'settings':
        callbacks.settings.call(this);
        break;
      case 'goaway':
      case 'error':
        callbacks.goaway.call(this, event.type === 'error' && event.code === 0 ? 2 : event.code, 0, undefined);
        break;
      default:
        break;
    }
  }

  settings(callback) {
    this.ensureEngine_();
    Promise.resolve().then(() => callback(true, 0));
    return true;
  }

  localSettings() { this.fillSettings_(); }
  remoteSettings() { this.fillSettings_(); }

  fillSettings_() {
    const values = [4096, 1, 65535, 16384, 4294967295, 65535, 0];
    values.forEach((value, index) => { settingsBuffer[index] = value; });
    settingsBuffer[7] = 127;
    settingsBuffer[8] = 0;
  }

  refreshState() {
    sessionState[0] = 65535;
    sessionState[1] = 0;
    sessionState[2] = 1;
    sessionState[3] = 65535;
    sessionState[4] = 0;
    sessionState[5] = 65535;
    sessionState[6] = 0;
    sessionState[7] = 0;
    sessionState[8] = 0;
  }

  request(list, options) {
    const engine = this.ensureEngine_();
    const id = engine.request(parseHeaders(list), (options & 1) !== 0);
    if (id < 0) return id;
    const stream = new Http2Stream(this, id);
    stream.wantTrailers_ = (options & 2) !== 0;
    this.streams_.set(id, stream);
    this.drain_();
    return stream;
  }

  goaway(code) {
    if (this.engine_ !== null) {
      this.engine_.goaway(code);
      this.drain_();
    }
  }

  ping(payload, callback) {
    if (this.engine_ === null || !this.engine_.ping()) return false;
    this.pings_.push({ callback, start: Date.now() });
    this.drain_();
    return true;
  }

  destroy() {
    if (this.destroyed_) return;
    this.destroyed_ = true;
    if (this.engine_ !== null) {
      this.engine_.shutdown();
      this.drain_();
    }
    // The socket reads for itself again, so that it sees the end of the connection.
    if (this.socket_ !== null) this.socket_.onread = this.previousRead_;
    this.streams_.clear();
    Promise.resolve().then(() => {
      if (typeof this.ondone === 'function') this.ondone();
    });
  }
}

function setCallbackFunctions(internalError, priority, settings, ping, headers, frameError, goaway, altsvc, origin,
  trailers, streamClose) {
  callbacks = { internalError, priority, settings, ping, headers, frameError, goaway, altsvc, origin, trailers, streamClose };
}
return {
  constants,
  nameForErrorCode,
  nghttp2ErrorString,
  settingsBuffer,
  optionsBuffer,
  sessionState,
  streamState,
  refreshDefaultSettings,
  packSettings,
  setCallbackFunctions,
  Http2Session,
  kBitfield: 0,
  kSessionPriorityListenerCount: 1,
  kSessionFrameErrorListenerCount: 2,
  kSessionMaxInvalidFrames: 4,
  kSessionMaxRejectedStreams: 8,
  kSessionUint8FieldCount: 12,
  kSessionHasRemoteSettingsListeners: 0,
  kSessionRemoteSettingsIsUpToDate: 1,
  kSessionHasPingListeners: 2,
  kSessionHasAltsvcListeners: 3,
};
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let engine_exports = scope.new_object()?;
    crate::h2engine::register(scope, engine_exports)?;
    let engine_class = scope.get_named(engine_exports, "H2Engine")?;
    let state = state_array(scope)?;
    let factory = scope.compile_function(
        &["H2Engine", "state", "UV_EOF"],
        HTTP2_SOURCE,
        &ScriptOptions::new("node:internal/nurt/http2").strict(),
    )?;
    let receiver = scope.undefined();
    let eof = scope.number(f64::from(crate::uv::UV_EOF));
    let members = scope.call(factory, receiver, &[engine_class, state, eof])?;
    for name in [
        "constants",
        "nameForErrorCode",
        "nghttp2ErrorString",
        "settingsBuffer",
        "optionsBuffer",
        "sessionState",
        "streamState",
        "refreshDefaultSettings",
        "packSettings",
        "setCallbackFunctions",
        "Http2Session",
        "kBitfield",
        "kSessionPriorityListenerCount",
        "kSessionFrameErrorListenerCount",
        "kSessionMaxInvalidFrames",
        "kSessionMaxRejectedStreams",
        "kSessionUint8FieldCount",
        "kSessionHasRemoteSettingsListeners",
        "kSessionRemoteSettingsIsUpToDate",
        "kSessionHasPingListeners",
        "kSessionHasAltsvcListeners",
    ] {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
