// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/sign.rs
// Responsibility:   Signatures and RSA encryption of the crypto binding: RSA PKCS#1 v1.5 and PSS, ECDSA, Ed25519, OAEP, the Sign, Verify and SignJob classes and publicEncrypt with its siblings.
// Dependencies:     nurt_js, rsa, p256, p384, p521, ed25519-dalek, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Signatures and RSA encryption.
//!
//! The paddings of RSA are built here over the raw operations of the `rsa`
//! crate, so every option of Node is available: PKCS#1 v1.5 and PSS with any
//! salt length (`RSA_PSS_SALTLEN_DIGEST`, `RSA_PSS_SALTLEN_MAX_SIGN`,
//! `RSA_PSS_SALTLEN_AUTO`) for signatures, and OAEP with any hash, MGF1 hash
//! and label, PKCS#1 v1.5 and no padding for encryption. ECDSA signs the
//! digest of the message (DER or IEEE P1363 form), Ed25519 the message itself.

use std::cell::RefCell;
use std::rc::Rc;

use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, Thrown, Value, ValueKind};
use rsa::BoxedUint;
use rsa::traits::PublicKeyParts;

use super::der;
use super::keys::{self, Asymmetric, KEY_PRIVATE, KEY_PUBLIC, KeyData, left_pad, on_curve};
use super::other_keys;
use super::{Digest, data_bytes, wrapped};
use crate::bindings::fs::codec;
use crate::errors;

/// `RSA_PKCS1_PADDING`.
pub(crate) const PADDING_PKCS1: i32 = 1;
/// `RSA_NO_PADDING`.
pub(crate) const PADDING_NONE: i32 = 3;
/// `RSA_PKCS1_OAEP_PADDING`.
pub(crate) const PADDING_OAEP: i32 = 4;
/// `RSA_PKCS1_PSS_PADDING`.
pub(crate) const PADDING_PSS: i32 = 6;
/// `RSA_PSS_SALTLEN_DIGEST`.
const SALT_DIGEST: i32 = -1;
/// `RSA_PSS_SALTLEN_MAX_SIGN` and `RSA_PSS_SALTLEN_AUTO`.
const SALT_MAX_OR_AUTO: i32 = -2;

/// The OIDs of the digests in a `DigestInfo`.
const DIGEST_OIDS: [(&str, &str); 8] = [
    ("md5", "1.2.840.113549.2.5"),
    ("sha1", "1.3.14.3.2.26"),
    ("sha224", "2.16.840.1.101.3.4.2.4"),
    ("sha256", "2.16.840.1.101.3.4.2.1"),
    ("sha384", "2.16.840.1.101.3.4.2.2"),
    ("sha512", "2.16.840.1.101.3.4.2.3"),
    ("sha512-224", "2.16.840.1.101.3.4.2.5"),
    ("sha512-256", "2.16.840.1.101.3.4.2.6"),
];

/// The canonical name of a digest name or alias of OpenSSL, as `Sign` and
/// `Verify` accept it (`sha256`, `RSA-SHA256`, `sha256WithRSAEncryption`,
/// `ecdsa-with-SHA256`, `SHA-256`).
pub(crate) fn canonical_digest(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let lower = lower.strip_prefix("rsa-").unwrap_or(&lower);
    let lower = lower.strip_prefix("ecdsa-with-").unwrap_or(lower);
    let lower = lower.strip_suffix("withrsaencryption").unwrap_or(lower);
    let canonical = match lower {
        "md5" => "md5",
        "sha1" | "sha-1" => "sha1",
        "sha224" | "sha-224" => "sha224",
        "sha256" | "sha-256" => "sha256",
        "sha384" | "sha-384" => "sha384",
        "sha512" | "sha-512" => "sha512",
        "sha512-224" | "sha-512/224" | "sha512/224" => "sha512-224",
        "sha512-256" | "sha-512/256" | "sha512/256" => "sha512-256",
        _ => return None,
    };
    Some(canonical)
}

/// The digest of `data` with the digest `name`.
pub(crate) fn hash(name: &str, data: &[u8]) -> Vec<u8> {
    let mut digest = Digest::new(name).unwrap_or_else(|| Digest::Sha256(sha2::Sha256::default()));
    digest.update(data);
    digest.finish()
}

/// Returns the length of the digest of the algorithm.
fn digest_length(name: &str) -> usize {
    hash(name, &[]).len()
}

/// The errors of the signatures and of RSA as Node reports them.
fn ossl(code: &str, message: &str) -> Thrown {
    keys::ossl_error(code, message)
}

/// Builds the error of an invalid digest of the cryptography library.
fn invalid_digest_ossl() -> Thrown {
    ossl("ERR_OSSL_INVALID_DIGEST", "error:1C80007A:Provider routines::invalid digest")
}

/// Builds the error of an operation that is not supported.
fn operation_failed() -> Thrown {
    ossl("ERR_OSSL_EVP_OPERATION_NOT_SUPPORTED_FOR_THIS_KEYTYPE", "error:03000096:digital envelope routines::operation not supported for this keytype")
}

/// Builds the error of an invalid digest name.
fn invalid_digest_name(name: &str) -> Thrown {
    errors::node_error(ErrorKind::TypeError, "ERR_CRYPTO_INVALID_DIGEST", format!("Invalid digest: {name}"))
}

// The raw RSA operations follow.

/// `m^e mod n` of a block of the length of the modulus.
pub(crate) fn rsa_public_op(key: &rsa::PublicKey, input: &[u8]) -> JsResult<Vec<u8>> {
    let size = key.size();
    let too_large = || ossl("ERR_OSSL_RSA_DATA_TOO_LARGE_FOR_MODULUS", "error:02000084:rsa routines::data too large for modulus");
    if input.len() > size {
        return Err(too_large());
    }
    let value = BoxedUint::from_be_slice(&left_pad(input, size), key.n_bits_precision()).map_err(|_| too_large())?;
    let modulus: &BoxedUint = key.n().as_ref();
    if value >= *modulus {
        return Err(too_large());
    }
    let result = rsa::hazmat::rsa_encrypt(key, &value).map_err(|_| too_large())?;
    Ok(left_pad(&result.to_be_bytes(), size))
}

/// `c^d mod n` with blinding and the check of the result.
pub(crate) fn rsa_private_op(key: &rsa::PrivateKey, input: &[u8]) -> JsResult<Vec<u8>> {
    let size = key.size();
    let too_large = || ossl("ERR_OSSL_RSA_DATA_TOO_LARGE_FOR_MODULUS", "error:02000084:rsa routines::data too large for modulus");
    if input.len() > size {
        return Err(too_large());
    }
    let value = BoxedUint::from_be_slice(&left_pad(input, size), key.n_bits_precision()).map_err(|_| too_large())?;
    let modulus: &BoxedUint = key.n().as_ref();
    if value >= *modulus {
        return Err(too_large());
    }
    let mut rng = getrandom::SysRng;
    let result = rsa::hazmat::rsa_decrypt_and_check(key, Some(&mut rng), &value)
        .map_err(|_| ossl("ERR_OSSL_RSA_INTERNAL_ERROR", "error:02000044:rsa routines::internal error"))?;
    Ok(left_pad(&result.to_be_bytes(), size))
}

/// MGF1 of RFC 8017 with the digest `name`.
fn mgf1(name: &str, seed: &[u8], length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(length);
    let mut counter = 0_u32;
    while out.len() < length {
        let mut input = seed.to_vec();
        input.extend_from_slice(&counter.to_be_bytes());
        out.extend(hash(name, &input));
        counter += 1;
    }
    out.truncate(length);
    out
}

/// Returns the random bytes of the length.
fn random_bytes(length: usize) -> JsResult<Vec<u8>> {
    let mut bytes = vec![0_u8; length];
    getrandom::fill(&mut bytes)
        .map_err(|_| errors::node_error(ErrorKind::Error, "ERR_OPERATION_FAILED", "Operation failed: random generator"))?;
    Ok(bytes)
}

// The signature paddings of RSA follow.

/// EMSA-PKCS1-v1_5 of the digest `hashed` of the digest `name`.
fn pkcs1_sign_block(name: &str, hashed: &[u8], size: usize) -> JsResult<Vec<u8>> {
    let oid = DIGEST_OIDS.iter().find(|entry| entry.0 == name).map(|entry| entry.1).ok_or_else(invalid_digest_ossl)?;
    let info = der::sequence(&[&der::sequence(&[&der::oid(oid), &der::null()]), &der::octet_string(hashed)]);
    if info.len() + 11 > size {
        return Err(ossl("ERR_OSSL_RSA_DIGEST_TOO_BIG_FOR_RSA_KEY", "error:02000070:rsa routines::digest too big for rsa key"));
    }
    let mut block = vec![0_u8, 1];
    block.extend(std::iter::repeat_n(0xff_u8, size - info.len() - 3));
    block.push(0);
    block.extend_from_slice(&info);
    Ok(block)
}

/// EMSA-PSS-ENCODE of RFC 8017.
fn pss_encode(name: &str, hashed: &[u8], bits: usize, salt_length: usize) -> JsResult<Vec<u8>> {
    let em_bits = bits - 1;
    let em_length = em_bits.div_ceil(8);
    let h_length = hashed.len();
    if em_length < h_length + salt_length + 2 {
        return Err(ossl("ERR_OSSL_RSA_DATA_TOO_LARGE_FOR_KEY_SIZE", "error:0200006E:rsa routines::data too large for key size"));
    }
    let salt = random_bytes(salt_length)?;
    let mut prefixed = vec![0_u8; 8];
    prefixed.extend_from_slice(hashed);
    prefixed.extend_from_slice(&salt);
    let h = hash(name, &prefixed);
    let mut db = vec![0_u8; em_length - salt_length - h_length - 2];
    db.push(1);
    db.extend_from_slice(&salt);
    let mask = mgf1(name, &h, db.len());
    for (byte, mask) in db.iter_mut().zip(&mask) {
        *byte ^= mask;
    }
    let unused = 8 * em_length - em_bits;
    if let Some(first) = db.first_mut() {
        *first &= 0xff_u8 >> unused;
    }
    let mut em = db;
    em.extend_from_slice(&h);
    em.push(0xbc);
    Ok(em)
}

/// EMSA-PSS-VERIFY of RFC 8017; `salt_length` `None` accepts any length.
fn pss_verify(name: &str, hashed: &[u8], em: &[u8], bits: usize, salt_length: Option<usize>) -> bool {
    let em_bits = bits - 1;
    let em_length = em_bits.div_ceil(8);
    let em = if em.len() > em_length {
        let Some((extra, tail)) = em.split_at_checked(em.len() - em_length) else {
            return false;
        };
        if extra.iter().any(|byte| *byte != 0) {
            return false;
        }
        tail
    } else {
        em
    };
    let h_length = hashed.len();
    if em.len() != em_length || em_length < h_length + 2 || em.last() != Some(&0xbc) {
        return false;
    }
    let (masked, rest) = em.split_at(em_length - h_length - 1);
    let Some(h) = rest.get(..h_length) else {
        return false;
    };
    let unused = 8 * em_length - em_bits;
    let Some(&masked_first) = masked.first() else {
        return false;
    };
    if masked_first & !(0xff_u8 >> unused) != 0 {
        return false;
    }
    let mask = mgf1(name, h, masked.len());
    let mut db: Vec<u8> = masked.iter().zip(&mask).map(|(byte, mask)| byte ^ mask).collect();
    if let Some(first) = db.first_mut() {
        *first &= 0xff_u8 >> unused;
    }
    let Some(one) = db.iter().position(|byte| *byte != 0) else { return false };
    if db.get(one) != Some(&1) {
        return false;
    }
    let salt = db.get(one + 1..).unwrap_or_default();
    if salt_length.is_some_and(|length| length != salt.len()) {
        return false;
    }
    let mut prefixed = vec![0_u8; 8];
    prefixed.extend_from_slice(hashed);
    prefixed.extend_from_slice(salt);
    super::cipher::constant_time_equal(&hash(name, &prefixed), h)
}

// The signatures follow.

/// The options of a signature.
#[derive(Clone, Debug, Default)]
pub(crate) struct SignOptions {
    pub(crate) padding: Option<i32>,
    pub(crate) salt_length: Option<i32>,
    /// IEEE P1363 (`r || s`) instead of DER for ECDSA and DSA.
    pub(crate) p1363: bool,
    /// The context of Ed448 and ML-DSA.
    pub(crate) context: Option<Vec<u8>>,
}

/// The digest of a signature: the given one, or the one of an RSA-PSS key,
/// or SHA-256.
fn signature_digest(key: &Asymmetric, digest: Option<&str>) -> &'static str {
    if let Some(name) = digest.and_then(canonical_digest) {
        return name;
    }
    if let Asymmetric::Rsa { pss: Some(pss), .. } = key
        && let Some(name) = pss.hash.as_deref().and_then(canonical_digest)
    {
        return name;
    }
    "sha256"
}

/// Returns the padding of the RSA key under the options.
fn rsa_padding(key: &Asymmetric, options: &SignOptions) -> i32 {
    match key {
        Asymmetric::Rsa { pss: Some(_), .. } => PADDING_PSS,
        _ => options.padding.unwrap_or(PADDING_PKCS1),
    }
}

/// Returns the length of the salt of the PSS signature.
fn pss_salt(key: &Asymmetric, options: &SignOptions) -> i32 {
    if let Some(salt) = options.salt_length {
        return salt;
    }
    match key {
        Asymmetric::Rsa { pss: Some(pss), .. } => pss.salt_length.map_or(SALT_MAX_OR_AUTO, num_traits::AsPrimitive::<i32>::as_),
        _ => SALT_MAX_OR_AUTO,
    }
}

/// Signs `data` with `key`; `digest` `None` uses the default of the key.
pub(crate) fn sign(key: &Asymmetric, digest: Option<&str>, data: &[u8], options: &SignOptions) -> JsResult<Vec<u8>> {
    if let Some(name) = digest
        && canonical_digest(name).is_none()
    {
        return Err(invalid_digest_name(name));
    }
    match key {
        Asymmetric::Rsa { private: Some(private), .. } => {
            let name = signature_digest(key, digest);
            let hashed = hash(name, data);
            let size = private.size();
            let block = match rsa_padding(key, options) {
                PADDING_PKCS1 => pkcs1_sign_block(name, &hashed, size)?,
                PADDING_PSS => {
                    let bits = private.n().as_ref().bit_width_vartime() as usize;
                    let em_length = (bits - 1).div_ceil(8);
                    let salt = match pss_salt(key, options) {
                        SALT_DIGEST => hashed.len(),
                        SALT_MAX_OR_AUTO => em_length.saturating_sub(hashed.len() + 2),
                        salt if salt >= 0 => num_traits::AsPrimitive::<usize>::as_(salt),
                        _ => return Err(ossl("ERR_OSSL_RSA_INVALID_SALT_LENGTH", "error:02000096:rsa routines::invalid salt length")),
                    };
                    pss_encode(name, &hashed, bits, salt)?
                }
                _ => return Err(ossl("ERR_OSSL_RSA_ILLEGAL_OR_UNSUPPORTED_PADDING_MODE", "error:0200009B:rsa routines::illegal or unsupported padding mode")),
            };
            rsa_private_op(private, &block)
        }
        Asymmetric::Ec { curve, secret: Some(secret), .. } => {
            let name = signature_digest(key, digest);
            let hashed = hash(name, data);
            on_curve!(*curve, c => {
                use c::ecdsa::signature::hazmat::PrehashSigner;
                let signer = c::ecdsa::SigningKey::from_slice(secret).map_err(|_| operation_failed())?;
                let signature: c::ecdsa::Signature = signer.sign_prehash(&hashed).map_err(|_| operation_failed())?;
                Ok(if options.p1363 { signature.to_bytes().to_vec() } else { signature.to_der().to_bytes().to_vec() })
            })
        }
        Asymmetric::Ed25519 { seed: Some(seed), .. } => {
            if digest.is_some() {
                return Err(invalid_digest_ossl());
            }
            use ed25519_dalek::Signer;
            Ok(ed25519_dalek::SigningKey::from_bytes(seed).sign(data).to_bytes().to_vec())
        }
        Asymmetric::Other(key) => other_keys::sign(key, digest, data, options.p1363, options.context.as_deref()),
        _ => Err(operation_failed()),
    }
}

/// Verifies `signature` of `data` with `key`.
pub(crate) fn verify(
    key: &Asymmetric,
    digest: Option<&str>,
    data: &[u8],
    signature: &[u8],
    options: &SignOptions,
) -> JsResult<bool> {
    if let Some(name) = digest
        && canonical_digest(name).is_none()
    {
        return Err(invalid_digest_name(name));
    }
    match key {
        Asymmetric::Rsa { public, .. } => {
            let name = signature_digest(key, digest);
            let hashed = hash(name, data);
            let size = public.size();
            if signature.len() != size {
                return Ok(false);
            }
            let Ok(block) = rsa_public_op(public, signature) else { return Ok(false) };
            match rsa_padding(key, options) {
                PADDING_PKCS1 => {
                    let expected = pkcs1_sign_block(name, &hashed, size)?;
                    Ok(super::cipher::constant_time_equal(&expected, &block))
                }
                PADDING_PSS => {
                    let bits = public.n().as_ref().bit_width_vartime() as usize;
                    let salt = match pss_salt(key, options) {
                        SALT_DIGEST => Some(hashed.len()),
                        SALT_MAX_OR_AUTO => None,
                        salt if salt >= 0 => Some(num_traits::AsPrimitive::<usize>::as_(salt)),
                        _ => return Ok(false),
                    };
                    Ok(pss_verify(name, &hashed, &block, bits, salt))
                }
                _ => Err(ossl("ERR_OSSL_RSA_ILLEGAL_OR_UNSUPPORTED_PADDING_MODE", "error:0200009B:rsa routines::illegal or unsupported padding mode")),
            }
        }
        Asymmetric::Ec { curve, point, .. } => {
            let name = signature_digest(key, digest);
            let hashed = hash(name, data);
            Ok(on_curve!(*curve, c => {
                use c::ecdsa::signature::hazmat::PrehashVerifier;
                let Ok(verifier) = c::ecdsa::VerifyingKey::from_sec1_bytes(point) else { return Ok(false) };
                let parsed = if options.p1363 {
                    c::ecdsa::Signature::from_slice(signature)
                } else {
                    c::ecdsa::Signature::from_der(signature)
                };
                match parsed {
                    Ok(parsed) => {
                        let normalized = parsed.normalize_s();
                        verifier.verify_prehash(&hashed, &normalized).is_ok()
                    }
                    Err(_) => false,
                }
            }))
        }
        Asymmetric::Ed25519 { public, .. } => {
            if digest.is_some() {
                return Err(invalid_digest_ossl());
            }
            use ed25519_dalek::Verifier;
            let Ok(bytes) = <[u8; 64]>::try_from(signature) else { return Ok(false) };
            let Ok(verifier) = ed25519_dalek::VerifyingKey::from_bytes(public) else { return Ok(false) };
            Ok(verifier.verify(data, &ed25519_dalek::Signature::from_bytes(&bytes)).is_ok())
        }
        Asymmetric::X25519 { .. } => Err(operation_failed()),
        Asymmetric::Other(key) => {
            other_keys::verify(key, digest, data, signature, options.p1363, options.context.as_deref())
        }
    }
}

/// `true` for a key type that signs the message itself and so has no
/// streaming `Sign` and `Verify`.
fn signs_message(key: &Asymmetric) -> bool {
    matches!(key, Asymmetric::Ed25519 { .. })
        || matches!(key, Asymmetric::Other(other) if matches!(other.type_name(), "ed448" | "ml-dsa-44" | "ml-dsa-65" | "ml-dsa-87"))
}

// The RSA encryption follows.

/// The options of `publicEncrypt` and its siblings.
#[derive(Clone, Debug)]
pub(crate) struct RsaCipherOptions {
    pub(crate) padding: i32,
    pub(crate) oaep_hash: String,
    pub(crate) mgf1_hash: Option<String>,
    pub(crate) label: Vec<u8>,
}

/// Pads the data with OAEP.
fn oaep_pad(options: &RsaCipherOptions, data: &[u8], size: usize) -> JsResult<Vec<u8>> {
    let name = canonical_digest(&options.oaep_hash).ok_or_else(|| invalid_digest_name(&options.oaep_hash))?;
    let mgf = options.mgf1_hash.as_deref().and_then(canonical_digest).unwrap_or(name);
    let h_length = digest_length(name);
    if data.len() + 2 * h_length + 2 > size {
        return Err(ossl("ERR_OSSL_RSA_DATA_TOO_LARGE_FOR_KEY_SIZE", "error:0200006E:rsa routines::data too large for key size"));
    }
    let mut db = hash(name, &options.label);
    db.extend(std::iter::repeat_n(0_u8, size - data.len() - 2 * h_length - 2));
    db.push(1);
    db.extend_from_slice(data);
    let seed = random_bytes(h_length)?;
    let db_mask = mgf1(mgf, &seed, db.len());
    let masked_db: Vec<u8> = db.iter().zip(&db_mask).map(|(byte, mask)| byte ^ mask).collect();
    let seed_mask = mgf1(mgf, &masked_db, h_length);
    let masked_seed: Vec<u8> = seed.iter().zip(&seed_mask).map(|(byte, mask)| byte ^ mask).collect();
    let mut block = vec![0_u8];
    block.extend(masked_seed);
    block.extend(masked_db);
    Ok(block)
}

/// Removes the OAEP padding of the block.
fn oaep_unpad(options: &RsaCipherOptions, block: &[u8]) -> JsResult<Vec<u8>> {
    let failure = || ossl("ERR_OSSL_RSA_OAEP_DECODING_ERROR", "error:02000079:rsa routines::oaep decoding error");
    let name = canonical_digest(&options.oaep_hash).ok_or_else(|| invalid_digest_name(&options.oaep_hash))?;
    let mgf = options.mgf1_hash.as_deref().and_then(canonical_digest).unwrap_or(name);
    let h_length = digest_length(name);
    if block.len() < 2 * h_length + 2 {
        return Err(failure());
    }
    let Some((first, body)) = block.split_first() else {
        return Err(failure());
    };
    let Some((masked_seed, masked_db)) = body.split_at_checked(h_length) else {
        return Err(failure());
    };
    let seed_mask = mgf1(mgf, masked_db, h_length);
    let seed: Vec<u8> = masked_seed.iter().zip(&seed_mask).map(|(byte, mask)| byte ^ mask).collect();
    let db_mask = mgf1(mgf, &seed, masked_db.len());
    let db: Vec<u8> = masked_db.iter().zip(&db_mask).map(|(byte, mask)| byte ^ mask).collect();
    let label_hash = hash(name, &options.label);
    let valid = *first == 0 && super::cipher::constant_time_equal(db.get(..h_length).unwrap_or_default(), &label_hash);
    let rest = db.get(h_length..).unwrap_or_default();
    match rest.iter().position(|byte| *byte != 0) {
        Some(index) if valid && rest.get(index) == Some(&1) => Ok(rest.get(index + 1..).unwrap_or_default().to_vec()),
        _ => Err(failure()),
    }
}

/// EME-PKCS1-v1_5 (type 2) or the signature block (type 1).
fn pkcs1_pad(data: &[u8], size: usize, block_type: u8) -> JsResult<Vec<u8>> {
    if data.len() + 11 > size {
        return Err(ossl("ERR_OSSL_RSA_DATA_TOO_LARGE_FOR_KEY_SIZE", "error:0200006E:rsa routines::data too large for key size"));
    }
    let mut block = vec![0_u8, block_type];
    let length = size - data.len() - 3;
    if block_type == 1 {
        block.extend(std::iter::repeat_n(0xff_u8, length));
    } else {
        let mut filler = Vec::with_capacity(length);
        while filler.len() < length {
            filler.extend(random_bytes(length - filler.len())?.into_iter().filter(|byte| *byte != 0));
        }
        block.extend(filler);
    }
    block.push(0);
    block.extend_from_slice(data);
    Ok(block)
}

/// Removes the PKCS#1 padding of the block.
fn pkcs1_unpad(block: &[u8], block_type: u8) -> JsResult<Vec<u8>> {
    let failure = || {
        if block_type == 1 {
            ossl("ERR_OSSL_RSA_INVALID_PADDING", "error:0200008A:rsa routines::invalid padding")
        } else {
            ossl("ERR_OSSL_RSA_PKCS_DECODING_ERROR", "error:02000072:rsa routines::pkcs decoding error")
        }
    };
    let [zero, kind, tail @ ..] = block else {
        return Err(failure());
    };
    if block.len() < 11 || *zero != 0 || *kind != block_type {
        return Err(failure());
    }
    let separator = tail.iter().position(|byte| *byte == 0).ok_or_else(failure)? + 2;
    if separator < 10 || (block_type == 1 && tail.get(..separator - 2).unwrap_or_default().iter().any(|byte| *byte != 0xff)) {
        return Err(failure());
    }
    Ok(block.get(separator + 1..).unwrap_or_default().to_vec())
}

/// Handles the data without padding.
fn no_padding(data: &[u8], size: usize) -> JsResult<Vec<u8>> {
    match data.len().cmp(&size) {
        std::cmp::Ordering::Less => Err(ossl("ERR_OSSL_RSA_DATA_TOO_SMALL_FOR_KEY_SIZE", "error:0200007A:rsa routines::data too small for key size")),
        std::cmp::Ordering::Greater => Err(ossl("ERR_OSSL_RSA_DATA_TOO_LARGE_FOR_KEY_SIZE", "error:0200006E:rsa routines::data too large for key size")),
        std::cmp::Ordering::Equal => Ok(data.to_vec()),
    }
}

/// The direction of an RSA encryption call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RsaDirection {
    PublicEncrypt,
    PrivateDecrypt,
    PrivateEncrypt,
    PublicDecrypt,
}

/// Returns the public and the private part of the RSA key.
fn rsa_parts(key: &Asymmetric) -> JsResult<(&Rc<rsa::PublicKey>, Option<&Rc<rsa::PrivateKey>>)> {
    match key {
        Asymmetric::Rsa { public, private, .. } => Ok((public, private.as_ref())),
        _ => Err(ossl("ERR_OSSL_EVP_OPERATION_NOT_SUPPORTED_FOR_THIS_KEYTYPE", "error:03000096:digital envelope routines::operation not supported for this keytype")),
    }
}

/// `publicEncrypt`, `privateDecrypt`, `privateEncrypt` or `publicDecrypt`.
pub(crate) fn rsa_cipher(key: &Asymmetric, direction: RsaDirection, data: &[u8], options: &RsaCipherOptions) -> JsResult<Vec<u8>> {
    let (public, private) = rsa_parts(key)?;
    let size = public.size();
    let private = || private.ok_or_else(operation_failed);
    match direction {
        RsaDirection::PublicEncrypt | RsaDirection::PrivateEncrypt => {
            let block = match options.padding {
                PADDING_OAEP if direction == RsaDirection::PublicEncrypt => oaep_pad(options, data, size)?,
                PADDING_PKCS1 => pkcs1_pad(data, size, if direction == RsaDirection::PublicEncrypt { 2 } else { 1 })?,
                PADDING_NONE => no_padding(data, size)?,
                _ => return Err(ossl("ERR_OSSL_RSA_UNKNOWN_PADDING_TYPE", "error:02000076:rsa routines::unknown padding type")),
            };
            if direction == RsaDirection::PublicEncrypt {
                rsa_public_op(public, &block)
            } else {
                rsa_private_op(private()?, &block)
            }
        }
        RsaDirection::PrivateDecrypt | RsaDirection::PublicDecrypt => {
            if data.len() != size {
                return Err(ossl("ERR_OSSL_RSA_DATA_GREATER_THAN_MOD_LEN", "error:0200006C:rsa routines::data greater than mod len"));
            }
            let block = if direction == RsaDirection::PrivateDecrypt {
                rsa_private_op(private()?, data)?
            } else {
                rsa_public_op(public, data)?
            };
            match options.padding {
                PADDING_OAEP if direction == RsaDirection::PrivateDecrypt => oaep_unpad(options, &block),
                PADDING_PKCS1 => pkcs1_unpad(&block, if direction == RsaDirection::PrivateDecrypt { 2 } else { 1 }),
                PADDING_NONE => Ok(block),
                _ => Err(ossl("ERR_OSSL_RSA_UNKNOWN_PADDING_TYPE", "error:02000076:rsa routines::unknown padding type")),
            }
        }
    }
}

// The bindings follow.

/// The state of `Sign` and `Verify`: the digest and the data so far.
pub(crate) struct SignState {
    digest: RefCell<Option<String>>,
    data: RefCell<Vec<u8>>,
}

/// Returns the signature object of the call.
fn this_sign(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<SignState>> {
    wrapped::<SignState>(scope, call.this)?.ok_or_else(|| errors::invalid_this("Sign"))
}

/// `new Sign()` and `new Verify()`.
pub(crate) fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(call.this, Rc::new(SignState { digest: RefCell::new(None), data: RefCell::new(Vec::new()) }))?;
    Ok(call.this)
}

/// `init(algorithm)`.
pub(crate) fn init(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_sign(scope, call)?;
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let Some(canonical) = canonical_digest(&name) else {
        return Err(errors::node_error(ErrorKind::TypeError, "ERR_CRYPTO_INVALID_DIGEST", "Invalid digest"));
    };
    *state.digest.borrow_mut() = Some(canonical.to_owned());
    Ok(scope.undefined())
}

/// `update(data, encoding)`.
pub(crate) fn update(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_sign(scope, call)?;
    let data = call.arg(scope, 0);
    let encoding = call.arg(scope, 1);
    let bytes = data_bytes(scope, data, encoding)?;
    state.data.borrow_mut().extend_from_slice(&bytes);
    Ok(scope.undefined())
}

/// Returns the optional integer of the value.
fn optional_int(scope: &mut dyn Scope, value: Value) -> Option<i32> {
    scope.as_number(value).map(num_traits::AsPrimitive::<i32>::as_)
}

fn key_arguments(scope: &mut dyn Scope, call: &CallInfo<'_>, first: usize) -> [Value; 5] {
    [
        call.arg(scope, first),
        call.arg(scope, first + 1),
        call.arg(scope, first + 2),
        call.arg(scope, first + 3),
        call.arg(scope, first + 4),
    ]
}

/// Returns the asymmetric key of the key data.
fn asymmetric_of(data: &KeyData) -> JsResult<&Asymmetric> {
    data.asymmetric().ok_or_else(operation_failed)
}

/// `sign(key..., rsaPadding, pssSaltLength, dsaSigEnc)`.
pub(crate) fn sign_final(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_sign(scope, call)?;
    let arguments = key_arguments(scope, call, 0);
    let key = keys::key_from_arguments(scope, arguments, KEY_PRIVATE)?;
    let padding = call.arg(scope, 5);
    let salt = call.arg(scope, 6);
    let encoding = call.arg(scope, 7);
    let options = SignOptions {
        padding: optional_int(scope, padding),
        salt_length: optional_int(scope, salt),
        p1363: scope.as_number(encoding) == Some(1.0),
        context: None,
    };
    let asymmetric = asymmetric_of(&key)?;
    if signs_message(asymmetric) {
        return Err(errors::node_error(ErrorKind::Error, "ERR_CRYPTO_UNSUPPORTED_OPERATION", "Unsupported crypto operation"));
    }
    let digest = state.digest.borrow().clone();
    let data = std::mem::take(&mut *state.data.borrow_mut());
    let signature = sign(asymmetric, digest.as_deref(), &data, &options)?;
    codec::make_buffer(scope, signature)
}

/// `verify(key..., signature, rsaPadding, pssSaltLength, dsaSigEnc)`.
pub(crate) fn verify_final(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = this_sign(scope, call)?;
    let arguments = key_arguments(scope, call, 0);
    let key = keys::key_from_arguments(scope, arguments, KEY_PUBLIC)?;
    let signature = call.arg(scope, 5);
    let undefined = scope.undefined();
    let signature = data_bytes(scope, signature, undefined)?;
    let padding = call.arg(scope, 6);
    let salt = call.arg(scope, 7);
    let encoding = call.arg(scope, 8);
    let options = SignOptions {
        padding: optional_int(scope, padding),
        salt_length: optional_int(scope, salt),
        p1363: scope.as_number(encoding) == Some(1.0),
        context: None,
    };
    let asymmetric = asymmetric_of(&key)?;
    if signs_message(asymmetric) {
        return Err(errors::node_error(ErrorKind::Error, "ERR_CRYPTO_UNSUPPORTED_OPERATION", "Unsupported crypto operation"));
    }
    let digest = state.digest.borrow().clone();
    let data = std::mem::take(&mut *state.data.borrow_mut());
    let valid = verify(asymmetric, digest.as_deref(), &data, &signature, &options)?;
    Ok(scope.boolean(valid))
}

/// The work of a `SignJob`.
pub(crate) struct SignWork {
    pub(crate) verify: bool,
    pub(crate) key: KeyData,
    pub(crate) data: Vec<u8>,
    pub(crate) digest: Option<String>,
    pub(crate) options: SignOptions,
    pub(crate) signature: Vec<u8>,
}

/// `new SignJob(mode, signMode, key..., data, algorithm, saltLength, padding,
/// dsaSigEnc, context, signature)`: the work of the job.
pub(crate) fn sign_job_work(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<SignWork> {
    let mode = call.arg(scope, 1);
    let verify = scope.as_number(mode) == Some(1.0);
    let arguments = key_arguments(scope, call, 2);
    let key = keys::key_from_arguments(scope, arguments, if verify { KEY_PUBLIC } else { KEY_PRIVATE })?;
    let undefined = scope.undefined();
    let data = call.arg(scope, 7);
    let data = data_bytes(scope, data, undefined)?;
    let algorithm = call.arg(scope, 8);
    let digest = if matches!(scope.kind(algorithm), ValueKind::String) { Some(scope.to_rust_string(algorithm)?) } else { None };
    let salt = call.arg(scope, 9);
    let padding = call.arg(scope, 10);
    let encoding = call.arg(scope, 11);
    let context = call.arg(scope, 12);
    let context = if matches!(scope.kind(context), ValueKind::Undefined | ValueKind::Null) {
        None
    } else {
        Some(data_bytes(scope, context, undefined)?)
    };
    let options = SignOptions {
        padding: optional_int(scope, padding),
        salt_length: optional_int(scope, salt),
        p1363: scope.as_number(encoding) == Some(1.0),
        context,
    };
    let signature = call.arg(scope, 13);
    let signature = if verify { data_bytes(scope, signature, undefined)? } else { Vec::new() };
    Ok(SignWork { verify, key, data, digest, options, signature })
}

/// Runs a `SignJob`: the signature as an `ArrayBuffer`, or the result of the
/// verification as a boolean.
pub(crate) fn run_sign_work(scope: &mut dyn Scope, work: SignWork) -> JsResult<Value> {
    let asymmetric = asymmetric_of(&work.key)?;
    if work.verify {
        let valid = verify(asymmetric, work.digest.as_deref(), &work.data, &work.signature, &work.options)?;
        Ok(scope.boolean(valid))
    } else {
        let signature = sign(asymmetric, work.digest.as_deref(), &work.data, &work.options)?;
        scope.new_array_buffer_from_vec(signature)
    }
}

/// `publicEncrypt(key..., buffer, padding, oaepHash, oaepLabel, mgf1Hash)` and
/// its siblings.
pub(crate) fn rsa_function(scope: &mut dyn Scope, call: &CallInfo<'_>, direction: RsaDirection) -> JsResult<Value> {
    let arguments = key_arguments(scope, call, 0);
    let want = match direction {
        RsaDirection::PublicEncrypt | RsaDirection::PublicDecrypt => KEY_PUBLIC,
        _ => KEY_PRIVATE,
    };
    let key = keys::key_from_arguments(scope, arguments, want)?;
    let undefined = scope.undefined();
    let buffer = call.arg(scope, 5);
    let buffer = data_bytes(scope, buffer, undefined)?;
    let padding = call.arg(scope, 6);
    let padding = optional_int(scope, padding).unwrap_or(PADDING_OAEP);
    let oaep_hash = call.arg(scope, 7);
    let oaep_hash = if matches!(scope.kind(oaep_hash), ValueKind::String) { scope.to_rust_string(oaep_hash)? } else { "sha1".to_owned() };
    let label = call.arg(scope, 8);
    let label = if matches!(scope.kind(label), ValueKind::Undefined | ValueKind::Null) { Vec::new() } else { data_bytes(scope, label, undefined)? };
    let mgf1_hash = call.arg(scope, 9);
    let mgf1_hash = if matches!(scope.kind(mgf1_hash), ValueKind::String) { Some(scope.to_rust_string(mgf1_hash)?) } else { None };
    let options = RsaCipherOptions { padding, oaep_hash, mgf1_hash, label };
    let asymmetric = asymmetric_of(&key)?;
    let out = rsa_cipher(asymmetric, direction, &buffer, &options)?;
    codec::make_buffer(scope, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds an RSA key for the tests.
    fn rsa_key() -> Asymmetric {
        let mut rng = getrandom::SysRng;
        let private = rsa::PrivateKey::new(&mut rng, 1024).unwrap();
        let public = private.to_public_key();
        Asymmetric::Rsa { public: Rc::new(public), private: Some(Rc::new(private)), pss: None }
    }

    /// Covers the case: rsa signatures verify with both paddings.
    #[test]
    fn rsa_signatures_verify_with_both_paddings() {
        let key = rsa_key();
        for padding in [PADDING_PKCS1, PADDING_PSS] {
            let options = SignOptions { padding: Some(padding), ..SignOptions::default() };
            let signature = sign(&key, Some("sha256"), b"message", &options).unwrap();
            assert!(verify(&key, Some("sha256"), b"message", &signature, &options).unwrap());
            assert!(!verify(&key, Some("sha256"), b"other", &signature, &options).unwrap());
        }
    }

    /// Covers the case: rsa encryption round trips.
    #[test]
    fn rsa_encryption_round_trips() {
        let key = rsa_key();
        for padding in [PADDING_OAEP, PADDING_PKCS1] {
            let options = RsaCipherOptions { padding, oaep_hash: "sha256".to_owned(), mgf1_hash: None, label: b"label".to_vec() };
            let sealed = rsa_cipher(&key, RsaDirection::PublicEncrypt, b"secret", &options).unwrap();
            assert_eq!(rsa_cipher(&key, RsaDirection::PrivateDecrypt, &sealed, &options).unwrap(), b"secret");
        }
        let options = RsaCipherOptions { padding: PADDING_PKCS1, oaep_hash: "sha1".to_owned(), mgf1_hash: None, label: Vec::new() };
        let sealed = rsa_cipher(&key, RsaDirection::PrivateEncrypt, b"hello", &options).unwrap();
        assert_eq!(rsa_cipher(&key, RsaDirection::PublicDecrypt, &sealed, &options).unwrap(), b"hello");
    }

    /// Covers the case: ecdsa and ed25519 signatures verify.
    #[test]
    fn ecdsa_and_ed25519_signatures_verify() {
        let ec = keys::ec_from_secret(keys::Curve::P384, &[5; 48]).unwrap();
        for p1363 in [false, true] {
            let options = SignOptions { p1363, ..SignOptions::default() };
            let signature = sign(&ec, Some("sha384"), b"data", &options).unwrap();
            assert!(verify(&ec, Some("sha384"), b"data", &signature, &options).unwrap());
        }
        let ed = keys::parse_pkcs8_der(&der::sequence(&[
            &der::small(0),
            &der::sequence(&[&der::oid("1.3.101.112")]),
            &der::octet_string(&der::octet_string(&[1; 32])),
        ]))
        .unwrap();
        let signature = sign(&ed, None, b"data", &SignOptions::default()).unwrap();
        assert_eq!(signature.len(), 64);
        assert!(verify(&ed, None, b"data", &signature, &SignOptions::default()).unwrap());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
