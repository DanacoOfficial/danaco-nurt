// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/secure_context.rs
// Responsibility:   The SecureContext class of internalBinding('crypto'): the script-facing side of the TLS context state.
// Dependencies:     nurt_js, crate::tls::context, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `SecureContext` class.
//!
//! `lib/internal/tls/common.js` creates a native `SecureContext`, calls `init`
//! and `lib/internal/tls/secure-context.js` configures it with the methods
//! below. The state is a [`ContextData`] that a connection reads when it
//! starts. The methods that Node implements with OpenSSL features that rustls
//! has no counterpart for (Diffie-Hellman parameters, signature algorithm
//! lists, session tickets, certificate revocation lists) accept their
//! arguments and keep the defaults; the engines and
//! certificate compression throw `ERR_METHOD_NOT_IMPLEMENTED`; `loadPKCS12`
//! reads the bundle with `p12-keystore`.

use std::cell::RefCell;
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, JsResult, MemberSpec, Scope, ScopeExt, Value, ValueKind,
    native_fn,
};

use crate::bindings::fs::codec;
use crate::errors;
use crate::tls::context::ContextData;
use crate::tls::pem::OsslError;
use crate::tls::pkcs12;
use crate::tls::session::SharedContext;

/// The object behind a native `SecureContext`.
pub(crate) struct ContextHandle {
    /// The shared state.
    pub(crate) data: SharedContext,
}

/// The context behind `value`, if it is a native `SecureContext`.
pub(crate) fn context_of(scope: &mut dyn Scope, value: Value) -> JsResult<Option<SharedContext>> {
    if !matches!(scope.kind(value), ValueKind::Object) {
        return Ok(None);
    }
    Ok(scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<ContextHandle>().ok())
        .map(|handle| handle.data.clone()))
}

/// Returns the context wrapped in the receiver of the call.
fn this_context(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<SharedContext> {
    context_of(scope, call.this)?.ok_or_else(|| errors::invalid_this("SecureContext"))
}

/// The thrown error of a failure of the PEM parser or of the context.
pub(crate) fn ossl_thrown(error: OsslError) -> nurt_js::Thrown {
    errors::node_error(ErrorKind::Error, error.code, error.message)
}

/// The bytes of a string (as UTF-8) or of a view.
pub(crate) fn bytes_arg(scope: &mut dyn Scope, value: Value, name: &str) -> JsResult<Vec<u8>> {
    if matches!(scope.kind(value), ValueKind::String) {
        return Ok(scope.to_rust_string(value)?.into_bytes());
    }
    let mut out = Vec::new();
    if scope.with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes)) {
        return Ok(out);
    }
    Err(errors::invalid_arg_type(
        scope,
        name,
        &["string", "Buffer", "TypedArray", "DataView"],
        value,
    ))
}

/// Constructs the secure context from the arguments of the call.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let data: SharedContext = Rc::new(RefCell::new(ContextData::new()));
    scope.wrap(call.this, Rc::new(ContextHandle { data }))?;
    Ok(call.this)
}

/// Converts the given value into a protocol version when it is a number.
fn version_of(scope: &mut dyn Scope, value: Value) -> Option<u32> {
    scope
        .as_number(value)
        .map(num_traits::AsPrimitive::<u32>::as_)
}

/// Initializes the context with the protocol method given in the arguments.
fn init(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let protocol = call.arg(scope, 0);
    let min = call.arg(scope, 1);
    let max = call.arg(scope, 2);
    let (mut min, mut max) = (version_of(scope, min), version_of(scope, max));
    if let Some(name) = scope.as_string(protocol) {
        let pinned = match name.as_str() {
            "TLSv1_method" | "TLSv1_client_method" | "TLSv1_server_method" => Some(0x0301),
            "TLSv1_1_method" | "TLSv1_1_client_method" | "TLSv1_1_server_method" => Some(0x0302),
            "TLSv1_2_method" | "TLSv1_2_client_method" | "TLSv1_2_server_method" => Some(0x0303),
            "TLSv1_3_method" | "TLSv1_3_client_method" | "TLSv1_3_server_method" => Some(0x0304),
            _ => None,
        };
        if pinned.is_some() {
            (min, max) = (pinned, pinned);
        }
    }
    context.borrow_mut().set_versions(min, max);
    Ok(scope.undefined())
}

/// Sets the option flags of the context.
fn set_options(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let options = scope
        .as_number(value)
        .map_or(0, num_traits::AsPrimitive::<u32>::as_);
    context.borrow_mut().set_options(options);
    Ok(scope.undefined())
}

/// Sets the list of the allowed ciphers of the context.
fn set_ciphers(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let list = scope.to_rust_string(value)?;
    context.borrow_mut().set_cipher_list(&list);
    Ok(scope.undefined())
}

/// Sets the list of the allowed TLS 1.3 cipher suites of the context.
fn set_cipher_suites(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let list = scope.to_rust_string(value)?;
    context.borrow_mut().set_cipher_suites(&list);
    Ok(scope.undefined())
}

/// Returns the minimum or the maximum protocol version of the context.
fn get_proto(scope: &mut dyn Scope, call: &CallInfo<'_>, max: bool) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let version = if max {
        context.borrow().max_version()
    } else {
        context.borrow().min_version()
    };
    Ok(scope.number(f64::from(version)))
}

/// Sets the minimum or the maximum protocol version of the context.
fn set_proto(scope: &mut dyn Scope, call: &CallInfo<'_>, max: bool) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let version = version_of(scope, value);
    if max {
        context.borrow_mut().set_versions(None, version);
    } else {
        context.borrow_mut().set_versions(version, None);
    }
    Ok(scope.undefined())
}

/// Adds the trusted certificate authority certificate to the context.
fn add_ca_cert(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let bytes = bytes_arg(scope, value, "ca")?;
    context.borrow_mut().add_ca(&bytes).map_err(ossl_thrown)?;
    Ok(scope.undefined())
}

/// Adds the root certificates to the context.
fn add_root_certs(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    context.borrow_mut().add_default_roots();
    Ok(scope.undefined())
}

/// Sets the certificate chain of the context.
fn set_cert(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let bytes = bytes_arg(scope, value, "cert")?;
    context.borrow_mut().set_cert(&bytes).map_err(ossl_thrown)?;
    Ok(scope.undefined())
}

/// Sets the private key of the context.
fn set_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let bytes = bytes_arg(scope, value, "key")?;
    let pass = call.arg(scope, 1);
    let passphrase = scope.as_string(pass);
    context
        .borrow_mut()
        .set_key(&bytes, passphrase.as_deref())
        .map_err(ossl_thrown)?;
    Ok(scope.undefined())
}

/// `loadPKCS12(bundle, passphrase)`: takes the key, the chain and the trusted
/// certificates of a PKCS#12 bundle.
fn load_pkcs12(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let context = this_context(scope, call)?;
    let value = call.arg(scope, 0);
    let bytes = bytes_arg(scope, value, "pfx")?;
    let pass = call.arg(scope, 1);
    let passphrase = scope.as_string(pass).unwrap_or_default();
    let bundle = pkcs12::parse(&bytes, &passphrase).map_err(ossl_thrown)?;
    context
        .borrow_mut()
        .set_bundle(bundle)
        .map_err(ossl_thrown)?;
    Ok(scope.undefined())
}

/// Returns the session ticket keys of the context.
fn ticket_keys(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let mut keys = vec![0_u8; 48];
    getrandom::fill(&mut keys).ok();
    codec::make_buffer(scope, keys)
}

/// Returns the function that reports the named operation as unavailable.
fn unavailable(name: &'static str) -> nurt_js::NativeFn {
    native_fn(move |_scope: &mut dyn Scope, _call: &CallInfo<'_>| {
        Err(errors::method_not_implemented(name))
    })
}

/// Accepts the call and returns without any effect.
fn accepted(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Defines `SecureContext` on `exports`.
pub(crate) fn register(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    let spec = ClassSpec::new("SecureContext", 0, native_fn(construct))
        .with_member(MemberSpec::method("init", native_fn(init)))
        .with_member(MemberSpec::method("setOptions", native_fn(set_options)))
        .with_member(MemberSpec::method("setCiphers", native_fn(set_ciphers)))
        .with_member(MemberSpec::method(
            "setCipherSuites",
            native_fn(set_cipher_suites),
        ))
        .with_member(MemberSpec::method(
            "getMinProto",
            native_fn(|scope, call| get_proto(scope, call, false)),
        ))
        .with_member(MemberSpec::method(
            "getMaxProto",
            native_fn(|scope, call| get_proto(scope, call, true)),
        ))
        .with_member(MemberSpec::method(
            "setMinProto",
            native_fn(|scope, call| set_proto(scope, call, false)),
        ))
        .with_member(MemberSpec::method(
            "setMaxProto",
            native_fn(|scope, call| set_proto(scope, call, true)),
        ))
        .with_member(MemberSpec::method("addCACert", native_fn(add_ca_cert)))
        .with_member(MemberSpec::method(
            "addRootCerts",
            native_fn(add_root_certs),
        ))
        .with_member(MemberSpec::method("setCert", native_fn(set_cert)))
        .with_member(MemberSpec::method("setKey", native_fn(set_key)))
        .with_member(MemberSpec::method("getTicketKeys", native_fn(ticket_keys)))
        .with_member(MemberSpec::method("loadPKCS12", native_fn(load_pkcs12)))
        .with_member(MemberSpec::method(
            "setClientCertEngine",
            unavailable("SecureContext.setClientCertEngine"),
        ))
        .with_member(MemberSpec::method(
            "setEngineKey",
            unavailable("SecureContext.setEngineKey"),
        ));
    let spec = accepted_members(spec);
    let class = scope.new_class(spec)?;
    scope.set_named(exports, "SecureContext", class)
}

/// Adds the methods that accept their arguments and keep the defaults.
fn accepted_members(mut spec: ClassSpec) -> ClassSpec {
    for name in [
        "setAllowPartialTrustChain",
        "setSigalgs",
        "setECDHCurve",
        "setDHParam",
        "addCRL",
        "setSessionIdContext",
        "setSessionTimeout",
        "setTicketKeys",
        "setCertificateCompression",
        "setFreeListLength",
        "enableTicketKeyCallback",
        "getCertificate",
        "getIssuer",
        "close",
    ] {
        spec = spec.with_member(MemberSpec::method(name, native_fn(accepted)));
    }
    spec
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
