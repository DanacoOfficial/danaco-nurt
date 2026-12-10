// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::tests::network
// Responsibility:   Behaviour of the network, cryptography, XML and process types against documented results.
// Dependencies:     nurt-ps-bcl, nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Behaviour tests of the types of `net.rs`, `http.rs`, `crypto.rs`,
//! `xml.rs`, `xpath.rs` and `diag.rs`. Hash, HMAC, PBKDF2, AES and GCM
//! vectors come from the standards (FIPS 180-4, RFC 2202, RFC 6070,
//! FIPS 197, NIST SP 800-38A and 800-38D). Requests, name resolution, ping
//! and processes run against a recording gateway, so the tests also check the
//! Nurt program each call produces.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    dead_code,
    unreachable_pub,
    missing_docs,
    reason = "the tests assert on results and share a context module with the unit tests"
)]
#![allow(
    unused_imports,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

#[path = "../src/testing.rs"]
mod testing;

use std::sync::Arc;

use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::gateway::{GatewayOptions, GatewayResult, SystemGateway};
use nurt_ps_runtime::instance::NetInstance;
use nurt_ps_runtime::types::PsType;
use nurt_ps_runtime::value::{PsReference, Value, ValueCell, new_cell};
use parking_lot::Mutex;
use serde_json::json;
use testing::TestContext;

const CRYPTO: &str = "System.Security.Cryptography";

fn ctx() -> TestContext {
    TestContext::new(nurt_ps_bcl::provider())
}

fn s(text: &str) -> Value {
    Value::string(text)
}

fn i(n: i32) -> Value {
    Value::Int32(n)
}

fn b(flag: bool) -> Value {
    Value::Bool(flag)
}

fn from_hex(text: &str) -> Value {
    let digits: Vec<u8> = text
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    Value::array(digits.into_iter().map(Value::Byte).collect())
}

fn text_bytes(text: &str) -> Value {
    Value::array(text.bytes().map(Value::Byte).collect())
}

fn hex(value: &Value) -> String {
    match value {
        Value::Array(array) => array
            .to_vec()
            .iter()
            .map(|item| match item {
                Value::Byte(byte) => format!("{byte:02x}"),
                _ => "??".to_owned(),
            })
            .collect(),
        _ => "not an array".to_owned(),
    }
}

fn must(result: Result<Value, RuntimeError>) -> Value {
    match result {
        Ok(value) => value,
        Err(e) => panic!("unexpected error {}: {}", e.exception_type, e.message),
    }
}

fn fails(result: Result<Value, RuntimeError>, exception: &str) -> bool {
    match result {
        Ok(_) => panic!("expected {exception}"),
        Err(e) => assert!(
            e.exception_type.contains(exception),
            "expected {exception}, got {} ({})",
            e.exception_type,
            e.message
        ),
    }
    true
}

fn say(c: &mut TestContext, value: &Value) -> String {
    match value {
        Value::Array(array) => {
            let items = array.to_vec();
            let parts: Vec<String> = items.iter().map(|item| say(c, item)).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Instance(instance) => match instance.enumerate(c) {
            Some(items) => {
                let parts: Vec<String> = items.iter().map(|item| say(c, item)).collect();
                format!("[{}]", parts.join(","))
            }
            None => c.text(value),
        },
        other => c.text(other),
    }
}

fn set(c: &mut TestContext, target: &Value, name: &str, value: Value) {
    match target {
        Value::Instance(instance) => {
            assert!(
                instance.set_property(name, value, c).unwrap(),
                "no settable property {name}"
            );
        }
        _ => panic!("not an object"),
    }
}

fn out() -> (Value, ValueCell) {
    let cell = new_cell(Value::Null);
    (Value::Reference(PsReference { cell: cell.clone() }), cell)
}

fn enum_of(c: &mut TestContext, ty: &str, name: &str) -> Value {
    must(c.static_get(ty, name))
}

struct Recorder {
    programs: Mutex<Vec<String>>,
    reply: Mutex<GatewayResult>,
}

impl Recorder {
    fn new(reply: GatewayResult) -> Arc<Recorder> {
        Arc::new(Recorder {
            programs: Mutex::new(Vec::new()),
            reply: Mutex::new(reply),
        })
    }

    fn seen(&self) -> Vec<String> {
        self.programs.lock().clone()
    }
}

impl SystemGateway for Recorder {
    fn run_program(
        &self,
        program: &str,
        _options: &GatewayOptions,
    ) -> Result<GatewayResult, RuntimeError> {
        self.programs.lock().push(program.to_owned());
        Ok(self.reply.lock().clone())
    }
}

fn reply_with(records: Vec<serde_json::Value>) -> GatewayResult {
    GatewayResult {
        records,
        ..GatewayResult::default()
    }
}

fn with_gateway(c: &mut TestContext, reply: GatewayResult) -> Arc<Recorder> {
    let recorder = Recorder::new(reply);
    let gateway: Arc<dyn SystemGateway> = recorder.clone();
    c.set_gateway(Some(gateway));
    recorder
}

// ---------------------------------------------------------------------------
// Cryptography
// ---------------------------------------------------------------------------

#[test]
fn hash_algorithms_match_the_standard_vectors() {
    let mut c = ctx();
    let rows = [
        ("MD5", "900150983cd24fb0d6963f7d28e17f72"),
        ("SHA1", "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (
            "SHA256",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            "SHA384",
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7",
        ),
        (
            "SHA512",
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        ),
    ];
    for (name, expected) in rows {
        let ty = format!("{CRYPTO}.{name}");
        let one_shot = must(c.static_call(&ty, "HashData", &[text_bytes("abc")]));
        assert_eq!(hex(&one_shot), expected, "{name} HashData");
        let algorithm = must(c.static_call(&ty, "Create", &[]));
        let computed = must(c.call(&algorithm, "ComputeHash", &[text_bytes("abc")]));
        assert_eq!(hex(&computed), expected, "{name} ComputeHash");
        let last = must(c.prop(&algorithm, "Hash"));
        assert_eq!(hex(&last), expected, "{name} Hash");
    }
}

#[test]
fn hash_algorithm_factory_by_name() {
    let mut c = ctx();
    let algorithm =
        must(c.static_call(&format!("{CRYPTO}.HashAlgorithm"), "Create", &[s("SHA256")]));
    let size = must(c.prop(&algorithm, "HashSize"));
    assert_eq!(c.text(&size), "256");
    let missing = must(c.static_call(
        &format!("{CRYPTO}.HashAlgorithm"),
        "Create",
        &[s("NoSuchHash")],
    ));
    assert!(missing.is_null());
}

#[test]
fn hmac_matches_the_published_vectors() {
    let mut c = ctx();
    let message = text_bytes("The quick brown fox jumps over the lazy dog");
    let rows = [
        ("HMACMD5", "80070713463e7749b90c2dc24911e275"),
        ("HMACSHA1", "de7c9b85b8b78aa6bc8a7a36f70a90701c9db4d9"),
        (
            "HMACSHA256",
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8",
        ),
    ];
    for (name, expected) in rows {
        let ty = format!("{CRYPTO}.{name}");
        let mac = must(c.new_object(&ty, &[text_bytes("key")]));
        let result = must(c.call(&mac, "ComputeHash", std::slice::from_ref(&message)));
        assert_eq!(hex(&result), expected, "{name}");
        let direct = must(c.static_call(&ty, "HashData", &[text_bytes("key"), message.clone()]));
        assert_eq!(hex(&direct), expected, "{name} HashData");
    }
}

#[test]
fn hmac_with_a_key_longer_than_the_block() {
    let mut c = ctx();
    let long_key = Value::array((0..80).map(|_| Value::Byte(0xaa)).collect());
    let message = text_bytes("Test Using Larger Than Block-Size Key - Hash Key First");
    let mac = must(c.static_call(
        &format!("{CRYPTO}.HMACSHA1"),
        "HashData",
        &[long_key, message],
    ));
    assert_eq!(hex(&mac), "aa4ae5e15272d00e95705637ce8a3b55ed402112");
}

#[test]
fn pbkdf2_matches_rfc_6070() {
    let mut c = ctx();
    let sha1 = enum_of(&mut c, &format!("{CRYPTO}.HashAlgorithmName"), "SHA1");
    let derived = must(c.static_call(
        &format!("{CRYPTO}.Rfc2898DeriveBytes"),
        "Pbkdf2",
        &[
            text_bytes("password"),
            text_bytes("salt"),
            i(1),
            sha1,
            i(20),
        ],
    ));
    assert_eq!(hex(&derived), "0c60c80f961f0e71f3a9b524af6012062fe037a6");
    let stream = must(c.new_object(
        &format!("{CRYPTO}.Rfc2898DeriveBytes"),
        &[s("password"), text_bytes("salt"), i(2)],
    ));
    let first = must(c.call(&stream, "GetBytes", &[i(20)]));
    assert_eq!(hex(&first), "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957");
    let continued = must(c.call(&stream, "GetBytes", &[i(10)]));
    let whole = must(c.static_call(
        &format!("{CRYPTO}.Rfc2898DeriveBytes"),
        "Pbkdf2",
        &[
            text_bytes("password"),
            text_bytes("salt"),
            i(2),
            s("SHA1"),
            i(30),
        ],
    ));
    assert_eq!(format!("{}{}", hex(&first), hex(&continued)), hex(&whole));
}

#[test]
fn aes_matches_fips_197_and_sp_800_38a() {
    let mut c = ctx();
    let aes = must(c.static_call(&format!("{CRYPTO}.Aes"), "Create", &[]));
    let none = enum_of(&mut c, &format!("{CRYPTO}.PaddingMode"), "None");
    set(
        &mut c,
        &aes,
        "Key",
        from_hex("000102030405060708090a0b0c0d0e0f"),
    );
    let cipher = must(c.call(
        &aes,
        "EncryptEcb",
        &[from_hex("00112233445566778899aabbccddeeff"), none.clone()],
    ));
    assert_eq!(hex(&cipher), "69c4e0d86a7b0430d8cdb78070b4c55a");
    let plain = must(c.call(&aes, "DecryptEcb", &[cipher, none.clone()]));
    assert_eq!(hex(&plain), "00112233445566778899aabbccddeeff");

    set(
        &mut c,
        &aes,
        "Key",
        from_hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"),
    );
    let wide = must(c.call(
        &aes,
        "EncryptEcb",
        &[from_hex("00112233445566778899aabbccddeeff"), none.clone()],
    ));
    assert_eq!(hex(&wide), "8ea2b7ca516745bfeafc49904b496089");

    set(
        &mut c,
        &aes,
        "Key",
        from_hex("2b7e151628aed2a6abf7158809cf4f3c"),
    );
    let chained = must(c.call(
        &aes,
        "EncryptCbc",
        &[
            from_hex("6bc1bee22e409f96e93d7e117393172a"),
            from_hex("000102030405060708090a0b0c0d0e0f"),
            none,
        ],
    ));
    assert_eq!(hex(&chained), "7649abac8119b246cee98e9b12e9197d");
}

#[test]
fn aes_transform_round_trips_with_pkcs7() {
    let mut c = ctx();
    let aes = must(c.static_call(&format!("{CRYPTO}.Aes"), "Create", &[]));
    set(
        &mut c,
        &aes,
        "Key",
        from_hex("2b7e151628aed2a6abf7158809cf4f3c"),
    );
    set(
        &mut c,
        &aes,
        "IV",
        from_hex("000102030405060708090a0b0c0d0e0f"),
    );
    let message = text_bytes("a message that is not a multiple of sixteen");
    let encryptor = must(c.call(&aes, "CreateEncryptor", &[]));
    let sealed = must(c.call(
        &encryptor,
        "TransformFinalBlock",
        &[message.clone(), i(0), i(43)],
    ));
    let Value::Array(sealed_bytes) = &sealed else {
        panic!("not an array");
    };
    assert_eq!(sealed_bytes.len(), 48);
    let decryptor = must(c.call(&aes, "CreateDecryptor", &[]));
    let opened = must(c.call(&decryptor, "TransformFinalBlock", &[sealed, i(0), i(48)]));
    assert_eq!(hex(&opened), hex(&message));
}

#[test]
fn aes_rejects_bad_keys_and_padding() {
    let mut c = ctx();
    let aes = must(c.static_call(&format!("{CRYPTO}.Aes"), "Create", &[]));
    match &aes {
        Value::Instance(instance) => {
            let result = instance.set_property("Key", from_hex("0001020304"), &mut c);
            assert!(result.is_err());
        }
        _ => panic!("not an object"),
    }
    set(
        &mut c,
        &aes,
        "Key",
        from_hex("2b7e151628aed2a6abf7158809cf4f3c"),
    );
    let none = enum_of(&mut c, &format!("{CRYPTO}.PaddingMode"), "None");
    let pkcs7 = enum_of(&mut c, &format!("{CRYPTO}.PaddingMode"), "PKCS7");
    fails(
        c.call(&aes, "EncryptEcb", &[from_hex("0102"), none.clone()]),
        "CryptographicException",
    );
    let block = must(c.call(
        &aes,
        "EncryptEcb",
        &[from_hex("000102030405060708090a0b0c0d0e0f"), none],
    ));
    fails(
        c.call(&aes, "DecryptEcb", &[block, pkcs7]),
        "CryptographicException",
    );
}

#[test]
fn aes_gcm_matches_the_nist_vectors() {
    let mut c = ctx();
    let key = from_hex("00000000000000000000000000000000");
    let gcm = must(c.new_object(&format!("{CRYPTO}.AesGcm"), &[key]));
    let nonce = from_hex("000000000000000000000000");
    let ciphertext = from_hex("00000000000000000000000000000000");
    let tag = from_hex("00000000000000000000000000000000");
    must(c.call(
        &gcm,
        "Encrypt",
        &[
            nonce.clone(),
            from_hex("00000000000000000000000000000000"),
            ciphertext.clone(),
            tag.clone(),
        ],
    ));
    assert_eq!(hex(&ciphertext), "0388dace60b6a392f328c2b971b2fe78");
    assert_eq!(hex(&tag), "ab6e47d42cec13bdf53a67b21257bddf");

    let empty_tag = from_hex("00000000000000000000000000000000");
    must(c.call(
        &gcm,
        "Encrypt",
        &[
            nonce.clone(),
            Value::array(Vec::new()),
            Value::array(Vec::new()),
            empty_tag.clone(),
        ],
    ));
    assert_eq!(hex(&empty_tag), "58e2fccefa7e3061367f1d57a4e7455a");

    let recovered = from_hex("ffffffffffffffffffffffffffffffff");
    must(c.call(
        &gcm,
        "Decrypt",
        &[
            nonce.clone(),
            ciphertext.clone(),
            tag.clone(),
            recovered.clone(),
        ],
    ));
    assert_eq!(hex(&recovered), "00000000000000000000000000000000");

    let forged = from_hex("ab6e47d42cec13bdf53a67b21257bddd");
    fails(
        c.call(&gcm, "Decrypt", &[nonce, ciphertext, forged, recovered]),
        "CryptographicException",
    );
}

#[test]
fn random_number_generator_fills_and_bounds() {
    let mut c = ctx();
    let ty = format!("{CRYPTO}.RandomNumberGenerator");
    let fresh = must(c.static_call(&ty, "GetBytes", &[i(16)]));
    let Value::Array(items) = &fresh else {
        panic!("not an array");
    };
    assert_eq!(items.len(), 16);
    let buffer = Value::array((0..32).map(|_| Value::Byte(0)).collect());
    must(c.static_call(&ty, "Fill", std::slice::from_ref(&buffer)));
    assert_ne!(hex(&buffer), "00".repeat(32));
    for _ in 0..50 {
        let n = must(c.static_call(&ty, "GetInt32", &[i(10)]));
        match n {
            Value::Int32(value) => assert!((0..10).contains(&value)),
            _ => panic!("not an int"),
        }
    }
    fails(
        c.static_call(&ty, "GetInt32", &[i(0)]),
        "ArgumentOutOfRange",
    );
}

#[test]
fn certificate_parsing_reports_bad_input() {
    let mut c = ctx();
    assert!(fails(
        c.new_object(
            &format!("{CRYPTO}.X509Certificates.X509Certificate2"),
            &[from_hex("0102030405")],
        ),
        "CryptographicException",
    ));
}

// ---------------------------------------------------------------------------
// XML
// ---------------------------------------------------------------------------

const SAMPLE: &str = "<?xml version=\"1.0\"?><root xmlns:x=\"urn:x\"><a id=\"1\">one</a><a id=\"2\">two</a><b/><x:c>three</x:c><!--note--></root>";

fn document(c: &mut TestContext) -> Value {
    let doc = must(c.new_object("System.Xml.XmlDocument", &[]));
    must(c.call(&doc, "LoadXml", &[s(SAMPLE)]));
    doc
}

#[test]
fn xml_cast_and_serialisation() {
    let mut c = ctx();
    let doc = document(&mut c);
    let root = must(c.prop(&doc, "DocumentElement"));
    let name = must(c.prop(&root, "Name"));
    assert_eq!(c.text(&name), "root");
    let outer = must(c.prop(&root, "OuterXml"));
    assert_eq!(
        c.text(&outer),
        "<root xmlns:x=\"urn:x\"><a id=\"1\">one</a><a id=\"2\">two</a><b /><x:c>three</x:c><!--note--></root>"
    );
    let ty = c.ty("System.Xml.XmlDocument").unwrap();
    let converted = ty.convert_from(&s("<r><k>v</k></r>"), &mut c).unwrap();
    let converted = converted.expect("string converts to XmlDocument");
    let inner = must(c.prop(&converted, "InnerXml"));
    assert_eq!(c.text(&inner), "<r><k>v</k></r>");
    fails(
        c.call(&converted, "LoadXml", &[s("<r><k>v</r>")]),
        "XmlException",
    );
    fails(
        c.call(&converted, "LoadXml", &[s("<a/><b/>")]),
        "XmlException",
    );
}

#[test]
fn xpath_selects_nodes() {
    let mut c = ctx();
    let doc = document(&mut c);
    let cases: [(&str, &str); 12] = [
        ("//a", "[one,two]"),
        ("/root/a[@id='2']", "[two]"),
        ("/root/a[1]", "[one]"),
        ("/root/a[last()]", "[two]"),
        ("//a[contains(., 'tw')]", "[two]"),
        ("//a[@id>1]", "[two]"),
        ("/root/*[name()='b']", "[]"),
        ("//a/@id", "[1,2]"),
        ("//a | //x:c", "[one,two,three]"),
        ("/root/a[1]/following-sibling::a", "[two]"),
        ("//a[.='one']/..", "[onetwothree]"),
        ("//text()[starts-with(., 't')]", "[two,three]"),
    ];
    for (expression, expected) in cases {
        let found = must(c.call(&doc, "SelectNodes", &[s(expression)]));
        let shown = say(&mut c, &found);
        assert_eq!(shown, expected, "{expression}");
    }
    let single = must(c.call(&doc, "SelectSingleNode", &[s("/root/a[@id='1']")]));
    let value = must(c.prop(&single, "InnerText"));
    assert_eq!(c.text(&value), "one");
    let none = must(c.call(&doc, "SelectSingleNode", &[s("/root/missing")]));
    assert!(none.is_null());
    fails(c.call(&doc, "SelectNodes", &[s("//a[")]), "XPathException");
    fails(
        c.call(&doc, "SelectNodes", &[s("count(//a)")]),
        "XPathException",
    );
}

#[test]
fn xml_adapter_reads_and_writes_by_name() {
    let mut c = ctx();
    let doc = document(&mut c);
    let root = must(c.prop(&doc, "root"));
    let items = must(c.prop(&root, "a"));
    assert_eq!(say(&mut c, &items), "[one,two]");
    let missing = c.prop(&root, "zzz");
    assert!(missing.is_err());
    let first = must(c.call(&doc, "SelectSingleNode", &[s("/root/a[1]")]));
    let id = must(c.prop(&first, "id"));
    assert_eq!(c.text(&id), "1");
    set(&mut c, &root, "b", s("filled"));
    let b_text = must(c.prop(&root, "b"));
    assert_eq!(c.text(&b_text), "filled");
}

#[test]
fn xml_editing() {
    let mut c = ctx();
    let doc = document(&mut c);
    let root = must(c.prop(&doc, "DocumentElement"));
    let added = must(c.call(&doc, "CreateElement", &[s("d")]));
    must(c.call(&added, "SetAttribute", &[s("k"), s("v")]));
    set(&mut c, &added, "InnerText", s("four & more"));
    must(c.call(&root, "AppendChild", std::slice::from_ref(&added)));
    let outer = must(c.prop(&added, "OuterXml"));
    assert_eq!(c.text(&outer), "<d k=\"v\">four &amp; more</d>");
    let count = must(c.call(&doc, "SelectNodes", &[s("/root/*")]));
    let n = must(c.prop(&count, "Count"));
    assert_eq!(c.text(&n), "5");
    must(c.call(&root, "RemoveChild", &[added]));
    let after = must(c.call(&doc, "SelectNodes", &[s("/root/*")]));
    let n = must(c.prop(&after, "Count"));
    assert_eq!(c.text(&n), "4");
    let has = must(c.call(&root, "HasAttribute", &[s("xmlns:x")]));
    assert!(matches!(has, Value::Bool(true)));
    let attribute = must(c.call(&root, "GetAttribute", &[s("xmlns:x")]));
    assert_eq!(c.text(&attribute), "urn:x");
    let stranger = must(c.new_object("System.Xml.XmlDocument", &[]));
    must(c.call(&stranger, "LoadXml", &[s("<o/>")]));
    let foreign = must(c.call(&stranger, "CreateElement", &[s("f")]));
    fails(
        c.call(&root, "AppendChild", std::slice::from_ref(&foreign)),
        "ArgumentException",
    );
    let imported = must(c.call(&doc, "ImportNode", &[foreign, b(true)]));
    must(c.call(&root, "AppendChild", &[imported]));
}

#[test]
fn xml_reload_keeps_old_handles_detached() {
    let mut c = ctx();
    let doc = document(&mut c);
    let old_root = must(c.prop(&doc, "DocumentElement"));
    must(c.call(&doc, "LoadXml", &[s("<fresh/>")]));
    let new_root = must(c.prop(&doc, "DocumentElement"));
    let fresh = must(c.prop(&new_root, "Name"));
    assert_eq!(c.text(&fresh), "fresh");
    let old = must(c.prop(&old_root, "Name"));
    assert_eq!(c.text(&old), "root");
    let parent = must(c.prop(&old_root, "ParentNode"));
    assert!(parent.is_null());
}

// ---------------------------------------------------------------------------
// System.Net
// ---------------------------------------------------------------------------

#[test]
fn ip_address_parse_and_members() {
    let mut c = ctx();
    let ty = "System.Net.IPAddress";
    let address = must(c.static_call(ty, "Parse", &[s("203.0.113.10")]));
    assert_eq!(c.text(&address), "203.0.113.10");
    let family = must(c.prop(&address, "AddressFamily"));
    assert_eq!(c.text(&family), "InterNetwork");
    let bytes = must(c.call(&address, "GetAddressBytes", &[]));
    assert_eq!(hex(&bytes), "cb00710a");
    let v6 = must(c.static_call(ty, "Parse", &[s("::1")]));
    let family = must(c.prop(&v6, "AddressFamily"));
    assert_eq!(c.text(&family), "InterNetworkV6");
    let loopback = must(c.static_call(ty, "IsLoopback", &[v6]));
    assert!(matches!(loopback, Value::Bool(true)));
    let (target, cell) = out();
    let ok = must(c.static_call(ty, "TryParse", &[s("not an address"), target]));
    assert!(matches!(ok, Value::Bool(false)));
    assert!(cell.read().is_null());
    let (target, cell) = out();
    let ok = must(c.static_call(ty, "TryParse", &[s("203.0.113.1"), target]));
    assert!(matches!(ok, Value::Bool(true)));
    let parsed = cell.read().clone();
    assert_eq!(c.text(&parsed), "203.0.113.1");
    fails(
        c.static_call(ty, "Parse", &[s("999.1.1.1")]),
        "FormatException",
    );
    let from_bytes = must(c.new_object(ty, &[from_hex("7f000001")]));
    assert_eq!(c.text(&from_bytes), "127.0.0.1");
    let any = must(c.static_get(ty, "Any"));
    assert_eq!(c.text(&any), "0.0.0.0");
}

#[test]
fn web_utility_encoding() {
    let mut c = ctx();
    let util = "System.Net.WebUtility";
    let encoded = must(c.static_call(util, "UrlEncode", &[s("a b&c=d/\u{e9}")]));
    assert_eq!(c.text(&encoded), "a+b%26c%3Dd%2F%C3%A9");
    let decoded = must(c.static_call(util, "UrlDecode", &[s("a+b%26c%3Dd%2F%C3%A9%u0105")]));
    assert_eq!(c.text(&decoded), "a b&c=d/\u{e9}\u{105}");
    let html = must(c.static_call(util, "HtmlEncode", &[s("<a href=\"x\">&'</a>")]));
    assert_eq!(
        c.text(&html),
        "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;"
    );
    let back = must(c.static_call(
        util,
        "HtmlDecode",
        &[s("&lt;b&gt;&amp;&#65;&#x42;&nbsp;&bogus;")],
    ));
    assert_eq!(c.text(&back), "<b>&AB\u{a0}&bogus;");
    let lower = must(c.static_call("System.Web.HttpUtility", "UrlEncode", &[s("\u{e9}/")]));
    assert_eq!(c.text(&lower), "%c3%a9%2f");
    let null = must(c.static_call(util, "UrlEncode", &[Value::Null]));
    assert!(null.is_null());
}

#[test]
fn service_point_manager_keeps_the_protocol() {
    let mut c = ctx();
    let ty = c.ty("System.Net.ServicePointManager").unwrap();
    let tls12 = enum_of(&mut c, "System.Net.SecurityProtocolType", "Tls12");
    assert!(ty.set_static("SecurityProtocol", tls12, &mut c).unwrap());
    let current = ty.get_static("SecurityProtocol", &mut c).unwrap().unwrap();
    assert_eq!(c.text(&current), "Tls12");
}

#[test]
fn dns_goes_through_the_gateway() {
    let mut c = ctx();
    let recorder = with_gateway(
        &mut c,
        reply_with(vec![
            json!({"name": "example.org", "type": "A", "value": "93.184.216.34", "ttl": "3600s"}),
        ]),
    );
    let addresses = must(c.static_call("System.Net.Dns", "GetHostAddresses", &[s("example.org")]));
    assert_eq!(say(&mut c, &addresses), "[93.184.216.34]");
    let programs = recorder.seen();
    assert_eq!(programs.len(), 2);
    assert_eq!(programs[0], "network.resolve \"example.org\" type: a");
    assert_eq!(programs[1], "network.resolve \"example.org\" type: aaaa");
    let entry = must(c.static_call("System.Net.Dns", "GetHostEntry", &[s("example.org")]));
    let host = must(c.prop(&entry, "HostName"));
    assert_eq!(c.text(&host), "example.org");
    let literal = must(c.static_call("System.Net.Dns", "GetHostAddresses", &[s("203.0.113.5")]));
    assert_eq!(say(&mut c, &literal), "[203.0.113.5]");
    assert_eq!(recorder.seen().len(), 4);
}

#[test]
fn dns_reports_an_unknown_host() {
    let mut c = ctx();
    with_gateway(&mut c, reply_with(Vec::new()));
    assert!(fails(
        c.static_call(
            "System.Net.Dns",
            "GetHostAddresses",
            &[s("nowhere.invalid")],
        ),
        "SocketException",
    ));
}

#[test]
fn ping_reads_the_record() {
    let mut c = ctx();
    let recorder = with_gateway(
        &mut c,
        reply_with(vec![
            json!({"host": "example.org", "address": "93.184.216.34", "sent": 1, "received": 1, "loss": 0, "rtt_avg": 12.4}),
        ]),
    );
    let ping = must(c.new_object("System.Net.NetworkInformation.Ping", &[]));
    let reply = must(c.call(&ping, "Send", &[s("example.org"), i(1500)]));
    let status = must(c.prop(&reply, "Status"));
    assert_eq!(c.text(&status), "Success");
    let rtt = must(c.prop(&reply, "RoundtripTime"));
    assert_eq!(c.text(&rtt), "12");
    assert_eq!(
        recorder.seen(),
        vec!["network.ping \"example.org\" count: 1 timeout: 2s".to_owned()]
    );
    let lost = with_gateway(
        &mut c,
        reply_with(vec![
            json!({"host": "example.org", "address": "93.184.216.34", "sent": 1, "received": 0, "loss": 100}),
        ]),
    );
    let reply = must(c.call(&ping, "Send", &[s("example.org")]));
    let status = must(c.prop(&reply, "Status"));
    assert_eq!(c.text(&status), "TimedOut");
    assert_eq!(lost.seen().len(), 1);
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

fn http_reply(status: u16, body: &str) -> GatewayResult {
    reply_with(vec![json!({
        "url": "https://example.org/",
        "status": status,
        "headers": {"content-type": "text/plain; charset=utf-8", "x-id": "7"},
        "body": body,
        "final_url": "https://example.org/",
        "bytes": body.len(),
    })])
}

#[test]
fn web_client_downloads_through_the_gateway() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, http_reply(200, "hello"));
    let client = must(c.new_object("System.Net.WebClient", &[]));
    let headers = must(c.prop(&client, "Headers"));
    must(c.call(&headers, "Add", &[s("User-Agent"), s("probe")]));
    let text = must(c.call(&client, "DownloadString", &[s("https://example.org/")]));
    assert_eq!(c.text(&text), "hello");
    let programs = recorder.seen();
    assert_eq!(programs.len(), 1);
    assert!(programs[0].starts_with("http.request \"https://example.org/\" method: get"));
    assert!(programs[0].contains("headers: {\"User-Agent\": \"probe\"}"));
    assert!(programs[0].contains("verify_tls: true"));
    let response_headers = must(c.prop(&client, "ResponseHeaders"));
    let id = must(c.call(&response_headers, "GetValues", &[s("X-Id")]));
    assert_eq!(say(&mut c, &id), "[7]");
}

#[test]
fn web_client_raises_for_an_error_status() {
    let mut c = ctx();
    with_gateway(&mut c, http_reply(404, "missing"));
    let client = must(c.new_object("System.Net.WebClient", &[]));
    assert!(fails(
        c.call(&client, "DownloadString", &[s("https://example.org/x")]),
        "WebException",
    ));
}

#[test]
fn web_client_posts_and_downloads_files() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, http_reply(200, "ok"));
    let client = must(c.new_object("System.Net.WebClient", &[]));
    let answer = must(c.call(
        &client,
        "UploadString",
        &[s("https://example.org/api"), s("payload")],
    ));
    assert_eq!(c.text(&answer), "ok");
    // An absolute path on every system: on Windows it needs a drive.
    let target = if cfg!(windows) {
        "C:/tmp/f.bin"
    } else {
        "/tmp/f.bin"
    };
    must(c.call(
        &client,
        "DownloadFile",
        &[s("https://example.org/f.bin"), s(target)],
    ));
    let programs = recorder.seen();
    assert!(programs[0].contains("method: post"));
    assert!(programs[0].contains("body: \"payload\""));
    assert_eq!(
        programs[1],
        format!("http.download \"https://example.org/f.bin\" \"{target}\" resume: false")
    );
}

#[test]
fn http_client_async_members_return_completed_tasks() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, http_reply(200, "payload"));
    let client = must(c.new_object("System.Net.Http.HttpClient", &[]));
    let task = must(c.call(&client, "GetStringAsync", &[s("https://example.org/")]));
    let done = must(c.prop(&task, "IsCompleted"));
    assert!(matches!(done, Value::Bool(true)));
    let result = must(c.prop(&task, "Result"));
    assert_eq!(c.text(&result), "payload");
    let awaiter = must(c.call(&task, "GetAwaiter", &[]));
    let same = must(c.call(&awaiter, "GetResult", &[]));
    assert_eq!(c.text(&same), "payload");

    let reply_task = must(c.call(&client, "GetAsync", &[s("https://example.org/")]));
    let reply = must(c.prop(&reply_task, "Result"));
    let status = must(c.prop(&reply, "StatusCode"));
    assert_eq!(c.text(&status), "OK");
    let success = must(c.prop(&reply, "IsSuccessStatusCode"));
    assert!(matches!(success, Value::Bool(true)));
    let content = must(c.prop(&reply, "Content"));
    let read = must(c.call(&content, "ReadAsStringAsync", &[]));
    let body = must(c.prop(&read, "Result"));
    assert_eq!(c.text(&body), "payload");
    assert_eq!(recorder.seen().len(), 2);
}

#[test]
fn http_client_sends_content_and_headers() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, http_reply(201, "made"));
    let client = must(c.new_object("System.Net.Http.HttpClient", &[]));
    let defaults = must(c.prop(&client, "DefaultRequestHeaders"));
    must(c.call(&defaults, "Add", &[s("Accept"), s("application/json")]));
    let content = must(c.new_object(
        "System.Net.Http.StringContent",
        &[s("{\"a\":1}"), Value::Null, s("application/json")],
    ));
    let task = must(c.call(
        &client,
        "PostAsync",
        &[s("https://example.org/items"), content],
    ));
    let reply = must(c.prop(&task, "Result"));
    let status = must(c.prop(&reply, "StatusCode"));
    assert_eq!(c.text(&status), "Created");
    let programs = recorder.seen();
    assert!(programs[0].contains("method: post"));
    assert!(programs[0].contains("\"Accept\": \"application/json\""));
    assert!(programs[0].contains("\"Content-Type\": \"application/json; charset=utf-8\""));
    assert!(programs[0].contains("body: \"{\\\"a\\\":1}\""));
}

#[test]
fn http_client_resolves_the_base_address_and_checks_status() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, http_reply(500, "boom"));
    let client = must(c.new_object("System.Net.Http.HttpClient", &[]));
    set(
        &mut c,
        &client,
        "BaseAddress",
        s("https://example.org/api/"),
    );
    let task = must(c.call(&client, "GetAsync", &[s("v1/items")]));
    let reply = must(c.prop(&task, "Result"));
    assert!(recorder.seen()[0].starts_with("http.request \"https://example.org/api/v1/items\""));
    fails(
        c.call(&reply, "EnsureSuccessStatusCode", &[]),
        "HttpRequestException",
    );
    let phrase = must(c.prop(&reply, "ReasonPhrase"));
    assert_eq!(c.text(&phrase), "Internal Server Error");
    fails(
        c.call(&client, "GetStringAsync", &[s("https://example.org/")]),
        "HttpRequestException",
    );
    let bare = must(c.new_object("System.Net.Http.HttpClient", &[]));
    fails(
        c.call(&bare, "GetAsync", &[s("relative")]),
        "InvalidOperation",
    );
}

#[test]
fn http_request_message_goes_through_send_async() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, http_reply(200, "sent"));
    let client = must(c.new_object("System.Net.Http.HttpClient", &[]));
    let method = enum_of(&mut c, "System.Net.Http.HttpMethod", "Put");
    let request = must(c.new_object(
        "System.Net.Http.HttpRequestMessage",
        &[method, s("https://example.org/r")],
    ));
    let request_headers = must(c.prop(&request, "Headers"));
    must(c.call(&request_headers, "Add", &[s("X-Trace"), s("t1")]));
    let task = must(c.call(&client, "SendAsync", &[request]));
    let reply = must(c.prop(&task, "Result"));
    let status = must(c.prop(&reply, "StatusCode"));
    assert_eq!(c.text(&status), "OK");
    let programs = recorder.seen();
    assert!(programs[0].contains("method: put"));
    assert!(programs[0].contains("\"X-Trace\": \"t1\""));
}

#[test]
fn form_content_encodes_pairs() {
    let mut c = ctx();
    let table = nurt_ps_runtime::value::PsHashtable::new(true);
    table.insert(s("q"), s("a b"));
    table.insert(s("n"), s("1&2"));
    let content = must(c.new_object(
        "System.Net.Http.FormUrlEncodedContent",
        &[Value::Hashtable(table)],
    ));
    let read = must(c.call(&content, "ReadAsStringAsync", &[]));
    let text = must(c.prop(&read, "Result"));
    assert_eq!(c.text(&text), "q=a+b&n=1%262");
}

// ---------------------------------------------------------------------------
// Processes and timing
// ---------------------------------------------------------------------------

fn exec_reply(exit_code: i32, stdout: &str, stderr: &str) -> GatewayResult {
    GatewayResult {
        records: vec![json!({"pid": 4242, "exit_code": exit_code})],
        exit_code: Some(exit_code),
        stdout: Some(stdout.to_owned()),
        stderr: Some(stderr.to_owned()),
        ..GatewayResult::default()
    }
}

#[test]
fn start_info_holds_its_settings() {
    let mut c = ctx();
    let info = must(c.new_object("System.Diagnostics.ProcessStartInfo", &[s("tool"), s("-v")]));
    let name = must(c.prop(&info, "FileName"));
    assert_eq!(c.text(&name), "tool");
    let arguments = must(c.prop(&info, "Arguments"));
    assert_eq!(c.text(&arguments), "-v");
    let shell = must(c.prop(&info, "UseShellExecute"));
    assert!(matches!(shell, Value::Bool(true)));
    set(&mut c, &info, "WorkingDirectory", s("/srv"));
    let directory = must(c.prop(&info, "WorkingDirectory"));
    assert_eq!(c.text(&directory), "/srv");
}

#[test]
fn process_start_info_is_shared_with_the_process() {
    let mut c = ctx();
    let process = must(c.new_object("System.Diagnostics.Process", &[]));
    let info = must(c.prop(&process, "StartInfo"));
    set(&mut c, &info, "FileName", s("viewed"));
    let again = must(c.prop(&process, "StartInfo"));
    let name = must(c.prop(&again, "FileName"));
    assert_eq!(c.text(&name), "viewed");
    let label = must(c.prop(&process, "ProcessName"));
    assert_eq!(c.text(&label), "viewed");
}

#[test]
fn process_with_redirected_output_runs_through_the_gateway() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, exec_reply(3, "out\n", "warn\n"));
    let info = must(c.new_object(
        "System.Diagnostics.ProcessStartInfo",
        &[s("tool"), s("\"a b\" c")],
    ));
    set(&mut c, &info, "RedirectStandardOutput", b(true));
    set(&mut c, &info, "RedirectStandardError", b(true));
    set(&mut c, &info, "UseShellExecute", b(false));
    let process = must(c.static_call("System.Diagnostics.Process", "Start", &[info]));
    let exited = must(c.prop(&process, "HasExited"));
    assert!(matches!(exited, Value::Bool(true)));
    let code = must(c.prop(&process, "ExitCode"));
    assert_eq!(c.text(&code), "3");
    let stdout = must(c.prop(&process, "StandardOutput"));
    let all = must(c.call(&stdout, "ReadToEnd", &[]));
    assert_eq!(c.text(&all), "out\n");
    let stderr = must(c.prop(&process, "StandardError"));
    let all = must(c.call(&stderr, "ReadToEnd", &[]));
    assert_eq!(c.text(&all), "warn\n");
    let id = must(c.prop(&process, "Id"));
    assert_eq!(c.text(&id), "4242");
    let programs = recorder.seen();
    assert_eq!(programs.len(), 1);
    assert!(programs[0].starts_with("run [\"tool\", \"a b\", \"c\"] cwd: "));
    assert!(programs[0].contains("wait: forever"));
}

#[test]
fn process_with_redirected_input_waits_for_the_first_result() {
    let mut c = ctx();
    let recorder = with_gateway(&mut c, exec_reply(0, "echo: hi\n", ""));
    let process = must(c.new_object("System.Diagnostics.Process", &[]));
    let info = must(c.prop(&process, "StartInfo"));
    set(&mut c, &info, "FileName", s("cat"));
    set(&mut c, &info, "RedirectStandardInput", b(true));
    set(&mut c, &info, "RedirectStandardOutput", b(true));
    set(&mut c, &process, "StartInfo", info);
    must(c.call(&process, "Start", &[]));
    assert!(recorder.seen().is_empty());
    let input = must(c.prop(&process, "StandardInput"));
    must(c.call(&input, "WriteLine", &[s("hi")]));
    must(c.call(&input, "Close", &[]));
    let stdout = must(c.prop(&process, "StandardOutput"));
    let all = must(c.call(&stdout, "ReadToEnd", &[]));
    assert_eq!(c.text(&all), "echo: hi\n");
    let programs = recorder.seen();
    assert_eq!(programs.len(), 1);
    assert!(programs[0].contains("stdin: \"hi\\n\""));
}

#[test]
fn process_without_redirection_starts_a_job() {
    let mut c = ctx();
    let recorder = with_gateway(
        &mut c,
        reply_with(vec![
            json!({"id": "j7", "pid": 99, "state": "exited", "exit_code": 0}),
        ]),
    );
    let process = must(c.static_call(
        "System.Diagnostics.Process",
        "Start",
        &[s("tool"), s("--flag")],
    ));
    must(c.call(&process, "WaitForExit", &[]));
    let code = must(c.prop(&process, "ExitCode"));
    assert_eq!(c.text(&code), "0");
    let programs = recorder.seen();
    assert!(programs[0].starts_with("run [\"tool\", \"--flag\"]"));
    assert!(programs[0].contains("background: true"));
    assert!(programs[1].starts_with("jobs \"j7\" wait: "));
}

#[test]
fn process_needs_the_engine_and_a_file_name() {
    let mut c = ctx();
    assert!(fails(
        c.static_call("System.Diagnostics.Process", "Start", &[s("tool")]),
        "NotSupported",
    ));
    let process = must(c.new_object("System.Diagnostics.Process", &[]));
    assert!(fails(c.call(&process, "Start", &[]), "InvalidOperation"));
}

#[test]
fn stopwatch_measures_and_resets() {
    let mut c = ctx();
    let watch = must(c.static_call("System.Diagnostics.Stopwatch", "StartNew", &[]));
    let running = must(c.prop(&watch, "IsRunning"));
    assert!(matches!(running, Value::Bool(true)));
    must(c.static_call("System.Threading.Thread", "Sleep", &[i(20)]));
    must(c.call(&watch, "Stop", &[]));
    let ms = must(c.prop(&watch, "ElapsedMilliseconds"));
    match ms {
        Value::Int64(value) => assert!(value >= 15),
        _ => panic!("not a long"),
    }
    must(c.call(&watch, "Reset", &[]));
    let ms = must(c.prop(&watch, "ElapsedMilliseconds"));
    assert_eq!(c.text(&ms), "0");
}

#[test]
fn interlocked_updates_references() {
    let mut c = ctx();
    let cell = new_cell(Value::Int32(5));
    let target = Value::Reference(PsReference { cell: cell.clone() });
    let ty = "System.Threading.Interlocked";
    let up = must(c.static_call(ty, "Increment", std::slice::from_ref(&target)));
    assert_eq!(c.text(&up), "6");
    let added = must(c.static_call(ty, "Add", &[target.clone(), i(10)]));
    assert_eq!(c.text(&added), "16");
    let before = must(c.static_call(ty, "Exchange", &[target.clone(), i(1)]));
    assert_eq!(c.text(&before), "16");
    let swapped = must(c.static_call(ty, "CompareExchange", &[target, i(9), i(1)]));
    assert_eq!(c.text(&swapped), "1");
    assert_eq!(c.text(&cell.read().clone()), "9");
}

#[test]
fn task_helpers() {
    let mut c = ctx();
    let task = must(c.static_call("System.Threading.Tasks.Task", "FromResult", &[i(5)]));
    let result = must(c.prop(&task, "Result"));
    assert_eq!(c.text(&result), "5");
    let status = must(c.prop(&task, "Status"));
    assert_eq!(c.text(&status), "RanToCompletion");
    let all = must(c.static_call(
        "System.Threading.Tasks.Task",
        "WhenAll",
        &[Value::array(vec![task])],
    ));
    let values = must(c.prop(&all, "Result"));
    assert_eq!(say(&mut c, &values), "[5]");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
