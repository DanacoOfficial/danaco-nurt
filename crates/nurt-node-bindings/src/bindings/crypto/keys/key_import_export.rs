// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings::bindings::crypto::keys::key_import_export
// Responsibility:   Import and export of keys: PEM, DER and JWK parsing, key objects, key details and raw key export.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Builds the error of an unknown cipher.
pub(super) fn unknown_cipher() -> Thrown {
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

/// Reports whether the bytes are an encrypted private key.
pub(super) fn is_encrypted_info(bytes: &[u8]) -> bool {
    let check = || -> der::DerResult<bool> {
        let mut seq = Reader::new(bytes).sequence()?;
        let mut algorithm = seq.sequence()?;
        Ok(algorithm.oid()? == OID_PBES2)
    };
    check().unwrap_or(false)
}

// The JSON Web Keys follow.

/// Returns the field of the JSON Web Key.
pub(super) fn jwk_field(scope: &mut dyn Scope, jwk: Value, name: &str) -> JsResult<Option<Vec<u8>>> {
    let value = scope.get_named(jwk, name)?;
    if scope.kind(value) != ValueKind::String {
        return Ok(None);
    }
    let text = scope.to_rust_string(value)?;
    Ok(Some(codec::base64_decode(&text)))
}

/// Returns the text of the field of the JSON Web Key.
pub(super) fn jwk_text(scope: &mut dyn Scope, jwk: Value, name: &str) -> JsResult<Option<String>> {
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
pub(super) fn other_jwk(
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

/// Returns the DER of the algorithm of the PSS parameters.
pub(super) fn pss_algorithm(pss: &PssParams) -> Vec<u8> {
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

/// Returns the DER of the RSA public key.
pub(super) fn rsa_public_der(public: &rsa::PublicKey) -> Vec<u8> {
    der::sequence(&[
        &der::unsigned(&uint_bytes(public.n().as_ref())),
        &der::unsigned(&uint_bytes(public.e())),
    ])
}

/// Returns the DER of the RSA private key.
pub(super) fn rsa_private_der(key: &rsa::PrivateKey) -> Vec<u8> {
    let parts = rsa_components(key);
    let mut encoded = vec![der::small(0)];
    encoded.extend(parts.iter().map(|part| der::unsigned(part)));
    let refs: Vec<&[u8]> = encoded.iter().map(Vec::as_slice).collect();
    der::sequence(&refs)
}

/// Returns the SEC1 DER of the key of the curve.
pub(super) fn sec1_der(curve: Curve, secret: &[u8], point: &[u8], with_params: bool) -> Vec<u8> {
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
                        let encrypted = super::super::cipher::aes_cbc_encrypt(&derived, &iv, &plain);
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

/// Returns the name of the type of the arguments.
pub(super) fn arguments_type_name(scope: &mut dyn Scope, value: Value) -> JsResult<String> {
    if matches!(scope.kind(value), ValueKind::String) {
        scope.to_rust_string(value)
    } else {
        Ok(String::new())
    }
}

/// A key of a raw form: the public key, or the private key or seed.
pub(super) fn raw_key(name: &str, curve: Option<Curve>, bytes: &[u8], public: bool) -> JsResult<Asymmetric> {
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
pub(super) fn adjust_kind(mut data: KeyData, want: f64) -> KeyData {
    if want == KEY_PUBLIC && data.kind == KEY_PRIVATE {
        if let Material::Asymmetric(key) = &data.material {
            data.material = Material::Asymmetric(key.to_public());
        }
        data.kind = KEY_PUBLIC;
    }
    data
}

// The methods of KeyObjectHandle follow.

/// Returns the key object of the call.
pub(super) fn this_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<KeyHandle>> {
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
pub(super) fn fingerprint(data: &KeyData) -> Vec<u8> {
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
pub(super) fn incompatible_raw() -> Thrown {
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
pub(super) const HANDLE_CLASS_KEY: &str = "nurt.node.crypto.key_handle_class";

/// The `KeyObjectHandle` class of a runtime.
pub(super) struct HandleClass {
    pub(super) class: nurt_js::Persistent,
}

/// Remembers the `KeyObjectHandle` class, so native code can create handles.
pub(crate) fn remember_class(scope: &mut dyn Scope, class: Value) -> JsResult<()> {
    let class = scope.persist(class, 1)?;
    scope.store_host_data(HANDLE_CLASS_KEY, HandleClass { class });
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
