// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/jobs.rs
// Responsibility:   The native jobs of the crypto binding: key derivation, key generation, Diffie-Hellman, primes and the jobs of crypto.subtle.
// Dependencies:     nurt_js, num-bigint, scrypt, rsa, p256, p384, p521, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native jobs.
//!
//! Each constructor of this module reads its arguments and returns the work
//! of the job as a closure; `run()` of the binding runs the closure at once
//! (`kCryptoJobSync`), in a microtask (`kCryptoJobAsync`) or into a promise
//! (`kCryptoJobWebCrypto`). The closure returns the result value or the error
//! that `run()` reports.

use std::rc::Rc;

use num_bigint::BigUint;
use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, ScopeExt, Thrown, Value, ValueKind};

use super::cipher;
use super::keys::{
    self, Asymmetric, Curve, KEY_PRIVATE, KEY_PUBLIC, KEY_SECRET, KeyData, Material, on_curve,
};
use super::other_keys;
use super::sign::{self, RsaCipherOptions, RsaDirection};
use super::{Digest, Hmac, data_bytes, wrapped};
use crate::bindings::fs::codec;
use crate::errors;

/// The work of a native job.
pub(crate) type NativeWork = Box<dyn FnOnce(&mut dyn Scope) -> JsResult<Value>>;

/// `kWebCryptoCipherEncrypt`.
const WEB_ENCRYPT: f64 = 0.0;

/// Returns the bytes of the value, or nothing for an undefined value.
fn undefined_or_bytes(scope: &mut dyn Scope, value: Value) -> JsResult<Option<Vec<u8>>> {
    if matches!(scope.kind(value), ValueKind::Undefined | ValueKind::Null) {
        return Ok(None);
    }
    let undefined = scope.undefined();
    Ok(Some(data_bytes(scope, value, undefined)?))
}

/// Returns the bytes of the value.
fn bytes(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    let undefined = scope.undefined();
    data_bytes(scope, value, undefined)
}

/// Returns the text of the value, if it is text.
fn text(scope: &mut dyn Scope, value: Value) -> JsResult<Option<String>> {
    if matches!(scope.kind(value), ValueKind::String) {
        Ok(Some(scope.to_rust_string(value)?))
    } else {
        Ok(None)
    }
}

/// Returns the number of the value, if it is one.
fn number(scope: &mut dyn Scope, value: Value) -> Option<f64> {
    scope.as_number(value)
}

/// Builds the error of a failed operation.
fn operation_failed(message: &str) -> Thrown {
    errors::node_error(ErrorKind::Error, "ERR_CRYPTO_OPERATION_FAILED", message)
}

/// The key data of a `KeyObjectHandle` argument.
fn handle_key(scope: &mut dyn Scope, value: Value) -> JsResult<KeyData> {
    keys::handle_data(scope, value)?
        .ok_or_else(|| errors::invalid_arg_type(scope, "key", &["KeyObjectHandle"], value))
}

/// Returns the random bytes of the length.
fn random(length: usize) -> JsResult<Vec<u8>> {
    let mut out = vec![0_u8; length];
    getrandom::fill(&mut out).map_err(|_| operation_failed("random generator"))?;
    Ok(out)
}

// The key derivation follows.

/// HKDF of RFC 5869.
pub(crate) fn hkdf(
    name: &str,
    key: &[u8],
    salt: &[u8],
    info: &[u8],
    length: usize,
) -> Option<Vec<u8>> {
    let digest = Digest::new(name)?;
    let size = digest.clone().finish().len();
    if length > 255 * size {
        return None;
    }
    let salt = if salt.is_empty() {
        vec![0_u8; size]
    } else {
        salt.to_vec()
    };
    let mut extract = Hmac::new(digest.clone(), &salt);
    extract.update(key);
    let prk = extract.finish();
    let mut out = Vec::with_capacity(length);
    let mut previous: Vec<u8> = Vec::new();
    let mut counter = 1_u8;
    while out.len() < length {
        let mut expand = Hmac::new(digest.clone(), &prk);
        expand.update(&previous);
        expand.update(info);
        expand.update(&[counter]);
        previous = expand.finish();
        out.extend_from_slice(&previous);
        counter = counter.wrapping_add(1);
    }
    out.truncate(length);
    Some(out)
}

/// `new HKDFJob(mode, hash, key, salt, info, length)`.
pub(crate) fn hkdf_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let hash = call.arg(scope, 1);
    let hash = scope.to_rust_string(hash)?;
    let key = call.arg(scope, 2);
    let key = match keys::handle_data(scope, key)? {
        Some(data) => data.secret_bytes().to_vec(),
        None => bytes(scope, key)?,
    };
    let salt = call.arg(scope, 3);
    let salt = bytes(scope, salt)?;
    let info = call.arg(scope, 4);
    let info = bytes(scope, info)?;
    let length = call.arg(scope, 5);
    let length = num_traits::AsPrimitive::<usize>::as_(number(scope, length).unwrap_or(0.0));
    if Digest::new(&hash).is_none() {
        return Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_CRYPTO_INVALID_DIGEST",
            format!("Invalid digest: {hash}"),
        ));
    }
    Ok(Box::new(move |scope| {
        if Digest::new(&hash).is_some_and(|digest| digest.is_xof()) {
            return Err(errors::node_error(
                ErrorKind::Error,
                "ERR_OSSL_XOF_DIGESTS_NOT_ALLOWED",
                "HKDF derivation failed",
            ));
        }
        let out = hkdf(&hash, &key, &salt, &info, length).ok_or_else(|| {
            errors::node_error(
                ErrorKind::RangeError,
                "ERR_CRYPTO_INVALID_KEYLEN",
                "Invalid key length",
            )
        })?;
        scope.new_array_buffer_from_vec(out)
    }))
}

/// `new ScryptJob(mode, password, salt, N, r, p, maxmem, keylen)`.
pub(crate) fn scrypt_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let password = call.arg(scope, 1);
    let password = bytes(scope, password)?;
    let salt = call.arg(scope, 2);
    let salt = bytes(scope, salt)?;
    let [n, r, p, maxmem, length] = [3, 4, 5, 6, 7].map(|index| {
        let value = call.arg(scope, index);
        scope.as_number(value).unwrap_or(0.0)
    });
    let (r, p, length) = (
        num_traits::AsPrimitive::<u32>::as_(r),
        num_traits::AsPrimitive::<u32>::as_(p),
        num_traits::AsPrimitive::<usize>::as_(length),
    );
    let invalid = || {
        errors::node_error(
            ErrorKind::RangeError,
            "ERR_CRYPTO_INVALID_SCRYPT_PARAMS",
            "Invalid scrypt params",
        )
    };
    if n < 2.0
        || n.fract() != 0.0
        || num_traits::AsPrimitive::<u64>::as_(n).count_ones() != 1
        || r == 0
        || p == 0
    {
        return Err(invalid());
    }
    let log_n =
        num_traits::AsPrimitive::<u8>::as_(num_traits::AsPrimitive::<u64>::as_(n).trailing_zeros());
    let memory = 128.0 * n * f64::from(r) + 128.0 * f64::from(r) * f64::from(p);
    if memory > maxmem {
        return Err(errors::node_error(
            ErrorKind::RangeError,
            "ERR_CRYPTO_INVALID_SCRYPT_PARAMS",
            "Invalid scrypt params: error:030000AC:digital envelope routines::memory limit exceeded",
        ));
    }
    let params = scrypt::Params::new(log_n, r, p).map_err(|_| invalid())?;
    Ok(Box::new(move |scope| {
        let mut out = vec![0_u8; length];
        if length > 0 {
            scrypt::scrypt(&password, &salt, &params, &mut out).map_err(|_| invalid())?;
        }
        scope.new_array_buffer_from_vec(out)
    }))
}

// The HMAC of crypto.subtle follows.

/// `new HmacJob(mode, signMode, hash, key, data, signature)`.
pub(crate) fn hmac_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let mode = call.arg(scope, 1);
    let verify = number(scope, mode) == Some(1.0);
    let name = call.arg(scope, 2);
    let name = scope.to_rust_string(name)?;
    let key = call.arg(scope, 3);
    let key = handle_key(scope, key)?.secret_bytes().to_vec();
    let data = call.arg(scope, 4);
    let data = bytes(scope, data)?;
    let signature = call.arg(scope, 5);
    let signature = undefined_or_bytes(scope, signature)?;
    let digest = Digest::new(&name).ok_or_else(|| operation_failed("unsupported digest"))?;
    Ok(Box::new(move |scope| {
        let mut mac = Hmac::new(digest, &key);
        mac.update(&data);
        let result = mac.finish();
        if verify {
            let valid =
                signature.is_some_and(|signature| cipher::constant_time_equal(&signature, &result));
            Ok(scope.boolean(valid))
        } else {
            scope.new_array_buffer_from_vec(result)
        }
    }))
}

// The ciphers of crypto.subtle follow.

/// `new AESCipherJob(mode, cipherMode, key, data, variant, iv, length,
/// additionalData)`.
pub(crate) fn aes_cipher_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let direction = call.arg(scope, 1);
    let encrypt = number(scope, direction) == Some(WEB_ENCRYPT);
    let key = call.arg(scope, 2);
    let key = handle_key(scope, key)?.secret_bytes().to_vec();
    let data = call.arg(scope, 3);
    let data = bytes(scope, data)?;
    let variant = call.arg(scope, 4);
    let variant = num_traits::AsPrimitive::<i32>::as_(number(scope, variant).unwrap_or(-1.0));
    let iv = call.arg(scope, 5);
    let iv = undefined_or_bytes(scope, iv)?.unwrap_or_default();
    let length = call.arg(scope, 6);
    let length = number(scope, length);
    let aad = call.arg(scope, 7);
    let aad = undefined_or_bytes(scope, aad)?.unwrap_or_default();
    // The variants of Node: CTR 0-2, CBC 3-5, GCM 6-8, KW 9-11, OCB 12-14.
    let kind = variant / 3;
    Ok(Box::new(move |scope| {
        let failed = || operation_failed("Cipher job failed");
        let out = match kind {
            0 => cipher::aes_ctr(
                &key,
                &iv,
                num_traits::AsPrimitive::<u32>::as_(length.unwrap_or(64.0)),
                &data,
            )
            .ok_or_else(failed)?,
            1 => {
                if encrypt {
                    cipher::aes_cbc_encrypt(&key, &iv, &data)
                } else {
                    cipher::aes_cbc_decrypt(&key, &iv, &data).ok_or_else(failed)?
                }
            }
            2 => {
                let tag = num_traits::AsPrimitive::<usize>::as_(length.unwrap_or(16.0));
                if encrypt {
                    cipher::gcm_seal(&key, &iv, &aad, &data, tag).ok_or_else(failed)?
                } else {
                    cipher::gcm_open(&key, &iv, &aad, &data, tag).ok_or_else(failed)?
                }
            }
            3 => {
                if encrypt {
                    cipher::aes_kw_wrap(&key, &data).ok_or_else(failed)?
                } else {
                    cipher::aes_kw_unwrap(&key, &data).ok_or_else(failed)?
                }
            }
            _ => return Err(operation_failed("Unsupported cipher")),
        };
        scope.new_array_buffer_from_vec(out)
    }))
}

/// `new ChaCha20Poly1305CipherJob(mode, cipherMode, key, data, iv,
/// additionalData)`.
pub(crate) fn chacha_cipher_job(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
) -> JsResult<NativeWork> {
    let direction = call.arg(scope, 1);
    let encrypt = number(scope, direction) == Some(WEB_ENCRYPT);
    let key = call.arg(scope, 2);
    let key = handle_key(scope, key)?.secret_bytes().to_vec();
    let data = call.arg(scope, 3);
    let data = bytes(scope, data)?;
    let iv = call.arg(scope, 4);
    let iv = bytes(scope, iv)?;
    let aad = call.arg(scope, 5);
    let aad = undefined_or_bytes(scope, aad)?.unwrap_or_default();
    Ok(Box::new(move |scope| {
        let out = if encrypt {
            cipher::chacha_seal(&key, &iv, &aad, &data)
        } else {
            cipher::chacha_open(&key, &iv, &aad, &data)
        };
        let out = out.ok_or_else(|| operation_failed("Cipher job failed"))?;
        scope.new_array_buffer_from_vec(out)
    }))
}

/// `new RSACipherJob(mode, cipherMode, key, data, variant, hash, label)`.
pub(crate) fn rsa_cipher_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let direction = call.arg(scope, 1);
    let encrypt = number(scope, direction) == Some(WEB_ENCRYPT);
    let key = call.arg(scope, 2);
    let key = handle_key(scope, key)?;
    let data = call.arg(scope, 3);
    let data = bytes(scope, data)?;
    let hash = call.arg(scope, 5);
    let hash = text(scope, hash)?.unwrap_or_else(|| "sha1".to_owned());
    let label = call.arg(scope, 6);
    let label = undefined_or_bytes(scope, label)?.unwrap_or_default();
    Ok(Box::new(move |scope| {
        let options = RsaCipherOptions {
            padding: sign::PADDING_OAEP,
            oaep_hash: hash,
            mgf1_hash: None,
            label,
        };
        let asymmetric = key
            .asymmetric()
            .ok_or_else(|| operation_failed("Not an RSA key"))?;
        let direction = if encrypt {
            RsaDirection::PublicEncrypt
        } else {
            RsaDirection::PrivateDecrypt
        };
        let out = sign::rsa_cipher(asymmetric, direction, &data, &options)?;
        scope.new_array_buffer_from_vec(out)
    }))
}

// The key generation follows.

/// The key of the web crypto `InternalCryptoKey` class of a runtime.
const CRYPTO_KEY_CLASS_KEY: &str = "nurt.node.crypto.internal_crypto_key";

/// The `InternalCryptoKey` class that `createCryptoKeyClass` returned.
pub(crate) struct CryptoKeyClass {
    pub(crate) class: nurt_js::Persistent,
}

/// Remembers the `InternalCryptoKey` class.
pub(crate) fn remember_crypto_key_class(scope: &mut dyn Scope, class: Value) -> JsResult<()> {
    let class = scope.persist(class, 1)?;
    scope.store_host_data(CRYPTO_KEY_CLASS_KEY, CryptoKeyClass { class });
    Ok(())
}

/// A new `CryptoKey` of `data`.
fn crypto_key(
    scope: &mut dyn Scope,
    data: KeyData,
    algorithm: Value,
    usages: Value,
    extractable: Value,
) -> JsResult<Value> {
    let Some(class) = scope.host_data_as::<CryptoKeyClass>(CRYPTO_KEY_CLASS_KEY) else {
        return Err(errors::invalid_state(
            "the class CryptoKey was not registered",
        ));
    };
    let Some(constructor) = scope.persistent_get(class.class) else {
        return Err(errors::invalid_state("the class CryptoKey was released"));
    };
    let handle = keys::new_handle(scope, data)?;
    scope.construct(constructor, &[handle, algorithm, usages, extractable])
}

/// The encoding of a private key: `(format, type, cipher, passphrase)`.
type PrivateEncoding = (f64, f64, Option<String>, Option<Vec<u8>>);

/// The output encodings of a key pair job: `(format, type)` of the public key
/// and the encoding of the private key.
struct PairEncoding {
    public: Option<(f64, f64)>,
    private: Option<PrivateEncoding>,
}

/// The rest of the arguments of a key pair job: the encodings, or the web
/// crypto arguments `(algorithm, public usages, private usages, extractable)`.
enum PairOutput {
    Node(PairEncoding),
    Web([nurt_js::Persistent; 4]),
}

/// Returns the output of a key pair.
fn pair_output(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    first: usize,
) -> JsResult<(bool, PairOutput)> {
    let mode = call.arg(scope, 0);
    if number(scope, mode) == Some(2.0) {
        let mut kept = Vec::with_capacity(4);
        for index in first..first + 4 {
            let value = call.arg(scope, index);
            kept.push(scope.persist(value, 1)?);
        }
        let &[algorithm, public_usages, private_usages, extractable] = kept.as_slice() else {
            return Err(errors::invalid_state(
                "the key pair arguments are incomplete",
            ));
        };
        return Ok((
            true,
            PairOutput::Web([algorithm, public_usages, private_usages, extractable]),
        ));
    }
    let values: Vec<Value> = (first..first + 6)
        .map(|index| call.arg(scope, index))
        .collect();
    let &[
        public_format,
        public_kind,
        private_format,
        private_kind,
        cipher_value,
        passphrase_value,
    ] = values.as_slice()
    else {
        return Err(errors::invalid_state(
            "the key pair arguments are incomplete",
        ));
    };
    let public = match (number(scope, public_format), number(scope, public_kind)) {
        (Some(format), Some(kind)) => Some((format, kind)),
        (Some(format), None) => Some((format, keys::ENCODING_SPKI)),
        _ => None,
    };
    let private = match number(scope, private_format) {
        Some(format) => {
            let kind = number(scope, private_kind).unwrap_or(keys::ENCODING_PKCS8);
            let cipher = text(scope, cipher_value)?;
            let passphrase = undefined_or_bytes(scope, passphrase_value)?;
            Some((format, kind, cipher, passphrase))
        }
        None => None,
    };
    Ok((false, PairOutput::Node(PairEncoding { public, private })))
}

/// Encodes the key data in the requested encoding.
fn encode_key(
    scope: &mut dyn Scope,
    data: KeyData,
    encoding: Option<PrivateEncoding>,
) -> JsResult<Value> {
    let Some((format, kind, cipher, passphrase)) = encoding else {
        return keys::new_handle(scope, data);
    };
    if format == keys::FORMAT_JWK {
        let target = scope.new_object()?;
        keys::write_jwk(scope, &data, target)?;
        return Ok(target);
    }
    let out = keys::export_asymmetric(
        &data,
        format,
        kind,
        cipher.as_deref(),
        passphrase.as_deref(),
    )?;
    if format == keys::FORMAT_PEM {
        scope.string(&String::from_utf8_lossy(&out))
    } else {
        codec::make_buffer(scope, out)
    }
}

/// Finishes the generation of a key pair.
fn finish_pair(scope: &mut dyn Scope, key: Asymmetric, output: PairOutput) -> JsResult<Value> {
    let public = KeyData {
        kind: KEY_PUBLIC,
        material: Material::Asymmetric(key.to_public()),
    };
    let private = KeyData {
        kind: KEY_PRIVATE,
        material: Material::Asymmetric(key),
    };
    match output {
        PairOutput::Node(encoding) => {
            let public = encode_key(
                scope,
                public,
                encoding
                    .public
                    .map(|(format, kind)| (format, kind, None, None)),
            )?;
            let private = encode_key(scope, private, encoding.private)?;
            scope.new_array_from(&[public, private])
        }
        PairOutput::Web(kept) => {
            let mut values = Vec::with_capacity(4);
            for handle in kept {
                values.push(
                    scope
                        .persistent_get(handle)
                        .unwrap_or_else(|| scope.undefined()),
                );
                scope.persistent_delete(handle);
            }
            let extractable = scope_true(scope);
            let &[
                algorithm,
                public_usages,
                private_usages,
                private_extractable,
            ] = values.as_slice()
            else {
                return Err(errors::invalid_state(
                    "the key pair arguments were released",
                ));
            };
            let public = crypto_key(scope, public, algorithm, public_usages, extractable)?;
            let private = crypto_key(
                scope,
                private,
                algorithm,
                private_usages,
                private_extractable,
            )?;
            let result = scope.new_object()?;
            scope.set_named(result, "publicKey", public)?;
            scope.set_named(result, "privateKey", private)?;
            Ok(result)
        }
    }
}

/// Returns the value true of the scope.
fn scope_true(scope: &mut dyn Scope) -> Value {
    scope.boolean(true)
}

/// A new RSA key.
pub(crate) fn generate_rsa(
    bits: usize,
    exponent: u64,
    pss: Option<keys::PssParams>,
) -> JsResult<Asymmetric> {
    let mut rng = getrandom::SysRng;
    let exponent = rsa::BoxedUint::from(exponent);
    let private = rsa::PrivateKey::new_with_exp(&mut rng, bits, exponent).map_err(|_| {
        keys::ossl_error(
            "ERR_OSSL_BN_BITS_TOO_SMALL",
            "error:1C80006C:Provider routines::key size too small",
        )
    })?;
    let public = private.to_public_key();
    Ok(Asymmetric::Rsa {
        public: Rc::new(public),
        private: Some(Rc::new(private)),
        pss,
    })
}

/// A new EC key on `curve`.
pub(crate) fn generate_ec(curve: Curve) -> JsResult<Asymmetric> {
    loop {
        let secret = random(curve.field_bytes())?;
        if let Ok(key) = keys::ec_from_secret(curve, &secret) {
            return Ok(key);
        }
    }
}

/// `new RsaKeyPairGenJob(mode, variant, modulusLength, publicExponent,
/// [hash, mgf1Hash, saltLength,] ...encoding)`.
pub(crate) fn rsa_pair_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let variant = call.arg(scope, 1);
    let pss_variant = number(scope, variant) == Some(1.0);
    let bits = call.arg(scope, 2);
    let bits = num_traits::AsPrimitive::<usize>::as_(number(scope, bits).unwrap_or(0.0));
    let exponent = call.arg(scope, 3);
    let exponent = num_traits::AsPrimitive::<u64>::as_(number(scope, exponent).unwrap_or(65_537.0));
    let web = {
        let mode = call.arg(scope, 0);
        number(scope, mode) == Some(2.0)
    };
    let (pss, first) = if pss_variant && !web {
        let hash = call.arg(scope, 4);
        let hash = text(scope, hash)?;
        let mgf1 = call.arg(scope, 5);
        let mgf1 = text(scope, mgf1)?;
        let salt = call.arg(scope, 6);
        let salt = number(scope, salt).map(num_traits::AsPrimitive::<u32>::as_);
        let hash = hash.and_then(|name| sign::canonical_digest(&name).map(str::to_owned));
        let mgf1 = mgf1.and_then(|name| sign::canonical_digest(&name).map(str::to_owned));
        let params = keys::PssParams {
            mgf1_hash: mgf1.or_else(|| hash.clone()),
            salt_length: salt.or_else(|| {
                hash.as_deref()
                    .map(|name| num_traits::AsPrimitive::<u32>::as_(sign::hash(name, &[]).len()))
            }),
            hash,
        };
        (Some(params), 7)
    } else {
        (
            if pss_variant {
                Some(keys::PssParams::default())
            } else {
                None
            },
            4,
        )
    };
    let (_, output) = pair_output(scope, call, first)?;
    if bits < 512 {
        return Err(keys::ossl_error(
            "ERR_OSSL_BN_BITS_TOO_SMALL",
            "error:1C80006C:Provider routines::key size too small",
        ));
    }
    Ok(Box::new(move |scope| {
        let key = generate_rsa(bits, exponent, pss)?;
        finish_pair(scope, key, output)
    }))
}

/// Builds the error of an invalid curve.
fn invalid_curve() -> Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_INVALID_CURVE",
        "Invalid EC curve name",
    )
}

/// `new EcKeyPairGenJob(mode, namedCurve, paramEncoding, ...encoding)`.
pub(crate) fn ec_pair_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let curve = Curve::from_name(&name).ok_or_else(invalid_curve)?;
    let (_, output) = pair_output(scope, call, 3)?;
    Ok(Box::new(move |scope| {
        let key = generate_ec(curve)?;
        finish_pair(scope, key, output)
    }))
}

/// `new NamedKeyPairGenJob(mode, name, ...encoding)` for Ed25519, X25519,
/// Ed448, X448, ML-DSA and ML-KEM.
pub(crate) fn named_pair_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let lower = name.to_ascii_lowercase();
    if other_keys::is_named(&lower) {
        let (_, output) = pair_output(scope, call, 2)?;
        return Ok(Box::new(move |scope| {
            let key =
                other_keys::generate_named(&lower).unwrap_or_else(|| Err(keys::unsupported()))?;
            finish_pair(scope, Asymmetric::Other(key), output)
        }));
    }
    if lower != "ed25519" && lower != "x25519" {
        return Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_INVALID_ARG_VALUE",
            format!("The argument 'type' must be a supported key type. Received '{name}'"),
        ));
    }
    let (_, output) = pair_output(scope, call, 2)?;
    Ok(Box::new(move |scope| {
        let seed: [u8; 32] = random(32)?
            .try_into()
            .map_err(|_| operation_failed("random generator"))?;
        let raw = if lower == "ed25519" {
            "ed25519"
        } else {
            "x25519"
        };
        let key = keys::raw_private(raw, &seed)?;
        finish_pair(scope, key, output)
    }))
}

/// `new DsaKeyPairGenJob(mode, modulusLength, divisorLength, ...encoding)`;
/// a divisor length of -1 takes the default of OpenSSL.
pub(crate) fn dsa_pair_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let modulus = call.arg(scope, 1);
    let modulus = num_traits::AsPrimitive::<u64>::as_(number(scope, modulus).unwrap_or(0.0));
    let divisor = call.arg(scope, 2);
    let divisor = number(scope, divisor).unwrap_or(-1.0);
    let divisor = if divisor < 0.0 {
        if modulus >= 2048 { 256 } else { 224 }
    } else {
        num_traits::AsPrimitive::<u64>::as_(divisor)
    };
    let (_, output) = pair_output(scope, call, 3)?;
    Ok(Box::new(move |scope| {
        let key = other_keys::generate_dsa(modulus, divisor)?;
        finish_pair(scope, Asymmetric::Other(key), output)
    }))
}

/// `new DhKeyPairGenJob(mode, group, ...encoding)` or `new
/// DhKeyPairGenJob(mode, prime | primeLength, generator, ...encoding)`.
pub(crate) fn dh_pair_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let first = call.arg(scope, 1);
    if let Some(group) = text(scope, first)? {
        let Some((prime, generator)) = other_keys::dh_group(&group) else {
            return Err(errors::node_error(
                ErrorKind::Error,
                "ERR_CRYPTO_UNKNOWN_DH_GROUP",
                "Unknown DH group",
            ));
        };
        let (_, output) = pair_output(scope, call, 2)?;
        return Ok(Box::new(move |scope| {
            let key = other_keys::generate_dh(prime, generator, true)?;
            finish_pair(scope, Asymmetric::Other(key), output)
        }));
    }
    let length = number(scope, first);
    let prime = if length.is_some() {
        None
    } else {
        Some(BigUint::from_bytes_be(&bytes(scope, first)?))
    };
    let generator = call.arg(scope, 2);
    let generator = BigUint::from(num_traits::AsPrimitive::<u64>::as_(
        number(scope, generator).unwrap_or(2.0),
    ));
    let (_, output) = pair_output(scope, call, 3)?;
    Ok(Box::new(move |scope| {
        let prime = match prime {
            Some(prime) => prime,
            None => {
                let bits = num_traits::AsPrimitive::<u64>::as_(length.unwrap_or(0.0));
                if bits < 512 {
                    return Err(keys::ossl_error(
                        "ERR_OSSL_DH_MODULUS_TOO_SMALL",
                        "error:0280006F:Diffie-Hellman routines::modulus too small",
                    ));
                }
                let twenty_four = BigUint::from(24_u32);
                let rem = BigUint::from(23_u32);
                generate_prime(bits, true, Some(&twenty_four), Some(&rem))
                    .ok_or_else(|| operation_failed("prime generation"))?
            }
        };
        let key = other_keys::generate_dh(prime, generator, false)?;
        finish_pair(scope, Asymmetric::Other(key), output)
    }))
}

/// `new KEMEncapsulateJob(mode, key...)`: the shared key and the ciphertext.
pub(crate) fn kem_encapsulate_job(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
) -> JsResult<NativeWork> {
    let mode = call.arg(scope, 0);
    let web = number(scope, mode) == Some(2.0);
    let arguments = [
        call.arg(scope, 1),
        call.arg(scope, 2),
        call.arg(scope, 3),
        call.arg(scope, 4),
        call.arg(scope, 5),
    ];
    let key = keys::key_from_arguments(scope, arguments, KEY_PUBLIC)?;
    Ok(Box::new(move |scope| {
        let Some(Asymmetric::Other(key)) = key.asymmetric() else {
            return Err(keys::unsupported());
        };
        let (shared, ciphertext) = other_keys::encapsulate(key)?;
        if web {
            let result = scope.new_object()?;
            let shared = scope.new_array_buffer_from_vec(shared)?;
            scope.set_named(result, "sharedKey", shared)?;
            let ciphertext = scope.new_array_buffer_from_vec(ciphertext)?;
            scope.set_named(result, "ciphertext", ciphertext)?;
            return Ok(result);
        }
        let shared = codec::make_buffer(scope, shared)?;
        let ciphertext = codec::make_buffer(scope, ciphertext)?;
        scope.new_array_from(&[shared, ciphertext])
    }))
}

/// `new KEMDecapsulateJob(mode, key..., ciphertext)`: the shared key.
pub(crate) fn kem_decapsulate_job(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
) -> JsResult<NativeWork> {
    let mode = call.arg(scope, 0);
    let web = number(scope, mode) == Some(2.0);
    let arguments = [
        call.arg(scope, 1),
        call.arg(scope, 2),
        call.arg(scope, 3),
        call.arg(scope, 4),
        call.arg(scope, 5),
    ];
    let key = keys::key_from_arguments(scope, arguments, KEY_PRIVATE)?;
    let ciphertext = call.arg(scope, 6);
    let ciphertext = bytes(scope, ciphertext)?;
    Ok(Box::new(move |scope| {
        let Some(Asymmetric::Other(key)) = key.asymmetric() else {
            return Err(keys::unsupported());
        };
        let shared = other_keys::decapsulate(key, &ciphertext)?;
        if web {
            scope.new_array_buffer_from_vec(shared)
        } else {
            codec::make_buffer(scope, shared)
        }
    }))
}

/// `new SecretKeyGenJob(mode, length[, algorithm, usages, extractable])`.
pub(crate) fn secret_key_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let mode = call.arg(scope, 0);
    let web = number(scope, mode) == Some(2.0);
    let length = call.arg(scope, 1);
    let length = num_traits::AsPrimitive::<usize>::as_(number(scope, length).unwrap_or(0.0));
    let mut kept = Vec::new();
    if web {
        for index in 2..5 {
            let value = call.arg(scope, index);
            kept.push(scope.persist(value, 1)?);
        }
    }
    Ok(Box::new(move |scope| {
        let data = KeyData {
            kind: KEY_SECRET,
            material: Material::Secret(random(length / 8)?),
        };
        if kept.is_empty() {
            return keys::new_handle(scope, data);
        }
        let mut values = Vec::with_capacity(3);
        for handle in kept {
            values.push(
                scope
                    .persistent_get(handle)
                    .unwrap_or_else(|| scope.undefined()),
            );
            scope.persistent_delete(handle);
        }
        let &[algorithm, usages, extractable] = values.as_slice() else {
            return Err(errors::invalid_state("the key arguments were released"));
        };
        crypto_key(scope, data, algorithm, usages, extractable)
    }))
}

// Diffie-Hellman follows.

/// The shared secret of a private and a public key of the same type.
pub(crate) fn shared_secret(private: &Asymmetric, public: &Asymmetric) -> JsResult<Vec<u8>> {
    let incompatible = || {
        errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INCOMPATIBLE_KEY",
            format!(
                "Incompatible key types for Diffie-Hellman: {} and {}",
                private.type_name(),
                public.type_name()
            ),
        )
    };
    match (private, public) {
        (
            Asymmetric::Ec {
                curve,
                secret: Some(secret),
                ..
            },
            Asymmetric::Ec {
                curve: other,
                point,
                ..
            },
        ) => {
            if curve != other {
                return Err(incompatible());
            }
            ecdh(*curve, secret, point).ok_or_else(|| {
                errors::node_error(
                    ErrorKind::Error,
                    "ERR_CRYPTO_ECDH_INVALID_PUBLIC_KEY",
                    "Public key is not valid for specified curve",
                )
            })
        }
        (
            Asymmetric::X25519 {
                secret: Some(secret),
                ..
            },
            Asymmetric::X25519 { public, .. },
        ) => {
            let shared = curve25519_dalek::montgomery::MontgomeryPoint(*public)
                .mul_clamped(*secret)
                .to_bytes();
            if shared.iter().all(|byte| *byte == 0) {
                return Err(keys::ossl_error(
                    "ERR_OSSL_FAILED_DURING_DERIVATION",
                    "error:1C80006F:Provider routines::failed during derivation",
                ));
            }
            Ok(shared.to_vec())
        }
        (Asymmetric::Other(private), Asymmetric::Other(public)) => {
            other_keys::shared_secret(private, public).unwrap_or_else(|| Err(incompatible()))
        }
        _ => Err(incompatible()),
    }
}

/// ECDH of a secret scalar and a SEC1 point.
pub(crate) fn ecdh(curve: Curve, secret: &[u8], point: &[u8]) -> Option<Vec<u8>> {
    on_curve!(curve, c => {
        let secret = c::SecretKey::from_slice(secret).ok()?;
        let public = c::PublicKey::from_sec1_bytes(point).ok()?;
        let shared = c::elliptic_curve::ecdh::diffie_hellman(secret.to_nonzero_scalar(), public.as_affine());
        Some(shared.raw_secret_bytes().to_vec())
    })
}

/// `new DHBitsJob(mode, publicKey..., privateKey...)`.
pub(crate) fn dh_bits_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let public = [
        call.arg(scope, 1),
        call.arg(scope, 2),
        call.arg(scope, 3),
        call.arg(scope, 4),
        call.arg(scope, 5),
    ];
    let public = keys::key_from_arguments(scope, public, KEY_PUBLIC)?;
    let private = [
        call.arg(scope, 6),
        call.arg(scope, 7),
        call.arg(scope, 8),
        call.arg(scope, 9),
        call.arg(scope, 10),
    ];
    let private = keys::key_from_arguments(scope, private, KEY_PRIVATE)?;
    Ok(Box::new(move |scope| {
        let (Some(private), Some(public)) = (private.asymmetric(), public.asymmetric()) else {
            return Err(operation_failed("Diffie-Hellman needs asymmetric keys"));
        };
        let secret = shared_secret(private, public)?;
        scope.new_array_buffer_from_vec(secret)
    }))
}

// The prime numbers follow.

const SMALL_PRIMES: [u32; 54] = [
    2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89, 97,
    101, 103, 107, 109, 113, 127, 131, 137, 139, 149, 151, 157, 163, 167, 173, 179, 181, 191, 193,
    197, 199, 211, 223, 227, 229, 233, 239, 241, 251,
];

/// Returns a random number below the limit.
fn random_below(limit: &BigUint) -> BigUint {
    let length = num_traits::AsPrimitive::<usize>::as_(limit.bits()).div_ceil(8) + 8;
    let bytes = random(length).unwrap_or_else(|_| vec![7; length]);
    BigUint::from_bytes_be(&bytes) % limit
}

/// The Miller-Rabin test with `rounds` random bases.
pub(crate) fn is_probable_prime(candidate: &BigUint, rounds: usize) -> bool {
    let two = BigUint::from(2_u32);
    if *candidate < two {
        return false;
    }
    for small in SMALL_PRIMES {
        let small = BigUint::from(small);
        if *candidate == small {
            return true;
        }
        if (candidate % &small) == BigUint::from(0_u32) {
            return false;
        }
    }
    let one = BigUint::from(1_u32);
    let minus_one = candidate - &one;
    let shift = minus_one.trailing_zeros().unwrap_or(0);
    let odd = &minus_one >> shift;
    let range = candidate - BigUint::from(3_u32);
    'witness: for _ in 0..rounds {
        let base = random_below(&range) + &two;
        let mut x = base.modpow(&odd, candidate);
        if x == one || x == minus_one {
            continue;
        }
        for _ in 1..shift {
            x = x.modpow(&two, candidate);
            if x == minus_one {
                continue 'witness;
            }
        }
        return false;
    }
    true
}

/// A random prime of `bits` bits; with `safe` also `(p - 1) / 2` is prime;
/// with `add` the prime satisfies `p mod add == rem` (`rem` defaults to 1,
/// or 3 for a safe prime).
pub(crate) fn generate_prime(
    bits: u64,
    safe: bool,
    add: Option<&BigUint>,
    rem: Option<&BigUint>,
) -> Option<BigUint> {
    if bits < 2 {
        return None;
    }
    let one = BigUint::from(1_u32);
    let top = &one << (bits - 1);
    let default_rem = if safe {
        BigUint::from(3_u32)
    } else {
        one.clone()
    };
    loop {
        let bytes = random(num_traits::AsPrimitive::<usize>::as_(bits).div_ceil(8)).ok()?;
        let mut candidate = BigUint::from_bytes_be(&bytes) % (&one << bits);
        candidate |= &top;
        if bits > 2 {
            candidate |= &one << (bits - 2);
        }
        candidate |= &one;
        if let Some(add) = add {
            let rem = rem.unwrap_or(&default_rem);
            candidate = &candidate - (&candidate % add) + rem;
            if candidate.bits() != bits {
                continue;
            }
        }
        if !is_probable_prime(&candidate, 20) {
            continue;
        }
        if safe && !is_probable_prime(&(&candidate >> 1_u32), 20) {
            continue;
        }
        return Some(candidate);
    }
}

/// Returns the big number of the value, if it is one.
fn big_from_value(scope: &mut dyn Scope, value: Value) -> JsResult<Option<BigUint>> {
    Ok(undefined_or_bytes(scope, value)?.map(|bytes| BigUint::from_bytes_be(&bytes)))
}

/// `new RandomPrimeJob(mode, bits, safe, add, rem)`.
pub(crate) fn random_prime_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let bits = call.arg(scope, 1);
    let bits = num_traits::AsPrimitive::<u64>::as_(number(scope, bits).unwrap_or(0.0));
    let safe = call.arg(scope, 2);
    let safe = scope.to_boolean(safe);
    let add = call.arg(scope, 3);
    let add = big_from_value(scope, add)?;
    let rem = call.arg(scope, 4);
    let rem = big_from_value(scope, rem)?;
    if let Some(add) = &add
        && add.bits() > bits
    {
        return Err(errors::node_error(
            ErrorKind::RangeError,
            "ERR_OUT_OF_RANGE",
            "invalid options.add",
        ));
    }
    Ok(Box::new(move |scope| {
        let prime = generate_prime(bits, safe, add.as_ref(), rem.as_ref()).ok_or_else(|| {
            keys::ossl_error(
                "ERR_OSSL_BN_BITS_TOO_SMALL",
                "error:0300009B:bignum routines::bits too small",
            )
        })?;
        scope.new_array_buffer_from_vec(prime.to_bytes_be())
    }))
}

/// `new CheckPrimeJob(mode, candidate, checks)`.
pub(crate) fn check_prime_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let candidate = call.arg(scope, 1);
    let candidate = big_from_value(scope, candidate)?.unwrap_or_default();
    let checks = call.arg(scope, 2);
    let checks = num_traits::AsPrimitive::<usize>::as_(
        number(scope, checks)
            .filter(|checks| *checks > 0.0)
            .unwrap_or(20.0),
    );
    Ok(Box::new(move |scope| {
        let prime = is_probable_prime(&candidate, checks);
        Ok(scope.boolean(prime))
    }))
}

// The classes DiffieHellman, DiffieHellmanGroup and ECDH follow.

/// The state of a `DiffieHellman` handle.
pub(crate) struct DhState {
    prime: BigUint,
    generator: BigUint,
    private: std::cell::RefCell<Option<BigUint>>,
    public: std::cell::RefCell<Option<BigUint>>,
}

/// The `DH_check` flags of a prime and a generator.
fn dh_check(prime: &BigUint, generator: &BigUint) -> u32 {
    let mut flags = 0;
    if prime.bits() < 512 {
        flags |= 0x80;
    }
    if !is_probable_prime(prime, 20) {
        flags |= 1;
    } else if !is_probable_prime(&(prime >> 1_u32), 20) {
        flags |= 2;
    }
    let two = BigUint::from(2_u32);
    if *generator < two || *generator >= prime - BigUint::from(1_u32) {
        flags |= 8;
    }
    flags
}

/// Creates a Diffie-Hellman object.
fn dh_new(
    scope: &mut dyn Scope,
    this: Value,
    prime: BigUint,
    generator: BigUint,
) -> JsResult<Value> {
    let verify = dh_check(&prime, &generator);
    let state = DhState {
        prime,
        generator,
        private: std::cell::RefCell::new(None),
        public: std::cell::RefCell::new(None),
    };
    scope.wrap(this, Rc::new(state))?;
    scope.set_number(this, "verifyError", f64::from(verify))?;
    Ok(this)
}

/// `new DiffieHellman(sizeOrKey, generator)`.
pub(crate) fn dh_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let size = call.arg(scope, 0);
    let generator = call.arg(scope, 1);
    let generator = match number(scope, generator) {
        Some(value) => BigUint::from(num_traits::AsPrimitive::<u64>::as_(value.max(0.0))),
        None => big_from_value(scope, generator)?.unwrap_or_else(|| BigUint::from(2_u32)),
    };
    let prime = match number(scope, size) {
        Some(bits) => {
            if bits < 2.0 {
                return Err(keys::ossl_error(
                    "ERR_OSSL_BN_BITS_TOO_SMALL",
                    "error:0300009B:bignum routines::bits too small",
                ));
            }
            generate_prime(num_traits::AsPrimitive::<u64>::as_(bits), true, None, None).ok_or_else(
                || {
                    keys::ossl_error(
                        "ERR_OSSL_BN_BITS_TOO_SMALL",
                        "error:0300009B:bignum routines::bits too small",
                    )
                },
            )?
        }
        None => big_from_value(scope, size)?.unwrap_or_default(),
    };
    if generator < BigUint::from(2_u32) {
        return Err(keys::ossl_error(
            "ERR_OSSL_DH_BAD_GENERATOR",
            "error:05000065:Diffie-Hellman routines::bad generator",
        ));
    }
    dh_new(scope, call.this, prime, generator)
}

/// `new DiffieHellmanGroup(name)`.
pub(crate) fn dh_group_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let Some((_, hex)) = super::dh_groups::GROUPS
        .iter()
        .find(|group| group.0 == name)
    else {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_UNKNOWN_DH_GROUP",
            "Unknown DH group",
        ));
    };
    let prime = BigUint::parse_bytes(hex.as_bytes(), 16).unwrap_or_default();
    dh_new(scope, call.this, prime, BigUint::from(2_u32))
}

/// Returns the Diffie-Hellman object of the call.
fn this_dh(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<DhState>> {
    wrapped::<DhState>(scope, call.this)?.ok_or_else(|| errors::invalid_this("DiffieHellman"))
}

/// Returns the bytes of the number padded to the length.
fn padded(value: &BigUint, length: usize) -> Vec<u8> {
    keys::left_pad(&value.to_bytes_be(), length)
}

/// `generateKeys()`.
pub(crate) fn dh_generate_keys(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_dh(scope, call)?;
    if state.private.borrow().is_none() {
        let limit = &state.prime - BigUint::from(2_u32);
        let private = random_below(&limit) + BigUint::from(1_u32);
        *state.private.borrow_mut() = Some(private);
    }
    let public = state.generator.modpow(
        state
            .private
            .borrow()
            .as_ref()
            .unwrap_or(&BigUint::default()),
        &state.prime,
    );
    *state.public.borrow_mut() = Some(public.clone());
    codec::make_buffer(scope, public.to_bytes_be())
}

/// `computeSecret(publicKey)`.
pub(crate) fn dh_compute_secret(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_dh(scope, call)?;
    let key = call.arg(scope, 0);
    let key = BigUint::from_bytes_be(&bytes(scope, key)?);
    let one = BigUint::from(1_u32);
    if key <= one || key >= &state.prime - &one {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INVALID_KEYTYPE",
            "Supplied key is too small",
        ));
    }
    let Some(private) = state.private.borrow().clone() else {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INVALID_STATE",
            "Not initialized",
        ));
    };
    let secret = key.modpow(&private, &state.prime);
    let length = num_traits::AsPrimitive::<usize>::as_(state.prime.bits()).div_ceil(8);
    codec::make_buffer(scope, padded(&secret, length))
}

/// `getPrime()`, `getGenerator()`, `getPublicKey()` and `getPrivateKey()`.
pub(crate) fn dh_get(scope: &mut dyn Scope, call: &CallInfo<'_>, which: u8) -> JsResult<Value> {
    let state = this_dh(scope, call)?;
    let value = match which {
        0 => Some(state.prime.clone()),
        1 => Some(state.generator.clone()),
        2 => state.public.borrow().clone(),
        _ => state.private.borrow().clone(),
    };
    match value {
        Some(value) => codec::make_buffer(scope, value.to_bytes_be()),
        None => Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INVALID_STATE",
            if which == 2 {
                "No public key - did you forget to generate one?"
            } else {
                "No private key - did you forget to generate one?"
            },
        )),
    }
}

/// `setPublicKey(key)` and `setPrivateKey(key)`.
pub(crate) fn dh_set(scope: &mut dyn Scope, call: &CallInfo<'_>, private: bool) -> JsResult<Value> {
    let state = this_dh(scope, call)?;
    let key = call.arg(scope, 0);
    let key = BigUint::from_bytes_be(&bytes(scope, key)?);
    if private {
        // As in OpenSSL, the public key comes only from `generateKeys()`.
        *state.private.borrow_mut() = Some(key);
    } else {
        *state.public.borrow_mut() = Some(key);
    }
    Ok(scope.undefined())
}

/// The state of an `ECDH` handle.
pub(crate) struct EcdhState {
    curve: Curve,
    secret: std::cell::RefCell<Option<Vec<u8>>>,
    point: std::cell::RefCell<Option<Vec<u8>>>,
}

/// Returns the ECDH object of the call.
fn this_ecdh(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<EcdhState>> {
    wrapped::<EcdhState>(scope, call.this)?.ok_or_else(|| errors::invalid_this("ECDH"))
}

/// `new ECDH(curve)`.
pub(crate) fn ecdh_construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let curve = Curve::from_name(&name).ok_or_else(invalid_curve)?;
    let state = EcdhState {
        curve,
        secret: std::cell::RefCell::new(None),
        point: std::cell::RefCell::new(None),
    };
    scope.wrap(call.this, Rc::new(state))?;
    Ok(call.this)
}

/// `generateKeys()`.
pub(crate) fn ecdh_generate_keys(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_ecdh(scope, call)?;
    if let Asymmetric::Ec { point, secret, .. } = generate_ec(state.curve)? {
        *state.secret.borrow_mut() = secret;
        *state.point.borrow_mut() = Some(point);
    }
    Ok(scope.undefined())
}

/// `computeSecret(publicKey)`: a string when the key is not on the curve.
pub(crate) fn ecdh_compute_secret(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_ecdh(scope, call)?;
    let key = call.arg(scope, 0);
    let key = bytes(scope, key)?;
    let Some(secret) = state.secret.borrow().clone() else {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INVALID_STATE",
            "Not initialized",
        ));
    };
    match ecdh(state.curve, &secret, &key) {
        Some(shared) => codec::make_buffer(scope, shared),
        None => scope.string("ERR_CRYPTO_ECDH_INVALID_PUBLIC_KEY"),
    }
}

/// `getPublicKey(form)`.
pub(crate) fn ecdh_get_public_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_ecdh(scope, call)?;
    let form = call.arg(scope, 0);
    let form = num_traits::AsPrimitive::<u32>::as_(number(scope, form).unwrap_or(4.0));
    let Some(point) = state.point.borrow().clone() else {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_ECDH_INVALID_PUBLIC_KEY",
            "Failed to get ECDH public key",
        ));
    };
    let out = keys::ec_point_form(state.curve, &point, form)?;
    codec::make_buffer(scope, out)
}

/// `getPrivateKey()`.
pub(crate) fn ecdh_get_private_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_ecdh(scope, call)?;
    let Some(secret) = state.secret.borrow().clone() else {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INVALID_STATE",
            "Failed to get ECDH private key",
        ));
    };
    codec::make_buffer(scope, secret)
}

/// `setPrivateKey(key)`.
pub(crate) fn ecdh_set_private_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_ecdh(scope, call)?;
    let key = call.arg(scope, 0);
    let key = bytes(scope, key)?;
    let Ok(Asymmetric::Ec { point, secret, .. }) = keys::ec_from_secret(state.curve, &key) else {
        return Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INVALID_KEYTYPE",
            "Private key is not valid for specified curve.",
        ));
    };
    *state.secret.borrow_mut() = secret;
    *state.point.borrow_mut() = Some(point);
    Ok(scope.undefined())
}

/// `setPublicKey(key)`.
pub(crate) fn ecdh_set_public_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_ecdh(scope, call)?;
    let key = call.arg(scope, 0);
    let key = bytes(scope, key)?;
    let point = keys::ec_normalize_point(state.curve, &key)?;
    *state.point.borrow_mut() = Some(point);
    Ok(scope.undefined())
}

/// `ECDHConvertKey(key, curve, form)`.
pub(crate) fn ecdh_convert_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let key = call.arg(scope, 0);
    let key = bytes(scope, key)?;
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let curve = Curve::from_name(&name).ok_or_else(invalid_curve)?;
    let form = call.arg(scope, 2);
    let form = num_traits::AsPrimitive::<u32>::as_(number(scope, form).unwrap_or(4.0));
    let point = keys::ec_normalize_point(curve, &key)?;
    let out = keys::ec_point_form(curve, &point, form)?;
    codec::make_buffer(scope, out)
}

/// The `SignJob` of the binding.
pub(crate) fn sign_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let work = sign::sign_job_work(scope, call)?;
    Ok(Box::new(move |scope| sign::run_sign_work(scope, work)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes the hexadecimal text for the tests.
    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
            .collect()
    }

    /// Covers the case: hkdf matches rfc 5869 case 1.
    #[test]
    fn hkdf_matches_rfc_5869_case_1() {
        let ikm = hex("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b");
        let salt = hex("000102030405060708090a0b0c");
        let info = hex("f0f1f2f3f4f5f6f7f8f9");
        let okm = hkdf("sha256", &ikm, &salt, &info, 42).unwrap();
        assert_eq!(
            okm,
            hex(
                "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
            )
        );
    }

    /// Covers the case: scrypt matches rfc 7914.
    #[test]
    fn scrypt_matches_rfc_7914() {
        let params = scrypt::Params::new(4, 1, 1).unwrap();
        let mut out = [0_u8; 64];
        scrypt::scrypt(b"", b"", &params, &mut out).unwrap();
        assert_eq!(
            out.to_vec(),
            hex(
                "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906"
            )
        );
    }

    /// Covers the case: primes are found and checked.
    #[test]
    fn primes_are_found_and_checked() {
        let prime = generate_prime(64, false, None, None).unwrap();
        assert_eq!(prime.bits(), 64);
        assert!(is_probable_prime(&prime, 20));
        assert!(!is_probable_prime(&BigUint::from(561_u32), 20));
        let safe = generate_prime(32, true, None, None).unwrap();
        assert!(is_probable_prime(&(&safe >> 1_u32), 20));
    }

    /// Covers the case: ecdh agrees on both sides.
    #[test]
    fn ecdh_agrees_on_both_sides() {
        let a = generate_ec(Curve::P256).unwrap();
        let b = generate_ec(Curve::P256).unwrap();
        assert_eq!(
            shared_secret(&a, &b.to_public()).unwrap(),
            shared_secret(&b, &a.to_public()).unwrap()
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
