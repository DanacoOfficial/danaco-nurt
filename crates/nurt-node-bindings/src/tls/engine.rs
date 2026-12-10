// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/engine.rs
// Responsibility:   The TlsEngine class that the TLSWrap of tls_wrap drives: the script-facing side of a TLS session.
// Dependencies:     nurt_js, crate::tls::session, crate::tls::certificate, crate::tls::secure_context
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `TlsEngine` class.
//!
//! The class wraps one [`Session`]. The `TLSWrap` of `internalBinding('tls_wrap')`
//! is written in JavaScript; it reads ciphertext from the underlying stream,
//! passes it to `feed`, writes what `output` returns to the underlying stream
//! and delivers what `plain` returns to the reader of the socket.
//!
//! | Method | Use |
//! |---|---|
//! | `new TlsEngine(context, isServer)` | a session over a native `SecureContext` |
//! | `setServername`, `setAlpn`, `setVerifyMode`, `setSniContext`, `enableCertCb`, `enableAlpnCb` | configuration before the handshake |
//! | `clientAlpn()`, `selectAlpn(offset)` | the protocols a ClientHello offers (a `Buffer` in the wire form, or `null`) and the choice of the `ALPNCallback`, by the offset of the protocol, or a negative number to reject all |
//! | `start()` | starts a client; returns the flags |
//! | `feed(bytes)`, `helloDone()` | advance the session; return the flags |
//! | `write(bytes)`, `shutdown()` | application data and `close_notify` |
//! | `output()`, `plain()` | the bytes for the peer (a `Buffer`) and the decrypted data (an `ArrayBuffer`), or `null` |
//! | `failure()`, `verifyError()` | `{ code, reason, message }` or `null` |
//! | `servername()`, `protocol()`, `cipher()`, `alpn()` | the negotiated values |
//! | `enableKeylog()`, `keylog()` | the key log of the handshake: an array of `Buffer`s, one line of the NSS key log format each, or `null` |
//! | `ephemeralKeyInfo()` | `{ type, name, size }` of the key exchange, `{}` when it is not described |
//! | `exportKeyingMaterial(length, label, context)` | a `Buffer` of keying material (RFC 5705), or `null` before the handshake is done |
//! | `hasPeerCertificate()`, `peerCertificate(detailed)` | the certificate of the peer |
//! | `close()` | releases the session |
//!
//! The flags are `1` handshake done, `2` the peer closed, `4` the ClientHello
//! of a server arrived, `8` the connection failed.

use std::cell::RefCell;
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, JsResult, MemberSpec, Scope, ScopeExt, Value, ValueKind,
    native_fn,
};

use crate::bindings::fs::codec;
use crate::errors;
use crate::tls::certificate::{CertInfo, KeyInfo, describe, info_access};
use crate::tls::secure_context::{bytes_arg, context_of};
use crate::tls::session::{CLIENT_HELLO, FAILED, HANDSHAKE_DONE, PEER_CLOSED, Session};
use crate::tls::verify::is_self_signed;

struct EngineHandle {
    session: RefCell<Session>,
}

/// Returns the engine handle wrapped in the given value.
fn engine_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<EngineHandle>> {
    if !matches!(scope.kind(value), ValueKind::Object) {
        return Err(errors::invalid_this("TlsEngine"));
    }
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<EngineHandle>().ok())
        .ok_or_else(|| errors::invalid_this("TlsEngine"))
}

/// Constructs the engine from the context given as the first argument.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = call.arg(scope, 0);
    let Some(context) = context_of(scope, context)? else {
        return Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_TLS_INVALID_CONTEXT",
            "context must be a SecureContext",
        ));
    };
    let server = call.arg(scope, 1);
    let server = scope.to_boolean(server);
    scope.wrap(
        call.this,
        Rc::new(EngineHandle {
            session: RefCell::new(Session::new(context, server)),
        }),
    )?;
    Ok(call.this)
}

/// Returns the given flags as a number value.
fn flags(scope: &mut dyn Scope, value: u32) -> JsResult<Value> {
    Ok(scope.number(f64::from(value)))
}

/// Parses the length-prefixed list of the application protocols.
fn parse_alpn(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut protocols = Vec::new();
    let mut index = 0;
    while let Some(length) = bytes.get(index).copied() {
        let end = index + 1 + usize::from(length);
        match bytes.get(index + 1..end) {
            Some(name) => protocols.push(name.to_vec()),
            None => break,
        }
        index = end;
    }
    protocols
}

/// Sets the server name of the engine.
fn set_servername(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    engine.session.borrow_mut().set_servername(&name);
    Ok(scope.undefined())
}

/// Sets the application protocols offered by the engine.
fn set_alpn(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let value = call.arg(scope, 0);
    let bytes = bytes_arg(scope, value, "ALPNProtocols")?;
    engine.session.borrow_mut().set_alpn(parse_alpn(&bytes));
    Ok(scope.undefined())
}

/// Sets the certificate verification mode of the engine.
fn set_verify_mode(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let request = call.arg(scope, 0);
    let request = scope.to_boolean(request);
    engine.session.borrow_mut().set_request_cert(request);
    Ok(scope.undefined())
}

/// Sets the context used after the server name is known.
fn set_sni_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let value = call.arg(scope, 0);
    if let Some(context) = context_of(scope, value)? {
        engine.session.borrow_mut().set_sni_context(context);
    }
    Ok(scope.undefined())
}

/// Enables the certificate callback of the engine.
fn enable_cert_cb(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    engine.session.borrow_mut().set_cert_callback(true);
    Ok(scope.undefined())
}

/// `enableAlpnCb()`: makes a server stop at a ClientHello that offers
/// protocols, so that `clientAlpn()` and `selectAlpn(offset)` choose one.
fn enable_alpn_cb(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    engine.session.borrow_mut().set_alpn_callback(true);
    Ok(scope.undefined())
}

/// `clientAlpn()`: the protocols of the ClientHello in the wire form of the
/// extension, as a `Buffer`, or `null` when the client offered none.
fn client_alpn(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let wire = engine.session.borrow().client_alpn_wire();
    match wire {
        Some(bytes) => codec::make_buffer(scope, bytes),
        None => Ok(scope.null()),
    }
}

/// Returns the offset in the wire form of the offered protocols that a number
/// of the script names, or `None` for a negative number, a fraction and a
/// number that no extension of a ClientHello can reach.
fn alpn_offset(number: f64) -> Option<usize> {
    format!("{number}").parse::<u16>().ok().map(usize::from)
}

/// `selectAlpn(offset)`: accepts the offered protocol that starts at `offset`
/// of the wire form; a negative or an unknown offset rejects all of them.
fn select_alpn(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let value = call.arg(scope, 0);
    let offset = alpn_offset(scope.to_number(value)?);
    engine.session.borrow_mut().select_alpn(offset);
    Ok(scope.undefined())
}

/// `enableKeylog()`: keeps the key log of the handshake for `keylog()`.
fn enable_keylog(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    engine.session.borrow_mut().enable_key_log();
    Ok(scope.undefined())
}

/// `keylog()`: the lines of the key log written since the last call, as an
/// array of `Buffer`s, or `null` when there is none.
fn keylog(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let lines = engine.session.borrow().take_key_log();
    if lines.is_empty() {
        return Ok(scope.null());
    }
    let mut values = Vec::with_capacity(lines.len());
    for line in lines {
        values.push(codec::make_buffer(scope, line)?);
    }
    scope.new_array_from(&values)
}

/// Starts the handshake of the engine.
fn start(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let result = engine.session.borrow_mut().start();
    flags(scope, result)
}

/// Feeds the bytes received from the peer to the engine.
fn feed(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let value = call.arg(scope, 0);
    let bytes = bytes_arg(scope, value, "data")?;
    let result = engine.session.borrow_mut().feed(&bytes);
    flags(scope, result)
}

/// Signals that the client hello callback has finished.
fn hello_done(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let result = engine.session.borrow_mut().client_hello_done();
    flags(scope, result)
}

/// Writes the application data to the engine.
fn write(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let value = call.arg(scope, 0);
    let bytes = bytes_arg(scope, value, "data")?;
    engine.session.borrow_mut().write_plain(&bytes);
    Ok(scope.undefined())
}

/// Shuts down the engine.
fn shutdown(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    engine.session.borrow_mut().shutdown();
    Ok(scope.undefined())
}

/// Returns the bytes that the engine has produced for the peer.
fn output(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let bytes = engine.session.borrow_mut().take_output();
    if bytes.is_empty() {
        return Ok(scope.null());
    }
    codec::make_buffer(scope, bytes)
}

/// Returns the plain data that the engine has decrypted.
fn plain(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let bytes = engine.session.borrow_mut().take_plain();
    if bytes.is_empty() {
        return Ok(scope.null());
    }
    scope.new_array_buffer_from_vec(bytes)
}

/// Builds the object that describes the problem with the given code and reason.
fn problem_object(
    scope: &mut dyn Scope,
    code: &str,
    reason: &str,
    message: &str,
) -> JsResult<Value> {
    let object = scope.new_object()?;
    scope.set_string(object, "code", code)?;
    scope.set_string(object, "reason", reason)?;
    scope.set_string(object, "message", message)?;
    Ok(object)
}

/// Returns the object that describes the failure of the engine.
fn failure(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let found = engine.session.borrow().failure().cloned();
    match found {
        Some(found) => problem_object(scope, &found.code, &found.reason, &found.message),
        None => Ok(scope.null()),
    }
}

/// Returns the object that describes the certificate verification error.
fn verify_error(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let found = engine.session.borrow().verify_failure();
    match found {
        Some(found) => problem_object(scope, found.code, found.reason, found.reason),
        None => Ok(scope.null()),
    }
}

/// Returns the text as a string value, or null when it is absent.
fn text_or_null(scope: &mut dyn Scope, text: Option<&str>) -> JsResult<Value> {
    match text {
        Some(text) => scope.string(text),
        None => Ok(scope.null()),
    }
}

/// Returns the server name of the engine.
fn servername(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let name = engine.session.borrow().servername().map(str::to_owned);
    text_or_null(scope, name.as_deref())
}

/// Returns the negotiated protocol version.
fn protocol(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let name = engine.session.borrow().protocol();
    text_or_null(scope, name)
}

/// Returns the negotiated cipher.
fn cipher(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let names = engine.session.borrow().cipher();
    let protocol = engine.session.borrow().protocol();
    let (Some((name, standard)), Some(protocol)) = (names, protocol) else {
        return Ok(scope.null());
    };
    let object = scope.new_object()?;
    scope.set_string(object, "name", name)?;
    scope.set_string(object, "standardName", standard)?;
    scope.set_string(object, "version", protocol)?;
    Ok(object)
}

/// `ephemeralKeyInfo()`: an object with the `type`, the `name` and the `size`
/// of the key exchange of the handshake, empty when the key exchange is not
/// described (before the handshake, or a hybrid group).
fn ephemeral_key_info(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let info = engine.session.borrow().key_exchange();
    let object = scope.new_object()?;
    if let Some((kind, name, size)) = info {
        scope.set_string(object, "type", kind)?;
        if let Some(name) = name {
            scope.set_string(object, "name", name)?;
        }
        scope.set_number(object, "size", f64::from(size))?;
    }
    Ok(object)
}

/// Returns the negotiated application protocol.
fn alpn(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let negotiated = engine.session.borrow().alpn_protocol();
    match negotiated {
        Some(name) => {
            let text = String::from_utf8_lossy(&name).into_owned();
            scope.string(&text)
        }
        None => Ok(scope.boolean(false)),
    }
}

/// Largest `length` of `exportKeyingMaterial`: the length of the output of
/// the key derivation of TLS 1.3 is a field of two bytes (RFC 8446, section
/// 7.1), so a longer request cannot be answered and is refused before any
/// memory is reserved for it.
pub(crate) const MAX_KEYING_MATERIAL: f64 = 65_535.0;

/// Why a `length` of `exportKeyingMaterial` is refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LengthError {
    /// The number is not an integer (a fraction, `NaN` or an infinity).
    NotInteger,
    /// The integer is below 1 or above [`MAX_KEYING_MATERIAL`].
    OutOfRange,
}

/// Checks the `length` of `exportKeyingMaterial` and returns it as a count of
/// bytes: an integer from 1 to [`MAX_KEYING_MATERIAL`].
pub(crate) fn check_keying_length(number: f64) -> Result<usize, LengthError> {
    if !number.is_finite() || number.fract() != 0.0 {
        return Err(LengthError::NotInteger);
    }
    if !(1.0..=MAX_KEYING_MATERIAL).contains(&number) {
        return Err(LengthError::OutOfRange);
    }
    Ok(num_traits::AsPrimitive::<usize>::as_(number))
}

/// The `length` argument of `exportKeyingMaterial`. A value that is not a
/// number throws `ERR_INVALID_ARG_TYPE`; a number that is not an integer or
/// lies outside the range of [`check_keying_length`] throws
/// `ERR_OUT_OF_RANGE`, as Node.js does.
fn keying_length(scope: &mut dyn Scope, value: Value) -> JsResult<usize> {
    let Some(number) = scope.as_number(value) else {
        return Err(errors::invalid_arg_type(
            scope,
            "length",
            &["number"],
            value,
        ));
    };
    check_keying_length(number).map_err(|refusal| {
        let range = match refusal {
            LengthError::NotInteger => "an integer",
            LengthError::OutOfRange => ">= 1 && <= 65535",
        };
        errors::out_of_range("length", range, &number.to_string())
    })
}

/// `exportKeyingMaterial(length, label, context)`: a `Buffer` of `length`
/// bytes derived from the session, or `null` when the session cannot derive it.
/// A `length` that is not an integer from 1 to 65535 throws.
fn export_keying_material(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let length = call.arg(scope, 0);
    let length = keying_length(scope, length)?;
    let label = call.arg(scope, 1);
    let label = scope.to_rust_string(label)?;
    let context = call.arg(scope, 2);
    let context = match scope.kind(context) {
        ValueKind::Undefined | ValueKind::Null => None,
        _ => Some(bytes_arg(scope, context, "context")?),
    };
    let derived = engine.session.borrow().export_keying_material(
        length,
        label.as_bytes(),
        context.as_deref(),
    );
    match derived {
        Some(bytes) => codec::make_buffer(scope, bytes),
        None => Ok(scope.null()),
    }
}

/// Returns whether the peer has presented a certificate.
fn has_peer_certificate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let present = !engine.session.borrow().peer_certificates().is_empty();
    Ok(scope.boolean(present))
}

/// An object of attributes; a repeated key becomes an array.
fn attributes_object(scope: &mut dyn Scope, attributes: &[(String, String)]) -> JsResult<Value> {
    let object = scope.new_object_with_prototype(None)?;
    let mut seen: Vec<&str> = Vec::new();
    for (name, _) in attributes {
        if seen.contains(&name.as_str()) {
            continue;
        }
        seen.push(name);
        let values: Vec<&String> = attributes
            .iter()
            .filter(|(other, _)| other == name)
            .map(|(_, value)| value)
            .collect();
        if let [single] = values.as_slice() {
            scope.set_string(object, name, single)?;
        } else {
            let mut items = Vec::new();
            for value in values {
                items.push(scope.string(value)?);
            }
            let array = scope.new_array_from(&items)?;
            scope.set_named(object, name, array)?;
        }
    }
    Ok(object)
}

/// The object of `getPeerCertificate()` and `X509Certificate.toLegacyObject()`.
/// As in Node, it always has the same keys in the same order, and a key without
/// a value holds `undefined`.
pub(crate) fn certificate_object(scope: &mut dyn Scope, info: &CertInfo) -> JsResult<Value> {
    let object = scope.new_object()?;
    let undefined = scope.undefined();
    for name in [
        "subject",
        "issuer",
        "subjectaltname",
        "infoAccess",
        "ca",
        "modulus",
        "exponent",
        "pubkey",
        "bits",
        "valid_from",
        "valid_to",
        "fingerprint",
        "fingerprint256",
        "fingerprint512",
        "ext_key_usage",
        "serialNumber",
        "raw",
        "asn1Curve",
        "nistCurve",
    ] {
        scope.set_named(object, name, undefined)?;
    }
    let subject = attributes_object(scope, &info.subject)?;
    scope.set_named(object, "subject", subject)?;
    let issuer = attributes_object(scope, &info.issuer)?;
    scope.set_named(object, "issuer", issuer)?;
    if let Some(names) = &info.alt_names {
        scope.set_string(object, "subjectaltname", names)?;
    }
    // `translatePeerCertificate` of the library turns the text into an object.
    let access = info_access(&info.raw);
    if !access.is_empty() {
        let lines: Vec<String> = access
            .iter()
            .map(|(method, uri)| format!("{method}:{uri}"))
            .collect();
        scope.set_string(object, "infoAccess", &lines.join("\n"))?;
    }
    scope.set_bool(object, "ca", info.ca)?;
    match &info.key {
        KeyInfo::Rsa {
            modulus,
            exponent,
            bits,
            der,
        } => {
            scope.set_string(object, "modulus", modulus)?;
            scope.set_number(object, "bits", f64::from(*bits))?;
            scope.set_string(object, "exponent", exponent)?;
            let key = codec::make_buffer(scope, der.clone())?;
            scope.set_named(object, "pubkey", key)?;
        }
        KeyInfo::Ec {
            bits,
            asn1_curve,
            nist_curve,
            point,
        } => {
            scope.set_number(object, "bits", f64::from(*bits))?;
            let key = codec::make_buffer(scope, point.clone())?;
            scope.set_named(object, "pubkey", key)?;
            scope.set_string(object, "asn1Curve", asn1_curve)?;
            scope.set_string(object, "nistCurve", nist_curve)?;
        }
        KeyInfo::Other => {}
    }
    scope.set_string(object, "valid_from", &info.valid_from)?;
    scope.set_string(object, "valid_to", &info.valid_to)?;
    scope.set_string(object, "fingerprint", &info.fingerprint)?;
    scope.set_string(object, "fingerprint256", &info.fingerprint256)?;
    scope.set_string(object, "fingerprint512", &info.fingerprint512)?;
    if !info.ext_key_usage.is_empty() {
        let mut items = Vec::new();
        for oid in &info.ext_key_usage {
            items.push(scope.string(oid)?);
        }
        let array = scope.new_array_from(&items)?;
        scope.set_named(object, "ext_key_usage", array)?;
    }
    scope.set_string(object, "serialNumber", &info.serial)?;
    let raw = codec::make_buffer(scope, info.raw.clone())?;
    scope.set_named(object, "raw", raw)?;
    Ok(object)
}

/// Returns the certificate presented by the peer.
fn peer_certificate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    let detailed = call.arg(scope, 0);
    let detailed = scope.to_boolean(detailed);
    let chain = engine.session.borrow().peer_certificates();
    let mut infos = Vec::new();
    for der in &chain {
        match describe(der.as_ref()) {
            Some(info) => infos.push(info),
            None => break,
        }
        if !detailed {
            break;
        }
    }
    let mut next: Option<Value> = None;
    let mut first = None;
    for (index, info) in infos.iter().enumerate().rev() {
        let object = certificate_object(scope, info)?;
        if detailed {
            match next {
                Some(issuer) => scope.set_named(object, "issuerCertificate", issuer)?,
                None if chain
                    .get(index)
                    .is_some_and(|der| is_self_signed(der.as_ref())) =>
                {
                    scope.set_named(object, "issuerCertificate", object)?;
                }
                None => {}
            }
        }
        next = Some(object);
        first = Some(object);
    }
    match first {
        Some(object) => Ok(object),
        None => Ok(scope.undefined()),
    }
}

/// Closes the engine.
fn close(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let engine = engine_of(scope, call.this)?;
    engine.session.borrow_mut().close();
    Ok(scope.undefined())
}

/// Defines `TlsEngine` and the flag constants on `exports`.
pub(crate) fn register(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    let methods: [(&str, nurt_js::NativeFn); 28] = [
        ("setServername", native_fn(set_servername)),
        ("setAlpn", native_fn(set_alpn)),
        ("setVerifyMode", native_fn(set_verify_mode)),
        ("setSniContext", native_fn(set_sni_context)),
        ("enableCertCb", native_fn(enable_cert_cb)),
        ("enableAlpnCb", native_fn(enable_alpn_cb)),
        ("clientAlpn", native_fn(client_alpn)),
        ("selectAlpn", native_fn(select_alpn)),
        ("enableKeylog", native_fn(enable_keylog)),
        ("keylog", native_fn(keylog)),
        ("start", native_fn(start)),
        ("feed", native_fn(feed)),
        ("helloDone", native_fn(hello_done)),
        ("write", native_fn(write)),
        ("shutdown", native_fn(shutdown)),
        ("output", native_fn(output)),
        ("plain", native_fn(plain)),
        ("failure", native_fn(failure)),
        ("verifyError", native_fn(verify_error)),
        ("servername", native_fn(servername)),
        ("protocol", native_fn(protocol)),
        ("cipher", native_fn(cipher)),
        ("alpn", native_fn(alpn)),
        ("ephemeralKeyInfo", native_fn(ephemeral_key_info)),
        ("exportKeyingMaterial", native_fn(export_keying_material)),
        ("hasPeerCertificate", native_fn(has_peer_certificate)),
        ("peerCertificate", native_fn(peer_certificate)),
        ("close", native_fn(close)),
    ];
    let mut spec = ClassSpec::new("TlsEngine", 2, native_fn(construct));
    for (name, callback) in methods {
        spec = spec.with_member(MemberSpec::method(name, callback));
    }
    let class = scope.new_class(spec)?;
    scope.set_named(exports, "TlsEngine", class)?;
    scope.set_number(exports, "TLS_HANDSHAKE_DONE", f64::from(HANDSHAKE_DONE))?;
    scope.set_number(exports, "TLS_PEER_CLOSED", f64::from(PEER_CLOSED))?;
    scope.set_number(exports, "TLS_CLIENT_HELLO", f64::from(CLIENT_HELLO))?;
    scope.set_number(exports, "TLS_FAILED", f64::from(FAILED))?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
