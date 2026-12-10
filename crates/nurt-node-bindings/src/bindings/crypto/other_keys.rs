// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/crypto/other_keys.rs
// Responsibility:   The key types Ed448, X448, DSA, DH, ML-DSA and ML-KEM of the crypto binding: their formats, signatures, key agreement, key encapsulation and generation.
// Dependencies:     nurt_js, num-bigint, ed448-goldilocks, dsa, aws-lc-rs, ml-kem, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Further asymmetric key types.
//!
//! [`OtherKey`] is the material of the key types that [`super::keys`] does
//! not hold itself:
//!
//! | Type | Crate | Private key in PKCS#8 |
//! |---|---|---|
//! | `ed448` | `ed448-goldilocks` | the 57-byte seed |
//! | `x448` | `ed448-goldilocks` (Montgomery ladder) | the 56-byte scalar |
//! | `dsa` | `dsa` (with own parameter generation of FIPS 186-4) | the integer `x` |
//! | `dh` | `num-bigint` | the integer `x` |
//! | `ml-dsa-44`, `ml-dsa-65`, `ml-dsa-87` | `aws-lc-rs` | the 32-byte seed `[0]` |
//! | `ml-kem-512`, `ml-kem-768`, `ml-kem-1024` | `ml-kem` | the 64-byte seed `[0]` |
//!
//! The private keys of ML-DSA and ML-KEM are written as the seed alone, as
//! OpenSSL 3.5 and Node write them; the seed form and the form with both the
//! seed and the expanded key are read. A signature of ML-DSA with the empty
//! context goes through the safe interface of `aws-lc-rs`; one with a context
//! string of up to 255 bytes goes through [`super::ml_dsa`].

use num_bigint::BigUint;
use nurt_js::{ErrorKind, JsResult, Scope, ScopeExt, Thrown, Value};

use super::der::{self, Reader};
use super::keys;
use crate::bindings::fs::codec;
use crate::errors;

/// The OID of Ed448.
pub(crate) const OID_ED448: &str = "1.3.101.113";
/// The OID of X448.
pub(crate) const OID_X448: &str = "1.3.101.111";
/// The OID of DSA.
pub(crate) const OID_DSA: &str = "1.2.840.10040.4.1";
/// The OID `dhKeyAgreement` of PKCS #3.
pub(crate) const OID_DH: &str = "1.2.840.113549.1.3.1";

/// The parameter sets of ML-DSA: the level and the OID.
const ML_DSA: [(u16, &str); 3] = [
    (44, "2.16.840.1.101.3.4.3.17"),
    (65, "2.16.840.1.101.3.4.3.18"),
    (87, "2.16.840.1.101.3.4.3.19"),
];
/// The parameter sets of ML-KEM: the level and the OID.
const ML_KEM: [(u16, &str); 3] = [
    (512, "2.16.840.1.101.3.4.4.1"),
    (768, "2.16.840.1.101.3.4.4.2"),
    (1024, "2.16.840.1.101.3.4.4.3"),
];

/// The length of the seed of an ML-DSA key.
const ML_DSA_SEED: usize = 32;
/// The length of the seed of an ML-KEM key.
const ML_KEM_SEED: usize = 64;

/// The material of a key of one of the further types.
#[derive(Clone)]
pub(crate) enum OtherKey {
    Ed448 {
        public: Vec<u8>,
        seed: Option<Vec<u8>>,
    },
    X448 {
        public: Vec<u8>,
        secret: Option<Vec<u8>>,
    },
    Dsa {
        p: BigUint,
        q: BigUint,
        g: BigUint,
        y: BigUint,
        x: Option<BigUint>,
    },
    Dh {
        p: BigUint,
        g: BigUint,
        y: BigUint,
        x: Option<BigUint>,
    },
    MlDsa {
        level: u16,
        public: Vec<u8>,
        seed: Option<Vec<u8>>,
    },
    MlKem {
        level: u16,
        public: Vec<u8>,
        seed: Option<Vec<u8>>,
    },
}

/// Builds the error of an unsupported operation.
fn unsupported() -> Thrown {
    keys::ossl_error(
        "ERR_OSSL_UNSUPPORTED",
        "error:1E08010C:DECODER routines::unsupported",
    )
}

/// Builds the error of a failed operation.
fn operation_failed() -> Thrown {
    keys::ossl_error(
        "ERR_OSSL_EVP_OPERATION_NOT_SUPPORTED_FOR_THIS_KEYTYPE",
        "error:03000096:digital envelope routines::operation not supported for this keytype",
    )
}

/// Builds the error of an invalid JSON Web Key of the kind.
fn invalid_jwk(kind: &str) -> Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_INVALID_JWK",
        format!("Invalid JWK {kind} key"),
    )
}

/// Returns the random bytes of the length.
fn random(length: usize) -> JsResult<Vec<u8>> {
    let mut out = vec![0_u8; length];
    getrandom::fill(&mut out).map_err(|_| {
        errors::node_error(
            ErrorKind::Error,
            "ERR_CRYPTO_OPERATION_FAILED",
            "random generator",
        )
    })?;
    Ok(out)
}

/// Returns a random number below the limit.
fn random_below(limit: &BigUint) -> BigUint {
    let length = num_traits::AsPrimitive::<usize>::as_(limit.bits()).div_ceil(8) + 8;
    let bytes = random(length).unwrap_or_else(|_| vec![7; length]);
    BigUint::from_bytes_be(&bytes) % limit
}

/// Returns the DER of the unsigned integer.
fn integer(value: &BigUint) -> Vec<u8> {
    der::unsigned(&value.to_bytes_be())
}

/// Returns the level of the ML-DSA algorithm with the name.
fn ml_dsa_level(name: &str) -> Option<u16> {
    match name.to_ascii_lowercase().as_str() {
        "ml-dsa-44" => Some(44),
        "ml-dsa-65" => Some(65),
        "ml-dsa-87" => Some(87),
        _ => None,
    }
}

/// Returns the level of the ML-KEM algorithm with the name.
fn ml_kem_level(name: &str) -> Option<u16> {
    match name.to_ascii_lowercase().as_str() {
        "ml-kem-512" => Some(512),
        "ml-kem-768" => Some(768),
        "ml-kem-1024" => Some(1024),
        _ => None,
    }
}

// The functions of Ed448 and X448 follow.

/// An Ed448 key from its 57-byte seed.
pub(crate) fn ed448_from_seed(seed: &[u8]) -> JsResult<OtherKey> {
    let key = ed448_goldilocks::SigningKey::try_from(seed).map_err(|_| unsupported())?;
    let public = key.verifying_key().to_bytes().to_vec();
    Ok(OtherKey::Ed448 {
        public,
        seed: Some(seed.to_vec()),
    })
}

/// Builds the Ed448 public key from the bytes.
fn ed448_public(bytes: &[u8]) -> JsResult<OtherKey> {
    let point: [u8; 57] = bytes.try_into().map_err(|_| unsupported())?;
    ed448_goldilocks::VerifyingKey::from_bytes(&point).map_err(|_| unsupported())?;
    Ok(OtherKey::Ed448 {
        public: bytes.to_vec(),
        seed: None,
    })
}

/// The X448 function of RFC 7748: the scalar `k` times the point `u`.
fn x448(k: &[u8], u: &[u8; 56]) -> [u8; 56] {
    let mut clamped: [u8; 56] = k.first_chunk::<56>().copied().unwrap_or([0; 56]);
    clamped[0] &= 252;
    clamped[55] |= 128;
    let mut wide = ed448_goldilocks::EdwardsScalarBytes::default();
    for (target, source) in wide.iter_mut().zip(clamped) {
        *target = source;
    }
    let scalar = ed448_goldilocks::EdwardsScalar::from_bytes_mod_order(&wide);
    // The ladder of the crate ends without the final swap, so it needs an even scalar; the
    // negated scalar gives the same u coordinate and is even when the scalar is odd.
    let negated = -scalar;
    let even = ed448_goldilocks::subtle::ConditionallySelectable::conditional_select(
        &scalar,
        &negated,
        ed448_goldilocks::elliptic_curve::ff::PrimeField::is_odd(&scalar),
    );
    (&ed448_goldilocks::MontgomeryPoint(*u) * &even).0
}

/// An X448 key from its 56-byte scalar.
pub(crate) fn x448_from_secret(secret: &[u8]) -> JsResult<OtherKey> {
    if secret.len() != 56 {
        return Err(unsupported());
    }
    let public = x448(secret, &ed448_goldilocks::MontgomeryPoint::GENERATOR.0).to_vec();
    Ok(OtherKey::X448 {
        public,
        secret: Some(secret.to_vec()),
    })
}

// The functions of ML-DSA follow.

/// Returns the ML-DSA signing algorithm of the level.
fn ml_dsa_signing(level: u16) -> &'static aws_lc_rs::signature::PqdsaSigningAlgorithm {
    use aws_lc_rs::signature::{ML_DSA_44_SIGNING, ML_DSA_65_SIGNING, ML_DSA_87_SIGNING};
    match level {
        44 => &ML_DSA_44_SIGNING,
        65 => &ML_DSA_65_SIGNING,
        _ => &ML_DSA_87_SIGNING,
    }
}

/// Returns the ML-DSA verifying algorithm of the level.
fn ml_dsa_verifying(level: u16) -> &'static aws_lc_rs::signature::PqdsaVerificationAlgorithm {
    use aws_lc_rs::signature::{ML_DSA_44, ML_DSA_65, ML_DSA_87};
    match level {
        44 => &ML_DSA_44,
        65 => &ML_DSA_65,
        _ => &ML_DSA_87,
    }
}

/// Builds the ML-DSA key pair of the level from the seed.
fn ml_dsa_pair(level: u16, seed: &[u8]) -> JsResult<aws_lc_rs::signature::PqdsaKeyPair> {
    aws_lc_rs::signature::PqdsaKeyPair::from_seed(ml_dsa_signing(level), seed)
        .map_err(|_| unsupported())
}

/// An ML-DSA key from its 32-byte seed.
pub(crate) fn ml_dsa_from_seed(level: u16, seed: &[u8]) -> JsResult<OtherKey> {
    use aws_lc_rs::signature::KeyPair;
    let pair = ml_dsa_pair(level, seed)?;
    let public = pair.public_key().as_ref().to_vec();
    Ok(OtherKey::MlDsa {
        level,
        public,
        seed: Some(seed.to_vec()),
    })
}

/// Returns the length of the ML-DSA public key of the level.
fn ml_dsa_public_length(level: u16) -> usize {
    match level {
        44 => 1312,
        65 => 1952,
        _ => 2592,
    }
}

// The functions of ML-KEM follow.

/// Runs `$body` with `$kem` naming the parameter set of `$level`.
macro_rules! on_kem {
    ($level:expr, $kem:ident => $body:block) => {
        match $level {
            512 => {
                type $kem = ml_kem::MlKem512;
                $body
            }
            768 => {
                type $kem = ml_kem::MlKem768;
                $body
            }
            _ => {
                type $kem = ml_kem::MlKem1024;
                $body
            }
        }
    };
}

/// An ML-KEM key from its 64-byte seed.
pub(crate) fn ml_kem_from_seed(level: u16, seed: &[u8]) -> JsResult<OtherKey> {
    use ml_kem::KeyExport;
    let array = ml_kem::Seed::try_from(seed).map_err(|_| unsupported())?;
    let public = on_kem!(level, K => {
        let key = ml_kem::DecapsulationKey::<K>::from_seed(array);
        key.encapsulation_key().to_bytes().to_vec()
    });
    Ok(OtherKey::MlKem {
        level,
        public,
        seed: Some(seed.to_vec()),
    })
}

/// Builds the ML-KEM public key of the level from the bytes.
fn ml_kem_public(level: u16, bytes: &[u8]) -> JsResult<OtherKey> {
    on_kem!(level, K => {
        let key = ml_kem::Key::<ml_kem::EncapsulationKey<K>>::try_from(bytes).map_err(|_| unsupported())?;
        ml_kem::EncapsulationKey::<K>::new(&key).map_err(|_| unsupported())?;
    });
    Ok(OtherKey::MlKem {
        level,
        public: bytes.to_vec(),
        seed: None,
    })
}

/// The seed of the private key structure of ML-DSA or ML-KEM: `[0] seed`, or
/// `SEQUENCE { seed, expandedKey }`.
fn lattice_seed(bytes: &[u8], length: usize) -> JsResult<Vec<u8>> {
    let mut reader = Reader::new(bytes);
    let (tag, content, _) = reader.any().map_err(|_| unsupported())?;
    let seed = match tag {
        0x80 => content.to_vec(),
        der::SEQUENCE => Reader::new(content)
            .expect_tag(der::OCTET_STRING)
            .map_err(|_| unsupported())?
            .to_vec(),
        _ => return Err(unsupported()),
    };
    if seed.len() != length || !reader.is_empty() {
        return Err(unsupported());
    }
    Ok(seed)
}

// The functions of DSA and DH follow.

/// Returns the components of the DSA parameters, if they are valid.
fn dsa_components(p: &BigUint, q: &BigUint, g: &BigUint) -> Option<dsa::Components> {
    dsa::Components::from_components_unchecked(
        dsa::BoxedUint::from_be_slice_vartime(&p.to_bytes_be()),
        dsa::BoxedUint::from_be_slice_vartime(&q.to_bytes_be()),
        dsa::BoxedUint::from_be_slice_vartime(&g.to_bytes_be()),
    )
    .ok()
}

/// Builds the DSA verifying key from the parameters.
fn dsa_verifying_key(
    p: &BigUint,
    q: &BigUint,
    g: &BigUint,
    y: &BigUint,
) -> Option<dsa::VerifyingKey> {
    let components = dsa_components(p, q, g)?;
    dsa::VerifyingKey::from_components(
        components,
        dsa::BoxedUint::from_be_slice_vartime(&y.to_bytes_be()),
    )
    .ok()
}

/// The parameters `(p, q, g)` of `Dss-Parms`.
fn parse_dsa_params(content: &[u8]) -> JsResult<(BigUint, BigUint, BigUint)> {
    let parse = || -> der::DerResult<(BigUint, BigUint, BigUint)> {
        let mut seq = Reader::new(content);
        let p = BigUint::from_bytes_be(seq.unsigned()?);
        let q = BigUint::from_bytes_be(seq.unsigned()?);
        let g = BigUint::from_bytes_be(seq.unsigned()?);
        Ok((p, q, g))
    };
    parse().map_err(|_| unsupported())
}

/// The parameters `(p, g)` of `DHParameter`.
fn parse_dh_params(content: &[u8]) -> JsResult<(BigUint, BigUint)> {
    let parse = || -> der::DerResult<(BigUint, BigUint)> {
        let mut seq = Reader::new(content);
        let p = BigUint::from_bytes_be(seq.unsigned()?);
        let g = BigUint::from_bytes_be(seq.unsigned()?);
        Ok((p, g))
    };
    parse().map_err(|_| unsupported())
}

/// Returns the only integer of the DER bytes.
fn single_integer(bytes: &[u8]) -> JsResult<BigUint> {
    let mut reader = Reader::new(bytes);
    let value = reader.unsigned().map_err(|_| unsupported())?;
    Ok(BigUint::from_bytes_be(value))
}

/// The bit length of the private value of a DH key over a prime of `bits`
/// bits, as OpenSSL chooses it for the MODP groups of RFC 3526.
fn dh_private_bits(bits: u64) -> u64 {
    match bits {
        0..=1536 => 200,
        1537..=2048 => 225,
        2049..=3072 => 275,
        3073..=4096 => 325,
        4097..=6144 => 375,
        _ => 400,
    }
}

impl OtherKey {
    /// The `asymmetricKeyType` of the key.
    pub(crate) fn type_name(&self) -> &'static str {
        match self {
            OtherKey::Ed448 { .. } => "ed448",
            OtherKey::X448 { .. } => "x448",
            OtherKey::Dsa { .. } => "dsa",
            OtherKey::Dh { .. } => "dh",
            OtherKey::MlDsa { level: 44, .. } => "ml-dsa-44",
            OtherKey::MlDsa { level: 65, .. } => "ml-dsa-65",
            OtherKey::MlDsa { .. } => "ml-dsa-87",
            OtherKey::MlKem { level: 512, .. } => "ml-kem-512",
            OtherKey::MlKem { level: 768, .. } => "ml-kem-768",
            OtherKey::MlKem { .. } => "ml-kem-1024",
        }
    }

    /// The name of the algorithm of a JWK of type `AKP`.
    fn jwk_algorithm(&self) -> &'static str {
        match self.type_name() {
            "ml-dsa-44" => "ML-DSA-44",
            "ml-dsa-65" => "ML-DSA-65",
            "ml-dsa-87" => "ML-DSA-87",
            "ml-kem-512" => "ML-KEM-512",
            "ml-kem-768" => "ML-KEM-768",
            _ => "ML-KEM-1024",
        }
    }

    /// `true` when the private part is present.
    pub(crate) fn is_private(&self) -> bool {
        match self {
            OtherKey::Ed448 { seed, .. }
            | OtherKey::MlDsa { seed, .. }
            | OtherKey::MlKem { seed, .. } => seed.is_some(),
            OtherKey::X448 { secret, .. } => secret.is_some(),
            OtherKey::Dsa { x, .. } | OtherKey::Dh { x, .. } => x.is_some(),
        }
    }

    /// The key without its private part.
    pub(crate) fn to_public(&self) -> OtherKey {
        let mut key = self.clone();
        match &mut key {
            OtherKey::Ed448 { seed, .. }
            | OtherKey::MlDsa { seed, .. }
            | OtherKey::MlKem { seed, .. } => *seed = None,
            OtherKey::X448 { secret, .. } => *secret = None,
            OtherKey::Dsa { x, .. } | OtherKey::Dh { x, .. } => *x = None,
        }
        key
    }

    /// The `AlgorithmIdentifier` of the key.
    pub(crate) fn algorithm_der(&self) -> Vec<u8> {
        match self {
            OtherKey::Ed448 { .. } => der::sequence(&[&der::oid(OID_ED448)]),
            OtherKey::X448 { .. } => der::sequence(&[&der::oid(OID_X448)]),
            OtherKey::Dsa { p, q, g, .. } => {
                let params = der::sequence(&[&integer(p), &integer(q), &integer(g)]);
                der::sequence(&[&der::oid(OID_DSA), &params])
            }
            OtherKey::Dh { p, g, .. } => {
                let params = der::sequence(&[&integer(p), &integer(g)]);
                der::sequence(&[&der::oid(OID_DH), &params])
            }
            OtherKey::MlDsa { level, .. } => {
                let oid = ML_DSA
                    .iter()
                    .find(|entry| entry.0 == *level)
                    .map_or(ML_DSA[0].1, |entry| entry.1);
                der::sequence(&[&der::oid(oid)])
            }
            OtherKey::MlKem { level, .. } => {
                let oid = ML_KEM
                    .iter()
                    .find(|entry| entry.0 == *level)
                    .map_or(ML_KEM[0].1, |entry| entry.1);
                der::sequence(&[&der::oid(oid)])
            }
        }
    }

    /// The content of the `subjectPublicKey` bit string.
    pub(crate) fn public_bits(&self) -> Vec<u8> {
        match self {
            OtherKey::Ed448 { public, .. }
            | OtherKey::X448 { public, .. }
            | OtherKey::MlDsa { public, .. }
            | OtherKey::MlKem { public, .. } => public.clone(),
            OtherKey::Dsa { y, .. } | OtherKey::Dh { y, .. } => integer(y),
        }
    }

    /// The content of the `privateKey` octet string of PKCS#8.
    pub(crate) fn private_octets(&self) -> Option<Vec<u8>> {
        match self {
            OtherKey::Ed448 {
                seed: Some(seed), ..
            } => Some(der::octet_string(seed)),
            OtherKey::X448 {
                secret: Some(secret),
                ..
            } => Some(der::octet_string(secret)),
            OtherKey::Dsa { x: Some(x), .. } | OtherKey::Dh { x: Some(x), .. } => Some(integer(x)),
            OtherKey::MlDsa {
                seed: Some(seed), ..
            }
            | OtherKey::MlKem {
                seed: Some(seed), ..
            } => Some(der::element(0x80, seed)),
            _ => None,
        }
    }

    /// The raw public key (`raw-public`).
    pub(crate) fn raw_public(&self) -> Option<Vec<u8>> {
        match self {
            OtherKey::Ed448 { public, .. }
            | OtherKey::X448 { public, .. }
            | OtherKey::MlDsa { public, .. }
            | OtherKey::MlKem { public, .. } => Some(public.clone()),
            _ => None,
        }
    }

    /// The raw private key (`raw-private`).
    pub(crate) fn raw_private(&self) -> Option<Vec<u8>> {
        match self {
            OtherKey::Ed448 { seed, .. } => seed.clone(),
            OtherKey::X448 { secret, .. } => secret.clone(),
            _ => None,
        }
    }

    /// The raw seed (`raw-seed`).
    pub(crate) fn raw_seed(&self) -> Option<Vec<u8>> {
        match self {
            OtherKey::MlDsa { seed, .. } | OtherKey::MlKem { seed, .. } => seed.clone(),
            _ => None,
        }
    }

    /// Writes the JWK members of the key; `false` for a type without a JWK.
    pub(crate) fn write_jwk(
        &self,
        scope: &mut dyn Scope,
        target: Value,
        private: bool,
    ) -> JsResult<bool> {
        let b64 = |bytes: &[u8]| codec::base64_encode(bytes, true);
        match self {
            OtherKey::Ed448 {
                public,
                seed: private_part,
            }
            | OtherKey::X448 {
                public,
                secret: private_part,
            } => {
                let crv = if matches!(self, OtherKey::Ed448 { .. }) {
                    "Ed448"
                } else {
                    "X448"
                };
                scope.set_string(target, "crv", crv)?;
                if private && let Some(part) = private_part {
                    scope.set_string(target, "d", &b64(part))?;
                }
                scope.set_string(target, "x", &b64(public))?;
                scope.set_string(target, "kty", "OKP")?;
                Ok(true)
            }
            OtherKey::MlDsa { public, seed, .. } | OtherKey::MlKem { public, seed, .. } => {
                if private && let Some(seed) = seed {
                    scope.set_string(target, "priv", &b64(seed))?;
                }
                scope.set_string(target, "kty", "AKP")?;
                scope.set_string(target, "alg", self.jwk_algorithm())?;
                scope.set_string(target, "pub", &b64(public))?;
                Ok(true)
            }
            OtherKey::Dsa { .. } | OtherKey::Dh { .. } => Ok(false),
        }
    }

    /// The members of `asymmetricKeyDetails`.
    pub(crate) fn write_details(&self, scope: &mut dyn Scope, target: Value) -> JsResult<()> {
        if let OtherKey::Dsa { p, q, .. } = self {
            scope.set_number(target, "modulusLength", p.bits() as f64)?;
            scope.set_number(target, "divisorLength", q.bits() as f64)?;
        }
        Ok(())
    }
}

/// The key of a PKCS#8 structure of one of the further types; `None` for
/// another algorithm.
pub(crate) fn from_pkcs8(
    oid: &str,
    params: Option<&(u8, Vec<u8>)>,
    key: &[u8],
) -> Option<JsResult<OtherKey>> {
    let parse = || -> JsResult<OtherKey> {
        match oid {
            OID_ED448 => {
                let seed = Reader::new(key)
                    .expect_tag(der::OCTET_STRING)
                    .map_err(|_| unsupported())?;
                ed448_from_seed(seed)
            }
            OID_X448 => {
                let secret = Reader::new(key)
                    .expect_tag(der::OCTET_STRING)
                    .map_err(|_| unsupported())?;
                x448_from_secret(secret)
            }
            OID_DSA => {
                let Some((der::SEQUENCE, content)) = params else {
                    return Err(unsupported());
                };
                let (p, q, g) = parse_dsa_params(content)?;
                let x = single_integer(key)?;
                let y = g.modpow(&x, &p);
                Ok(OtherKey::Dsa {
                    p,
                    q,
                    g,
                    y,
                    x: Some(x),
                })
            }
            OID_DH => {
                let Some((der::SEQUENCE, content)) = params else {
                    return Err(unsupported());
                };
                let (p, g) = parse_dh_params(content)?;
                let x = single_integer(key)?;
                let y = g.modpow(&x, &p);
                Ok(OtherKey::Dh {
                    p,
                    g,
                    y,
                    x: Some(x),
                })
            }
            _ => {
                if let Some((level, _)) = ML_DSA.iter().find(|entry| entry.1 == oid) {
                    return ml_dsa_from_seed(*level, &lattice_seed(key, ML_DSA_SEED)?);
                }
                if let Some((level, _)) = ML_KEM.iter().find(|entry| entry.1 == oid) {
                    return ml_kem_from_seed(*level, &lattice_seed(key, ML_KEM_SEED)?);
                }
                Err(unsupported())
            }
        }
    };
    let known = matches!(oid, OID_ED448 | OID_X448 | OID_DSA | OID_DH)
        || ML_DSA.iter().any(|entry| entry.1 == oid)
        || ML_KEM.iter().any(|entry| entry.1 == oid);
    known.then(parse)
}

/// The key of a `SubjectPublicKeyInfo` of one of the further types; `None`
/// for another algorithm.
pub(crate) fn from_spki(
    oid: &str,
    params: Option<&(u8, Vec<u8>)>,
    key: &[u8],
) -> Option<JsResult<OtherKey>> {
    let parse = || -> JsResult<OtherKey> {
        match oid {
            OID_ED448 => ed448_public(key),
            OID_X448 => {
                if key.len() != 56 {
                    return Err(unsupported());
                }
                Ok(OtherKey::X448 {
                    public: key.to_vec(),
                    secret: None,
                })
            }
            OID_DSA => {
                let Some((der::SEQUENCE, content)) = params else {
                    return Err(unsupported());
                };
                let (p, q, g) = parse_dsa_params(content)?;
                let y = single_integer(key)?;
                Ok(OtherKey::Dsa {
                    p,
                    q,
                    g,
                    y,
                    x: None,
                })
            }
            OID_DH => {
                let Some((der::SEQUENCE, content)) = params else {
                    return Err(unsupported());
                };
                let (p, g) = parse_dh_params(content)?;
                let y = single_integer(key)?;
                Ok(OtherKey::Dh { p, g, y, x: None })
            }
            _ => {
                if let Some((level, _)) = ML_DSA.iter().find(|entry| entry.1 == oid) {
                    if key.len() != ml_dsa_public_length(*level) {
                        return Err(unsupported());
                    }
                    return Ok(OtherKey::MlDsa {
                        level: *level,
                        public: key.to_vec(),
                        seed: None,
                    });
                }
                if let Some((level, _)) = ML_KEM.iter().find(|entry| entry.1 == oid) {
                    return ml_kem_public(*level, key);
                }
                Err(unsupported())
            }
        }
    };
    let known = matches!(oid, OID_ED448 | OID_X448 | OID_DSA | OID_DH)
        || ML_DSA.iter().any(|entry| entry.1 == oid)
        || ML_KEM.iter().any(|entry| entry.1 == oid);
    known.then(parse)
}

/// The key of a raw form (`raw-public`, `raw-private` or `raw-seed`) of the
/// type `name`; `None` for another type.
pub(crate) fn from_raw(name: &str, bytes: &[u8], format: f64) -> Option<JsResult<OtherKey>> {
    let public = format == keys::FORMAT_RAW_PUBLIC;
    let seed = format == keys::FORMAT_RAW_SEED;
    let lower = name.to_ascii_lowercase();
    let result = match lower.as_str() {
        "ed448" => Some(if public {
            ed448_public(bytes)
        } else if seed {
            Err(unsupported())
        } else {
            ed448_from_seed(bytes)
        }),
        "x448" => Some(if public {
            if bytes.len() == 56 {
                Ok(OtherKey::X448 {
                    public: bytes.to_vec(),
                    secret: None,
                })
            } else {
                Err(unsupported())
            }
        } else if seed {
            Err(unsupported())
        } else {
            x448_from_secret(bytes)
        }),
        _ => None,
    };
    if result.is_some() {
        return result;
    }
    if let Some(level) = ml_dsa_level(&lower) {
        return Some(if public {
            if bytes.len() == ml_dsa_public_length(level) {
                Ok(OtherKey::MlDsa {
                    level,
                    public: bytes.to_vec(),
                    seed: None,
                })
            } else {
                Err(unsupported())
            }
        } else if seed && bytes.len() == ML_DSA_SEED {
            ml_dsa_from_seed(level, bytes)
        } else {
            Err(unsupported())
        });
    }
    if let Some(level) = ml_kem_level(&lower) {
        return Some(if public {
            ml_kem_public(level, bytes)
        } else if seed && bytes.len() == ML_KEM_SEED {
            ml_kem_from_seed(level, bytes)
        } else {
            Err(unsupported())
        });
    }
    None
}

/// The key of a JWK of type `OKP` with the curve `Ed448` or `X448`, or of
/// type `AKP`; `None` for another JWK.
pub(crate) fn from_jwk(
    kty: &str,
    crv: Option<&str>,
    alg: Option<&str>,
    public: Option<Vec<u8>>,
    private: Option<Vec<u8>>,
) -> Option<JsResult<OtherKey>> {
    match (kty, crv) {
        ("OKP", Some("Ed448")) => Some((|| {
            let public = public.ok_or_else(|| invalid_jwk("OKP"))?;
            let key = match private {
                Some(seed) => ed448_from_seed(&seed).map_err(|_| invalid_jwk("OKP"))?,
                None => ed448_public(&public).map_err(|_| invalid_jwk("OKP"))?,
            };
            Ok(key)
        })()),
        ("OKP", Some("X448")) => Some((|| {
            let public = public.ok_or_else(|| invalid_jwk("OKP"))?;
            match private {
                Some(secret) => x448_from_secret(&secret).map_err(|_| invalid_jwk("OKP")),
                None if public.len() == 56 => Ok(OtherKey::X448 {
                    public,
                    secret: None,
                }),
                None => Err(invalid_jwk("OKP")),
            }
        })()),
        ("AKP", _) => Some((|| {
            let alg = alg.unwrap_or_default().to_ascii_lowercase();
            let public = public.ok_or_else(|| invalid_jwk("AKP"))?;
            let key = if let Some(level) = ml_dsa_level(&alg) {
                match &private {
                    Some(seed) => ml_dsa_from_seed(level, seed).map_err(|_| invalid_jwk("AKP"))?,
                    None if public.len() == ml_dsa_public_length(level) => OtherKey::MlDsa {
                        level,
                        public: public.clone(),
                        seed: None,
                    },
                    None => return Err(invalid_jwk("AKP")),
                }
            } else if let Some(level) = ml_kem_level(&alg) {
                match &private {
                    Some(seed) => ml_kem_from_seed(level, seed).map_err(|_| invalid_jwk("AKP"))?,
                    None => ml_kem_public(level, &public).map_err(|_| invalid_jwk("AKP"))?,
                }
            } else {
                return Err(errors::node_error(
                    ErrorKind::Error,
                    "ERR_CRYPTO_JWK_UNSUPPORTED_KEY_TYPE",
                    "Unsupported JWK Key Type.",
                ));
            };
            if key.raw_public().as_deref() != Some(public.as_slice()) {
                return Err(invalid_jwk("AKP"));
            }
            Ok(key)
        })()),
        _ => None,
    }
}

// The signatures follow.

/// Signs `data` with `key`: Ed448 and ML-DSA sign the message itself with an
/// optional context, DSA signs the digest `digest` (SHA-256 when absent).
pub(crate) fn sign(
    key: &OtherKey,
    digest: Option<&str>,
    data: &[u8],
    p1363: bool,
    context: Option<&[u8]>,
) -> JsResult<Vec<u8>> {
    match key {
        OtherKey::Ed448 {
            seed: Some(seed), ..
        } => {
            if digest.is_some() {
                return Err(invalid_digest());
            }
            let signer = ed448_goldilocks::SigningKey::try_from(seed.as_slice())
                .map_err(|_| operation_failed())?;
            let signature = match context {
                Some(context) if !context.is_empty() => signer
                    .sign_ctx(context, data)
                    .map_err(|_| operation_failed())?,
                _ => signer.sign_raw(data),
            };
            Ok(signature.to_bytes().to_vec())
        }
        OtherKey::MlDsa {
            level,
            seed: Some(seed),
            ..
        } => {
            if digest.is_some() {
                return Err(invalid_digest());
            }
            let length = ml_dsa_signing(*level).signature_len();
            if let Some(context) = context.filter(|context| !context.is_empty()) {
                return super::ml_dsa::sign(*level, seed, context, data, length)
                    .ok_or_else(operation_failed);
            }
            let pair = ml_dsa_pair(*level, seed)?;
            let mut signature = vec![0_u8; length];
            let length = pair
                .sign(data, &mut signature)
                .map_err(|_| operation_failed())?;
            signature.truncate(length);
            Ok(signature)
        }
        OtherKey::Dsa {
            p,
            q,
            g,
            y,
            x: Some(x),
        } => {
            use dsa::signature::hazmat::PrehashSigner;
            let name = digest
                .and_then(super::sign::canonical_digest)
                .unwrap_or("sha256");
            let hashed = super::sign::hash(name, data);
            let verifying = dsa_verifying_key(p, q, g, y).ok_or_else(operation_failed)?;
            let signer = dsa::SigningKey::from_components(
                verifying,
                dsa::BoxedUint::from_be_slice_vartime(&x.to_bytes_be()),
            )
            .map_err(|_| operation_failed())?;
            let signature = signer
                .sign_prehash(&hashed)
                .map_err(|_| operation_failed())?;
            let r = signature.r().to_be_bytes();
            let s = signature.s().to_be_bytes();
            if p1363 {
                let length = num_traits::AsPrimitive::<usize>::as_(q.bits()).div_ceil(8);
                let mut out = keys::left_pad(&r, length);
                out.extend(keys::left_pad(&s, length));
                Ok(out)
            } else {
                Ok(der::sequence(&[
                    &der::unsigned(der::strip_zeros(&r)),
                    &der::unsigned(der::strip_zeros(&s)),
                ]))
            }
        }
        _ => Err(operation_failed()),
    }
}

/// Verifies `signature` of `data` with `key`.
pub(crate) fn verify(
    key: &OtherKey,
    digest: Option<&str>,
    data: &[u8],
    signature: &[u8],
    p1363: bool,
    context: Option<&[u8]>,
) -> JsResult<bool> {
    match key {
        OtherKey::Ed448 { public, .. } => {
            if digest.is_some() {
                return Err(invalid_digest());
            }
            let Ok(point) = <[u8; 57]>::try_from(public.as_slice()) else {
                return Ok(false);
            };
            let Ok(verifier) = ed448_goldilocks::VerifyingKey::from_bytes(&point) else {
                return Ok(false);
            };
            let Ok(parsed) = ed448_goldilocks::Signature::from_slice(signature) else {
                return Ok(false);
            };
            Ok(match context {
                Some(context) if !context.is_empty() => {
                    verifier.verify_ctx(&parsed, context, data).is_ok()
                }
                _ => verifier.verify_raw(&parsed, data).is_ok(),
            })
        }
        OtherKey::MlDsa { level, public, .. } => {
            if digest.is_some() {
                return Err(invalid_digest());
            }
            if let Some(context) = context.filter(|context| !context.is_empty()) {
                return Ok(super::ml_dsa::verify(
                    *level, public, context, data, signature,
                ));
            }
            let verifier =
                aws_lc_rs::signature::UnparsedPublicKey::new(ml_dsa_verifying(*level), public);
            Ok(verifier.verify(data, signature).is_ok())
        }
        OtherKey::Dsa { p, q, g, y, .. } => {
            use dsa::signature::hazmat::PrehashVerifier;
            let name = digest
                .and_then(super::sign::canonical_digest)
                .unwrap_or("sha256");
            let hashed = super::sign::hash(name, data);
            let Some(verifying) = dsa_verifying_key(p, q, g, y) else {
                return Ok(false);
            };
            let parts = if p1363 {
                let length = num_traits::AsPrimitive::<usize>::as_(q.bits()).div_ceil(8);
                if signature.len() != 2 * length {
                    return Ok(false);
                }
                signature
                    .split_at_checked(length)
                    .map(|(first, second)| (first.to_vec(), second.to_vec()))
            } else {
                let parse = || -> der::DerResult<(Vec<u8>, Vec<u8>)> {
                    let mut outer = Reader::new(signature);
                    let mut seq = outer.sequence()?;
                    let r = seq.unsigned()?.to_vec();
                    let s = seq.unsigned()?.to_vec();
                    if !seq.is_empty() || !outer.is_empty() {
                        return Err(der::DerError);
                    }
                    Ok((r, s))
                };
                parse().ok()
            };
            let Some((r, s)) = parts else {
                return Ok(false);
            };
            let Some(parsed) = dsa::Signature::from_components(
                dsa::BoxedUint::from_be_slice_vartime(&r),
                dsa::BoxedUint::from_be_slice_vartime(&s),
            ) else {
                return Ok(false);
            };
            Ok(verifying.verify_prehash(&hashed, &parsed).is_ok())
        }
        _ => Err(operation_failed()),
    }
}

/// Builds the error of an invalid digest.
fn invalid_digest() -> Thrown {
    keys::ossl_error(
        "ERR_OSSL_INVALID_DIGEST",
        "error:1C80007A:Provider routines::invalid digest",
    )
}

// The key agreement and the key encapsulation follow.

/// The shared secret of X448 or DH keys; `None` for other types.
pub(crate) fn shared_secret(private: &OtherKey, public: &OtherKey) -> Option<JsResult<Vec<u8>>> {
    match (private, public) {
        (
            OtherKey::X448 {
                secret: Some(secret),
                ..
            },
            OtherKey::X448 { public, .. },
        ) => Some((|| {
            let point: [u8; 56] = public
                .as_slice()
                .try_into()
                .map_err(|_| operation_failed())?;
            let shared = x448(secret, &point);
            if shared.iter().all(|byte| *byte == 0) {
                return Err(keys::ossl_error(
                    "ERR_OSSL_FAILED_DURING_DERIVATION",
                    "error:1C8000E3:Provider routines::failed during derivation",
                ));
            }
            Ok(shared.to_vec())
        })()),
        (
            OtherKey::Dh {
                p, g, x: Some(x), ..
            },
            OtherKey::Dh {
                p: other_p,
                g: other_g,
                y,
                ..
            },
        ) => Some((|| {
            if p != other_p || g != other_g {
                return Err(keys::ossl_error(
                    "ERR_OSSL_EVP_DIFFERENT_PARAMETERS",
                    "error:03000099:digital envelope routines::different parameters",
                ));
            }
            let one = BigUint::from(1_u32);
            if *y <= one || *y >= p - &one {
                return Err(keys::ossl_error(
                    "ERR_OSSL_DH_INVALID_PUBLIC_KEY",
                    "error:028000CA:Diffie-Hellman routines::invalid public key",
                ));
            }
            let shared = y.modpow(x, p);
            Ok(keys::left_pad(
                &shared.to_bytes_be(),
                num_traits::AsPrimitive::<usize>::as_(p.bits()).div_ceil(8),
            ))
        })()),
        _ => None,
    }
}

/// Encapsulates a fresh shared key with an ML-KEM public key: the shared
/// key and the ciphertext.
pub(crate) fn encapsulate(key: &OtherKey) -> JsResult<(Vec<u8>, Vec<u8>)> {
    let OtherKey::MlKem { level, public, .. } = key else {
        return Err(operation_failed());
    };
    let message = random(32)?;
    on_kem!(*level, K => {
        let bytes = ml_kem::Key::<ml_kem::EncapsulationKey<K>>::try_from(public.as_slice()).map_err(|_| operation_failed())?;
        let encapsulation = ml_kem::EncapsulationKey::<K>::new(&bytes).map_err(|_| operation_failed())?;
        let message = ml_kem::B32::try_from(message.as_slice()).map_err(|_| operation_failed())?;
        let (ciphertext, shared) = encapsulation.encapsulate_deterministic(&message);
        Ok((shared.to_vec(), ciphertext.to_vec()))
    })
}

/// Decapsulates `ciphertext` with an ML-KEM private key: the shared key.
pub(crate) fn decapsulate(key: &OtherKey, ciphertext: &[u8]) -> JsResult<Vec<u8>> {
    use ml_kem::Decapsulate;
    let OtherKey::MlKem {
        level,
        seed: Some(seed),
        ..
    } = key
    else {
        return Err(operation_failed());
    };
    let seed = ml_kem::Seed::try_from(seed.as_slice()).map_err(|_| operation_failed())?;
    on_kem!(*level, K => {
        let decapsulation = ml_kem::DecapsulationKey::<K>::from_seed(seed);
        let ciphertext = ml_kem::Ciphertext::<K>::try_from(ciphertext)
            .map_err(|_| errors::node_error(ErrorKind::Error, "ERR_CRYPTO_OPERATION_FAILED", "Decapsulation failed"))?;
        Ok(decapsulation.decapsulate(&ciphertext).to_vec())
    })
}

// The key generation follows.

/// `true` for the name of a type that [`generate_named`] generates.
pub(crate) fn is_named(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "ed448"
        || lower == "x448"
        || ml_dsa_level(&lower).is_some()
        || ml_kem_level(&lower).is_some()
}

/// A fresh key of the named type; `None` for a name of another type.
pub(crate) fn generate_named(name: &str) -> Option<JsResult<OtherKey>> {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "ed448" => return Some(random(57).and_then(|seed| ed448_from_seed(&seed))),
        "x448" => return Some(random(56).and_then(|secret| x448_from_secret(&secret))),
        _ => {}
    }
    if let Some(level) = ml_dsa_level(&lower) {
        return Some(random(ML_DSA_SEED).and_then(|seed| ml_dsa_from_seed(level, &seed)));
    }
    if let Some(level) = ml_kem_level(&lower) {
        return Some(random(ML_KEM_SEED).and_then(|seed| ml_kem_from_seed(level, &seed)));
    }
    None
}

/// A random odd number of exactly `bits` bits.
fn random_bits(bits: u64) -> JsResult<BigUint> {
    let bytes = random(num_traits::AsPrimitive::<usize>::as_(bits).div_ceil(8))?;
    let mut value = BigUint::from_bytes_be(&bytes);
    let excess = (bytes.len() as u64) * 8 - bits;
    value >>= excess;
    value.set_bit(bits - 1, true);
    value.set_bit(0, true);
    Ok(value)
}

/// A DSA key with fresh parameters: `l` bits of `p` and `n` bits of `q`, by
/// the probable primes of FIPS 186-4, appendix A.1.
pub(crate) fn generate_dsa(l: u64, n: u64) -> JsResult<OtherKey> {
    if n >= l || n < 160 || l < 512 {
        return Err(keys::ossl_error(
            "ERR_OSSL_DSA_BAD_FFC_PARAMETERS",
            "error:0A000077:dsa routines::bad ffc parameters",
        ));
    }
    let q = loop {
        let candidate = random_bits(n)?;
        if super::jobs::is_probable_prime(&candidate, 40) {
            break candidate;
        }
    };
    let two_q = &q * 2_u32;
    let one = BigUint::from(1_u32);
    let p = loop {
        let x = random_bits(l)?;
        let remainder = &x % &two_q;
        let candidate = &x - &remainder + &one;
        if candidate.bits() == l && super::jobs::is_probable_prime(&candidate, 40) {
            break candidate;
        }
    };
    let exponent = (&p - &one) / &q;
    let mut h = BigUint::from(2_u32);
    let g = loop {
        let g = h.modpow(&exponent, &p);
        if g > one {
            break g;
        }
        h += 1_u32;
    };
    let x = random_below(&(&q - &one)) + &one;
    let y = g.modpow(&x, &p);
    Ok(OtherKey::Dsa {
        p,
        q,
        g,
        y,
        x: Some(x),
    })
}

/// A DH key in the group of the prime `p` and the generator `g`.
pub(crate) fn generate_dh(p: BigUint, g: BigUint, named: bool) -> JsResult<OtherKey> {
    let two = BigUint::from(2_u32);
    if p.bits() < 512 || g < two || g >= p {
        return Err(keys::ossl_error(
            "ERR_OSSL_DH_MODULUS_TOO_SMALL",
            "error:0280006F:Diffie-Hellman routines::modulus too small",
        ));
    }
    let x = if named {
        let bits = dh_private_bits(p.bits());
        let mut x = random_bits(bits)?;
        x.set_bit(0, false);
        x.set_bit(bits - 1, true);
        x
    } else {
        random_below(&(&p - &two)) + BigUint::from(1_u32)
    };
    let y = g.modpow(&x, &p);
    Ok(OtherKey::Dh {
        p,
        g,
        y,
        x: Some(x),
    })
}

/// The DH group named `name` of `crypto.getDiffieHellman`.
pub(crate) fn dh_group(name: &str) -> Option<(BigUint, BigUint)> {
    let (_, hex) = super::dh_groups::GROUPS
        .iter()
        .find(|entry| entry.0 == name)?;
    let prime = BigUint::parse_bytes(hex.as_bytes(), 16)?;
    Some((prime, BigUint::from(2_u32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: x448 matches rfc 7748.
    #[test]
    fn x448_matches_rfc_7748() {
        let scalar = keys::hex_decode("9a8f4925d1519f5775cf46b04b5800d4ee9ee8bae8bc5565d498c28dd9c9baf574a9419744897391006382a6f127ab1d9ac2d8c0a598726b").unwrap_or_default();
        let public = x448_from_secret(&scalar)
            .map(|key| key.public_bits())
            .unwrap_or_default();
        assert_eq!(
            keys::hex_encode(&public).to_ascii_lowercase(),
            "9b08f7cc31b7e3e67d22d5aea121074a273bd2b83de09c63faa73d2c22c5d9bbc836647241d953d40c5b12da88120d53177f80e532c41fa0"
        );
    }

    /// Covers the case: ed448 signs the rfc 8032 blank message.
    #[test]
    fn ed448_signs_the_rfc_8032_blank_message() {
        let seed = keys::hex_decode("6c82a562cb808d10d632be89c8513ebf6c929f34ddfa8c9f63c9960ef6e348a3528c8a3fcc2f044e39a3fc5b94492f8f032e7549a20098f95b").unwrap_or_default();
        let key = ed448_from_seed(&seed).unwrap_or_else(|_| OtherKey::Ed448 {
            public: Vec::new(),
            seed: None,
        });
        let signature = sign(&key, None, b"", false, None).unwrap_or_default();
        assert_eq!(
            keys::hex_encode(&signature).to_ascii_lowercase(),
            concat!(
                "533a37f6bbe457251f023c0d88f976ae2dfb504a843e34d2074fd823d41a591f2b233f034f628281f2fd7a22ddd47d78",
                "28c59bd0a21bfd3980ff0d2028d4b18a9df63e006c5d1c2d345b925d8dc00b4104852db99ac5c7cdda8530a113a0f4db",
                "b61149f05a7363268c71d95808ff2e652600"
            )
        );
        assert_eq!(
            verify(&key.to_public(), None, b"", &signature, false, None).ok(),
            Some(true)
        );
    }

    /// Covers the case: dh agrees in a named group.
    #[test]
    fn dh_agrees_in_a_named_group() {
        let (p, g) = dh_group("modp14").unwrap_or_default();
        let a = generate_dh(p.clone(), g.clone(), true);
        let b = generate_dh(p, g, true);
        let (Ok(a), Ok(b)) = (a, b) else {
            panic!("generation failed")
        };
        let one = shared_secret(&a, &b.to_public()).and_then(Result::ok);
        let two = shared_secret(&b, &a.to_public()).and_then(Result::ok);
        assert!(one.is_some());
        assert_eq!(one, two);
    }

    /// Covers the case: ml kem round trips.
    #[test]
    fn ml_kem_round_trips() {
        let key = generate_named("ml-kem-768").and_then(Result::ok);
        let Some(key) = key else {
            panic!("generation failed")
        };
        let (shared, ciphertext) = encapsulate(&key.to_public()).unwrap_or_default();
        assert_eq!(decapsulate(&key, &ciphertext).ok(), Some(shared));
    }

    /// Covers the case: ml dsa signs and verifies.
    #[test]
    fn ml_dsa_signs_and_verifies() {
        let Some(Ok(key)) = generate_named("ml-dsa-44") else {
            panic!("generation failed")
        };
        let signature = sign(&key, None, b"message", false, None).unwrap_or_default();
        assert_eq!(
            verify(&key.to_public(), None, b"message", &signature, false, None).ok(),
            Some(true)
        );
        assert_eq!(
            verify(&key.to_public(), None, b"other", &signature, false, None).ok(),
            Some(false)
        );
    }

    /// Covers the case: ml dsa signs and verifies with a context.
    #[test]
    fn ml_dsa_signs_and_verifies_with_a_context() {
        let Some(Ok(key)) = generate_named("ml-dsa-65") else {
            panic!("generation failed")
        };
        let signature = sign(&key, None, b"message", false, Some(b"context")).unwrap_or_default();
        let public = key.to_public();
        assert_eq!(
            verify(
                &public,
                None,
                b"message",
                &signature,
                false,
                Some(b"context")
            )
            .ok(),
            Some(true)
        );
        assert_eq!(
            verify(&public, None, b"message", &signature, false, Some(b"other")).ok(),
            Some(false)
        );
        assert_eq!(
            verify(&public, None, b"message", &signature, false, None).ok(),
            Some(false)
        );
        let plain = sign(&key, None, b"message", false, Some(b"")).unwrap_or_default();
        assert_eq!(
            verify(&public, None, b"message", &plain, false, None).ok(),
            Some(true)
        );
        assert!(sign(&key, None, b"message", false, Some(&[0_u8; 256])).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
