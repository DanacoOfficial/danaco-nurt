// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/x509.rs
// Responsibility:   The X509Certificate class of the crypto binding: parsing of PEM and DER certificates, their fields, host, IP and e-mail checks and the verification of signatures.
// Dependencies:     nurt_js, x509-parser, crate::tls::certificate, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `X509Certificate`.
//!
//! The native class `NativeX509Certificate` takes a PEM or DER certificate.
//! The fields come from [`crate::tls::certificate::describe`] (the same
//! description that `getPeerCertificate` uses) and from the DER structure of
//! the certificate; the signature of a certificate is verified with the
//! signatures of [`super::sign`].

use std::rc::Rc;

use nurt_js::{CallInfo, ClassSpec, ErrorKind, JsResult, MemberSpec, Persistent, Scope, ScopeExt, Value, native_fn};
use x509_parser::extensions::GeneralName;

use super::der::{self, Reader};
use super::keys::{self, Asymmetric, KEY_PUBLIC, KeyData, Material};
use super::sign::{self, SignOptions};
use super::{data_bytes, wrapped};
use crate::bindings::fs::codec;
use crate::errors;
use crate::tls::certificate::{CertInfo, describe, info_access as info_access_entries};

/// The state of a certificate object.
pub(crate) struct Certificate {
    der: Vec<u8>,
    info: CertInfo,
}

/// Builds the error of an invalid certificate.
fn invalid_certificate() -> nurt_js::Thrown {
    keys::ossl_error("ERR_OSSL_PEM_NO_START_LINE", "error:0480006C:PEM routines::no start line")
}

/// The DER bytes of a PEM or DER certificate.
fn certificate_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.first() == Some(&der::SEQUENCE) {
        return Some(bytes.to_vec());
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let block = keys::parse_pem(text)?;
    (block.label == "CERTIFICATE" || block.label == "TRUSTED CERTIFICATE" || block.label == "X509 CERTIFICATE")
        .then_some(block.bytes)
}

/// The parts of a certificate: the TBS certificate, the OID of the signature
/// algorithm with its parameters, the signature and the public key.
struct Parts<'a> {
    tbs: &'a [u8],
    algorithm: String,
    parameters: Option<&'a [u8]>,
    signature: &'a [u8],
    spki: &'a [u8],
    version: u64,
}

/// Splits the bytes of the certificate into its parts.
fn parts(bytes: &[u8]) -> Option<Parts<'_>> {
    let parse = || -> der::DerResult<Parts<'_>> {
        let mut certificate = Reader::new(bytes).sequence()?;
        let (_, tbs_content, tbs) = certificate.any()?;
        let mut algorithm = certificate.sequence()?;
        let oid = algorithm.oid()?;
        let parameters = if algorithm.is_empty() { None } else { Some(algorithm.any()?.2) };
        let signature = certificate.bit_string()?;
        let mut fields = Reader::new(tbs_content);
        let version = match fields.context(0)? {
            Some(content) => Reader::new(content).small()?,
            None => 0,
        };
        for _ in 0..5 {
            fields.any()?;
        }
        let (_, _, spki) = fields.any()?;
        Ok(Parts { tbs, algorithm: oid, parameters, signature, spki, version })
    };
    parse().ok()
}

/// The OpenSSL name of a signature algorithm and the digest it uses.
fn signature_algorithm(oid: &str) -> (&'static str, Option<&'static str>) {
    match oid {
        "1.2.840.113549.1.1.4" => ("md5WithRSAEncryption", Some("md5")),
        "1.2.840.113549.1.1.5" => ("sha1WithRSAEncryption", Some("sha1")),
        "1.2.840.113549.1.1.14" => ("sha224WithRSAEncryption", Some("sha224")),
        "1.2.840.113549.1.1.11" => ("sha256WithRSAEncryption", Some("sha256")),
        "1.2.840.113549.1.1.12" => ("sha384WithRSAEncryption", Some("sha384")),
        "1.2.840.113549.1.1.13" => ("sha512WithRSAEncryption", Some("sha512")),
        "1.2.840.113549.1.1.10" => ("RSASSA-PSS", None),
        "1.2.840.10045.4.1" => ("ecdsa-with-SHA1", Some("sha1")),
        "1.2.840.10045.4.3.1" => ("ecdsa-with-SHA224", Some("sha224")),
        "1.2.840.10045.4.3.2" => ("ecdsa-with-SHA256", Some("sha256")),
        "1.2.840.10045.4.3.3" => ("ecdsa-with-SHA384", Some("sha384")),
        "1.2.840.10045.4.3.4" => ("ecdsa-with-SHA512", Some("sha512")),
        "1.3.101.112" => ("ED25519", None),
        _ => ("UNDEF", None),
    }
}

/// Verifies the signature of the certificate `bytes` with `key`.
fn verify_with(bytes: &[u8], key: &Asymmetric) -> bool {
    let Some(parts) = parts(bytes) else { return false };
    let (_, digest) = signature_algorithm(&parts.algorithm);
    let result = match parts.algorithm.as_str() {
        "1.3.101.112" => sign::verify(key, None, parts.tbs, parts.signature, &SignOptions::default()),
        "1.2.840.113549.1.1.10" => {
            let (hash, salt) = pss_parameters(parts.parameters);
            let options = SignOptions { padding: Some(sign::PADDING_PSS), salt_length: Some(salt), p1363: false, context: None };
            sign::verify(key, Some(hash), parts.tbs, parts.signature, &options)
        }
        _ => match digest {
            Some(digest) => sign::verify(key, Some(digest), parts.tbs, parts.signature, &SignOptions::default()),
            None => return false,
        },
    };
    result.unwrap_or(false)
}

/// The digest and the salt length of RSASSA-PSS-params.
fn pss_parameters(parameters: Option<&[u8]>) -> (&'static str, i32) {
    let mut hash = "sha1";
    let mut salt = 20;
    let Some(parameters) = parameters else { return (hash, salt) };
    let mut reader = Reader::new(parameters);
    let Ok(mut fields) = reader.sequence() else { return (hash, salt) };
    if let Ok(Some(content)) = fields.context(0)
        && let Ok(mut algorithm) = Reader::new(content).sequence()
        && let Ok(oid) = algorithm.oid()
    {
        hash = match oid.as_str() {
            "2.16.840.1.101.3.4.2.1" => "sha256",
            "2.16.840.1.101.3.4.2.2" => "sha384",
            "2.16.840.1.101.3.4.2.3" => "sha512",
            "2.16.840.1.101.3.4.2.4" => "sha224",
            _ => "sha1",
        };
    }
    fields.context(1).ok();
    if let Ok(Some(content)) = fields.context(2)
        && let Ok(value) = Reader::new(content).small()
    {
        salt = num_traits::AsPrimitive::<i32>::as_(value);
    }
    (hash, salt)
}

/// Returns the certificate of the call.
fn this_certificate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<Certificate>> {
    wrapped::<Certificate>(scope, call.this)?.ok_or_else(|| errors::invalid_this("X509Certificate"))
}

/// Returns the text of the names.
fn names_text(names: &[(String, String)]) -> String {
    names.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("\n")
}

/// The general names of the subject alternative name extension.
fn alternative_names(bytes: &[u8]) -> Vec<(u8, String)> {
    let Ok((_, certificate)) = x509_parser::parse_x509_certificate(bytes) else { return Vec::new() };
    let Ok(Some(extension)) = certificate.subject_alternative_name() else { return Vec::new() };
    extension
        .value
        .general_names
        .iter()
        .filter_map(|name| match name {
            GeneralName::DNSName(text) => Some((0, (*text).to_owned())),
            GeneralName::RFC822Name(text) => Some((1, (*text).to_owned())),
            GeneralName::IPAddress(bytes) => match bytes.len() {
                4 => <[u8; 4]>::try_from(*bytes).ok().map(|octets| (2, std::net::Ipv4Addr::from(octets).to_string())),
                16 => <[u8; 16]>::try_from(*bytes).ok().map(|octets| (2, std::net::Ipv6Addr::from(octets).to_string())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// `true` when the pattern of a certificate name matches `host`, with a
/// wildcard in the first label.
fn host_matches(pattern: &str, host: &str, wildcards: bool) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    let host = host.to_ascii_lowercase();
    if pattern == host {
        return true;
    }
    if !wildcards {
        return false;
    }
    let Some(rest) = pattern.strip_prefix("*.") else { return false };
    match host.split_once('.') {
        Some((label, domain)) => !label.is_empty() && domain == rest && rest.contains('.'),
        None => false,
    }
}

/// `new NativeX509Certificate(buffer)`.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let undefined = scope.undefined();
    let bytes = data_bytes(scope, buffer, undefined)?;
    let der_bytes = certificate_bytes(&bytes).ok_or_else(invalid_certificate)?;
    let info = describe(&der_bytes)
        .ok_or_else(|| keys::ossl_error("ERR_OSSL_ASN1_WRONG_TAG", "error:0680007B:asn1 encoding routines::header too long"))?;
    scope.wrap(call.this, Rc::new(Certificate { der: der_bytes, info }))?;
    Ok(call.this)
}

/// Converts the optional text to a string or an undefined value.
fn string_or_undefined(scope: &mut dyn Scope, text: Option<String>) -> JsResult<Value> {
    match text {
        Some(text) => scope.string(&text),
        None => Ok(scope.undefined()),
    }
}

/// Returns the subject of the certificate.
fn subject(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    scope.string(&names_text(&certificate.info.subject))
}

/// Returns the issuer of the certificate.
fn issuer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    scope.string(&names_text(&certificate.info.issuer))
}

/// Returns the alternative names of the subject.
fn subject_alt_name(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let text = certificate.info.alt_names.clone();
    string_or_undefined(scope, text)
}

/// Returns the information access extension.
fn info_access(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let lines: Vec<String> =
        info_access_entries(&certificate.der).into_iter().map(|(method, uri)| format!("{method}:{uri}")).collect();
    string_or_undefined(scope, (!lines.is_empty()).then(|| lines.join("\n")))
}

/// Returns the start of the validity.
fn valid_from(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    scope.string(&certificate.info.valid_from)
}

/// Returns the end of the validity.
fn valid_to(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    scope.string(&certificate.info.valid_to)
}

/// Returns the date of the start or of the end of the validity.
fn validity_date(scope: &mut dyn Scope, call: &CallInfo<'_>, to: bool) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let seconds = x509_parser::parse_x509_certificate(&certificate.der)
        .ok()
        .map(|(_, parsed)| {
            let validity = parsed.validity();
            if to { validity.not_after.timestamp() } else { validity.not_before.timestamp() }
        })
        .unwrap_or(0);
    scope.new_date(seconds as f64 * 1000.0)
}

/// Returns the fingerprint of the certificate.
fn fingerprint(scope: &mut dyn Scope, call: &CallInfo<'_>, which: u8) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let text = match which {
        1 => certificate.info.fingerprint.clone(),
        2 => certificate.info.fingerprint256.clone(),
        _ => certificate.info.fingerprint512.clone(),
    };
    scope.string(&text)
}

/// Returns the key usages.
fn key_usage(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    if certificate.info.ext_key_usage.is_empty() {
        return Ok(scope.undefined());
    }
    let mut items = Vec::new();
    for oid in &certificate.info.ext_key_usage {
        items.push(scope.string(oid)?);
    }
    scope.new_array_from(&items)
}

/// Returns the serial number.
fn serial_number(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    scope.string(&certificate.info.serial)
}

/// Returns the name of the signature algorithm.
fn signature_algorithm_name(scope: &mut dyn Scope, call: &CallInfo<'_>, oid: bool) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let Some(parts) = parts(&certificate.der) else { return Ok(scope.undefined()) };
    if oid {
        scope.string(&parts.algorithm)
    } else {
        let (name, _) = signature_algorithm(&parts.algorithm);
        if name == "UNDEF" { scope.string(&parts.algorithm) } else { scope.string(name) }
    }
}

/// Returns the raw bytes of the certificate.
fn raw(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    codec::make_buffer(scope, certificate.der.clone())
}

/// Returns the PEM text of the certificate.
fn pem(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    scope.string(&keys::to_pem("CERTIFICATE", &[], &certificate.der))
}

/// Reports whether the certificate is a certificate authority.
fn check_ca(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    Ok(scope.boolean(certificate.info.ca))
}

/// Returns the public key of the certificate.
fn public_key_of(certificate: &Certificate) -> JsResult<Asymmetric> {
    keys::parse_certificate_der(&certificate.der)
}

/// Returns the public key object of the certificate.
fn public_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let key = public_key_of(&certificate)?;
    keys::new_handle(scope, KeyData { kind: KEY_PUBLIC, material: Material::Asymmetric(key) })
}

/// Checks that the certificate matches the host name.
fn check_host(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let flags = call.arg(scope, 1);
    let flags = num_traits::AsPrimitive::<u32>::as_(scope.as_number(flags).unwrap_or(0.0));
    let wildcards = flags & 2 == 0;
    let names = alternative_names(&certificate.der);
    let dns: Vec<&String> = names.iter().filter(|(kind, _)| *kind == 0).map(|(_, text)| text).collect();
    for pattern in &dns {
        if host_matches(pattern, &name, wildcards) {
            return scope.string(pattern);
        }
    }
    let check_subject = flags & 1 != 0 || (dns.is_empty() && flags & 32 == 0);
    if check_subject {
        for (attribute, value) in &certificate.info.subject {
            if attribute == "CN" && host_matches(value, &name, wildcards) {
                return scope.string(value);
            }
        }
    }
    Ok(scope.undefined())
}

/// Checks that the certificate matches the e-mail address.
fn check_email(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let email = call.arg(scope, 0);
    let email = scope.to_rust_string(email)?;
    let names = alternative_names(&certificate.der);
    for (kind, value) in &names {
        if *kind == 1 && value.eq_ignore_ascii_case(&email) {
            return scope.string(value);
        }
    }
    if !names.iter().any(|(kind, _)| *kind == 1) {
        for (attribute, value) in &certificate.info.subject {
            if attribute == "emailAddress" && value.eq_ignore_ascii_case(&email) {
                return scope.string(value);
            }
        }
    }
    Ok(scope.undefined())
}

/// Checks that the certificate matches the IP address.
fn check_ip(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let ip = call.arg(scope, 0);
    let ip = scope.to_rust_string(ip)?;
    let Ok(wanted) = ip.parse::<std::net::IpAddr>() else { return Ok(scope.undefined()) };
    for (kind, value) in alternative_names(&certificate.der) {
        if kind == 2 && value.parse::<std::net::IpAddr>().is_ok_and(|address| address == wanted) {
            return scope.string(&ip);
        }
    }
    Ok(scope.undefined())
}

/// Checks that the certificate was issued by the other certificate.
fn check_issued(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let other = call.arg(scope, 0);
    let Some(other) = wrapped::<Certificate>(scope, other)? else { return Ok(scope.boolean(false)) };
    let issued = certificate.info.issuer == other.info.subject
        && public_key_of(&other).is_ok_and(|key| verify_with(&certificate.der, &key));
    Ok(scope.boolean(issued))
}

/// Checks that the private key matches the certificate.
fn check_private_key(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let handle = call.arg(scope, 0);
    let Some(data) = keys::handle_data(scope, handle)? else { return Ok(scope.boolean(false)) };
    let Some(key) = data.asymmetric() else { return Ok(scope.boolean(false)) };
    let matches = parts(&certificate.der).is_some_and(|parts| keys::spki_der(&key.to_public()) == parts.spki);
    Ok(scope.boolean(matches))
}

/// Verifies the certificate with the public key.
fn verify(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    let handle = call.arg(scope, 0);
    let Some(data) = keys::handle_data(scope, handle)? else { return Ok(scope.boolean(false)) };
    let valid = data.asymmetric().is_some_and(|key| verify_with(&certificate.der, key));
    Ok(scope.boolean(valid))
}

/// Returns the certificate of the issuer.
fn issuer_certificate(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// Converts the certificate to the legacy object.
fn to_legacy(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    crate::tls::engine::certificate_object(scope, &certificate.info)
}

/// Returns the version of the certificate.
fn version(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    match parts(&certificate.der) {
        Some(parts) => Ok(scope.number(parts.version as f64 + 1.0)),
        None => Ok(scope.undefined()),
    }
}

/// Returns the signed part of the certificate.
fn tbs(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    match parts(&certificate.der) {
        Some(parts) => codec::make_buffer(scope, parts.tbs.to_vec()),
        None => Ok(scope.undefined()),
    }
}

/// Returns the signature of the certificate.
fn signature(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let certificate = this_certificate(scope, call)?;
    match parts(&certificate.der) {
        Some(parts) => codec::make_buffer(scope, parts.signature.to_vec()),
        None => Ok(scope.undefined()),
    }
}

/// Returns an undefined value.
fn undefined(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    Ok(scope.undefined())
}

/// The key of the `InternalX509Certificate` class of a runtime.
const CLASS_KEY: &str = "nurt.node.crypto.internal_x509";

struct X509Class {
    class: Persistent,
}

/// `createX509CertificateClass(callback)`.
pub(crate) fn create_class(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    type Method = fn(&mut dyn Scope, &CallInfo<'_>) -> JsResult<Value>;
    let methods: [(&str, Method); 33] = [
        ("checkCA", check_ca),
        ("checkEmail", check_email),
        ("checkHost", check_host),
        ("checkIP", check_ip),
        ("checkIssued", check_issued),
        ("checkPrivateKey", check_private_key),
        ("fingerprint", |scope, call| fingerprint(scope, call, 1)),
        ("fingerprint256", |scope, call| fingerprint(scope, call, 2)),
        ("fingerprint512", |scope, call| fingerprint(scope, call, 3)),
        ("getIssuerCert", issuer_certificate),
        ("infoAccess", info_access),
        ("issuerName", issuer),
        ("issuer", issuer),
        ("extensions", undefined),
        ("keyUsage", key_usage),
        ("pem", pem),
        ("publicKey", public_key),
        ("raw", raw),
        ("serialNumber", serial_number),
        ("signature", signature),
        ("signatureAlgorithm", |scope, call| signature_algorithm_name(scope, call, false)),
        ("signatureAlgorithmOid", |scope, call| signature_algorithm_name(scope, call, true)),
        ("subject", subject),
        ("subjectName", subject),
        ("subjectAltName", subject_alt_name),
        ("toLegacy", to_legacy),
        ("validFrom", valid_from),
        ("validFromDate", |scope, call| validity_date(scope, call, false)),
        ("validTo", valid_to),
        ("validToDate", |scope, call| validity_date(scope, call, true)),
        ("version", version),
        ("verify", verify),
        ("tbs", tbs),
    ];
    let mut spec = ClassSpec::new("NativeX509Certificate", 1, native_fn(construct));
    for (name, method) in methods {
        spec = spec.with_member(MemberSpec::method(name, native_fn(method)));
    }
    let class = scope.new_class(spec)?;
    let callback = call.arg(scope, 0);
    let receiver = scope.undefined();
    let result = scope.call(callback, receiver, &[class])?;
    let internal = scope.get(result, nurt_js::PropertyKey::Index(1))?;
    let kept = scope.persist(internal, 1)?;
    scope.store_host_data(CLASS_KEY, X509Class { class: kept });
    Ok(result)
}

/// `isX509Certificate(value)`.
pub(crate) fn is_certificate(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let found = wrapped::<Certificate>(scope, value)?.is_some();
    Ok(scope.boolean(found))
}

/// `getX509CertificateSnapshot(certificate)`: the DER bytes.
pub(crate) fn snapshot(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let Some(certificate) = wrapped::<Certificate>(scope, value)? else {
        return Err(errors::invalid_arg_type(scope, "certificate", &["X509Certificate"], value));
    };
    codec::make_buffer(scope, certificate.der.clone())
}

/// `parseX509Snapshot(snapshot)`: the bytes for the constructor.
pub(crate) fn parse_snapshot(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let undefined = scope.undefined();
    let bytes = data_bytes(scope, value, undefined)?;
    codec::make_buffer(scope, bytes)
}

/// A new `X509Certificate` of DER bytes, for the TLS layer.
#[allow(dead_code, reason = "used by getPeerX509Certificate when the TLS layer asks for it")]
pub(crate) fn new_certificate(scope: &mut dyn Scope, der_bytes: Vec<u8>) -> JsResult<Value> {
    let Some(class) = scope.host_data_as::<X509Class>(CLASS_KEY) else {
        return Err(errors::node_error(ErrorKind::Error, "ERR_INVALID_STATE", "X509Certificate is not loaded"));
    };
    let Some(constructor) = scope.persistent_get(class.class) else {
        return Err(errors::node_error(ErrorKind::Error, "ERR_INVALID_STATE", "X509Certificate is not loaded"));
    };
    let buffer = codec::make_buffer(scope, der_bytes)?;
    scope.construct(constructor, &[buffer])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: wildcards match one label.
    #[test]
    fn wildcards_match_one_label() {
        assert!(host_matches("*.example.com", "www.example.com", true));
        assert!(!host_matches("*.example.com", "a.b.example.com", true));
        assert!(!host_matches("*.com", "example.com", true));
        assert!(!host_matches("*.example.com", "www.example.com", false));
        assert!(host_matches("Example.COM", "example.com", true));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
