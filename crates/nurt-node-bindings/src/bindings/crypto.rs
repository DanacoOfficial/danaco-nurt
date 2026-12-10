// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/crypto.rs
// Responsibility:   The internalBinding('crypto') binding: hashes, HMAC, PBKDF2, random bytes, keys, ciphers, signatures, key derivation, key generation, Diffie-Hellman, X.509 and the jobs of crypto.subtle.
// Dependencies:     nurt_js, md-5, sha1, sha2, keccak, argon2, getrandom, aes, chacha20, ghash, poly1305, rsa, p256, p384, p521, ed25519-dalek, curve25519-dalek, scrypt, num-bigint, x509-parser, crate::environment, crate::errors, crate::bindings::buffer
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `crypto` binding.
//!
//! The binding gives `lib/crypto.js` and the modules of `lib/internal/crypto`
//! the native half of `node:crypto` and `crypto.subtle`. The OpenSSL library of
//! the system is not used; the algorithms come from the RustCrypto crates and
//! from the submodules:
//!
//! | Export | Module | Use |
//! |---|---|---|
//! | `Hash`, `Hmac`, `oneShotDigest`, `PBKDF2Job`, `HmacJob` | this module, `jobs` | digests `md5`, `sha1`, `sha224`, `sha256`, `sha384`, `sha512`, `sha512-224`, `sha512-256`, `sha3-224`, `sha3-256`, `sha3-384`, `sha3-512`, `shake128`, `shake256`, HMAC, PBKDF2 |
//! | `HashJob`, `KmacJob`, `TurboShakeJob`, `KangarooTwelveJob` | `hash_jobs`, `keccak` | the digests above with an output length, cSHAKE, KMAC, TurboSHAKE, KangarooTwelve |
//! | `Argon2Job` | `argon2_job` | Argon2d, Argon2i, Argon2id |
//! | `RandomBytesJob`, `randomFillSync`, `secureBuffer`, `RandomPrimeJob`, `CheckPrimeJob` | this module, `jobs` | random bytes and primes |
//! | `KeyObjectHandle` | `keys` | secret keys, RSA, RSA-PSS, EC (P-256, P-384, P-521), Ed25519 and X25519 keys in PEM, DER, JWK and raw form |
//! | `CipherBase`, `getCipherInfo`, `AESCipherJob`, `ChaCha20Poly1305CipherJob` | `cipher` | AES-ECB, CBC, CFB, CFB8, OFB, CTR, GCM, AES-KW, ChaCha20, ChaCha20-Poly1305 |
//! | `Sign`, `Verify`, `SignJob`, `publicEncrypt`, `privateDecrypt`, `privateEncrypt`, `publicDecrypt`, `RSACipherJob` | `sign` | RSA PKCS#1 v1.5 and PSS, ECDSA, Ed25519, OAEP |
//! | `ScryptJob`, `HKDFJob` | `jobs` | scrypt, HKDF |
//! | `RsaKeyPairGenJob`, `EcKeyPairGenJob`, `NamedKeyPairGenJob`, `SecretKeyGenJob` | `jobs` | key generation |
//! | `DiffieHellman`, `DiffieHellmanGroup`, `ECDH`, `ECDHConvertKey`, `DHBitsJob` | `jobs` | Diffie-Hellman and ECDH |
//! | `createX509CertificateClass` | `x509` | `X509Certificate` |
//!
//! A job runs at once with `kCryptoJobSync` and returns `[error, result]`;
//! with `kCryptoJobAsync` it reports through `job.ondone` from a microtask;
//! with `kCryptoJobWebCrypto` `run()` returns a promise that rejects with an
//! `OperationError`. DSA, DH key objects, Ed448, X448, ML-DSA and ML-KEM are
//! not available.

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

mod argon2_job;
mod argon2_long;
mod cipher;
mod der;
mod dh_groups;
mod hash_jobs;
mod jobs;
mod keccak;
mod keys;
mod ml_dsa;
mod other_keys;
mod sign;
mod x509;

use keys::KeyHandle;

const JOB_ASYNC: f64 = 0.0;
const JOB_SYNC: f64 = 1.0;
const JOB_WEB_CRYPTO: f64 = 2.0;
const KEY_TYPE_SECRET: f64 = 0.0;

/// The digests of the binding, by their canonical names.
const HASH_NAMES: [&str; 16] = [
    "cshake128",
    "cshake256",
    "md5",
    "sha1",
    "sha224",
    "sha256",
    "sha3-224",
    "sha3-256",
    "sha3-384",
    "sha3-512",
    "sha384",
    "sha512",
    "sha512-224",
    "sha512-256",
    "shake128",
    "shake256",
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

/// Converts the certificates to an array.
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
        ("kKeyVariantRSA_SSA_PKCS1_v1_5", 0.0),
        ("kKeyVariantRSA_PSS", 1.0),
        ("kKeyVariantRSA_OAEP", 2.0),
        ("kKeyVariantAES_CTR_128", 0.0),
        ("kKeyVariantAES_CTR_192", 1.0),
        ("kKeyVariantAES_CTR_256", 2.0),
        ("kKeyVariantAES_CBC_128", 3.0),
        ("kKeyVariantAES_CBC_192", 4.0),
        ("kKeyVariantAES_CBC_256", 5.0),
        ("kKeyVariantAES_GCM_128", 6.0),
        ("kKeyVariantAES_GCM_192", 7.0),
        ("kKeyVariantAES_GCM_256", 8.0),
        ("kKeyVariantAES_KW_128", 9.0),
        ("kKeyVariantAES_KW_192", 10.0),
        ("kKeyVariantAES_KW_256", 11.0),
        ("kKeyVariantAES_OCB_128", 12.0),
        ("kKeyVariantAES_OCB_192", 13.0),
        ("kKeyVariantAES_OCB_256", 14.0),
        ("kKEMEncapsulate", 0.0),
        ("kKEMDecapsulate", 1.0),
        ("kTypeArgon2d", 0.0),
        ("kTypeArgon2i", 1.0),
        ("kTypeArgon2id", 2.0),
        ("EVP_PKEY_ED25519", 1087.0),
        ("EVP_PKEY_ED448", 1088.0),
        ("EVP_PKEY_X25519", 1034.0),
        ("EVP_PKEY_X448", 1035.0),
        ("OPENSSL_EC_EXPLICIT_CURVE", 0.0),
        ("OPENSSL_EC_NAMED_CURVE", 1.0),
        ("RSA_PKCS1_PSS_PADDING", 6.0),
        ("X509_CHECK_FLAG_ALWAYS_CHECK_SUBJECT", 1.0),
        ("X509_CHECK_FLAG_NO_WILDCARDS", 2.0),
        ("X509_CHECK_FLAG_NO_PARTIAL_WILDCARDS", 4.0),
        ("X509_CHECK_FLAG_MULTI_LABEL_WILDCARDS", 8.0),
        ("X509_CHECK_FLAG_SINGLE_LABEL_SUBDOMAINS", 16.0),
        ("X509_CHECK_FLAG_NEVER_CHECK_SUBJECT", 32.0),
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
    scope.set_method(exports, "isKeyAlgorithmAvailable", 1, is_key_algorithm_available)?;
    scope.set_method(exports, "getHashes", 0, |scope, _call| string_array(scope, &HASH_NAMES))?;
    scope.set_method(exports, "getCiphers", 0, |scope, _call| string_array(scope, &cipher::CIPHER_NAMES))?;
    scope.set_method(exports, "getCurves", 0, |scope, _call| string_array(scope, &CURVE_NAMES))?;
    scope.set_method(exports, "getCipherInfo", 3, cipher::get_cipher_info)?;
    scope.set_method(exports, "publicEncrypt", 10, |scope, call| sign::rsa_function(scope, call, sign::RsaDirection::PublicEncrypt))?;
    scope.set_method(exports, "privateDecrypt", 10, |scope, call| sign::rsa_function(scope, call, sign::RsaDirection::PrivateDecrypt))?;
    scope.set_method(exports, "privateEncrypt", 10, |scope, call| sign::rsa_function(scope, call, sign::RsaDirection::PrivateEncrypt))?;
    scope.set_method(exports, "publicDecrypt", 10, |scope, call| sign::rsa_function(scope, call, sign::RsaDirection::PublicDecrypt))?;
    scope.set_method(exports, "ECDHConvertKey", 3, jobs::ecdh_convert_key)?;
    scope.set_method(exports, "getX509CertificateSnapshot", 1, x509::snapshot)?;
    scope.set_method(exports, "parseX509Snapshot", 1, x509::parse_snapshot)?;
    scope.set_method(exports, "getMacs", 0, |scope, _call| string_array(scope, &["hmac", "kmac128", "kmac256"]))?;
    scope.set_method(exports, "getCachedAliases", 0, |scope, _call| scope.new_object())?;
    scope.set_method(exports, "getCachedMacAliases", 0, |scope, _call| scope.new_object())?;
    scope.set_method(exports, "timingSafeEqual", 2, timing_safe_equal)?;
    scope.set_method(exports, "oneShotDigest", 7, one_shot_digest)?;
    scope.set_method(exports, "randomFillSync", 3, random_fill_sync)?;
    scope.set_method(exports, "secureBuffer", 1, secure_buffer)?;
    scope.set_method(exports, "createNativeKeyObjectClass", 1, create_native_key_object_class)?;
    scope.set_method(exports, "createCryptoKeyClass", 1, create_crypto_key_class)?;
    scope.set_method(exports, "createX509CertificateClass", 1, x509::create_class)?;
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
    scope.set_method(exports, "isX509Certificate", 1, x509::is_certificate)?;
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
    register_classes(scope, exports)?;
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
    let native_jobs: [(&str, JobBuilder); 24] = [
        ("SignJob", jobs::sign_job),
        ("HKDFJob", jobs::hkdf_job),
        ("ScryptJob", jobs::scrypt_job),
        ("HashJob", hash_jobs::hash_job),
        ("KmacJob", hash_jobs::kmac_job),
        ("TurboShakeJob", hash_jobs::turboshake_job),
        ("KangarooTwelveJob", hash_jobs::kangaroo_twelve_job),
        ("Argon2Job", argon2_job::argon2_job),
        ("HmacJob", jobs::hmac_job),
        ("AESCipherJob", jobs::aes_cipher_job),
        ("ChaCha20Poly1305CipherJob", jobs::chacha_cipher_job),
        ("RSACipherJob", jobs::rsa_cipher_job),
        ("RsaKeyPairGenJob", jobs::rsa_pair_job),
        ("EcKeyPairGenJob", jobs::ec_pair_job),
        ("NamedKeyPairGenJob", jobs::named_pair_job),
        ("SecretKeyGenJob", jobs::secret_key_job),
        ("DHBitsJob", jobs::dh_bits_job),
        ("RandomPrimeJob", jobs::random_prime_job),
        ("CheckPrimeJob", jobs::check_prime_job),
        ("NidKeyPairGenJob", unsupported_job),
        ("DhKeyPairGenJob", jobs::dh_pair_job),
        ("DsaKeyPairGenJob", jobs::dsa_pair_job),
        ("KEMEncapsulateJob", jobs::kem_encapsulate_job),
        ("KEMDecapsulateJob", jobs::kem_decapsulate_job),
    ];
    for (name, build) in native_jobs {
        let class = scope.new_class(
            ClassSpec::new(name, 0, native_fn(move |scope, call| native_job_construct(scope, call, build)))
                .with_member(MemberSpec::method("run", native_fn(job_run))),
        )?;
        scope.set_named(exports, name, class)?;
    }
    Ok(())
}

/// The curves of `crypto.getCurves()`.
const CURVE_NAMES: [&str; 3] = ["prime256v1", "secp384r1", "secp521r1"];

/// The constructor half of a native job: it reads the arguments and returns
/// the work.
type JobBuilder = fn(&mut dyn Scope, &CallInfo<'_>) -> JsResult<jobs::NativeWork>;

/// Reports that the job is not supported.
fn unsupported_job(_scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<jobs::NativeWork> {
    Err(errors::method_not_implemented("this key type"))
}

/// Constructs a native job with the builder.
fn native_job_construct(scope: &mut dyn Scope, call: &CallInfo<'_>, build: JobBuilder) -> JsResult<Value> {
    let mode = call.arg(scope, 0);
    let mode = scope.to_number(mode)?;
    let work = build(scope, call)?;
    scope.wrap(call.this, Rc::new(JobState { mode, work: RefCell::new(Some(JobWork::Native(work))) }))?;
    Ok(call.this)
}

/// Defines the classes of keys, ciphers, signatures and Diffie-Hellman.
fn register_classes(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    type Method = fn(&mut dyn Scope, &CallInfo<'_>) -> JsResult<Value>;
    let key_methods: [(&str, Method); 15] = [
        ("init", keys::init),
        ("getSymmetricKeySize", keys::symmetric_key_size),
        ("getKeyType", keys::key_type),
        ("getAsymmetricKeyType", keys::asymmetric_key_type),
        ("keyDetail", keys::key_detail),
        ("export", keys::export),
        ("exportJwk", keys::export_jwk),
        ("equals", keys::equals),
        ("rawPublicKey", keys::raw_public_key),
        ("rawPrivateKey", keys::raw_private_key),
        ("rawSeed", keys::raw_seed),
        ("exportECPublicRaw", keys::export_ec_public_raw),
        ("exportECPrivateRaw", keys::export_ec_private_raw),
        ("exportECPrivatePkcs8", keys::export_ec_private_pkcs8),
        ("checkEcKeyData", keys::check_ec_key_data),
    ];
    let mut spec = ClassSpec::new("KeyObjectHandle", 0, native_fn(keys::construct));
    for (name, method) in key_methods {
        spec = spec.with_member(MemberSpec::method(name, native_fn(method)));
    }
    let key_handle = scope.new_class(spec)?;
    keys::remember_class(scope, key_handle)?;
    scope.set_named(exports, "KeyObjectHandle", key_handle)?;

    type ClassEntry<'a> = (&'a str, u32, Method, &'a [(&'a str, Method)]);
    let classes: [ClassEntry<'_>; 6] = [
        (
            "CipherBase",
            5,
            cipher::construct,
            &[
                ("update", cipher::update),
                ("final", cipher::finish),
                ("setAutoPadding", cipher::set_auto_padding),
                ("getAuthTag", cipher::get_auth_tag),
                ("setAuthTag", cipher::set_auth_tag),
                ("setAAD", cipher::set_aad),
            ],
        ),
        ("Sign", 0, sign::construct, &[("init", sign::init), ("update", sign::update), ("sign", sign::sign_final)]),
        ("Verify", 0, sign::construct, &[("init", sign::init), ("update", sign::update), ("verify", sign::verify_final)]),
        (
            "DiffieHellman",
            2,
            jobs::dh_construct,
            &[
                ("generateKeys", jobs::dh_generate_keys),
                ("computeSecret", jobs::dh_compute_secret),
                ("getPrime", |scope, call| jobs::dh_get(scope, call, 0)),
                ("getGenerator", |scope, call| jobs::dh_get(scope, call, 1)),
                ("getPublicKey", |scope, call| jobs::dh_get(scope, call, 2)),
                ("getPrivateKey", |scope, call| jobs::dh_get(scope, call, 3)),
                ("setPublicKey", |scope, call| jobs::dh_set(scope, call, false)),
                ("setPrivateKey", |scope, call| jobs::dh_set(scope, call, true)),
            ],
        ),
        (
            "DiffieHellmanGroup",
            1,
            jobs::dh_group_construct,
            &[
                ("generateKeys", jobs::dh_generate_keys),
                ("computeSecret", jobs::dh_compute_secret),
                ("getPrime", |scope, call| jobs::dh_get(scope, call, 0)),
                ("getGenerator", |scope, call| jobs::dh_get(scope, call, 1)),
                ("getPublicKey", |scope, call| jobs::dh_get(scope, call, 2)),
                ("getPrivateKey", |scope, call| jobs::dh_get(scope, call, 3)),
            ],
        ),
        (
            "ECDH",
            1,
            jobs::ecdh_construct,
            &[
                ("generateKeys", jobs::ecdh_generate_keys),
                ("computeSecret", jobs::ecdh_compute_secret),
                ("getPublicKey", jobs::ecdh_get_public_key),
                ("getPrivateKey", jobs::ecdh_get_private_key),
                ("setPublicKey", jobs::ecdh_set_public_key),
                ("setPrivateKey", jobs::ecdh_set_private_key),
            ],
        ),
    ];
    for (name, length, constructor, methods) in classes {
        let mut spec = ClassSpec::new(name, length, native_fn(constructor));
        for (method_name, method) in methods {
            spec = spec.with_member(MemberSpec::method(*method_name, native_fn(*method)));
        }
        let class = scope.new_class(spec)?;
        scope.set_named(exports, name, class)?;
    }
    Ok(())
}

/// Converts the names to an array of strings.
fn string_array(scope: &mut dyn Scope, names: &[&str]) -> JsResult<Value> {
    let mut items = Vec::with_capacity(names.len());
    for name in names {
        items.push(scope.string(name)?);
    }
    scope.new_array_from(&items)
}

/// Returns the wrapped value of the type, if the value holds one.
fn wrapped<T: 'static>(scope: &mut dyn Scope, value: Value) -> JsResult<Option<Rc<T>>> {
    if !matches!(scope.kind(value), ValueKind::Object | ValueKind::Function) {
        return Ok(None);
    }
    Ok(scope.wrapped(value)?.and_then(|data| data.downcast::<T>().ok()))
}

/// Sets the FIPS mode of the cryptography.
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
    Keccak(keccak::KeccakHash),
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
            other => Digest::Keccak(keccak::KeccakHash::new(keccak::Kind::parse(other)?)),
        })
    }

    /// The digest of `name` as cSHAKE when a function name or a customization
    /// string is given; any other digest ignores both.
    pub(crate) fn new_customized(name: &str, function_name: &[u8], customization: &[u8]) -> Option<Digest> {
        let digest = Digest::new(name)?;
        Some(match digest {
            Digest::Keccak(hash) => {
                Digest::Keccak(keccak::KeccakHash::new_customized(hash.kind(), function_name, customization))
            }
            other => other,
        })
    }

    /// Whether the length of the output is free, as with SHAKE.
    pub(crate) fn is_xof(&self) -> bool {
        matches!(self, Digest::Keccak(hash) if hash.kind().is_xof())
    }

    /// The size of the output in bytes when no length is requested.
    pub(crate) fn output_size(&self) -> usize {
        match self {
            Digest::Md5(_) => 16,
            Digest::Sha1(_) => 20,
            Digest::Sha224(_) | Digest::Sha512_224(_) => 28,
            Digest::Sha256(_) | Digest::Sha512_256(_) => 32,
            Digest::Sha384(_) => 48,
            Digest::Sha512(_) => 64,
            Digest::Keccak(hash) => hash.kind().output_size(),
        }
    }

    /// The output of `length` bytes of a digest of the Keccak family; `None`
    /// for any other digest or when the memory for the output is not available.
    fn finish_keccak(self, length: usize) -> Option<Vec<u8>> {
        match self {
            Digest::Keccak(hash) => hash.finish(length),
            _ => None,
        }
    }

    /// Updates the digest with the data.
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
            Digest::Keccak(state) => state.update(data),
        }
    }

    /// Finishes the digest and returns its bytes.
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
            Digest::Keccak(state) => {
                let size = state.kind().output_size();
                state.finish(size).unwrap_or_default()
            }
        }
    }

    /// The block size in bytes, the size of the HMAC pads.
    pub(crate) fn block_size(&self) -> usize {
        match self {
            Digest::Md5(_) | Digest::Sha1(_) | Digest::Sha224(_) | Digest::Sha256(_) => 64,
            Digest::Keccak(hash) => hash.kind().rate(),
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
            Digest::Keccak(hash) => Digest::Keccak(keccak::KeccakHash::new(hash.kind())),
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
    /// Creates the HMAC of the digest with the key.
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

    /// Updates the HMAC with the data.
    pub(crate) fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
    }

    /// Finishes the HMAC and returns its bytes.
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

/// Builds the error of an invalid digest.
fn invalid_digest(name: &str) -> nurt_js::Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_INVALID_DIGEST",
        format!("Invalid digest: {name}"),
    )
}

/// Returns the encoding with the name.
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

/// Constructs a hash object.
fn hash_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let source = call.arg(scope, 0);
    let length_value = call.arg(scope, 1);
    let length = match scope.kind(length_value) {
        ValueKind::Number => Some(num_traits::AsPrimitive::<usize>::as_(scope.to_number(length_value)?)),
        _ => None,
    };
    let running = if let Some(other) = wrapped::<HashState>(scope, source)? {
        match &*other.running.borrow() {
            Running::Hash(digest, own_length) => {
                let length = if matches!(digest, Digest::Keccak(_)) { length } else { length.or(*own_length) };
                check_output_length(digest, length)?;
                Running::Hash(digest.clone(), length)
            }
            _ => return Err(errors::invalid_state("the hash to copy is finished")),
        }
    } else {
        let name = scope.to_rust_string(source)?;
        let function_name = call.arg(scope, 4);
        let function_name = hash_jobs::optional_bytes(scope, function_name)?;
        let customization = call.arg(scope, 5);
        let customization = hash_jobs::optional_bytes(scope, customization)?;
        let Some(digest) = Digest::new_customized(&name, &function_name, &customization) else {
            return Err(nurt_js::Thrown::Error(nurt_js::ErrorSpec::new(ErrorKind::Error, "Digest method not supported")));
        };
        check_output_length(&digest, length)?;
        Running::Hash(digest, length)
    };
    scope.wrap(call.this, Rc::new(HashState { running: RefCell::new(running) }))?;
    Ok(call.this)
}

/// Constructs an HMAC object.
fn hmac_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(HashState { running: RefCell::new(Running::Empty) }))?;
    Ok(call.this)
}

/// Rejects an output length that a fixed-size digest of the Keccak family
/// cannot give; the other digests keep their way of truncating the output.
fn check_output_length(digest: &Digest, length: Option<usize>) -> JsResult<()> {
    let fixed = matches!(digest, Digest::Keccak(_)) && !digest.is_xof();
    if fixed && length.is_some_and(|length| length != digest.output_size()) {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_OSSL_EVP_NOT_XOF_OR_INVALID_LENGTH",
            "error:030000B2:digital envelope routines::not XOF or invalid length",
        ));
    }
    Ok(())
}

/// Builds the error of a failed allocation.
fn allocation_failed() -> nurt_js::Thrown {
    errors::node_error(ErrorKind::RangeError, "ERR_MEMORY_ALLOCATION_FAILED", "Array buffer allocation failed")
}

/// The output of a digest: a digest of the Keccak family gives `length` bytes
/// or its own size, any other digest is cut to `length` when that is shorter.
fn finish_digest(digest: Digest, length: Option<usize>) -> JsResult<Vec<u8>> {
    if matches!(digest, Digest::Keccak(_)) {
        let size = length.unwrap_or_else(|| digest.output_size());
        return digest.finish_keccak(size).ok_or_else(allocation_failed);
    }
    let mut bytes = digest.finish();
    if let Some(length) = length.filter(|length| *length < bytes.len()) {
        bytes.truncate(length);
    }
    Ok(bytes)
}

/// `isKeyAlgorithmAvailable(name)`: the asymmetric key types of `crypto.subtle`
/// that the binding implements beyond RSA and EC.
fn is_key_algorithm_available(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    Ok(scope.boolean(matches!(
        name.as_str(),
        "Ed25519"
            | "X25519"
            | "Ed448"
            | "X448"
            | "ML-DSA-44"
            | "ML-DSA-65"
            | "ML-DSA-87"
            | "ML-KEM-512"
            | "ML-KEM-768"
            | "ML-KEM-1024"
    )))
}

/// Returns the bytes of the key.
fn key_bytes(scope: &mut dyn Scope, key: Value) -> JsResult<Vec<u8>> {
    if let Some(handle) = wrapped::<KeyHandle>(scope, key)? {
        return Ok(handle.data.borrow().secret_bytes().to_vec());
    }
    let undefined = scope.undefined();
    data_bytes(scope, key, undefined)
}

/// Initializes the HMAC with the key.
fn hmac_init(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(state) = wrapped::<HashState>(scope, call.this)? else {
        return Err(errors::invalid_this("Hmac"));
    };
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let Some(digest) = Digest::new(&name) else {
        return Err(invalid_digest(&name));
    };
    if digest.is_xof() {
        return Err(nurt_js::Thrown::Error(nurt_js::ErrorSpec::new(
            ErrorKind::Error,
            "error:00000000:lib(0)::reason(0)",
        )));
    }
    let key = call.arg(scope, 1);
    let key = key_bytes(scope, key)?;
    *state.running.borrow_mut() = Running::Hmac(Hmac::new(digest, &key));
    Ok(scope.undefined())
}

/// Updates the hash with the data.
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

/// Returns the digest of the hash.
fn hash_digest(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let Some(state) = wrapped::<HashState>(scope, call.this)? else {
        return Err(errors::invalid_this("Hash"));
    };
    let running = std::mem::replace(&mut *state.running.borrow_mut(), Running::Empty);
    let bytes = match running {
        Running::Hash(digest, length) => finish_digest(digest, length)?,
        Running::Hmac(mac) => mac.finish(),
        Running::Empty => Vec::new(),
    };
    let encoding = call.arg(scope, 0);
    output(scope, bytes, encoding)
}

/// Returns the digest of the data in one call.
fn one_shot_digest(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let function_name = call.arg(scope, 7);
    let function_name = hash_jobs::optional_bytes(scope, function_name)?;
    let customization = call.arg(scope, 8);
    let customization = hash_jobs::optional_bytes(scope, customization)?;
    let Some(mut digest) = Digest::new_customized(&name, &function_name, &customization) else {
        return Err(nurt_js::Thrown::Error(nurt_js::ErrorSpec::new(
            ErrorKind::Error,
            format!("Digest method {name} is not supported"),
        )));
    };
    let length = call.arg(scope, 6);
    let length = match scope.kind(length) {
        ValueKind::Number => Some(num_traits::AsPrimitive::<usize>::as_(scope.to_number(length)?)),
        _ => None,
    };
    if check_output_length(&digest, length).is_err() {
        let length = length.unwrap_or_default();
        return Err(nurt_js::Thrown::Error(nurt_js::ErrorSpec::new(
            ErrorKind::Error,
            format!("Output length {length} is invalid for {name}, which does not support XOF"),
        )));
    }
    let input = call.arg(scope, 3);
    let undefined = scope.undefined();
    let bytes = data_bytes(scope, input, undefined)?;
    digest.update(&bytes);
    let result = finish_digest(digest, length)?;
    let encoding = call.arg(scope, 4);
    output(scope, result, encoding)
}

/// Compares two buffers in constant time.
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
        if let Some(window) = bytes.get_mut(start..end) {
            failed = getrandom::fill(window).is_err();
        }
    });
    if !found {
        return Err(errors::invalid_arg_type(scope, "buf", &["ArrayBuffer", "ArrayBufferView"], target));
    }
    if failed {
        return Err(errors::node_error(ErrorKind::Error, "ERR_OPERATION_FAILED", "Operation failed: random generator"));
    }
    Ok(())
}

/// Returns the optional index of the value.
fn optional_index(scope: &mut dyn Scope, value: Value) -> JsResult<Option<usize>> {
    match scope.kind(value) {
        ValueKind::Number => Ok(Some(num_traits::AsPrimitive::<usize>::as_(scope.to_number(value)?.max(0.0)))),
        _ => Ok(None),
    }
}

/// Fills the buffer with random bytes synchronously.
fn random_fill_sync(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let target = call.arg(scope, 0);
    let offset = call.arg(scope, 1);
    let offset = optional_index(scope, offset)?.unwrap_or(0);
    let size = call.arg(scope, 2);
    let size = optional_index(scope, size)?;
    fill_random(scope, target, offset, size)?;
    Ok(target)
}

/// Returns a secure buffer of random bytes.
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
    Native(jobs::NativeWork),
}

struct JobState {
    mode: f64,
    work: RefCell<Option<JobWork>>,
}

/// Constructs the job that generates random bytes.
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

/// Constructs the job that derives a key with PBKDF2.
fn pbkdf2_job_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mode = call.arg(scope, 0);
    let mode = scope.to_number(mode)?;
    let undefined = scope.undefined();
    let password = call.arg(scope, 1);
    let password = key_bytes(scope, password)?;
    let salt = call.arg(scope, 2);
    let salt = data_bytes(scope, salt, undefined)?;
    let iterations = call.arg(scope, 3);
    let iterations = num_traits::AsPrimitive::<u32>::as_(scope.to_number(iterations)?.max(1.0));
    let length = call.arg(scope, 4);
    let length = num_traits::AsPrimitive::<usize>::as_(scope.to_number(length)?.max(0.0));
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
        JobWork::Pbkdf2 { digest, .. } if digest.is_xof() => {
            let error = scope.new_error(
                &nurt_js::ErrorSpec::new(ErrorKind::Error, "PBKDF2 derivation failed")
                    .with_code("ERR_OSSL_XOF_DIGESTS_NOT_ALLOWED"),
            )?;
            Ok((error, undefined))
        }
        JobWork::Pbkdf2 { digest, password, salt, iterations, length } => {
            let bytes = pbkdf2(&digest, &password, &salt, iterations, length);
            let result = scope.new_array_buffer_from_vec(bytes)?;
            Ok((undefined, result))
        }
        JobWork::Native(work) => match work(scope) {
            Ok(result) => Ok((undefined, result)),
            Err(nurt_js::Thrown::Error(spec)) => {
                let error = scope.new_error(&spec)?;
                Ok((error, undefined))
            }
            Err(nurt_js::Thrown::Value(error)) => Ok((error, undefined)),
            Err(other) => Err(other),
        },
    }
}

/// The promise of a job of `crypto.subtle`: the result, or a rejection with an
/// `OperationError` whose cause is the error of the job.
fn web_crypto_promise(scope: &mut dyn Scope, error: Value, result: Value) -> JsResult<Value> {
    if scope.kind(error) == ValueKind::Undefined {
        return scope.promise_resolve(result);
    }
    let class = crate::bindings::builtins::per_context_export(scope, "DOMException")?;
    let message = scope.string("The operation failed for an operation-specific reason")?;
    let options = scope.new_object()?;
    scope.set_string(options, "name", "OperationError")?;
    scope.set_named(options, "cause", error)?;
    let exception = scope.construct(class, &[message, options])?;
    scope.promise_reject(exception)
}

/// Runs the job.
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
    if state.mode == JOB_WEB_CRYPTO {
        let (error, result) = perform(scope, work)?;
        return web_crypto_promise(scope, error, result);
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

/// The handle behind an object of the `NativeKeyObject` class.
struct NativeKey {
    handle: Persistent,
}

/// The slots behind an object of the `NativeCryptoKey` class.
struct NativeCryptoKey {
    slots: Vec<Persistent>,
}

/// Creates the class of native key objects.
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

/// Returns the slots of the key object.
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

/// Creates the class of cryptographic keys.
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
    let result = scope.call(callback, undefined, &[class])?;
    let internal = scope.get(result, PropertyKey::Index(1))?;
    jobs::remember_crypto_key_class(scope, internal)?;
    Ok(result)
}

/// Returns the slots of the cryptographic key.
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the hexadecimal text of the bytes for the tests.
    fn hex(bytes: &[u8]) -> String {
        codec::hex_encode(bytes)
    }

    /// Covers the case: digests accept the names of openssl.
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

    /// Covers the case: hmac matches rfc 4231.
    #[test]
    fn hmac_matches_rfc_4231() {
        let mut mac = Hmac::new(Digest::new("sha256").unwrap(), b"Jefe");
        mac.update(b"what do ya want for nothing?");
        assert_eq!(
            hex(&mac.finish()),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    /// Covers the case: sha3 and shake digests accept the names of openssl.
    #[test]
    fn sha3_and_shake_digests_accept_the_names_of_openssl() {
        for name in ["sha3-256", "SHA3-256", "RSA-SHA3-256"] {
            let mut digest = Digest::new(name).unwrap();
            digest.update(b"abc");
            assert_eq!(
                hex(&digest.finish()),
                "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"
            );
        }
        assert!(Digest::new("sha3_256").is_none());
        assert!(Digest::new("sha3-128").is_none());
        let shake = Digest::new("SHAKE128").unwrap();
        assert!(shake.is_xof());
        assert_eq!(shake.output_size(), 16);
        assert_eq!(Digest::new("shake256").unwrap().output_size(), 32);
        assert!(!Digest::new("sha3-512").unwrap().is_xof());
    }

    /// Covers the case: xof output has the requested length.
    #[test]
    fn xof_output_has_the_requested_length() {
        let mut digest = Digest::new("shake128").unwrap();
        digest.update(b"abc");
        assert_eq!(hex(&finish_digest(digest.clone(), Some(5)).unwrap()), "5881092dd8");
        assert_eq!(hex(&finish_digest(digest.clone(), None).unwrap()), "5881092dd818bf5cf8a3ddb793fbcba7");
        assert!(finish_digest(digest, Some(0)).unwrap().is_empty());
        let fixed = Digest::new("sha3-256").unwrap();
        assert!(check_output_length(&fixed, Some(32)).is_ok());
        assert!(check_output_length(&fixed, Some(31)).is_err());
        assert!(check_output_length(&Digest::new("sha256").unwrap(), Some(10)).is_ok());
    }

    /// Covers the case: customized shake follows sp 800 185.
    #[test]
    fn customized_shake_follows_sp_800_185() {
        let mut digest = Digest::new_customized("shake128", b"", b"Email Signature").unwrap();
        digest.update(&[0, 1, 2, 3]);
        assert_eq!(
            hex(&finish_digest(digest, Some(32)).unwrap()),
            "c1c36925b6409a04f1b504fcbca9d82b4017277cb5ed2b2065fc1d3814d5aaf5"
        );
        let mut plain = Digest::new_customized("cshake128", b"", b"").unwrap();
        plain.update(b"abc");
        assert_eq!(hex(&finish_digest(plain, Some(32)).unwrap()), "5881092dd818bf5cf8a3ddb793fbcba74097d5c526a6d35f97b83351940f2cc8");
    }

    /// Covers the case: hmac over sha3 uses the rate as the block.
    #[test]
    fn hmac_over_sha3_uses_the_rate_as_the_block() {
        let key: Vec<u8> = (0..32).collect();
        let mut mac = Hmac::new(Digest::new("sha3-256").unwrap(), &key);
        mac.update(b"Sample message for keylen<blocklen");
        assert_eq!(
            hex(&mac.finish()),
            "4fe8e202c4f058e8dddc23d8c34e467343e23555e24fc2f025d598f558f67205"
        );
        let mut long = Hmac::new(Digest::new("sha3-512").unwrap(), b"Jefe");
        long.update(b"what do ya want for nothing?");
        assert_eq!(
            hex(&long.finish()),
            "5a4bfeab6166427c7a3647b747292b8384537cdb89afb3bf5665e4c5e709350b287baec921fd7ca0ee7a0c31d022a95e1fc92ba9d77df883960275beb4e62024"
        );
        assert_eq!(Digest::new("sha3-224").unwrap().block_size(), 144);
        assert_eq!(Digest::new("sha3-384").unwrap().block_size(), 104);
    }

    /// Covers the case: pbkdf2 and hkdf accept sha3.
    #[test]
    fn pbkdf2_and_hkdf_accept_sha3() {
        let digest = Digest::new("sha3-256").unwrap();
        assert_eq!(hex(&pbkdf2(&digest, b"p", b"s", 2, 20)), "d15fbbb4c04a81cc42cfafd1091fe153926d900b");
        assert_eq!(
            hex(&jobs::hkdf("sha3-256", b"k", b"s", b"i", 20).unwrap()),
            "75b84d244b91bf9d0b898bcc2488ac7107496a90"
        );
    }

    /// Covers the case: pbkdf2 matches rfc 6070.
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
