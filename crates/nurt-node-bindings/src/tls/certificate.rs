// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/certificate.rs
// Responsibility:   The description of an X.509 certificate for getPeerCertificate().
// Dependencies:     x509-parser, sha1, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The description of a certificate.
//!
//! [`describe`] reads a DER certificate into the fields that
//! `tlsSocket.getPeerCertificate()` returns in Node: the subject and the issuer
//! as lists of attributes, the alternative names in the text format of OpenSSL,
//! the public key, the validity period, the serial number and the fingerprints.

use sha1::Sha1;
use sha2::{Digest as _, Sha256, Sha512};
use x509_parser::extensions::{GeneralName, ParsedExtension};
use x509_parser::public_key::PublicKey;
use x509_parser::x509::X509Name;

/// The public key of a certificate.
pub(crate) enum KeyInfo {
    /// An RSA key.
    Rsa {
        /// The modulus as upper-case hexadecimal.
        modulus: String,
        /// The exponent as `0x` followed by upper-case hexadecimal.
        exponent: String,
        /// The size of the modulus in bits.
        bits: u32,
        /// The DER encoding of the `RSAPublicKey`.
        der: Vec<u8>,
    },
    /// An elliptic-curve key.
    Ec {
        /// The size of the curve in bits.
        bits: u32,
        /// The name of the curve in ASN.1 (`prime256v1`).
        asn1_curve: &'static str,
        /// The NIST name of the curve (`P-256`).
        nist_curve: &'static str,
        /// The encoded point.
        point: Vec<u8>,
    },
    /// Another kind of key.
    Other,
}

/// The fields of a certificate.
pub(crate) struct CertInfo {
    pub(crate) subject: Vec<(String, String)>,
    pub(crate) issuer: Vec<(String, String)>,
    pub(crate) alt_names: Option<String>,
    pub(crate) ca: bool,
    pub(crate) key: KeyInfo,
    pub(crate) valid_from: String,
    pub(crate) valid_to: String,
    pub(crate) serial: String,
    pub(crate) fingerprint: String,
    pub(crate) fingerprint256: String,
    pub(crate) fingerprint512: String,
    pub(crate) ext_key_usage: Vec<String>,
    pub(crate) raw: Vec<u8>,
}

/// Formats the bytes as upper-case hexadecimal text.
fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Formats the bytes as a fingerprint of colon-separated upper-case hexadecimal pairs.
fn fingerprint(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Returns the short name of the attribute with the given object identifier.
fn attribute_name(oid: &str) -> String {
    match oid {
        "2.5.4.3" => "CN",
        "2.5.4.5" => "serialNumber",
        "2.5.4.6" => "C",
        "2.5.4.7" => "L",
        "2.5.4.8" => "ST",
        "2.5.4.9" => "street",
        "2.5.4.10" => "O",
        "2.5.4.11" => "OU",
        "0.9.2342.19200300.100.1.1" => "UID",
        "0.9.2342.19200300.100.1.25" => "DC",
        "1.2.840.113549.1.9.1" => "emailAddress",
        other => other,
    }
    .to_owned()
}

/// Returns the attributes of the name as pairs of short name and value.
fn attributes(name: &X509Name<'_>) -> Vec<(String, String)> {
    name.iter_attributes()
        .filter_map(|attribute| {
            let value = attribute.as_str().ok()?;
            Some((
                attribute_name(&attribute.attr_type().to_id_string()),
                value.to_owned(),
            ))
        })
        .collect()
}

/// An IP address in the text format of OpenSSL: dotted for IPv4, and eight
/// upper-case groups without compression for IPv6.
fn ip_text(bytes: &[u8]) -> String {
    match bytes {
        [a, b, c, d] => format!("{a}.{b}.{c}.{d}"),
        _ if bytes.len() == 16 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| format!("{:X}", u16::from_be_bytes(*pair)))
            .collect::<Vec<_>>()
            .join(":"),
        _ => hex_upper(bytes),
    }
}

/// A date in the format of OpenSSL: `Jan  1 00:00:00 2024 GMT`.
fn date_text(time: x509_parser::time::ASN1Time) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let date = time.to_datetime();
    let month = MONTHS
        .get(usize::from(date.month() as u8).saturating_sub(1))
        .copied()
        .unwrap_or("Jan");
    format!(
        "{month} {:>2} {:02}:{:02}:{:02} {} GMT",
        date.day(),
        date.hour(),
        date.minute(),
        date.second(),
        date.year()
    )
}

/// Returns the name and the curve parameters for the given curve identifier.
fn curve_of(oid: &str) -> Option<(&'static str, &'static str, u32)> {
    match oid {
        "1.2.840.10045.3.1.7" => Some(("prime256v1", "P-256", 256)),
        "1.3.132.0.34" => Some(("secp384r1", "P-384", 384)),
        "1.3.132.0.35" => Some(("secp521r1", "P-521", 521)),
        _ => None,
    }
}

/// Returns the information about the public key of the certificate.
fn key_info(certificate: &x509_parser::certificate::X509Certificate<'_>) -> KeyInfo {
    let info = certificate.public_key();
    match info.parsed() {
        Ok(PublicKey::RSA(rsa)) => {
            let modulus = rsa.modulus;
            let trimmed: &[u8] = match modulus.iter().position(|byte| *byte != 0) {
                Some(index) => modulus.get(index..).unwrap_or_default(),
                None => modulus,
            };
            let bits = u32::try_from(trimmed.len()).unwrap_or(0) * 8
                - trimmed.first().map_or(0, |byte| byte.leading_zeros());
            let exponent = rsa.exponent;
            let exponent_text = exponent
                .iter()
                .skip_while(|byte| **byte == 0)
                .map(|byte| format!("{byte:02X}"))
                .collect::<String>()
                .trim_start_matches('0')
                .to_owned();
            KeyInfo::Rsa {
                modulus: hex_upper(trimmed),
                exponent: format!("0x{exponent_text}"),
                bits,
                der: info.subject_public_key.data.to_vec(),
            }
        }
        Ok(PublicKey::EC(point)) => {
            let curve = info
                .algorithm
                .parameters
                .as_ref()
                .and_then(|parameters| parameters.as_oid().ok())
                .and_then(|oid| curve_of(&oid.to_id_string()));
            match curve {
                Some((asn1_curve, nist_curve, bits)) => KeyInfo::Ec {
                    bits,
                    asn1_curve,
                    nist_curve,
                    point: point.data().to_vec(),
                },
                None => KeyInfo::Other,
            }
        }
        _ => KeyInfo::Other,
    }
}

/// Returns the subject alternative names of the certificate as text when present.
fn alt_names(certificate: &x509_parser::certificate::X509Certificate<'_>) -> Option<String> {
    let extension = certificate.subject_alternative_name().ok().flatten()?;
    let names: Vec<String> = extension
        .value
        .general_names
        .iter()
        .filter_map(|name| match name {
            GeneralName::DNSName(text) => Some(format!("DNS:{text}")),
            GeneralName::RFC822Name(text) => Some(format!("email:{text}")),
            GeneralName::URI(text) => Some(format!("URI:{text}")),
            GeneralName::IPAddress(bytes) => Some(format!("IP Address:{}", ip_text(bytes))),
            _ => None,
        })
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// Returns the extended key usages of the certificate.
fn ext_key_usage(certificate: &x509_parser::certificate::X509Certificate<'_>) -> Vec<String> {
    let Some(extension) = certificate.extended_key_usage().ok().flatten() else {
        return Vec::new();
    };
    let usage = extension.value;
    let mut found = Vec::new();
    for (flag, oid) in [
        (usage.server_auth, "1.3.6.1.5.5.7.3.1"),
        (usage.client_auth, "1.3.6.1.5.5.7.3.2"),
        (usage.code_signing, "1.3.6.1.5.5.7.3.3"),
        (usage.email_protection, "1.3.6.1.5.5.7.3.4"),
        (usage.time_stamping, "1.3.6.1.5.5.7.3.8"),
        (usage.ocsp_signing, "1.3.6.1.5.5.7.3.9"),
    ] {
        if flag {
            found.push(oid.to_owned());
        }
    }
    found.extend(usage.other.iter().map(|oid| oid.to_id_string()));
    found
}

/// The entries of the Authority Information Access extension of a DER
/// certificate as pairs of the OpenSSL label (`OCSP - URI`, `CA Issuers - URI`)
/// and the address.
pub(crate) fn info_access(der: &[u8]) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let Ok((_, certificate)) = x509_parser::parse_x509_certificate(der) else {
        return entries;
    };
    for extension in certificate.extensions() {
        if let ParsedExtension::AuthorityInfoAccess(access) = extension.parsed_extension() {
            for description in &access.accessdescs {
                let method = match description.access_method.to_id_string().as_str() {
                    "1.3.6.1.5.5.7.48.1" => "OCSP".to_owned(),
                    "1.3.6.1.5.5.7.48.2" => "CA Issuers".to_owned(),
                    other => other.to_owned(),
                };
                if let GeneralName::URI(uri) = &description.access_location {
                    entries.push((format!("{method} - URI"), (*uri).to_owned()));
                }
            }
        }
    }
    entries
}

/// The description of a DER certificate, or `None` when it does not parse.
pub(crate) fn describe(der: &[u8]) -> Option<CertInfo> {
    let (_, certificate) = x509_parser::parse_x509_certificate(der).ok()?;
    let serial = certificate.raw_serial();
    let serial_text = {
        let trimmed: &[u8] = match serial.iter().position(|byte| *byte != 0) {
            Some(index) => serial.get(index..).unwrap_or_default(),
            None => serial
                .get(serial.len().saturating_sub(1)..)
                .unwrap_or_default(),
        };
        hex_upper(trimmed)
    };
    let ca = certificate
        .basic_constraints()
        .ok()
        .flatten()
        .is_some_and(|extension| extension.value.ca);
    Some(CertInfo {
        subject: attributes(certificate.subject()),
        issuer: attributes(certificate.issuer()),
        alt_names: alt_names(&certificate),
        ca,
        key: key_info(&certificate),
        valid_from: date_text(certificate.validity().not_before),
        valid_to: date_text(certificate.validity().not_after),
        serial: serial_text,
        fingerprint: fingerprint(&Sha1::digest(der)),
        fingerprint256: fingerprint(&Sha256::digest(der)),
        fingerprint512: fingerprint(&Sha512::digest(der)),
        ext_key_usage: ext_key_usage(&certificate),
        raw: der.to_vec(),
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
