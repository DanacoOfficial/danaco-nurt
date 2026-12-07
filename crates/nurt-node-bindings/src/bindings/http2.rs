// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/http2.rs
// Responsibility:   The internalBinding('http2') binding: the constants, settings buffers and helpers that node:http2 reads at load time; HTTP/2 sessions are not available.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.8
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
//! Creating a session (`new Http2Session`) fails with
//! `ERR_METHOD_NOT_IMPLEMENTED`: the binding has no HTTP/2 protocol engine.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

/// The members of the binding. It is the body of a function without
/// parameters that returns the exports.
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
class Http2Session {
  constructor() {
    const error = new Error('The http2 session is not implemented');
    error.code = 'ERR_METHOD_NOT_IMPLEMENTED';
    throw error;
  }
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
  setCallbackFunctions() {},
  Http2Session,
  kBitfield: 0,
  kSessionPriorityListenerCount: 1,
  kSessionFrameErrorListenerCount: 2,
  kSessionMaxInvalidFrames: 3,
  kSessionMaxRejectedStreams: 4,
  kSessionUint8FieldCount: 5,
  kSessionHasRemoteSettingsListeners: 0,
  kSessionRemoteSettingsIsUpToDate: 1,
  kSessionHasPingListeners: 2,
  kSessionHasAltsvcListeners: 3,
};
"##;

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(&[], HTTP2_SOURCE, &ScriptOptions::new("node:internal/nurt/http2").strict())?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[])?;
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
