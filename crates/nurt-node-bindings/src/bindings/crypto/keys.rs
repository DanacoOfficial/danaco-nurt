// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/crypto/keys.rs
// Responsibility:   The keys of the crypto binding: secret and asymmetric key material, its formats (PEM, DER, JWK, raw) and the methods of KeyObjectHandle.
// Dependencies:     nurt_js, rsa, p256, p384, p521, ed25519-dalek, curve25519-dalek, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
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

pub(crate) fn unsupported() -> Thrown {
    ossl_error(
        "ERR_OSSL_UNSUPPORTED",
        "error:1E08010C:DECODER routines::unsupported",
    )
}

fn bad_decrypt() -> Thrown {
    ossl_error(
        "ERR_OSSL_BAD_DECRYPT",
        "error:1C800064:Provider routines::bad decrypt",
    )
}

fn missing_passphrase() -> Thrown {
    ossl_error(
        "ERR_OSSL_CRYPTO_INTERRUPTED_OR_CANCELLED",
        "error:07880109:common libcrypto routines::interrupted or cancelled",
    )
}

fn wrong_der() -> Thrown {
    ossl_error("ERR_OSSL_ASN1_WRONG_TAG", "Failed to read asymmetric key")
}

fn invalid_jwk(kind: &str) -> Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_INVALID_JWK",
        format!("Invalid JWK {kind} key"),
    )
}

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

fn uint(bytes: &[u8]) -> BoxedUint {
    BoxedUint::from_be_slice_vartime(bytes)
}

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

fn rsa_public(n: &[u8], e: &[u8]) -> JsResult<rsa::PublicKey> {
    rsa::PublicKey::new_with_size_limits(uint(n), uint(e), 1..=RSA_MAX_BITS)
        .map_err(|_| unsupported())
}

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

fn ed25519_from_seed(seed: [u8; 32]) -> Asymmetric {
    let public = ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes();
    Asymmetric::Ed25519 {
        public,
        seed: Some(seed),
    }
}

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

fn hash_of_oid(oid: &str) -> Option<&'static str> {
    HASH_OIDS
        .iter()
        .find(|entry| entry.1 == oid)
        .map(|entry| entry.0)
}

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

fn unreachable_digest() -> Digest {
    Digest::Md5(md5::Md5::default())
}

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

pub(crate) fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).ok())
        .collect()
}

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

fn unknown_cipher() -> Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_UNKNOWN_CIPHER",
        "Unknown cipher",
    )
}

/// The key of a PEM text for the use `want` (`KEY_PUBLIC` accepts a public or
/// a private key, `KEY_PRIVATE` only a private key).
pub(crate) fn parse_pem_key(
    text: &str,
    passphrase: Option<&[u8]>,
    want: f64,
) -> JsResult<Asymmetric> {
    let block = parse_pem(text).ok_or_else(unsupported)?;
    let key = match block.label.as_str() {
        "PRIVATE KEY" => parse_pkcs8_der(&block.bytes)?,
        "ENCRYPTED PRIVATE KEY" => {
            let passphrase = passphrase.ok_or_else(missing_passphrase)?;
            parse_pkcs8_der(&pbes2_decrypt(&block.bytes, passphrase)?)?
        }
        "RSA PRIVATE KEY" => parse_pkcs1_private_der(&legacy_decrypt(&block, passphrase)?, None)?,
        "EC PRIVATE KEY" => parse_sec1_der(&legacy_decrypt(&block, passphrase)?, None)?,
        "PUBLIC KEY" if want != KEY_PRIVATE => parse_spki_der(&block.bytes)?,
        "RSA PUBLIC KEY" if want != KEY_PRIVATE => parse_pkcs1_public_der(&block.bytes, None)?,
        "CERTIFICATE" | "X509 CERTIFICATE" if want != KEY_PRIVATE => {
            parse_certificate_der(&block.bytes)?
        }
        _ => return Err(unsupported()),
    };
    Ok(key)
}

/// The key of DER bytes of the encoding `encoding`.
pub(crate) fn parse_der_key(
    bytes: &[u8],
    encoding: Option<f64>,
    passphrase: Option<&[u8]>,
    want: f64,
) -> JsResult<Asymmetric> {
    match encoding {
        Some(ENCODING_PKCS1) => {
            if want == KEY_PRIVATE {
                parse_pkcs1_private_der(bytes, None)
            } else {
                parse_pkcs1_public_der(bytes, None)
                    .or_else(|_| parse_pkcs1_private_der(bytes, None))
            }
        }
        Some(ENCODING_PKCS8) => match parse_pkcs8_der(bytes) {
            Ok(key) => Ok(key),
            Err(error) => match passphrase {
                Some(passphrase) => parse_pkcs8_der(&pbes2_decrypt(bytes, passphrase)?),
                None if pbes2_decrypt(bytes, b"").is_err() && is_encrypted_info(bytes) => {
                    Err(missing_passphrase())
                }
                None => Err(error),
            },
        },
        Some(ENCODING_SPKI) if want != KEY_PRIVATE => parse_spki_der(bytes),
        Some(ENCODING_SEC1) => parse_sec1_der(bytes, None),
        _ => {
            if want != KEY_PRIVATE
                && let Ok(key) = parse_spki_der(bytes)
            {
                return Ok(key);
            }
            parse_pkcs8_der(bytes)
        }
    }
}

fn is_encrypted_info(bytes: &[u8]) -> bool {
    let check = || -> der::DerResult<bool> {
        let mut seq = Reader::new(bytes).sequence()?;
        let mut algorithm = seq.sequence()?;
        Ok(algorithm.oid()? == OID_PBES2)
    };
    check().unwrap_or(false)
}

// The JSON Web Keys follow.

fn jwk_field(scope: &mut dyn Scope, jwk: Value, name: &str) -> JsResult<Option<Vec<u8>>> {
    let value = scope.get_named(jwk, name)?;
    if scope.kind(value) != ValueKind::String {
        return Ok(None);
    }
    let text = scope.to_rust_string(value)?;
    Ok(Some(codec::base64_decode(&text)))
}

fn jwk_text(scope: &mut dyn Scope, jwk: Value, name: &str) -> JsResult<Option<String>> {
    let value = scope.get_named(jwk, name)?;
    if scope.kind(value) != ValueKind::String {
        return Ok(None);
    }
    Ok(Some(scope.to_rust_string(value)?))
}

/// The material of a JWK object.
pub(crate) fn parse_jwk(scope: &mut dyn Scope, jwk: Value, want: f64) -> JsResult<Material> {
    let kty = jwk_text(scope, jwk, "kty")?.unwrap_or_default();
    let private = want == KEY_PRIVATE;
    if let Some(key) = other_jwk(scope, jwk, &kty, private)? {
        return Ok(Material::Asymmetric(Asymmetric::Other(key)));
    }
    match kty.as_str() {
        "oct" => {
            let key = jwk_field(scope, jwk, "k")?.ok_or_else(|| invalid_jwk("secret"))?;
            Ok(Material::Secret(key))
        }
        "RSA" => {
            let n = jwk_field(scope, jwk, "n")?.ok_or_else(|| invalid_jwk("RSA"))?;
            let e = jwk_field(scope, jwk, "e")?.ok_or_else(|| invalid_jwk("RSA"))?;
            let public = rsa_public(&n, &e).map_err(|_| invalid_jwk("RSA"))?;
            if !private {
                return Ok(Material::Asymmetric(rsa_key(public, None, None)));
            }
            let mut parts = Vec::new();
            for name in ["d", "p", "q"] {
                parts.push(jwk_field(scope, jwk, name)?.ok_or_else(|| invalid_jwk("RSA"))?);
            }
            let [d, p, q] = parts.as_slice() else {
                return Err(invalid_jwk("RSA"));
            };
            let key = rsa_private(&n, &e, d, p, q).map_err(|_| invalid_jwk("RSA"))?;
            Ok(Material::Asymmetric(rsa_key(public, Some(key), None)))
        }
        "EC" => {
            let curve = jwk_text(scope, jwk, "crv")?
                .and_then(|name| Curve::from_name(&name))
                .ok_or_else(|| invalid_jwk("EC"))?;
            let x = jwk_field(scope, jwk, "x")?.ok_or_else(|| invalid_jwk("EC"))?;
            let y = jwk_field(scope, jwk, "y")?.ok_or_else(|| invalid_jwk("EC"))?;
            let size = curve.field_bytes();
            if x.len() != size || y.len() != size {
                return Err(invalid_jwk("EC"));
            }
            let mut point = vec![4_u8];
            point.extend_from_slice(&x);
            point.extend_from_slice(&y);
            let public = ec_from_point(curve, &point).map_err(|_| invalid_jwk("EC"))?;
            if !private {
                return Ok(Material::Asymmetric(public));
            }
            let d = jwk_field(scope, jwk, "d")?.ok_or_else(|| invalid_jwk("EC"))?;
            let key = ec_from_secret(curve, &d).map_err(|_| invalid_jwk("EC"))?;
            if let (Asymmetric::Ec { point: derived, .. }, Asymmetric::Ec { point: given, .. }) =
                (&key, &public)
                && derived != given
            {
                return Err(invalid_jwk("EC"));
            }
            Ok(Material::Asymmetric(key))
        }
        "OKP" => {
            let crv = jwk_text(scope, jwk, "crv")?.unwrap_or_default();
            let x = jwk_field(scope, jwk, "x")?.ok_or_else(|| invalid_jwk("OKP"))?;
            let x = array32(&x).map_err(|_| invalid_jwk("OKP"))?;
            let d = if private {
                Some(jwk_field(scope, jwk, "d")?.ok_or_else(|| invalid_jwk("OKP"))?)
            } else {
                None
            };
            let key = match (crv.as_str(), d) {
                ("Ed25519", None) => Asymmetric::Ed25519 {
                    public: x,
                    seed: None,
                },
                ("X25519", None) => Asymmetric::X25519 {
                    public: x,
                    secret: None,
                },
                ("Ed25519", Some(d)) => {
                    ed25519_from_seed(array32(&d).map_err(|_| invalid_jwk("OKP"))?)
                }
                ("X25519", Some(d)) => {
                    x25519_from_secret(array32(&d).map_err(|_| invalid_jwk("OKP"))?)
                }
                _ => {
                    return Err(errors::node_error(
                        ErrorKind::Error,
                        "ERR_CRYPTO_JWK_UNSUPPORTED_CURVE",
                        format!("Unsupported JWK EC curve: {crv}."),
                    ));
                }
            };
            Ok(Material::Asymmetric(key))
        }
        _ => Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_JWK_UNSUPPORTED_KEY_TYPE",
            "Unsupported JWK Key Type.",
        )),
    }
}

/// Writes the JWK members of `data` on `target`.
pub(crate) fn write_jwk(scope: &mut dyn Scope, data: &KeyData, target: Value) -> JsResult<()> {
    let b64 = |bytes: &[u8]| codec::base64_encode(bytes, true);
    let private = data.kind == KEY_PRIVATE;
    match &data.material {
        Material::Secret(bytes) => {
            scope.set_string(target, "kty", "oct")?;
            scope.set_string(target, "k", &b64(bytes))?;
        }
        Material::Asymmetric(Asymmetric::Rsa {
            public,
            private: key,
            pss,
        }) => {
            if pss.is_some() {
                return Err(errors::node_error(
                    ErrorKind::Error,
                    "ERR_CRYPTO_JWK_UNSUPPORTED_KEY_TYPE",
                    "Unsupported JWK Key Type.",
                ));
            }
            scope.set_string(target, "kty", "RSA")?;
            scope.set_string(target, "n", &b64(&uint_bytes(public.n().as_ref())))?;
            scope.set_string(target, "e", &b64(&uint_bytes(public.e())))?;
            if private && let Some(key) = key {
                let parts = rsa_components(key);
                for (name, index) in [
                    ("d", 2),
                    ("p", 3),
                    ("q", 4),
                    ("dp", 5),
                    ("dq", 6),
                    ("qi", 7),
                ] {
                    let part = parts
                        .get(index)
                        .ok_or_else(|| errors::invalid_state("the RSA key has missing components"))?;
                    scope.set_string(target, name, &b64(part))?;
                }
            }
        }
        Material::Asymmetric(Asymmetric::Ec {
            curve,
            point,
            secret,
        }) => {
            let size = curve.field_bytes();
            scope.set_string(target, "kty", "EC")?;
            scope.set_string(target, "crv", curve.jwk_name())?;
            scope.set_string(target, "x", &b64(point.get(1..1 + size).unwrap_or_default()))?;
            scope.set_string(target, "y", &b64(point.get(1 + size..).unwrap_or_default()))?;
            if private && let Some(secret) = secret {
                scope.set_string(target, "d", &b64(secret))?;
            }
        }
        Material::Asymmetric(Asymmetric::Ed25519 { public, seed }) => {
            scope.set_string(target, "crv", "Ed25519")?;
            if private && let Some(seed) = seed {
                scope.set_string(target, "d", &b64(seed))?;
            }
            scope.set_string(target, "x", &b64(public))?;
            scope.set_string(target, "kty", "OKP")?;
        }
        Material::Asymmetric(Asymmetric::X25519 { public, secret }) => {
            scope.set_string(target, "crv", "X25519")?;
            if private && let Some(secret) = secret {
                scope.set_string(target, "d", &b64(secret))?;
            }
            scope.set_string(target, "x", &b64(public))?;
            scope.set_string(target, "kty", "OKP")?;
        }
        Material::Asymmetric(Asymmetric::Other(key)) => {
            if !key.write_jwk(scope, target, private)? {
                return Err(errors::node_error(
                    ErrorKind::Error,
                    "ERR_CRYPTO_JWK_UNSUPPORTED_KEY_TYPE",
                    "Unsupported JWK Key Type.",
                ));
            }
        }
    }
    Ok(())
}

/// The key of a JWK of Ed448, X448, ML-DSA or ML-KEM; `None` for another JWK.
fn other_jwk(
    scope: &mut dyn Scope,
    jwk: Value,
    kty: &str,
    private: bool,
) -> JsResult<Option<OtherKey>> {
    let crv = jwk_text(scope, jwk, "crv")?;
    let alg = jwk_text(scope, jwk, "alg")?;
    let (public_name, private_name) = if kty == "AKP" {
        ("pub", "priv")
    } else {
        ("x", "d")
    };
    let public = jwk_field(scope, jwk, public_name)?;
    let secret = if private {
        jwk_field(scope, jwk, private_name)?
    } else {
        None
    };
    if private
        && secret.is_none()
        && (kty == "AKP" || matches!(crv.as_deref(), Some("Ed448" | "X448")))
    {
        return Err(invalid_jwk(kty));
    }
    match other_keys::from_jwk(kty, crv.as_deref(), alg.as_deref(), public, secret) {
        Some(result) => Ok(Some(result?)),
        None => Ok(None),
    }
}

// The export of keys follows.

fn pss_algorithm(pss: &PssParams) -> Vec<u8> {
    let Some(hash) = pss.hash.as_deref().and_then(oid_of_hash) else {
        return der::sequence(&[&der::oid(OID_RSA_PSS)]);
    };
    let mgf1 = pss
        .mgf1_hash
        .as_deref()
        .and_then(oid_of_hash)
        .unwrap_or(hash);
    // As in OpenSSL, the fields equal to their defaults (SHA-1 and a salt of
    // 20 bytes) are left out, and a hash identifier carries NULL parameters.
    let sha1 = oid_of_hash("sha1");
    let mut parts = Vec::new();
    if Some(hash) != sha1 {
        parts.push(der::context(
            0,
            &der::sequence(&[&der::oid(hash), &der::null()]),
        ));
    }
    if Some(mgf1) != sha1 {
        let mgf1_id = der::sequence(&[&der::oid(mgf1), &der::null()]);
        parts.push(der::context(
            1,
            &der::sequence(&[&der::oid(OID_MGF1), &mgf1_id]),
        ));
    }
    if let Some(salt) = pss.salt_length.filter(|salt| *salt != 20) {
        parts.push(der::context(2, &der::small(u64::from(salt))));
    }
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    der::sequence(&[&der::oid(OID_RSA_PSS), &der::sequence(&refs)])
}

fn rsa_public_der(public: &rsa::PublicKey) -> Vec<u8> {
    der::sequence(&[
        &der::unsigned(&uint_bytes(public.n().as_ref())),
        &der::unsigned(&uint_bytes(public.e())),
    ])
}

fn rsa_private_der(key: &rsa::PrivateKey) -> Vec<u8> {
    let parts = rsa_components(key);
    let mut encoded = vec![der::small(0)];
    encoded.extend(parts.iter().map(|part| der::unsigned(part)));
    let refs: Vec<&[u8]> = encoded.iter().map(Vec::as_slice).collect();
    der::sequence(&refs)
}

fn sec1_der(curve: Curve, secret: &[u8], point: &[u8], with_params: bool) -> Vec<u8> {
    let mut parts = vec![
        der::small(1),
        der::octet_string(&left_pad(secret, curve.field_bytes())),
    ];
    if with_params {
        parts.push(der::context(0, &der::oid(curve.oid())));
    }
    parts.push(der::context(1, &der::bit_string(point)));
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    der::sequence(&refs)
}

/// The `SubjectPublicKeyInfo` of a key.
pub(crate) fn spki_der(key: &Asymmetric) -> Vec<u8> {
    match key {
        Asymmetric::Rsa { public, pss, .. } => {
            let algorithm = match pss {
                Some(pss) => pss_algorithm(pss),
                None => der::sequence(&[&der::oid(OID_RSA), &der::null()]),
            };
            der::sequence(&[&algorithm, &der::bit_string(&rsa_public_der(public))])
        }
        Asymmetric::Ec { curve, point, .. } => {
            let algorithm = der::sequence(&[&der::oid(OID_EC), &der::oid(curve.oid())]);
            der::sequence(&[&algorithm, &der::bit_string(point)])
        }
        Asymmetric::Ed25519 { public, .. } => der::sequence(&[
            &der::sequence(&[&der::oid(OID_ED25519)]),
            &der::bit_string(public),
        ]),
        Asymmetric::X25519 { public, .. } => der::sequence(&[
            &der::sequence(&[&der::oid(OID_X25519)]),
            &der::bit_string(public),
        ]),
        Asymmetric::Other(key) => {
            der::sequence(&[&key.algorithm_der(), &der::bit_string(&key.public_bits())])
        }
    }
}

/// The `PrivateKeyInfo` of a private key.
pub(crate) fn pkcs8_der(key: &Asymmetric) -> Option<Vec<u8>> {
    let (algorithm, inner) = match key {
        Asymmetric::Rsa {
            private: Some(private),
            pss,
            ..
        } => {
            let algorithm = match pss {
                Some(pss) => pss_algorithm(pss),
                None => der::sequence(&[&der::oid(OID_RSA), &der::null()]),
            };
            (algorithm, rsa_private_der(private))
        }
        Asymmetric::Ec {
            curve,
            point,
            secret: Some(secret),
        } => (
            der::sequence(&[&der::oid(OID_EC), &der::oid(curve.oid())]),
            sec1_der(*curve, secret, point, false),
        ),
        Asymmetric::Ed25519 {
            seed: Some(seed), ..
        } => (
            der::sequence(&[&der::oid(OID_ED25519)]),
            der::octet_string(seed),
        ),
        Asymmetric::X25519 {
            secret: Some(secret),
            ..
        } => (
            der::sequence(&[&der::oid(OID_X25519)]),
            der::octet_string(secret),
        ),
        Asymmetric::Other(key) => (key.algorithm_der(), key.private_octets()?),
        _ => return None,
    };
    Some(der::sequence(&[
        &der::small(0),
        &algorithm,
        &der::octet_string(&inner),
    ]))
}

/// Exports a key in `format` (PEM or DER) and `encoding`, encrypted with
/// `cipher` and `passphrase` when both are given.
pub(crate) fn export_asymmetric(
    data: &KeyData,
    format: f64,
    encoding: f64,
    cipher: Option<&str>,
    passphrase: Option<&[u8]>,
) -> JsResult<Vec<u8>> {
    let key = data.asymmetric().ok_or_else(unsupported)?;
    let private = data.kind == KEY_PRIVATE;
    let incompatible = |what: &str, why: &str| {
        errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
            format!("The selected key encoding {what} {why}."),
        )
    };
    let (label, der_bytes, headers): (&str, Vec<u8>, Vec<(String, String)>) =
        match (private, encoding) {
            (false, ENCODING_SPKI) => ("PUBLIC KEY", spki_der(key), Vec::new()),
            (false, ENCODING_PKCS1) => match key {
                Asymmetric::Rsa {
                    public, pss: None, ..
                } => ("RSA PUBLIC KEY", rsa_public_der(public), Vec::new()),
                _ => return Err(incompatible("pkcs1", "can only be used for RSA keys")),
            },
            (true, ENCODING_PKCS8) => {
                let info = pkcs8_der(key).ok_or_else(unsupported)?;
                match (cipher, passphrase) {
                    (Some(cipher), Some(passphrase)) => (
                        "ENCRYPTED PRIVATE KEY",
                        pbes2_encrypt(&info, cipher, passphrase)?,
                        Vec::new(),
                    ),
                    _ => ("PRIVATE KEY", info, Vec::new()),
                }
            }
            (true, ENCODING_PKCS1 | ENCODING_SEC1) => {
                let (label, plain) = match (encoding, key) {
                    (
                        ENCODING_PKCS1,
                        Asymmetric::Rsa {
                            private: Some(private),
                            pss: None,
                            ..
                        },
                    ) => ("RSA PRIVATE KEY", rsa_private_der(private)),
                    (ENCODING_PKCS1, _) => {
                        return Err(incompatible("pkcs1", "can only be used for RSA keys"));
                    }
                    (
                        _,
                        Asymmetric::Ec {
                            curve,
                            point,
                            secret: Some(secret),
                        },
                    ) => ("EC PRIVATE KEY", sec1_der(*curve, secret, point, true)),
                    _ => return Err(incompatible("sec1", "can only be used for EC keys")),
                };
                match (cipher, passphrase) {
                    (Some(cipher), Some(passphrase)) if format == FORMAT_PEM => {
                        let (name, _, key_length) =
                            pbe_cipher(cipher).ok_or_else(unknown_cipher)?;
                        let mut iv = [0_u8; 16];
                        getrandom::fill(&mut iv).map_err(|_| unsupported())?;
                        let derived = bytes_to_key(passphrase, &iv[..8], key_length);
                        let encrypted = super::cipher::aes_cbc_encrypt(&derived, &iv, &plain);
                        let headers = vec![
                            ("Proc-Type".to_owned(), "4,ENCRYPTED".to_owned()),
                            (
                                "DEK-Info".to_owned(),
                                format!("{},{}", name.to_ascii_uppercase(), hex_encode(&iv)),
                            ),
                        ];
                        (label, encrypted, headers)
                    }
                    _ => (label, plain, Vec::new()),
                }
            }
            _ => return Err(unsupported()),
        };
    if format == FORMAT_PEM {
        Ok(to_pem(label, &headers, &der_bytes).into_bytes())
    } else {
        Ok(der_bytes)
    }
}

// The key arguments of the bindings follow.

/// The material of the key arguments `(data, format, type, passphrase,
/// namedCurve)` that the JavaScript layer passes after `prepareAsymmetricKey` or
/// `prepareSecretKey`, for the use `want`.
pub(crate) fn key_from_arguments(
    scope: &mut dyn Scope,
    arguments: [Value; 5],
    want: f64,
) -> JsResult<KeyData> {
    let [data, format, encoding, passphrase, named_curve] = arguments;
    if let Some(handle) = wrapped::<KeyHandle>(scope, data)? {
        let held = handle.data.borrow().clone();
        return Ok(adjust_kind(held, want));
    }
    let format = scope.as_number(format);
    let encoding = scope.as_number(encoding);
    let passphrase = if matches!(
        scope.kind(passphrase),
        ValueKind::Undefined | ValueKind::Null
    ) {
        None
    } else {
        let undefined = scope.undefined();
        Some(data_bytes(scope, passphrase, undefined)?)
    };
    if format == Some(FORMAT_JWK) {
        let material = parse_jwk(scope, data, want)?;
        let kind = if matches!(material, Material::Secret(_)) {
            KEY_SECRET
        } else {
            want
        };
        return Ok(adjust_kind(KeyData { kind, material }, want));
    }
    let undefined = scope.undefined();
    let bytes = data_bytes(scope, data, undefined)?;
    let key = match format {
        Some(FORMAT_RAW_PUBLIC | FORMAT_RAW_PRIVATE | FORMAT_RAW_SEED) => {
            let name = arguments_type_name(scope, arguments[2])?;
            if let Some(result) = other_keys::from_raw(&name, &bytes, format.unwrap_or_default()) {
                let key = Asymmetric::Other(result?);
                let kind = if key.is_private() {
                    KEY_PRIVATE
                } else {
                    KEY_PUBLIC
                };
                return Ok(adjust_kind(
                    KeyData {
                        kind,
                        material: Material::Asymmetric(key),
                    },
                    want,
                ));
            }
            let curve = if matches!(scope.kind(named_curve), ValueKind::String) {
                Curve::from_name(&scope.to_rust_string(named_curve)?)
            } else {
                None
            };
            raw_key(&name, curve, &bytes, format == Some(FORMAT_RAW_PUBLIC))?
        }
        Some(FORMAT_DER) => {
            parse_der_key(&bytes, encoding, passphrase.as_deref(), want).map_err(|error| {
                if is_unsupported(&error) {
                    wrong_der()
                } else {
                    error
                }
            })?
        }
        _ => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if text.contains("-----BEGIN") {
                parse_pem_key(&text, passphrase.as_deref(), want)?
            } else {
                parse_der_key(&bytes, encoding, passphrase.as_deref(), want)?
            }
        }
    };
    let kind = if key.is_private() {
        KEY_PRIVATE
    } else {
        KEY_PUBLIC
    };
    Ok(adjust_kind(
        KeyData {
            kind,
            material: Material::Asymmetric(key),
        },
        want,
    ))
}

fn arguments_type_name(scope: &mut dyn Scope, value: Value) -> JsResult<String> {
    if matches!(scope.kind(value), ValueKind::String) {
        scope.to_rust_string(value)
    } else {
        Ok(String::new())
    }
}

/// A key of a raw form: the public key, or the private key or seed.
fn raw_key(name: &str, curve: Option<Curve>, bytes: &[u8], public: bool) -> JsResult<Asymmetric> {
    match name {
        "ec" | "ECDSA" | "ECDH" => {
            let curve = curve.ok_or_else(unsupported)?;
            if public {
                ec_from_point(curve, bytes)
            } else {
                ec_from_secret(curve, bytes)
            }
        }
        "ed25519" | "Ed25519" => {
            let key = array32(bytes)?;
            if public {
                ed25519_dalek::VerifyingKey::from_bytes(&key).map_err(|_| unsupported())?;
                Ok(Asymmetric::Ed25519 {
                    public: key,
                    seed: None,
                })
            } else {
                Ok(ed25519_from_seed(key))
            }
        }
        "x25519" | "X25519" => {
            let key = array32(bytes)?;
            Ok(if public {
                Asymmetric::X25519 {
                    public: key,
                    secret: None,
                }
            } else {
                x25519_from_secret(key)
            })
        }
        _ => Err(errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_INVALID_KEYTYPE",
            format!("Invalid key type {name}"),
        )),
    }
}

/// A private key of a raw form: the seed of Ed25519 or the secret of X25519.
pub(crate) fn raw_private(name: &str, bytes: &[u8]) -> JsResult<Asymmetric> {
    raw_key(name, None, bytes, false)
}

/// A key data for the use `want`: a private key used as a public key loses
/// its private part.
fn adjust_kind(mut data: KeyData, want: f64) -> KeyData {
    if want == KEY_PUBLIC && data.kind == KEY_PRIVATE {
        if let Material::Asymmetric(key) = &data.material {
            data.material = Material::Asymmetric(key.to_public());
        }
        data.kind = KEY_PUBLIC;
    }
    data
}

// The methods of KeyObjectHandle follow.

fn this_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<KeyHandle>> {
    wrapped::<KeyHandle>(scope, call.this)?.ok_or_else(|| errors::invalid_this("KeyObjectHandle"))
}

/// `new KeyObjectHandle()`.
pub(crate) fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(
        call.this,
        Rc::new(KeyHandle {
            data: RefCell::new(KeyData::default()),
        }),
    )?;
    Ok(call.this)
}

/// `init(type, data, format, encoding, passphrase, namedCurve)`.
pub(crate) fn init(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let kind = call.arg(scope, 0);
    let kind = scope.to_number(kind)?;
    let data = call.arg(scope, 1);
    let format = call.arg(scope, 2);
    if kind == KEY_SECRET {
        let material = if scope.as_number(format) == Some(FORMAT_JWK) {
            parse_jwk(scope, data, KEY_SECRET)?
        } else if let Some(other) = wrapped::<KeyHandle>(scope, data)? {
            other.data.borrow().material.clone()
        } else {
            let undefined = scope.undefined();
            Material::Secret(data_bytes(scope, data, undefined)?)
        };
        *handle.data.borrow_mut() = KeyData { kind, material };
        return Ok(scope.undefined());
    }
    let arguments = [
        data,
        format,
        call.arg(scope, 3),
        call.arg(scope, 4),
        call.arg(scope, 5),
    ];
    let key = key_from_arguments(scope, arguments, kind)?;
    if kind == KEY_PRIVATE && key.kind != KEY_PRIVATE {
        return Err(unsupported());
    }
    *handle.data.borrow_mut() = key;
    Ok(scope.undefined())
}

/// `getSymmetricKeySize()`.
pub(crate) fn symmetric_key_size(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let size = handle.data.borrow().secret_bytes().len();
    Ok(scope.number(size as f64))
}

/// `getKeyType()`.
pub(crate) fn key_type(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let kind = handle.data.borrow().kind;
    Ok(scope.number(kind))
}

/// `getAsymmetricKeyType()`.
pub(crate) fn asymmetric_key_type(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let name = handle.data.borrow().asymmetric().map(Asymmetric::type_name);
    match name {
        Some(name) => scope.string(name),
        None => Ok(scope.undefined()),
    }
}

/// `keyDetail(target)`: the details of `asymmetricKeyDetails`.
pub(crate) fn key_detail(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let target = call.arg(scope, 0);
    let target = if matches!(scope.kind(target), ValueKind::Object) {
        target
    } else {
        scope.new_object()?
    };
    let data = handle.data.borrow().clone();
    match data.asymmetric() {
        Some(Asymmetric::Rsa { public, pss, .. }) => {
            scope.set_number(
                target,
                "modulusLength",
                f64::from(public.n().as_ref().bit_width()),
            )?;
            let exponent = uint_bytes(public.e());
            let buffer = scope.new_array_buffer_from_vec(exponent)?;
            scope.set_named(target, "publicExponent", buffer)?;
            if let Some(pss) = pss
                && let Some(hash) = &pss.hash
            {
                scope.set_string(target, "hashAlgorithm", hash)?;
                scope.set_string(
                    target,
                    "mgf1HashAlgorithm",
                    pss.mgf1_hash.as_deref().unwrap_or(hash),
                )?;
                scope.set_number(
                    target,
                    "saltLength",
                    f64::from(pss.salt_length.unwrap_or(20)),
                )?;
            }
        }
        Some(Asymmetric::Ec { curve, .. }) => {
            scope.set_string(target, "namedCurve", curve.node_name())?;
        }
        Some(Asymmetric::Other(key)) => key.write_details(scope, target)?,
        _ => {}
    }
    Ok(target)
}

/// `export(format, type, cipher, passphrase)`.
pub(crate) fn export(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let data = handle.data.borrow().clone();
    if data.kind == KEY_SECRET {
        return codec::make_buffer(scope, data.secret_bytes().to_vec());
    }
    let format = call.arg(scope, 0);
    let format = scope.to_number(format)?;
    let encoding = call.arg(scope, 1);
    let encoding = scope.to_number(encoding)?;
    let cipher = call.arg(scope, 2);
    let cipher = if matches!(scope.kind(cipher), ValueKind::String) {
        Some(scope.to_rust_string(cipher)?)
    } else {
        None
    };
    let passphrase = call.arg(scope, 3);
    let passphrase = if matches!(
        scope.kind(passphrase),
        ValueKind::Undefined | ValueKind::Null
    ) {
        None
    } else {
        let undefined = scope.undefined();
        Some(data_bytes(scope, passphrase, undefined)?)
    };
    let bytes = export_asymmetric(
        &data,
        format,
        encoding,
        cipher.as_deref(),
        passphrase.as_deref(),
    )?;
    if format == FORMAT_PEM {
        scope.string(&String::from_utf8_lossy(&bytes))
    } else {
        codec::make_buffer(scope, bytes)
    }
}

/// `exportJwk(target, handleRsaPss)`.
pub(crate) fn export_jwk(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let target = call.arg(scope, 0);
    let target = if matches!(scope.kind(target), ValueKind::Object) {
        target
    } else {
        scope.new_object()?
    };
    let data = handle.data.borrow().clone();
    write_jwk(scope, &data, target)?;
    Ok(target)
}

/// `equals(other)`.
pub(crate) fn equals(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let other = call.arg(scope, 0);
    let equal = match wrapped::<KeyHandle>(scope, other)? {
        Some(other) => {
            let a = handle.data.borrow();
            let b = other.data.borrow();
            a.kind.total_cmp(&b.kind).is_eq() && fingerprint(&a) == fingerprint(&b)
        }
        None => false,
    };
    Ok(scope.boolean(equal))
}

/// Bytes that identify a key: the secret, or the encoded key.
fn fingerprint(data: &KeyData) -> Vec<u8> {
    match &data.material {
        Material::Secret(bytes) => bytes.clone(),
        Material::Asymmetric(key) => {
            if data.kind == KEY_PRIVATE {
                pkcs8_der(key).unwrap_or_default()
            } else {
                spki_der(key)
            }
        }
    }
}

/// `rawPublicKey()`.
pub(crate) fn raw_public_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let bytes = match handle.data.borrow().asymmetric() {
        Some(Asymmetric::Ed25519 { public, .. }) | Some(Asymmetric::X25519 { public, .. }) => {
            public.to_vec()
        }
        Some(Asymmetric::Ec { point, .. }) => point.clone(),
        Some(Asymmetric::Rsa { public, .. }) => rsa_public_der(public),
        Some(Asymmetric::Other(key)) => key.raw_public().ok_or_else(incompatible_raw)?,
        None => return Err(incompatible_raw()),
    };
    codec::make_buffer(scope, bytes)
}

/// `rawPrivateKey()`.
pub(crate) fn raw_private_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let bytes = match handle.data.borrow().asymmetric() {
        Some(Asymmetric::Ed25519 {
            seed: Some(seed), ..
        }) => seed.to_vec(),
        Some(Asymmetric::X25519 {
            secret: Some(secret),
            ..
        }) => secret.to_vec(),
        Some(Asymmetric::Ec {
            secret: Some(secret),
            ..
        }) => secret.clone(),
        Some(Asymmetric::Other(key)) => key.raw_private().ok_or_else(incompatible_raw)?,
        _ => return Err(incompatible_raw()),
    };
    codec::make_buffer(scope, bytes)
}

/// `rawSeed()`: the seed of an ML-DSA or ML-KEM key.
pub(crate) fn raw_seed(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let seed = match handle.data.borrow().asymmetric() {
        Some(Asymmetric::Other(key)) => key.raw_seed(),
        _ => None,
    };
    codec::make_buffer(scope, seed.ok_or_else(incompatible_raw)?)
}

/// The error of a raw export that the key type does not have.
fn incompatible_raw() -> Thrown {
    errors::node_error(
        ErrorKind::Error,
        "ERR_CRYPTO_INCOMPATIBLE_KEY_OPTIONS",
        "The selected key encoding is incompatible with the key type",
    )
}

/// `exportECPublicRaw(form)`.
pub(crate) fn export_ec_public_raw(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let form = call.arg(scope, 0);
    let form = num_traits::AsPrimitive::<u32>::as_(scope.as_number(form).unwrap_or(4.0));
    let (curve, point) = match handle.data.borrow().asymmetric() {
        Some(Asymmetric::Ec { curve, point, .. }) => (*curve, point.clone()),
        _ => return Err(unsupported()),
    };
    let bytes = ec_point_form(curve, &point, form)?;
    codec::make_buffer(scope, bytes)
}

/// `exportECPrivateRaw()`.
pub(crate) fn export_ec_private_raw(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    raw_private_key(scope, call)
}

/// `exportECPrivatePkcs8()`: the PKCS#8 DER of an EC private key.
pub(crate) fn export_ec_private_pkcs8(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let bytes = match handle.data.borrow().asymmetric() {
        Some(
            key @ Asymmetric::Ec {
                secret: Some(_), ..
            },
        ) => pkcs8_der(key),
        _ => None,
    };
    let bytes = bytes.ok_or_else(unsupported)?;
    codec::make_buffer(scope, bytes)
}

/// `checkEcKeyData()`: the key was validated when it was imported.
pub(crate) fn check_ec_key_data(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_key(scope, call)?;
    let valid = matches!(
        handle.data.borrow().asymmetric(),
        Some(Asymmetric::Ec { .. })
    );
    Ok(scope.boolean(valid))
}

/// The key data of a value that is a `KeyObjectHandle`.
pub(crate) fn handle_data(scope: &mut dyn Scope, value: Value) -> JsResult<Option<KeyData>> {
    Ok(wrapped::<KeyHandle>(scope, value)?.map(|handle| handle.data.borrow().clone()))
}

/// A new `KeyObjectHandle` object for `data`.
pub(crate) fn new_handle(scope: &mut dyn Scope, data: KeyData) -> JsResult<Value> {
    let Some(class) = scope.host_data_as::<HandleClass>(HANDLE_CLASS_KEY) else {
        return Err(errors::invalid_state(
            "the class KeyObjectHandle was not registered",
        ));
    };
    let Some(constructor) = scope.persistent_get(class.class) else {
        return Err(errors::invalid_state(
            "the class KeyObjectHandle was released",
        ));
    };
    let object = scope.construct(constructor, &[])?;
    let Some(handle) = wrapped::<KeyHandle>(scope, object)? else {
        return Err(errors::invalid_state("the KeyObjectHandle has no key"));
    };
    *handle.data.borrow_mut() = data;
    Ok(object)
}

/// Key of the host data that keeps the `KeyObjectHandle` class.
const HANDLE_CLASS_KEY: &str = "nurt.node.crypto.key_handle_class";

/// The `KeyObjectHandle` class of a runtime.
struct HandleClass {
    class: nurt_js::Persistent,
}

/// Remembers the `KeyObjectHandle` class, so native code can create handles.
pub(crate) fn remember_class(scope: &mut dyn Scope, class: Value) -> JsResult<()> {
    let class = scope.persist(class, 1)?;
    scope.store_host_data(HANDLE_CLASS_KEY, HandleClass { class });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pem_blocks_keep_their_headers() {
        let text = "x\n-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nAAEC\n-----END RSA PRIVATE KEY-----\n";
        let block = parse_pem(text).unwrap();
        assert_eq!(block.label, "RSA PRIVATE KEY");
        assert_eq!(block.headers.len(), 2);
        assert_eq!(block.bytes, vec![0, 1, 2]);
    }

    #[test]
    fn ed25519_keys_round_trip_through_pkcs8_and_spki() {
        let key = ed25519_from_seed([7; 32]);
        let private = pkcs8_der(&key).unwrap();
        let parsed = parse_pkcs8_der(&private).unwrap();
        assert_eq!(spki_der(&parsed), spki_der(&key));
        let public = parse_spki_der(&spki_der(&key)).unwrap();
        assert!(!public.is_private());
    }

    #[test]
    fn ec_keys_round_trip_through_sec1() {
        let key = ec_from_secret(Curve::P256, &[3; 32]).unwrap();
        let info = pkcs8_der(&key).unwrap();
        let parsed = parse_pkcs8_der(&info).unwrap();
        assert_eq!(spki_der(&parsed), spki_der(&key));
        let compressed = match &key {
            Asymmetric::Ec { point, .. } => ec_point_form(Curve::P256, point, 2).unwrap(),
            _ => unreachable!(),
        };
        assert_eq!(compressed.len(), 33);
    }

    #[test]
    fn pbes2_round_trips() {
        let key = ed25519_from_seed([9; 32]);
        let info = pkcs8_der(&key).unwrap();
        let encrypted = pbes2_encrypt(&info, "aes-256-cbc", b"top secret").unwrap();
        assert_eq!(pbes2_decrypt(&encrypted, b"top secret").unwrap(), info);
        assert!(pbes2_decrypt(&encrypted, b"wrong").is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
