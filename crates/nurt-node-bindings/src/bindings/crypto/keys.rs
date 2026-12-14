// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/crypto/keys.rs
// Responsibility:   The keys of the crypto binding: secret and asymmetric key material, its formats (PEM, DER, JWK, raw) and the methods of KeyObjectHandle.
// Dependencies:     nurt_js, rsa, p256, p384, p521, ed25519-dalek, curve25519-dalek, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Keys of the `crypto` binding.
//!
//! A `KeyObjectHandle` holds [`KeyData`]: the type of the key (secret, public
//! or private) and its [`Material`]. Asymmetric material is RSA (also with
//! the RSA-PSS algorithm identifier and its restrictions), EC on the curves
//! P-256, P-384 and P-521, Ed25519 or X25519.
//!
//! Input formats: PEM (`PUBLIC KEY`, `PRIVATE KEY`, `ENCRYPTED PRIVATE KEY`
//! with PBES2, `RSA PUBLIC KEY`, `RSA PRIVATE KEY` and `EC PRIVATE KEY`, also
//! with the legacy `Proc-Type`/`DEK-Info` encryption, and `CERTIFICATE` for a
//! public key), DER as PKCS#1, PKCS#8, SPKI or SEC1, JWK (`RSA`, `EC`, `OKP`,
//! `oct`) and the raw forms of `raw-public`, `raw-private` and `raw-seed`.
//! Output formats are the same, with PBES2 (PBKDF2 with HMAC-SHA-256 and
//! AES-CBC) for an encrypted PKCS#8 key and the legacy PEM encryption for
//! PKCS#1 and SEC1.

use std::cell::RefCell;
use std::rc::Rc;

use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, ScopeExt, Thrown, Value, ValueKind};
use rsa::BoxedUint;
use rsa::traits::{PrivateKeyParts, PublicKeyParts};

use super::der::{self, Reader};
use super::other_keys::{self, OtherKey};
use super::{Digest, data_bytes, pbkdf2, wrapped};
use crate::bindings::fs::codec;
use crate::errors;

/// `kKeyTypeSecret`.
pub(crate) const KEY_SECRET: f64 = 0.0;
/// `kKeyTypePublic`.
pub(crate) const KEY_PUBLIC: f64 = 1.0;
/// `kKeyTypePrivate`.
pub(crate) const KEY_PRIVATE: f64 = 2.0;

/// `kKeyFormatDER`.
pub(crate) const FORMAT_DER: f64 = 0.0;
/// `kKeyFormatPEM`.
pub(crate) const FORMAT_PEM: f64 = 1.0;
/// `kKeyFormatJWK`.
pub(crate) const FORMAT_JWK: f64 = 2.0;
/// `kKeyFormatRawPublic`.
pub(crate) const FORMAT_RAW_PUBLIC: f64 = 3.0;
/// `kKeyFormatRawPrivate`.
pub(crate) const FORMAT_RAW_PRIVATE: f64 = 4.0;
/// `kKeyFormatRawSeed`.
pub(crate) const FORMAT_RAW_SEED: f64 = 5.0;

/// `kKeyEncodingPKCS1`.
pub(crate) const ENCODING_PKCS1: f64 = 0.0;
/// `kKeyEncodingPKCS8`.
pub(crate) const ENCODING_PKCS8: f64 = 1.0;
/// `kKeyEncodingSPKI`.
pub(crate) const ENCODING_SPKI: f64 = 2.0;
/// `kKeyEncodingSEC1`.
pub(crate) const ENCODING_SEC1: f64 = 3.0;

const OID_RSA: &str = "1.2.840.113549.1.1.1";
const OID_RSA_PSS: &str = "1.2.840.113549.1.1.10";
const OID_MGF1: &str = "1.2.840.113549.1.1.8";
const OID_EC: &str = "1.2.840.10045.2.1";
const OID_ED25519: &str = "1.3.101.112";
const OID_X25519: &str = "1.3.101.110";
const OID_PBES2: &str = "1.2.840.113549.1.5.13";
const OID_PBKDF2: &str = "1.2.840.113549.1.5.12";
const OID_HMAC_SHA1: &str = "1.2.840.113549.2.7";
const OID_HMAC_SHA256: &str = "1.2.840.113549.2.9";

/// The hash algorithms that keys and signatures name, with their OIDs and the
/// OIDs of HMAC over them.
const HASH_OIDS: [(&str, &str, &str); 6] = [
    ("sha1", "1.3.14.3.2.26", "1.2.840.113549.2.7"),
    ("sha224", "2.16.840.1.101.3.4.2.4", "1.2.840.113549.2.8"),
    ("sha256", "2.16.840.1.101.3.4.2.1", "1.2.840.113549.2.9"),
    ("sha384", "2.16.840.1.101.3.4.2.2", "1.2.840.113549.2.10"),
    ("sha512", "2.16.840.1.101.3.4.2.3", "1.2.840.113549.2.11"),
    (
        "sha512-256",
        "2.16.840.1.101.3.4.2.6",
        "1.2.840.113549.2.13",
    ),
];

/// The AES-CBC ciphers of PBES2 and of the legacy PEM encryption: the name,
/// the OID and the key length.
const PBE_CIPHERS: [(&str, &str, usize); 3] = [
    ("aes-128-cbc", "2.16.840.1.101.3.4.1.2", 16),
    ("aes-192-cbc", "2.16.840.1.101.3.4.1.22", 24),
    ("aes-256-cbc", "2.16.840.1.101.3.4.1.42", 32),
];

/// A named elliptic curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Curve {
    P256,
    P384,
    P521,
}

impl Curve {
    /// The curve of an OpenSSL, NIST or JWK name.
    pub(crate) fn from_name(name: &str) -> Option<Curve> {
        match name {
            "prime256v1" | "secp256r1" | "P-256" => Some(Curve::P256),
            "secp384r1" | "P-384" => Some(Curve::P384),
            "secp521r1" | "P-521" => Some(Curve::P521),
            _ => None,
        }
    }

    /// Returns the curve with the object identifier.
    fn from_oid(oid: &str) -> Option<Curve> {
        match oid {
            "1.2.840.10045.3.1.7" => Some(Curve::P256),
            "1.3.132.0.34" => Some(Curve::P384),
            "1.3.132.0.35" => Some(Curve::P521),
            _ => None,
        }
    }

    /// The OpenSSL name that `asymmetricKeyDetails.namedCurve` reports.
    pub(crate) fn node_name(self) -> &'static str {
        match self {
            Curve::P256 => "prime256v1",
            Curve::P384 => "secp384r1",
            Curve::P521 => "secp521r1",
        }
    }

    /// The name of the curve in JWK and Web Crypto.
    pub(crate) fn jwk_name(self) -> &'static str {
        match self {
            Curve::P256 => "P-256",
            Curve::P384 => "P-384",
            Curve::P521 => "P-521",
        }
    }

    /// Returns the object identifier of the curve.
    fn oid(self) -> &'static str {
        match self {
            Curve::P256 => "1.2.840.10045.3.1.7",
            Curve::P384 => "1.3.132.0.34",
            Curve::P521 => "1.3.132.0.35",
        }
    }

    /// The length of a coordinate and of a scalar in bytes.
    pub(crate) fn field_bytes(self) -> usize {
        match self {
            Curve::P256 => 32,
            Curve::P384 => 48,
            Curve::P521 => 66,
        }
    }
}

/// Runs `$body` with `$c` naming the crate of the curve `$curve`.
macro_rules! on_curve {
    ($curve:expr, $c:ident => $body:expr) => {
        match $curve {
            $crate::bindings::crypto::keys::Curve::P256 => {
                use p256 as $c;
                $body
            }
            $crate::bindings::crypto::keys::Curve::P384 => {
                use p384 as $c;
                $body
            }
            $crate::bindings::crypto::keys::Curve::P521 => {
                use p521 as $c;
                $body
            }
        }
    };
}
pub(crate) use on_curve;

/// The restrictions of an RSA-PSS key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PssParams {
    pub(crate) hash: Option<String>,
    pub(crate) mgf1_hash: Option<String>,
    pub(crate) salt_length: Option<u32>,
}

/// Asymmetric key material.
#[derive(Clone)]
pub(crate) enum Asymmetric {
    Rsa {
        public: Rc<rsa::PublicKey>,
        private: Option<Rc<rsa::PrivateKey>>,
        /// `Some` for a key of the RSA-PSS algorithm, with its restrictions.
        pss: Option<PssParams>,
    },
    Ec {
        curve: Curve,
        /// The uncompressed SEC1 point.
        point: Vec<u8>,
        /// The secret scalar, `field_bytes` long.
        secret: Option<Vec<u8>>,
    },
    Ed25519 {
        public: [u8; 32],
        seed: Option<[u8; 32]>,
    },
    X25519 {
        public: [u8; 32],
        secret: Option<[u8; 32]>,
    },
    /// Ed448, X448, DSA, DH, ML-DSA or ML-KEM.
    Other(OtherKey),
}

impl Asymmetric {
    /// The `asymmetricKeyType` of the key.
    pub(crate) fn type_name(&self) -> &'static str {
        match self {
            Asymmetric::Rsa { pss: Some(_), .. } => "rsa-pss",
            Asymmetric::Rsa { .. } => "rsa",
            Asymmetric::Ec { .. } => "ec",
            Asymmetric::Ed25519 { .. } => "ed25519",
            Asymmetric::X25519 { .. } => "x25519",
            Asymmetric::Other(key) => key.type_name(),
        }
    }

    /// `true` when the private part is present.
    pub(crate) fn is_private(&self) -> bool {
        match self {
            Asymmetric::Rsa { private, .. } => private.is_some(),
            Asymmetric::Ec { secret, .. } => secret.is_some(),
            Asymmetric::Ed25519 { seed, .. } => seed.is_some(),
            Asymmetric::X25519 { secret, .. } => secret.is_some(),
            Asymmetric::Other(key) => key.is_private(),
        }
    }

    /// The key without its private part.
    pub(crate) fn to_public(&self) -> Asymmetric {
        match self {
            Asymmetric::Rsa { public, pss, .. } => Asymmetric::Rsa {
                public: public.clone(),
                private: None,
                pss: pss.clone(),
            },
            Asymmetric::Ec { curve, point, .. } => Asymmetric::Ec {
                curve: *curve,
                point: point.clone(),
                secret: None,
            },
            Asymmetric::Ed25519 { public, .. } => Asymmetric::Ed25519 {
                public: *public,
                seed: None,
            },
            Asymmetric::X25519 { public, .. } => Asymmetric::X25519 {
                public: *public,
                secret: None,
            },
            Asymmetric::Other(key) => Asymmetric::Other(key.to_public()),
        }
    }
}

/// The material of a key.
#[derive(Clone)]
pub(crate) enum Material {
    Secret(Vec<u8>),
    Asymmetric(Asymmetric),
}

/// The key behind a `KeyObjectHandle`.
#[derive(Clone)]
pub(crate) struct KeyData {
    pub(crate) kind: f64,
    pub(crate) material: Material,
}

impl Default for KeyData {
    /// Returns the default key data, which is a secret key.
    fn default() -> KeyData {
        KeyData {
            kind: KEY_SECRET,
            material: Material::Secret(Vec::new()),
        }
    }
}

impl KeyData {
    /// The bytes of a secret key; empty for an asymmetric key.
    pub(crate) fn secret_bytes(&self) -> &[u8] {
        match &self.material {
            Material::Secret(bytes) => bytes,
            Material::Asymmetric(_) => &[],
        }
    }

    /// The asymmetric material of the key.
    pub(crate) fn asymmetric(&self) -> Option<&Asymmetric> {
        match &self.material {
            Material::Asymmetric(key) => Some(key),
            Material::Secret(_) => None,
        }
    }
}

/// The state of a `KeyObjectHandle`.
pub(crate) struct KeyHandle {
    pub(crate) data: RefCell<KeyData>,
}

// The errors of the key layer follow.

/// An error of OpenSSL as Node reports it: the message and the code.
pub(crate) fn ossl_error(code: &str, message: &str) -> Thrown {
    errors::node_error(ErrorKind::Error, code, message)
}

/// Builds the error of an unsupported operation.
pub(crate) fn unsupported() -> Thrown {
    ossl_error(
        "ERR_OSSL_UNSUPPORTED",
        "error:1E08010C:DECODER routines::unsupported",
    )
}

/// Builds the error of a failed decryption.
fn bad_decrypt() -> Thrown {
    ossl_error(
        "ERR_OSSL_BAD_DECRYPT",
        "error:1C800064:Provider routines::bad decrypt",
    )
}

/// Builds the error of a missing passphrase.
fn missing_passphrase() -> Thrown {
    ossl_error(
        "ERR_OSSL_CRYPTO_INTERRUPTED_OR_CANCELLED",
        "error:07880109:common libcrypto routines::interrupted or cancelled",
    )
}

/// Builds the error of a wrong DER tag.
fn wrong_der() -> Thrown {
    ossl_error("ERR_OSSL_ASN1_WRONG_TAG", "Failed to read asymmetric key")
}

/// Builds the error of an invalid JSON Web Key of the kind.
fn invalid_jwk(kind: &str) -> Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_INVALID_JWK",
        format!("Invalid JWK {kind} key"),
    )
}

/// Converts the DER error to an unsupported operation.
fn der_failure(_: der::DerError) -> Thrown {
    unsupported()
}

/// `true` for the error of [`unsupported`].
fn is_unsupported(error: &Thrown) -> bool {
    match error {
        Thrown::Error(spec) => spec.code.as_deref() == Some("ERR_OSSL_UNSUPPORTED"),
        _ => false,
    }
}

// The conversions of big numbers follow.

/// Converts the big-endian bytes to an unsigned integer.
fn uint(bytes: &[u8]) -> BoxedUint {
    BoxedUint::from_be_slice_vartime(bytes)
}

/// Converts the unsigned integer to big-endian bytes.
fn uint_bytes(value: &BoxedUint) -> Vec<u8> {
    let bytes = value.to_be_bytes_trimmed_vartime().to_vec();
    if bytes.is_empty() { vec![0] } else { bytes }
}

/// `bytes` padded with leading zeros to `length` bytes.
pub(crate) fn left_pad(bytes: &[u8], length: usize) -> Vec<u8> {
    let trimmed = der::strip_zeros(bytes);
    let mut out = vec![0_u8; length.saturating_sub(trimmed.len())];
    out.extend_from_slice(trimmed);
    out
}

/// The largest modulus that a key may have, as in OpenSSL.
const RSA_MAX_BITS: usize = 16_384;

/// Builds the RSA public key from the modulus and the exponent.
fn rsa_public(n: &[u8], e: &[u8]) -> JsResult<rsa::PublicKey> {
    rsa::PublicKey::new_with_size_limits(uint(n), uint(e), 1..=RSA_MAX_BITS)
        .map_err(|_| unsupported())
}

/// Builds the RSA private key from its components.
fn rsa_private(n: &[u8], e: &[u8], d: &[u8], p: &[u8], q: &[u8]) -> JsResult<rsa::PrivateKey> {
    rsa::PrivateKey::from_components(uint(n), uint(e), uint(d), vec![uint(p), uint(q)])
        .map_err(|_| unsupported())
}

/// The components `n, e, d, p, q, dp, dq, qi` of an RSA private key.
pub(crate) fn rsa_components(key: &rsa::PrivateKey) -> [Vec<u8>; 8] {
    let primes = key.primes();
    let p: &BoxedUint = primes
        .first()
        .map(|prime| prime.as_ref())
        .unwrap_or(key.d());
    let q: &BoxedUint = primes.get(1).map(|prime| prime.as_ref()).unwrap_or(key.d());
    let dp = key.dp().map(uint_bytes).unwrap_or_default();
    let dq = key.dq().map(uint_bytes).unwrap_or_default();
    let qi = key
        .crt_coefficient()
        .map(|value| uint_bytes(&value))
        .unwrap_or_default();
    [
        uint_bytes(key.n().as_ref()),
        uint_bytes(key.e()),
        uint_bytes(key.d()),
        uint_bytes(p),
        uint_bytes(q),
        dp,
        dq,
        qi,
    ]
}

/// Builds the RSA key from the public and the private key.
fn rsa_key(
    public: rsa::PublicKey,
    private: Option<rsa::PrivateKey>,
    pss: Option<PssParams>,
) -> Asymmetric {
    Asymmetric::Rsa {
        public: Rc::new(public),
        private: private.map(Rc::new),
        pss,
    }
}

// The keys of elliptic curves follow.

/// An EC key from its secret scalar.
pub(crate) fn ec_from_secret(curve: Curve, secret: &[u8]) -> JsResult<Asymmetric> {
    let padded = left_pad(secret, curve.field_bytes());
    let point = on_curve!(curve, c => {
        use c::elliptic_curve::sec1::ToSec1Point;
        let key = c::SecretKey::from_slice(&padded).map_err(|_| unsupported())?;
        key.public_key().to_sec1_point(false).as_bytes().to_vec()
    });
    Ok(Asymmetric::Ec {
        curve,
        point,
        secret: Some(padded),
    })
}

/// An EC public key from a SEC1 point, compressed or not.
pub(crate) fn ec_from_point(curve: Curve, point: &[u8]) -> JsResult<Asymmetric> {
    let point = ec_normalize_point(curve, point)?;
    Ok(Asymmetric::Ec {
        curve,
        point,
        secret: None,
    })
}

/// The uncompressed form of a SEC1 point; an error for a point that is not on
/// the curve.
pub(crate) fn ec_normalize_point(curve: Curve, point: &[u8]) -> JsResult<Vec<u8>> {
    on_curve!(curve, c => {
        use c::elliptic_curve::sec1::ToSec1Point;
        let key = c::PublicKey::from_sec1_bytes(point).map_err(|_| {
            ossl_error("ERR_CRYPTO_INVALID_KEYTYPE", "Failed to convert Buffer to EC_POINT")
        })?;
        Ok(key.to_sec1_point(false).as_bytes().to_vec())
    })
}

/// A SEC1 point in the form `form` (2 compressed, 4 uncompressed, 6 hybrid).
pub(crate) fn ec_point_form(curve: Curve, point: &[u8], form: u32) -> JsResult<Vec<u8>> {
    let mut out = on_curve!(curve, c => {
        use c::elliptic_curve::sec1::ToSec1Point;
        let key = c::PublicKey::from_sec1_bytes(point).map_err(|_| unsupported())?;
        key.to_sec1_point(form == 2).as_bytes().to_vec()
    });
    if form == 6 && out.first() == Some(&4) {
        let y_odd = out.last().is_some_and(|byte| byte & 1 == 1);
        if let Some(form_byte) = out.first_mut() {
            *form_byte = if y_odd { 7 } else { 6 };
        }
    }
    Ok(out)
}

/// Builds the Ed25519 key from the seed.
fn ed25519_from_seed(seed: [u8; 32]) -> Asymmetric {
    let public = ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes();
    Asymmetric::Ed25519 {
        public,
        seed: Some(seed),
    }
}

/// Builds the X25519 key from the secret.
fn x25519_from_secret(secret: [u8; 32]) -> Asymmetric {
    let public = curve25519_dalek::montgomery::MontgomeryPoint::mul_base_clamped(secret).to_bytes();
    Asymmetric::X25519 {
        public,
        secret: Some(secret),
    }
}

fn array32(bytes: &[u8]) -> JsResult<[u8; 32]> {
    bytes.try_into().map_err(|_| unsupported())
}

// The parsers of DER structures follow.

/// Returns the name of the hash with the object identifier.
fn hash_of_oid(oid: &str) -> Option<&'static str> {
    HASH_OIDS
        .iter()
        .find(|entry| entry.1 == oid)
        .map(|entry| entry.0)
}

/// Returns the object identifier of the hash with the name.
fn oid_of_hash(name: &str) -> Option<&'static str> {
    HASH_OIDS
        .iter()
        .find(|entry| entry.0 == name)
        .map(|entry| entry.1)
}

/// The restrictions of RSASSA-PSS-params.
fn parse_pss_params(content: &[u8]) -> der::DerResult<PssParams> {
    let mut reader = Reader::new(content);
    let mut params = PssParams::default();
    if let Some(hash) = reader.context(0)? {
        let mut algorithm = Reader::new(hash).sequence()?;
        params.hash = hash_of_oid(&algorithm.oid()?).map(str::to_owned);
    }
    if let Some(mask) = reader.context(1)? {
        let mut algorithm = Reader::new(mask).sequence()?;
        if algorithm.oid()? == OID_MGF1 {
            let mut inner = algorithm.sequence()?;
            params.mgf1_hash = hash_of_oid(&inner.oid()?).map(str::to_owned);
        }
    }
    if let Some(salt) = reader.context(2)? {
        params.salt_length = Some(num_traits::AsPrimitive::<u32>::as_(Reader::new(salt).small()?));
    }
    if params.hash.is_some() && params.mgf1_hash.is_none() {
        params.mgf1_hash = Some("sha1".to_owned());
    }
    if params.hash.is_some() && params.salt_length.is_none() {
        params.salt_length = Some(20);
    }
    Ok(params)
}

/// Parses a PKCS#1 private key in DER.
fn parse_pkcs1_private_der(bytes: &[u8], pss: Option<PssParams>) -> JsResult<Asymmetric> {
    let parse = || -> der::DerResult<[Vec<u8>; 5]> {
        let mut seq = Reader::new(bytes).sequence()?;
        seq.small()?;
        let n = seq.unsigned()?.to_vec();
        let e = seq.unsigned()?.to_vec();
        let d = seq.unsigned()?.to_vec();
        let p = seq.unsigned()?.to_vec();
        let q = seq.unsigned()?.to_vec();
        Ok([n, e, d, p, q])
    };
    let [n, e, d, p, q] = parse().map_err(der_failure)?;
    let private = rsa_private(&n, &e, &d, &p, &q)?;
    let public = rsa_public(&n, &e)?;
    Ok(rsa_key(public, Some(private), pss))
}

/// Parses a PKCS#1 public key in DER.
fn parse_pkcs1_public_der(bytes: &[u8], pss: Option<PssParams>) -> JsResult<Asymmetric> {
    let parse = || -> der::DerResult<(Vec<u8>, Vec<u8>)> {
        let mut seq = Reader::new(bytes).sequence()?;
        Ok((seq.unsigned()?.to_vec(), seq.unsigned()?.to_vec()))
    };
    let (n, e) = parse().map_err(der_failure)?;
    Ok(rsa_key(rsa_public(&n, &e)?, None, pss))
}

/// An SEC1 `ECPrivateKey`; `curve` comes from the algorithm identifier of a
/// PKCS#8 wrapper when the structure has no parameters.
fn parse_sec1_der(bytes: &[u8], curve: Option<Curve>) -> JsResult<Asymmetric> {
    let parse = || -> der::DerResult<(Vec<u8>, Option<String>)> {
        let mut seq = Reader::new(bytes).sequence()?;
        if seq.small()? != 1 {
            return Err(der::DerError);
        }
        let secret = seq.expect_tag(der::OCTET_STRING)?.to_vec();
        let oid = match seq.context(0)? {
            Some(params) => Some(Reader::new(params).oid()?),
            None => None,
        };
        Ok((secret, oid))
    };
    let (secret, oid) = parse().map_err(der_failure)?;
    let curve = match oid {
        Some(oid) => Curve::from_oid(&oid).ok_or_else(unsupported)?,
        None => curve.ok_or_else(unsupported)?,
    };
    ec_from_secret(curve, &secret)
}

/// The parts of a key structure: the algorithm identifier, its parameters as
/// `(tag, content)` and the key bytes.
type KeyParts = (String, Option<(u8, Vec<u8>)>, Vec<u8>);

/// A PKCS#8 `PrivateKeyInfo`.
pub(crate) fn parse_pkcs8_der(bytes: &[u8]) -> JsResult<Asymmetric> {
    let parse = || -> der::DerResult<KeyParts> {
        let mut seq = Reader::new(bytes).sequence()?;
        seq.small()?;
        let mut algorithm = seq.sequence()?;
        let oid = algorithm.oid()?;
        let params = if algorithm.is_empty() {
            None
        } else {
            let (tag, content, _) = algorithm.any()?;
            Some((tag, content.to_vec()))
        };
        let key = seq.expect_tag(der::OCTET_STRING)?.to_vec();
        Ok((oid, params, key))
    };
    let (oid, params, key) = parse().map_err(der_failure)?;
    match oid.as_str() {
        OID_RSA => parse_pkcs1_private_der(&key, None),
        OID_RSA_PSS => {
            let pss = match &params {
                Some((der::SEQUENCE, content)) => parse_pss_params(content).map_err(der_failure)?,
                _ => PssParams::default(),
            };
            parse_pkcs1_private_der(&key, Some(pss))
        }
        OID_EC => {
            let curve = match &params {
                Some((der::OID, content)) => {
                    Curve::from_oid(&der::oid_to_string(content).map_err(der_failure)?)
                }
                _ => None,
            };
            if curve.is_none() {
                return Err(unsupported());
            }
            parse_sec1_der(&key, curve)
        }
        OID_ED25519 | OID_X25519 => {
            let seed = Reader::new(&key)
                .expect_tag(der::OCTET_STRING)
                .map_err(der_failure)?;
            let seed = array32(seed)?;
            Ok(if oid == OID_ED25519 {
                ed25519_from_seed(seed)
            } else {
                x25519_from_secret(seed)
            })
        }
        other => match other_keys::from_pkcs8(other, params.as_ref(), &key) {
            Some(result) => result.map(Asymmetric::Other),
            None => Err(unsupported()),
        },
    }
}

/// A `SubjectPublicKeyInfo`.
pub(crate) fn parse_spki_der(bytes: &[u8]) -> JsResult<Asymmetric> {
    let parse = || -> der::DerResult<KeyParts> {
        let mut seq = Reader::new(bytes).sequence()?;
        let mut algorithm = seq.sequence()?;
        let oid = algorithm.oid()?;
        let params = if algorithm.is_empty() {
            None
        } else {
            let (tag, content, _) = algorithm.any()?;
            Some((tag, content.to_vec()))
        };
        let key = seq.bit_string()?.to_vec();
        Ok((oid, params, key))
    };
    let (oid, params, key) = parse().map_err(der_failure)?;
    match oid.as_str() {
        OID_RSA => parse_pkcs1_public_der(&key, None),
        OID_RSA_PSS => {
            let pss = match &params {
                Some((der::SEQUENCE, content)) => parse_pss_params(content).map_err(der_failure)?,
                _ => PssParams::default(),
            };
            parse_pkcs1_public_der(&key, Some(pss))
        }
        OID_EC => {
            let curve = match &params {
                Some((der::OID, content)) => {
                    Curve::from_oid(&der::oid_to_string(content).map_err(der_failure)?)
                }
                _ => None,
            };
            ec_from_point(curve.ok_or_else(unsupported)?, &key)
        }
        OID_ED25519 => {
            let public = array32(&key)?;
            ed25519_dalek::VerifyingKey::from_bytes(&public).map_err(|_| unsupported())?;
            Ok(Asymmetric::Ed25519 { public, seed: None })
        }
        OID_X25519 => Ok(Asymmetric::X25519 {
            public: array32(&key)?,
            secret: None,
        }),
        other => match other_keys::from_spki(other, params.as_ref(), &key) {
            Some(result) => result.map(Asymmetric::Other),
            None => Err(unsupported()),
        },
    }
}

/// The public key of an X.509 certificate.
pub(crate) fn parse_certificate_der(bytes: &[u8]) -> JsResult<Asymmetric> {
    let parse = || -> der::DerResult<Vec<u8>> {
        let mut certificate = Reader::new(bytes).sequence()?;
        let mut tbs = certificate.sequence()?;
        if tbs.peek_tag() == Some(0xa0) {
            tbs.any()?;
        }
        tbs.any()?;
        tbs.any()?;
        tbs.any()?;
        tbs.any()?;
        tbs.any()?;
        let (_, _, spki) = tbs.any()?;
        Ok(spki.to_vec())
    };
    parse_spki_der(&parse().map_err(der_failure)?)
}

// The PEM blocks and their encryption follow.

/// A PEM block: its label, its headers and its bytes.
pub(crate) struct PemBlock {
    pub(crate) label: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) bytes: Vec<u8>,
}

/// The first PEM block of `text`.
pub(crate) fn parse_pem(text: &str) -> Option<PemBlock> {
    let start = text.find("-----BEGIN ")?;
    let rest = &text[start + 11..];
    let label_end = rest.find("-----")?;
    let label = rest[..label_end].to_owned();
    let body_start = &rest[label_end + 5..];
    let end_marker = format!("-----END {label}-----");
    let body_end = body_start.find(&end_marker)?;
    let body = &body_start[..body_end];
    let mut headers = Vec::new();
    let mut data = String::new();
    let mut in_headers = true;
    for line in body.lines() {
        let line = line.trim();
        if in_headers && line.contains(':') {
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_owned(), value.trim().to_owned()));
            }
            continue;
        }
        if line.is_empty() {
            // The rest of the BEGIN line is empty and does not end the headers.
            if !headers.is_empty() || !data.is_empty() {
                in_headers = false;
            }
            continue;
        }
        in_headers = false;
        data.push_str(line);
    }
    Some(PemBlock {
        label,
        headers,
        bytes: codec::base64_decode(&data),
    })
}

/// The PEM text of `bytes` under `label`, with 64 characters a line.
pub(crate) fn to_pem(label: &str, headers: &[(String, String)], bytes: &[u8]) -> String {
    let encoded = codec::base64_encode(bytes, false);
    let mut out = format!("-----BEGIN {label}-----\n");
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\n"));
    }
    if !headers.is_empty() {
        out.push('\n');
    }
    for chunk in encoded.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

/// The key derivation of the legacy PEM encryption (`EVP_BytesToKey` with
/// MD5 and one iteration).
fn bytes_to_key(passphrase: &[u8], salt: &[u8], length: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut previous: Vec<u8> = Vec::new();
    while out.len() < length {
        let mut digest = Digest::new("md5").unwrap_or_else(unreachable_digest);
        digest.update(&previous);
        digest.update(passphrase);
        digest.update(salt);
        previous = digest.finish();
        out.extend_from_slice(&previous);
    }
    out.truncate(length);
    out
}

/// Returns a digest that the code never uses.
fn unreachable_digest() -> Digest {
    Digest::Md5(md5::Md5::default())
}

/// Returns the parameters of the encryption scheme with the name.
fn pbe_cipher(name: &str) -> Option<(&'static str, &'static str, usize)> {
    let name = name.to_ascii_lowercase();
    let name = match name.as_str() {
        "aes128" => "aes-128-cbc",
        "aes192" => "aes-192-cbc",
        "aes256" => "aes-256-cbc",
        other => other,
    }
    .to_owned();
    PBE_CIPHERS.iter().find(|entry| entry.0 == name).copied()
}

/// Decrypts the body of a PEM block with the legacy `DEK-Info` encryption.
fn legacy_decrypt(block: &PemBlock, passphrase: Option<&[u8]>) -> JsResult<Vec<u8>> {
    let Some((_, info)) = block
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("DEK-Info"))
    else {
        return Ok(block.bytes.clone());
    };
    let passphrase = passphrase.ok_or_else(missing_passphrase)?;
    let (name, iv_hex) = info.split_once(',').ok_or_else(unsupported)?;
    let (_, _, key_length) = pbe_cipher(name.trim()).ok_or_else(unsupported)?;
    let iv = hex_decode(iv_hex.trim()).ok_or_else(unsupported)?;
    if iv.len() != 16 {
        return Err(unsupported());
    }
    let key = bytes_to_key(passphrase, iv.get(..8).unwrap_or_default(), key_length);
    super::cipher::aes_cbc_decrypt(&key, &iv, &block.bytes).ok_or_else(bad_decrypt)
}

/// Decodes the hexadecimal text.
pub(crate) fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).ok())
        .collect()
}

/// Encodes the bytes as hexadecimal text.
pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Decrypts an `EncryptedPrivateKeyInfo` of PBES2 with PBKDF2 and AES-CBC.
fn pbes2_decrypt(bytes: &[u8], passphrase: &[u8]) -> JsResult<Vec<u8>> {
    struct Parsed {
        salt: Vec<u8>,
        iterations: u32,
        prf: String,
        cipher: String,
        iv: Vec<u8>,
        data: Vec<u8>,
    }
    let parse = || -> der::DerResult<Parsed> {
        let mut seq = Reader::new(bytes).sequence()?;
        let mut algorithm = seq.sequence()?;
        if algorithm.oid()? != OID_PBES2 {
            return Err(der::DerError);
        }
        let mut params = algorithm.sequence()?;
        let mut kdf = params.sequence()?;
        if kdf.oid()? != OID_PBKDF2 {
            return Err(der::DerError);
        }
        let mut kdf_params = kdf.sequence()?;
        let salt = kdf_params.expect_tag(der::OCTET_STRING)?.to_vec();
        let iterations = num_traits::AsPrimitive::<u32>::as_(kdf_params.small()?);
        if kdf_params.peek_tag() == Some(der::INTEGER) {
            kdf_params.small()?;
        }
        let prf = if kdf_params.peek_tag() == Some(der::SEQUENCE) {
            kdf_params.sequence()?.oid()?
        } else {
            OID_HMAC_SHA1.to_owned()
        };
        let mut scheme = params.sequence()?;
        let cipher = scheme.oid()?;
        let iv = scheme.expect_tag(der::OCTET_STRING)?.to_vec();
        let data = seq.expect_tag(der::OCTET_STRING)?.to_vec();
        Ok(Parsed {
            salt,
            iterations,
            prf,
            cipher,
            iv,
            data,
        })
    };
    let parsed = parse().map_err(|_| unsupported())?;
    let hash = HASH_OIDS
        .iter()
        .find(|entry| entry.2 == parsed.prf)
        .map(|entry| entry.0)
        .ok_or_else(unsupported)?;
    let (_, _, key_length) = PBE_CIPHERS
        .iter()
        .find(|entry| entry.1 == parsed.cipher)
        .copied()
        .ok_or_else(unsupported)?;
    let digest = Digest::new(hash).ok_or_else(unsupported)?;
    let key = pbkdf2(
        &digest,
        passphrase,
        &parsed.salt,
        parsed.iterations,
        key_length,
    );
    super::cipher::aes_cbc_decrypt(&key, &parsed.iv, &parsed.data).ok_or_else(bad_decrypt)
}

/// Encrypts a `PrivateKeyInfo` as an `EncryptedPrivateKeyInfo` of PBES2.
fn pbes2_encrypt(info: &[u8], cipher: &str, passphrase: &[u8]) -> JsResult<Vec<u8>> {
    let (_, oid, key_length) = pbe_cipher(cipher).ok_or_else(unknown_cipher)?;
    let mut salt = [0_u8; 16];
    let mut iv = [0_u8; 16];
    getrandom::fill(&mut salt).map_err(|_| unsupported())?;
    getrandom::fill(&mut iv).map_err(|_| unsupported())?;
    let iterations = 2048;
    let digest = Digest::new("sha256").ok_or_else(unsupported)?;
    let key = pbkdf2(&digest, passphrase, &salt, iterations, key_length);
    let data = super::cipher::aes_cbc_encrypt(&key, &iv, info);
    let prf = der::sequence(&[&der::oid(OID_HMAC_SHA256), &der::null()]);
    let kdf_params = der::sequence(&[
        &der::octet_string(&salt),
        &der::small(u64::from(iterations)),
        &prf,
    ]);
    let kdf = der::sequence(&[&der::oid(OID_PBKDF2), &kdf_params]);
    let scheme = der::sequence(&[&der::oid(oid), &der::octet_string(&iv)]);
    let params = der::sequence(&[&kdf, &scheme]);
    let algorithm = der::sequence(&[&der::oid(OID_PBES2), &params]);
    Ok(der::sequence(&[&algorithm, &der::octet_string(&data)]))
}

mod key_import_export;
pub(crate) use self::key_import_export::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
