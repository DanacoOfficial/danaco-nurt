// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/crypto.rs
// Responsibility:   The internalBinding('crypto') binding: hashes, HMAC, PBKDF2, random bytes, secret keys and the key classes.
// Dependencies:     nurt_js, md-5, sha1, sha2, getrandom, crate::environment, crate::errors, crate::bindings::buffer
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `crypto` binding.
//!
//! The binding gives `lib/crypto.js` and the modules of
//! `lib/internal/crypto` what they need to load and the operations that
//! build tools use most:
//!
//! | Export | Use |
//! |---|---|
//! | `Hash` | `createHash`, `hash`, `copy()`: `md5`, `sha1`, `sha224`, `sha256`, `sha384`, `sha512`, `sha512-224`, `sha512-256` (case-insensitive, `RSA-` prefix and `SHA-256` forms accepted) |
//! | `Hmac` | `createHmac` with the same digests |
//! | `oneShotDigest` | `crypto.hash()` |
//! | `PBKDF2Job` | `pbkdf2`, `pbkdf2Sync` |
//! | `RandomBytesJob`, `randomFillSync`, `secureBuffer` | `randomBytes`, `randomFill`, `randomUUID`, `getRandomValues` |
//! | `timingSafeEqual` | constant-time comparison |
//! | `KeyObjectHandle`, `createNativeKeyObjectClass`, `getKeyObjectSlots`, `isKeyObject` | secret keys of `createSecretKey` and HMAC keys |
//! | `createCryptoKeyClass`, `getCryptoKeySlots`, `isCryptoKey` | the `CryptoKey` class |
//! | `createX509CertificateClass` | the `X509Certificate` class; its constructor throws |
//! | `getHashes`, `getCiphers`, `getCurves`, `getMacs`, `getCachedAliases` | the lists |
//!
//! Ciphers, asymmetric keys, signatures, Diffie-Hellman, scrypt, HKDF, prime
//! generation, X.509 parsing and the operations of `crypto.subtle` beyond
//! digests are not implemented: their jobs and classes are missing from the
//! binding or throw `ERR_METHOD_NOT_IMPLEMENTED`. An asynchronous job reports
//! through `job.ondone` from a microtask.

use std::cell::RefCell;
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, JsResult, MemberSpec, Persistent, PropertyKey, Scope, ScopeExt,
    TypedArrayKind, Value, ValueKind, native_fn,
};
use sha2::Digest as _;

use crate::bindings::buffer::{EncodingId, decode_bytes, encode_units};
use crate::bindings::fs::codec;
use crate::environment::Environment;
use crate::errors;

const JOB_ASYNC: f64 = 0.0;
const JOB_SYNC: f64 = 1.0;
const KEY_TYPE_SECRET: f64 = 0.0;

/// The digests of the binding, by their canonical names.
const HASH_NAMES: [&str; 8] = [
    "md5", "sha1", "sha224", "sha256", "sha384", "sha512", "sha512-224", "sha512-256",
];

/// The TLS cipher suites of the TLS layer, in the lower-case OpenSSL names that
/// `tls.getCiphers()` reports.
const TLS_CIPHERS: [&str; 9] = [
    "tls_aes_256_gcm_sha384",
    "tls_aes_128_gcm_sha256",
    "tls_chacha20_poly1305_sha256",
    "ecdhe-ecdsa-aes256-gcm-sha384",
    "ecdhe-ecdsa-aes128-gcm-sha256",
    "ecdhe-ecdsa-chacha20-poly1305",
    "ecdhe-rsa-aes256-gcm-sha384",
    "ecdhe-rsa-aes128-gcm-sha256",
    "ecdhe-rsa-chacha20-poly1305",
];

/// The files of the system certificate store, the first existing one is read.
const SYSTEM_CA_FILES: [&str; 4] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/cert.pem",
    "/etc/ssl/ca-bundle.pem",
];

/// The PEM blocks `-----BEGIN CERTIFICATE-----` of a text, each with its end line.
fn pem_certificates(text: &str) -> Vec<String> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(BEGIN) {
        let tail = &rest[start..];
        let Some(stop) = tail.find(END) else { break };
        found.push(format!("{}\n", &tail[..stop + END.len()]));
        rest = &tail[stop + END.len()..];
    }
    found
}

fn certificates_array(scope: &mut dyn Scope, certificates: &[String]) -> JsResult<Value> {
    let names: Vec<&str> = certificates.iter().map(String::as_str).collect();
    string_array(scope, &names)
}

/// The certificates of the system store; an empty list when no store file exists.
fn system_certificates(scope: &mut dyn Scope) -> JsResult<Value> {
    let certificates = SYSTEM_CA_FILES
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .map(|text| pem_certificates(&text))
        .unwrap_or_default();
    certificates_array(scope, &certificates)
}

/// The certificates of the file named by `NODE_EXTRA_CA_CERTS`.
fn extra_certificates(scope: &mut dyn Scope) -> JsResult<Value> {
    let certificates = std::env::var_os("NODE_EXTRA_CA_CERTS")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| pem_certificates(&text))
        .unwrap_or_default();
    certificates_array(scope, &certificates)
}

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    for (name, value) in [
        ("kCryptoJobAsync", JOB_ASYNC),
        ("kCryptoJobSync", JOB_SYNC),
        ("kCryptoJobWebCrypto", 2.0),
        ("kKeyTypeSecret", KEY_TYPE_SECRET),
        ("kKeyTypePublic", 1.0),
        ("kKeyTypePrivate", 2.0),
        ("kKeyFormatDER", 0.0),
        ("kKeyFormatPEM", 1.0),
        ("kKeyFormatJWK", 2.0),
        ("kKeyFormatRawPublic", 3.0),
        ("kKeyFormatRawPrivate", 4.0),
        ("kKeyFormatRawSeed", 5.0),
        ("kKeyFormatStore", 6.0),
        ("kKeyEncodingPKCS1", 0.0),
        ("kKeyEncodingPKCS8", 1.0),
        ("kKeyEncodingSPKI", 2.0),
        ("kKeyEncodingSEC1", 3.0),
        ("kSigEncDER", 0.0),
        ("kSigEncP1363", 1.0),
        ("kSignJobModeSign", 0.0),
        ("kSignJobModeVerify", 1.0),
        ("kWebCryptoKeyFormatRaw", 0.0),
        ("kWebCryptoKeyFormatPKCS8", 1.0),
        ("kWebCryptoKeyFormatSPKI", 2.0),
        ("kWebCryptoKeyFormatJWK", 3.0),
        ("kWebCryptoCipherEncrypt", 0.0),
        ("kWebCryptoCipherDecrypt", 1.0),
    ] {
        scope.set_number(exports, name, value)?;
    }
    scope.set_method(exports, "getFipsCrypto", 0, |scope, _call| Ok(scope.number(0.0)))?;
    scope.set_method(exports, "getFipsCryptoGeneration", 0, |scope, _call| Ok(scope.number(0.0)))?;
    scope.set_method(exports, "setFipsCrypto", 1, set_fips_crypto)?;
    scope.set_method(exports, "testFipsCrypto", 0, |scope, _call| Ok(scope.boolean(false)))?;
    scope.set_method(exports, "secureHeapUsed", 0, |scope, _call| Ok(scope.undefined()))?;
    scope.set_method(exports, "setEngine", 2, |scope, _call| Ok(scope.boolean(true)))?;
    scope.set_method(exports, "getOpenSSLSecLevelCrypto", 0, |scope, _call| Ok(scope.number(1.0)))?;
    scope.set_method(exports, "isKeyAlgorithmAvailable", 1, |scope, _call| Ok(scope.boolean(false)))?;
    scope.set_method(exports, "getHashes", 0, |scope, _call| string_array(scope, &HASH_NAMES))?;
    scope.set_method(exports, "getCiphers", 0, |scope, _call| string_array(scope, &[]))?;
    scope.set_method(exports, "getCurves", 0, |scope, _call| string_array(scope, &[]))?;
    scope.set_method(exports, "getMacs", 0, |scope, _call| string_array(scope, &["hmac"]))?;
    scope.set_method(exports, "getCachedAliases", 0, |scope, _call| scope.new_object())?;
    scope.set_method(exports, "getCachedMacAliases", 0, |scope, _call| scope.new_object())?;
    scope.set_method(exports, "timingSafeEqual", 2, timing_safe_equal)?;
    scope.set_method(exports, "oneShotDigest", 7, one_shot_digest)?;
    scope.set_method(exports, "randomFillSync", 3, random_fill_sync)?;
    scope.set_method(exports, "secureBuffer", 1, secure_buffer)?;
    scope.set_method(exports, "createNativeKeyObjectClass", 1, create_native_key_object_class)?;
    scope.set_method(exports, "createCryptoKeyClass", 1, create_crypto_key_class)?;
    scope.set_method(exports, "createX509CertificateClass", 1, create_x509_certificate_class)?;
    scope.set_method(exports, "getKeyObjectSlots", 1, get_key_object_slots)?;
    scope.set_method(exports, "isKeyObject", 1, |scope, call| {
        let value = call.arg(scope, 0);
        let found = wrapped::<NativeKey>(scope, value)?.is_some();
        Ok(scope.boolean(found))
    })?;
    scope.set_method(exports, "getCryptoKeySlots", 1, get_crypto_key_slots)?;
    scope.set_method(exports, "isCryptoKey", 1, |scope, call| {
        let value = call.arg(scope, 0);
        let found = wrapped::<NativeCryptoKey>(scope, value)?.is_some();
        Ok(scope.boolean(found))
    })?;
    scope.set_method(exports, "isX509Certificate", 1, |scope, _call| Ok(scope.boolean(false)))?;
    scope.set_method(exports, "getBundledRootCertificates", 0, |scope, _call| system_certificates(scope))?;
    scope.set_method(exports, "getSystemCACertificates", 0, |scope, _call| system_certificates(scope))?;
    scope.set_method(exports, "getExtraCACertificates", 0, |scope, _call| extra_certificates(scope))?;
    scope.set_method(exports, "getUserRootCertificates", 0, |scope, _call| string_array(scope, &[]))?;
    scope.set_method(exports, "resetRootCertStore", 0, |scope, _call| Ok(scope.undefined()))?;
    scope.set_method(exports, "startLoadingCertificatesOffThread", 0, |scope, _call| Ok(scope.undefined()))?;
    scope.set_method(exports, "getSSLCiphers", 0, |scope, _call| string_array(scope, &TLS_CIPHERS))?;
    scope.set_method(exports, "getCertificateCompressionAlgorithms", 0, |scope, _call| string_array(scope, &[]))?;
    crate::tls::secure_context::register(scope, exports)?;

    let hash = scope.new_class(
        ClassSpec::new("Hash", 4, native_fn(hash_construct))
            .with_member(MemberSpec::method("update", native_fn(hash_update)))
            .with_member(MemberSpec::method("digest", native_fn(hash_digest))),
    )?;
    scope.set_named(exports, "Hash", hash)?;
    let hmac = scope.new_class(
        ClassSpec::new("Hmac", 0, native_fn(hmac_construct))
            .with_member(MemberSpec::method("init", native_fn(hmac_init)))
            .with_member(MemberSpec::method("update", native_fn(hash_update)))
            .with_member(MemberSpec::method("digest", native_fn(hash_digest))),
    )?;
    scope.set_named(exports, "Hmac", hmac)?;
    let key_handle = scope.new_class(
        ClassSpec::new("KeyObjectHandle", 0, native_fn(key_handle_construct))
            .with_member(MemberSpec::method("init", native_fn(key_handle_init)))
            .with_member(MemberSpec::method("getSymmetricKeySize", native_fn(key_handle_size)))
            .with_member(MemberSpec::method("getKeyType", native_fn(key_handle_type)))
            .with_member(MemberSpec::method("export", native_fn(key_handle_export)))
            .with_member(MemberSpec::method("exportJwk", native_fn(key_handle_export_jwk)))
            .with_member(MemberSpec::method("equals", native_fn(key_handle_equals))),
    )?;
    scope.set_named(exports, "KeyObjectHandle", key_handle)?;
    let random_job = scope.new_class(
        ClassSpec::new("RandomBytesJob", 4, native_fn(random_job_construct))
            .with_member(MemberSpec::method("run", native_fn(job_run))),
    )?;
    scope.set_named(exports, "RandomBytesJob", random_job)?;
    let pbkdf2_job = scope.new_class(
        ClassSpec::new("PBKDF2Job", 6, native_fn(pbkdf2_job_construct))
            .with_member(MemberSpec::method("run", native_fn(job_run))),
    )?;
    scope.set_named(exports, "PBKDF2Job", pbkdf2_job)?;
    for name in ["RandomPrimeJob", "CheckPrimeJob", "SecretKeyGenJob"] {
        let class = scope.new_class(ClassSpec::new(
            name,
            0,
            native_fn(move |_scope, _call| Err(errors::method_not_implemented(name))),
        ))?;
        scope.set_named(exports, name, class)?;
    }
    Ok(())
}

fn string_array(scope: &mut dyn Scope, names: &[&str]) -> JsResult<Value> {
    let mut items = Vec::with_capacity(names.len());
    for name in names {
        items.push(scope.string(name)?);
    }
    scope.new_array_from(&items)
}

fn wrapped<T: 'static>(scope: &mut dyn Scope, value: Value) -> JsResult<Option<Rc<T>>> {
    if !matches!(scope.kind(value), ValueKind::Object | ValueKind::Function) {
        return Ok(None);
    }
    Ok(scope.wrapped(value)?.and_then(|data| data.downcast::<T>().ok()))
}

fn set_fips_crypto(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    if scope.to_boolean(value) {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_FIPS_FORCED",
            "Cannot set FIPS mode in a non-FIPS build.",
        ));
    }
    Ok(scope.undefined())
}

/// A running digest.
#[derive(Clone)]
pub(crate) enum Digest {
    Md5(md5::Md5),
    Sha1(sha1::Sha1),
    Sha224(sha2::Sha224),
    Sha256(sha2::Sha256),
    Sha384(sha2::Sha384),
    Sha512(sha2::Sha512),
    Sha512_224(sha2::Sha512_224),
    Sha512_256(sha2::Sha512_256),
}

impl Digest {
    /// The digest named `name` as OpenSSL accepts it; `None` for an unknown name.
    pub(crate) fn new(name: &str) -> Option<Digest> {
        let lower = name.to_ascii_lowercase();
        let lower = lower.strip_prefix("rsa-").unwrap_or(&lower);
        let canonical = match lower {
            "sha-1" => "sha1",
            "sha-224" => "sha224",
            "sha-256" => "sha256",
            "sha-384" => "sha384",
            "sha-512" => "sha512",
            "sha-512/224" | "sha512/224" => "sha512-224",
            "sha-512/256" | "sha512/256" => "sha512-256",
            other => other,
        };
        Some(match canonical {
            "md5" => Digest::Md5(md5::Md5::new()),
            "sha1" => Digest::Sha1(sha1::Sha1::new()),
            "sha224" => Digest::Sha224(sha2::Sha224::new()),
            "sha256" => Digest::Sha256(sha2::Sha256::new()),
            "sha384" => Digest::Sha384(sha2::Sha384::new()),
            "sha512" => Digest::Sha512(sha2::Sha512::new()),
            "sha512-224" => Digest::Sha512_224(sha2::Sha512_224::new()),
            "sha512-256" => Digest::Sha512_256(sha2::Sha512_256::new()),
            _ => return None,
        })
    }

    pub(crate) fn update(&mut self, data: &[u8]) {
        match self {
            Digest::Md5(state) => state.update(data),
            Digest::Sha1(state) => state.update(data),
            Digest::Sha224(state) => state.update(data),
            Digest::Sha256(state) => state.update(data),
            Digest::Sha384(state) => state.update(data),
            Digest::Sha512(state) => state.update(data),
            Digest::Sha512_224(state) => state.update(data),
            Digest::Sha512_256(state) => state.update(data),
        }
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        match self {
            Digest::Md5(state) => state.finalize().to_vec(),
            Digest::Sha1(state) => state.finalize().to_vec(),
            Digest::Sha224(state) => state.finalize().to_vec(),
            Digest::Sha256(state) => state.finalize().to_vec(),
            Digest::Sha384(state) => state.finalize().to_vec(),
            Digest::Sha512(state) => state.finalize().to_vec(),
            Digest::Sha512_224(state) => state.finalize().to_vec(),
            Digest::Sha512_256(state) => state.finalize().to_vec(),
        }
    }

    /// The block size in bytes, the size of the HMAC pads.
    pub(crate) fn block_size(&self) -> usize {
        match self {
            Digest::Md5(_) | Digest::Sha1(_) | Digest::Sha224(_) | Digest::Sha256(_) => 64,
            _ => 128,
        }
    }

    /// A fresh digest of the same algorithm.
    fn fresh(&self) -> Digest {
        match self {
            Digest::Md5(_) => Digest::Md5(md5::Md5::new()),
            Digest::Sha1(_) => Digest::Sha1(sha1::Sha1::new()),
            Digest::Sha224(_) => Digest::Sha224(sha2::Sha224::new()),
            Digest::Sha256(_) => Digest::Sha256(sha2::Sha256::new()),
            Digest::Sha384(_) => Digest::Sha384(sha2::Sha384::new()),
            Digest::Sha512(_) => Digest::Sha512(sha2::Sha512::new()),
            Digest::Sha512_224(_) => Digest::Sha512_224(sha2::Sha512_224::new()),
            Digest::Sha512_256(_) => Digest::Sha512_256(sha2::Sha512_256::new()),
        }
    }
}

/// HMAC of RFC 2104 over a [`Digest`].
#[derive(Clone)]
pub(crate) struct Hmac {
    inner: Digest,
    outer: Digest,
}

impl Hmac {
    pub(crate) fn new(digest: Digest, key: &[u8]) -> Hmac {
        let block = digest.block_size();
        let mut key = if key.len() > block {
            let mut hashed = digest.fresh();
            hashed.update(key);
            hashed.finish()
        } else {
            key.to_vec()
        };
        key.resize(block, 0);
        let mut inner = digest.fresh();
        inner.update(&key.iter().map(|byte| byte ^ 0x36).collect::<Vec<u8>>());
        let mut outer = digest.fresh();
        outer.update(&key.iter().map(|byte| byte ^ 0x5c).collect::<Vec<u8>>());
        Hmac { inner, outer }
    }

    pub(crate) fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        let inner = self.inner.finish();
        let mut outer = self.outer;
        outer.update(&inner);
        outer.finish()
    }
}

/// PBKDF2 of RFC 8018 with HMAC over `digest`.
pub(crate) fn pbkdf2(digest: &Digest, password: &[u8], salt: &[u8], iterations: u32, length: usize) -> Vec<u8> {
    let keyed = Hmac::new(digest.fresh(), password);
    let mut out = Vec::with_capacity(length);
    let mut block = 1_u32;
    while out.len() < length {
        let mut mac = keyed.clone();
        mac.update(salt);
        mac.update(&block.to_be_bytes());
        let mut u = mac.finish();
        let mut t = u.clone();
        for _ in 1..iterations {
            let mut mac = keyed.clone();
            mac.update(&u);
            u = mac.finish();
            for (acc, byte) in t.iter_mut().zip(&u) {
                *acc ^= byte;
            }
        }
        out.extend_from_slice(&t);
        block += 1;
    }
    out.truncate(length);
    out
}

fn invalid_digest(name: &str) -> nurt_js::Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_INVALID_DIGEST",
        format!("Invalid digest: {name}"),
    )
}

fn encoding_of(name: &str) -> Option<EncodingId> {
    Some(match codec::Encoding::parse(name)? {
        codec::Encoding::Utf8 => EncodingId::Utf8,
        codec::Encoding::Ucs2 => EncodingId::Ucs2,
        codec::Encoding::Latin1 => EncodingId::Latin1,
        codec::Encoding::Ascii => EncodingId::Ascii,
        codec::Encoding::Base64 => EncodingId::Base64,
        codec::Encoding::Base64Url => EncodingId::Base64Url,
        codec::Encoding::Hex => EncodingId::Hex,
        codec::Encoding::Buffer => EncodingId::Buffer,
    })
}

/// The bytes of data given as a string in `encoding` (UTF-8 by default) or
/// as an `ArrayBuffer` or a view.
fn data_bytes(scope: &mut dyn Scope, data: Value, encoding: Value) -> JsResult<Vec<u8>> {
    if matches!(scope.kind(data), ValueKind::String) {
        let encoding = match scope.kind(encoding) {
            ValueKind::String => {
                let name = scope.to_rust_string(encoding)?;
                encoding_of(&name).unwrap_or(EncodingId::Utf8)
            }
            _ => EncodingId::Utf8,
        };
        let units = scope.as_utf16(data).unwrap_or_default();
        return Ok(encode_units(&units, encoding));
    }
    let mut bytes = Vec::new();
    if scope.with_bytes(data, &mut |view: &mut [u8]| bytes.extend_from_slice(view)) {
        Ok(bytes)
    } else {
        Err(errors::invalid_arg_type(
            scope,
            "data",
            &["string", "Buffer", "TypedArray", "DataView"],
            data,
        ))
    }
}

/// The digest as a `Buffer`, or as text in the encoding named by `encoding`.
fn output(scope: &mut dyn Scope, bytes: Vec<u8>, encoding: Value) -> JsResult<Value> {
    if matches!(scope.kind(encoding), ValueKind::String) {
        let name = scope.to_rust_string(encoding)?;
        if let Some(id) = encoding_of(&name).filter(|id| *id != EncodingId::Buffer) {
            return decode_bytes(scope, &bytes, id);
        }
    }
    codec::make_buffer(scope, bytes)
}

/// The state behind `Hash` and `Hmac`.
#[allow(clippy::large_enum_variant, reason = "one value lives per handle and moves rarely")]
enum Running {
    Hash(Digest, Option<usize>),
    Hmac(Hmac),
    Empty,
}

struct HashState {
    running: RefCell<Running>,
}

fn hash_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let source = call.arg(scope, 0);
    let length_value = call.arg(scope, 1);
    let length = match scope.kind(length_value) {
        ValueKind::Number => Some(scope.to_number(length_value)? as usize),
        _ => None,
    };
    let running = if let Some(other) = wrapped::<HashState>(scope, source)? {
        match &*other.running.borrow() {
            Running::Hash(digest, own_length) => Running::Hash(digest.clone(), length.or(*own_length)),
            _ => return Err(errors::invalid_state("the hash to copy is finished")),
        }
    } else {
        let name = scope.to_rust_string(source)?;
        let Some(digest) = Digest::new(&name) else {
            return Err(errors::node_error(ErrorKind::Error, "ERR_OSSL_EVP_UNSUPPORTED", "Digest method not supported"));
        };
        Running::Hash(digest, length)
    };
    scope.wrap(call.this, Rc::new(HashState { running: RefCell::new(running) }))?;
    Ok(call.this)
}

fn hmac_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(HashState { running: RefCell::new(Running::Empty) }))?;
    Ok(call.this)
}

fn key_bytes(scope: &mut dyn Scope, key: Value) -> JsResult<Vec<u8>> {
    if let Some(handle) = wrapped::<KeyHandle>(scope, key)? {
        return Ok(handle.data.borrow().bytes.clone());
    }
    let undefined = scope.undefined();
    data_bytes(scope, key, undefined)
}

fn hmac_init(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(state) = wrapped::<HashState>(scope, call.this)? else {
        return Err(errors::invalid_this("Hmac"));
    };
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let Some(digest) = Digest::new(&name) else {
        return Err(invalid_digest(&name));
    };
    let key = call.arg(scope, 1);
    let key = key_bytes(scope, key)?;
    *state.running.borrow_mut() = Running::Hmac(Hmac::new(digest, &key));
    Ok(scope.undefined())
}

fn hash_update(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(state) = wrapped::<HashState>(scope, call.this)? else {
        return Err(errors::invalid_this("Hash"));
    };
    let data = call.arg(scope, 0);
    let encoding = call.arg(scope, 1);
    let bytes = data_bytes(scope, data, encoding)?;
    let updated = match &mut *state.running.borrow_mut() {
        Running::Hash(digest, _) => {
            digest.update(&bytes);
            true
        }
        Running::Hmac(mac) => {
            mac.update(&bytes);
            true
        }
        Running::Empty => false,
    };
    Ok(scope.boolean(updated))
}

fn hash_digest(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(state) = wrapped::<HashState>(scope, call.this)? else {
        return Err(errors::invalid_this("Hash"));
    };
    let running = std::mem::replace(&mut *state.running.borrow_mut(), Running::Empty);
    let bytes = match running {
        Running::Hash(digest, length) => {
            let mut bytes = digest.finish();
            if let Some(length) = length.filter(|length| *length < bytes.len()) {
                bytes.truncate(length);
            }
            bytes
        }
        Running::Hmac(mac) => mac.finish(),
        Running::Empty => Vec::new(),
    };
    let encoding = call.arg(scope, 0);
    output(scope, bytes, encoding)
}

fn one_shot_digest(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let Some(mut digest) = Digest::new(&name) else {
        return Err(errors::node_error(ErrorKind::Error, "ERR_OSSL_EVP_UNSUPPORTED", "Digest method not supported"));
    };
    let input = call.arg(scope, 3);
    let undefined = scope.undefined();
    let bytes = data_bytes(scope, input, undefined)?;
    digest.update(&bytes);
    let mut result = digest.finish();
    let length = call.arg(scope, 6);
    if matches!(scope.kind(length), ValueKind::Number) {
        let length = scope.to_number(length)? as usize;
        result.truncate(length);
    }
    let encoding = call.arg(scope, 4);
    output(scope, result, encoding)
}

fn timing_safe_equal(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let first = call.arg(scope, 0);
    let second = call.arg(scope, 1);
    let mut a = Vec::new();
    if !scope.with_bytes(first, &mut |bytes: &mut [u8]| a.extend_from_slice(bytes)) {
        return Err(errors::invalid_arg_type(scope, "buf1", &["ArrayBuffer", "Buffer", "TypedArray", "DataView"], first));
    }
    let mut b = Vec::new();
    if !scope.with_bytes(second, &mut |bytes: &mut [u8]| b.extend_from_slice(bytes)) {
        return Err(errors::invalid_arg_type(scope, "buf2", &["ArrayBuffer", "Buffer", "TypedArray", "DataView"], second));
    }
    if a.len() != b.len() {
        return Err(errors::node_error(
            ErrorKind::RangeError,
            "ERR_CRYPTO_TIMING_SAFE_EQUAL_LENGTH",
            "Input buffers must have the same byte length",
        ));
    }
    let difference = a.iter().zip(&b).fold(0_u8, |acc, (x, y)| acc | (x ^ y));
    Ok(scope.boolean(difference == 0))
}

/// Fills `length` bytes from `offset` of a view or buffer with random bytes.
fn fill_random(scope: &mut dyn Scope, target: Value, offset: usize, length: Option<usize>) -> JsResult<()> {
    let mut failed = false;
    let found = scope.with_bytes(target, &mut |bytes: &mut [u8]| {
        let start = offset.min(bytes.len());
        let end = length.map_or(bytes.len(), |length| start.saturating_add(length).min(bytes.len()));
        failed = getrandom::fill(&mut bytes[start..end]).is_err();
    });
    if !found {
        return Err(errors::invalid_arg_type(scope, "buf", &["ArrayBuffer", "ArrayBufferView"], target));
    }
    if failed {
        return Err(errors::node_error(ErrorKind::Error, "ERR_OPERATION_FAILED", "Operation failed: random generator"));
    }
    Ok(())
}

fn optional_index(scope: &mut dyn Scope, value: Value) -> JsResult<Option<usize>> {
    match scope.kind(value) {
        ValueKind::Number => Ok(Some(scope.to_number(value)?.max(0.0) as usize)),
        _ => Ok(None),
    }
}

fn random_fill_sync(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let offset = call.arg(scope, 1);
    let offset = optional_index(scope, offset)?.unwrap_or(0);
    let size = call.arg(scope, 2);
    let size = optional_index(scope, size)?;
    fill_random(scope, target, offset, size)?;
    Ok(target)
}

fn secure_buffer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let size = call.arg(scope, 0);
    let size = optional_index(scope, size)?.unwrap_or(0);
    let storage = scope.new_array_buffer(size)?;
    scope.new_typed_array(TypedArrayKind::Uint8, storage, 0, size)
}

/// The work of a job object.
#[allow(clippy::large_enum_variant, reason = "one value lives per handle and moves rarely")]
enum JobWork {
    Random { target: Persistent, offset: usize, size: usize },
    Pbkdf2 { digest: Digest, password: Vec<u8>, salt: Vec<u8>, iterations: u32, length: usize },
}

struct JobState {
    mode: f64,
    work: RefCell<Option<JobWork>>,
}

fn random_job_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mode = call.arg(scope, 0);
    let mode = scope.to_number(mode)?;
    let target = call.arg(scope, 1);
    let target = scope.persist(target, 1)?;
    let offset = call.arg(scope, 2);
    let offset = optional_index(scope, offset)?.unwrap_or(0);
    let size = call.arg(scope, 3);
    let size = optional_index(scope, size)?.unwrap_or(0);
    let state = JobState {
        mode,
        work: RefCell::new(Some(JobWork::Random { target, offset, size })),
    };
    scope.wrap(call.this, Rc::new(state))?;
    Ok(call.this)
}

fn pbkdf2_job_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mode = call.arg(scope, 0);
    let mode = scope.to_number(mode)?;
    let undefined = scope.undefined();
    let password = call.arg(scope, 1);
    let password = data_bytes(scope, password, undefined)?;
    let salt = call.arg(scope, 2);
    let salt = data_bytes(scope, salt, undefined)?;
    let iterations = call.arg(scope, 3);
    let iterations = scope.to_number(iterations)?.max(1.0) as u32;
    let length = call.arg(scope, 4);
    let length = scope.to_number(length)?.max(0.0) as usize;
    let name = call.arg(scope, 5);
    let name = scope.to_rust_string(name)?;
    let Some(digest) = Digest::new(&name) else {
        return Err(invalid_digest(&name));
    };
    let state = JobState {
        mode,
        work: RefCell::new(Some(JobWork::Pbkdf2 { digest, password, salt, iterations, length })),
    };
    scope.wrap(call.this, Rc::new(state))?;
    Ok(call.this)
}

/// Runs the work of a job: the error (or `undefined`) and the result.
fn perform(scope: &mut dyn Scope, work: JobWork) -> JsResult<(Value, Value)> {
    let undefined = scope.undefined();
    match work {
        JobWork::Random { target, offset, size } => {
            let Some(view) = scope.persistent_get(target) else {
                return Ok((undefined, undefined));
            };
            scope.persistent_delete(target);
            match fill_random(scope, view, offset, Some(size)) {
                Ok(()) => Ok((undefined, undefined)),
                Err(_) => {
                    let error = scope.new_error(
                        &nurt_js::ErrorSpec::new(ErrorKind::Error, "Operation failed: random generator")
                            .with_code("ERR_OPERATION_FAILED"),
                    )?;
                    Ok((error, undefined))
                }
            }
        }
        JobWork::Pbkdf2 { digest, password, salt, iterations, length } => {
            let bytes = pbkdf2(&digest, &password, &salt, iterations, length);
            let result = scope.new_array_buffer_from_vec(bytes)?;
            Ok((undefined, result))
        }
    }
}

fn job_run(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(state) = wrapped::<JobState>(scope, call.this)? else {
        return Err(errors::invalid_this("CryptoJob"));
    };
    let Some(work) = state.work.borrow_mut().take() else {
        return Ok(scope.undefined());
    };
    if state.mode == JOB_SYNC {
        let (error, result) = perform(scope, work)?;
        return scope.new_array_from(&[error, result]);
    }
    let job = scope.persist(call.this, 1)?;
    let pending = RefCell::new(Some(work));
    scope.enqueue_microtask(native_fn(move |scope, _call| {
        let Some(work) = pending.borrow_mut().take() else {
            return Ok(scope.undefined());
        };
        let Some(object) = scope.persistent_get(job) else {
            return Ok(scope.undefined());
        };
        scope.persistent_delete(job);
        let (error, result) = perform(scope, work)?;
        let ondone = scope.get(object, PropertyKey::Name("ondone"))?;
        if scope.is_callable(ondone) {
            scope.call(ondone, object, &[error, result])?;
        }
        Ok(scope.undefined())
    }))?;
    Ok(scope.undefined())
}

/// The key behind a `KeyObjectHandle`.
#[derive(Default)]
struct KeyData {
    kind: f64,
    bytes: Vec<u8>,
}

struct KeyHandle {
    data: RefCell<KeyData>,
}

fn key_handle_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(KeyHandle { data: RefCell::new(KeyData::default()) }))?;
    Ok(call.this)
}

fn this_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<KeyHandle>> {
    wrapped::<KeyHandle>(scope, call.this)?.ok_or_else(|| errors::invalid_this("KeyObjectHandle"))
}

fn key_handle_init(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let kind = call.arg(scope, 0);
    let kind = scope.to_number(kind)?;
    if kind != KEY_TYPE_SECRET {
        return Err(errors::method_not_implemented("KeyObjectHandle.init for asymmetric keys"));
    }
    let data = call.arg(scope, 1);
    let undefined = scope.undefined();
    let bytes = data_bytes(scope, data, undefined)?;
    *handle.data.borrow_mut() = KeyData { kind, bytes };
    Ok(scope.undefined())
}

fn key_handle_size(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let size = handle.data.borrow().bytes.len();
    Ok(scope.number(size as f64))
}

fn key_handle_type(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let kind = handle.data.borrow().kind;
    Ok(scope.number(kind))
}

fn key_handle_export(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let bytes = handle.data.borrow().bytes.clone();
    codec::make_buffer(scope, bytes)
}

fn key_handle_export_jwk(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let target = call.arg(scope, 0);
    let target = if matches!(scope.kind(target), ValueKind::Object) { target } else { scope.new_object()? };
    let encoded = codec::base64_encode(&handle.data.borrow().bytes, true);
    scope.set_string(target, "kty", "oct")?;
    scope.set_string(target, "k", &encoded)?;
    Ok(target)
}

fn key_handle_equals(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let other = call.arg(scope, 0);
    let equal = match wrapped::<KeyHandle>(scope, other)? {
        Some(other) => {
            let a = handle.data.borrow();
            let b = other.data.borrow();
            a.kind == b.kind
                && a.bytes.len() == b.bytes.len()
                && a.bytes.iter().zip(&b.bytes).fold(0_u8, |acc, (x, y)| acc | (x ^ y)) == 0
        }
        None => false,
    };
    Ok(scope.boolean(equal))
}

/// The handle behind an object of the `NativeKeyObject` class.
struct NativeKey {
    handle: Persistent,
}

/// The slots behind an object of the `NativeCryptoKey` class.
struct NativeCryptoKey {
    slots: Vec<Persistent>,
}

fn create_native_key_object_class(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let class = scope.new_class(ClassSpec::new(
        "NativeKeyObject",
        1,
        native_fn(|scope, call| {
            let handle = call.arg(scope, 0);
            if wrapped::<KeyHandle>(scope, handle)?.is_none() {
                return Err(errors::invalid_arg_type(scope, "handle", &["KeyObjectHandle"], handle));
            }
            let handle = scope.persist(handle, 1)?;
            scope.wrap(call.this, Rc::new(NativeKey { handle }))?;
            Ok(call.this)
        }),
    ))?;
    let callback = call.arg(scope, 0);
    let undefined = scope.undefined();
    scope.call(callback, undefined, &[class])
}

fn get_key_object_slots(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let key = call.arg(scope, 0);
    let Some(native) = wrapped::<NativeKey>(scope, key)? else {
        return Err(errors::invalid_this("KeyObject"));
    };
    let Some(handle) = scope.persistent_get(native.handle) else {
        return Err(errors::invalid_this("KeyObject"));
    };
    let kind = match wrapped::<KeyHandle>(scope, handle)? {
        Some(data) => data.data.borrow().kind,
        None => KEY_TYPE_SECRET,
    };
    let kind = scope.number(kind);
    scope.new_array_from(&[kind, handle])
}

fn create_crypto_key_class(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let class = scope.new_class(ClassSpec::new(
        "NativeCryptoKey",
        6,
        native_fn(|scope, call| {
            let mut slots = Vec::with_capacity(6);
            for index in 0..6 {
                let value = call.arg(scope, index);
                slots.push(scope.persist(value, 1)?);
            }
            scope.wrap(call.this, Rc::new(NativeCryptoKey { slots }))?;
            Ok(call.this)
        }),
    ))?;
    let callback = call.arg(scope, 0);
    let undefined = scope.undefined();
    scope.call(callback, undefined, &[class])
}

fn get_crypto_key_slots(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let key = call.arg(scope, 0);
    let Some(native) = wrapped::<NativeCryptoKey>(scope, key)? else {
        return Err(errors::invalid_this("CryptoKey"));
    };
    let mut values = Vec::with_capacity(7);
    for kept in &native.slots {
        values.push(scope.persistent_get(*kept).unwrap_or_else(|| scope.undefined()));
    }
    let handle = values.first().copied().unwrap_or_else(|| scope.undefined());
    let kind = match wrapped::<KeyHandle>(scope, handle)? {
        Some(data) => data.data.borrow().kind,
        None => KEY_TYPE_SECRET,
    };
    let kind = scope.number(kind);
    let get = |index: usize| values.get(index).copied();
    let undefined = scope.undefined();
    let ordered = [
        kind,
        get(3).unwrap_or(undefined),
        get(1).unwrap_or(undefined),
        get(2).unwrap_or(undefined),
        handle,
        get(4).unwrap_or(undefined),
        get(5).unwrap_or(undefined),
    ];
    scope.new_array_from(&ordered)
}

fn create_x509_certificate_class(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let class = scope.new_class(ClassSpec::new(
        "NativeX509Certificate",
        0,
        native_fn(|_scope, _call| Err(errors::method_not_implemented("X509Certificate"))),
    ))?;
    let callback = call.arg(scope, 0);
    let undefined = scope.undefined();
    scope.call(callback, undefined, &[class])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        codec::hex_encode(bytes)
    }

    #[test]
    fn digests_accept_the_names_of_openssl() {
        for name in ["sha256", "SHA256", "sha-256", "RSA-SHA256"] {
            let mut digest = Digest::new(name).unwrap();
            digest.update(b"abc");
            assert_eq!(
                hex(&digest.finish()),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            );
        }
        assert!(Digest::new("whirlpool").is_none());
        let mut md5 = Digest::new("md5").unwrap();
        md5.update(b"");
        assert_eq!(hex(&md5.finish()), "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn hmac_matches_rfc_4231() {
        let mut mac = Hmac::new(Digest::new("sha256").unwrap(), b"Jefe");
        mac.update(b"what do ya want for nothing?");
        assert_eq!(
            hex(&mac.finish()),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn pbkdf2_matches_rfc_6070() {
        let digest = Digest::new("sha1").unwrap();
        assert_eq!(
            hex(&pbkdf2(&digest, b"password", b"salt", 2, 20)),
            "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957"
        );
        assert_eq!(
            hex(&pbkdf2(&digest, b"password", b"salt", 1, 20)),
            "0c60c80f961f0e71f3a9b524af6012062fe037a6"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
