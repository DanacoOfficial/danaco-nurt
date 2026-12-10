// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/tests.rs
// Responsibility:   Tests of the TLS engine: handshakes between a client and a server session over buffers.
// Dependencies:     rcgen, crate::tls
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the TLS engine.
//!
//! A client session and a server session exchange their output buffers until
//! both are quiet; no socket is used.

#![allow(
    clippy::expect_used,
    reason = "a failed set-up step must fail the test with its message"
)]

use std::cell::RefCell;
use std::rc::Rc;

use crate::tls::context::ContextData;
use crate::tls::session::{
    CLIENT_HELLO, FAILED, HANDSHAKE_DONE, PEER_CLOSED, Session, SharedContext,
};

struct Identity {
    certificate: String,
    key: String,
}

fn identity(names: &[&str]) -> Identity {
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let generated = rcgen::generate_simple_self_signed(names).expect("a self-signed certificate");
    Identity {
        certificate: generated.cert.pem(),
        key: generated.signing_key.serialize_pem(),
    }
}

fn server_context(identity: &Identity) -> SharedContext {
    let mut data = ContextData::new();
    data.set_cert(identity.certificate.as_bytes())
        .expect("the certificate loads");
    data.set_key(identity.key.as_bytes(), None)
        .expect("the key loads");
    Rc::new(RefCell::new(data))
}

fn client_context(trusted: Option<&Identity>) -> SharedContext {
    let mut data = ContextData::new();
    if let Some(identity) = trusted {
        data.add_ca(identity.certificate.as_bytes())
            .expect("the certificate is trusted");
    }
    Rc::new(RefCell::new(data))
}

/// Moves the output of each side to the other until both are quiet. Returns the
/// accumulated flags of the client and the server.
fn pump(client: &mut Session, server: &mut Session) -> (u32, u32) {
    let (mut client_flags, mut server_flags) = (client.start(), 0);
    for _ in 0..16 {
        let to_server = client.take_output();
        let mut moved = !to_server.is_empty();
        if moved {
            server_flags |= server.feed(&to_server);
        }
        let to_client = server.take_output();
        if !to_client.is_empty() {
            moved = true;
            client_flags |= client.feed(&to_client);
        }
        if !moved {
            break;
        }
    }
    (client_flags, server_flags)
}

#[test]
fn handshake_exchanges_data_and_negotiates_alpn() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    server.set_alpn(vec![b"h2".to_vec(), b"http/1.1".to_vec()]);
    let mut client = Session::new(client_context(Some(&identity)), false);
    client.set_servername("localhost");
    client.set_alpn(vec![b"http/1.1".to_vec()]);
    let (client_flags, server_flags) = pump(&mut client, &mut server);
    assert_ne!(client_flags & HANDSHAKE_DONE, 0, "the client finishes");
    assert_ne!(server_flags & HANDSHAKE_DONE, 0, "the server finishes");
    assert!(
        client.verify_failure().is_none(),
        "the trusted certificate verifies"
    );
    assert_eq!(client.alpn_protocol().as_deref(), Some(&b"http/1.1"[..]));
    assert_eq!(server.servername(), Some("localhost"));
    assert!(matches!(client.protocol(), Some("TLSv1.3" | "TLSv1.2")));
    assert!(client.cipher().is_some());
    assert_eq!(client.peer_certificates().len(), 1);
    client.write_plain(b"ping");
    let to_server = client.take_output();
    server.feed(&to_server);
    assert_eq!(server.take_plain(), b"ping");
    server.write_plain(b"pong");
    let to_client = server.take_output();
    client.feed(&to_client);
    assert_eq!(client.take_plain(), b"pong");
}

#[test]
fn untrusted_certificate_is_reported_with_the_name_of_openssl() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    let mut client = Session::new(client_context(None), false);
    client.set_servername("localhost");
    let (client_flags, _) = pump(&mut client, &mut server);
    assert_ne!(
        client_flags & HANDSHAKE_DONE,
        0,
        "the handshake still completes"
    );
    let failure = client.verify_failure().expect("the chain is not trusted");
    assert_eq!(failure.code, "DEPTH_ZERO_SELF_SIGNED_CERT");
}

#[test]
fn trusted_ca_certificate_used_as_end_entity_is_accepted() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    let mut client = Session::new(client_context(Some(&identity)), false);
    client.set_servername("localhost");
    pump(&mut client, &mut server);
    assert!(client.verify_failure().is_none());
}

#[test]
fn server_context_follows_the_client_hello_callback() {
    let default = identity(&["default.local"]);
    let selected = identity(&["selected.local"]);
    let mut server = Session::new(server_context(&default), true);
    server.set_cert_callback(true);
    let mut client = Session::new(client_context(Some(&selected)), false);
    client.set_servername("selected.local");
    let mut client_flags = client.start();
    let mut server_flags = server.feed(&client.take_output());
    assert_ne!(
        server_flags & CLIENT_HELLO,
        0,
        "the server waits for the context"
    );
    assert_eq!(server.servername(), Some("selected.local"));
    server.set_sni_context(server_context(&selected));
    server_flags |= server.client_hello_done();
    for _ in 0..8 {
        let to_client = server.take_output();
        if !to_client.is_empty() {
            client_flags |= client.feed(&to_client);
        }
        let to_server = client.take_output();
        if !to_server.is_empty() {
            server_flags |= server.feed(&to_server);
        }
    }
    assert_ne!(client_flags & HANDSHAKE_DONE, 0);
    assert_ne!(server_flags & HANDSHAKE_DONE, 0);
    assert!(
        client.verify_failure().is_none(),
        "the selected certificate is the one trusted"
    );
}

/// Runs a handshake of a server that waits for the choice of the protocol
/// after the ClientHello: `choose` gets the wire form of the offered protocols.
/// Returns the client, the server and their flags.
fn alpn_callback_handshake(
    offered: &[&[u8]],
    choose: impl FnOnce(&[u8]) -> Option<usize>,
) -> (Session, Session, u32, u32) {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    server.set_alpn_callback(true);
    let mut client = Session::new(client_context(Some(&identity)), false);
    client.set_servername("localhost");
    client.set_alpn(offered.iter().map(|name| name.to_vec()).collect());
    let mut client_flags = client.start();
    let mut server_flags = server.feed(&client.take_output());
    assert_ne!(
        server_flags & CLIENT_HELLO,
        0,
        "the server waits for a choice"
    );
    let wire = server
        .client_alpn_wire()
        .expect("the client offers protocols");
    server.select_alpn(choose(&wire));
    server_flags |= server.client_hello_done();
    for _ in 0..8 {
        let to_client = server.take_output();
        if !to_client.is_empty() {
            client_flags |= client.feed(&to_client);
        }
        let to_server = client.take_output();
        if !to_server.is_empty() {
            server_flags |= server.feed(&to_server);
        }
    }
    (client, server, client_flags, server_flags)
}

#[test]
fn alpn_callback_chooses_among_the_offered_protocols() {
    let (client, server, client_flags, server_flags) =
        alpn_callback_handshake(&[b"h2", b"http/1.1"], |wire| {
            assert_eq!(wire, b"\x02h2\x08http/1.1");
            Some(3)
        });
    assert_ne!(client_flags & HANDSHAKE_DONE, 0);
    assert_ne!(server_flags & HANDSHAKE_DONE, 0);
    assert_eq!(client.alpn_protocol().as_deref(), Some(&b"http/1.1"[..]));
    assert_eq!(server.alpn_protocol().as_deref(), Some(&b"http/1.1"[..]));
}

#[test]
fn alpn_callback_that_returns_nothing_rejects_the_protocols() {
    let (client, server, client_flags, server_flags) =
        alpn_callback_handshake(&[b"h2", b"http/1.1"], |_| None);
    assert_ne!(server_flags & FAILED, 0, "the server fails the handshake");
    assert_eq!(client_flags & HANDSHAKE_DONE, 0);
    assert_eq!(
        server.failure().map(|failure| failure.code.as_str()),
        Some("ERR_SSL_TLSV1_ALERT_NO_APPLICATION_PROTOCOL")
    );
    assert!(client.alpn_protocol().is_none());
}

#[test]
fn alpn_callback_is_not_asked_when_the_client_offers_no_protocol() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    server.set_alpn_callback(true);
    let mut client = Session::new(client_context(Some(&identity)), false);
    client.set_servername("localhost");
    let (client_flags, server_flags) = pump(&mut client, &mut server);
    assert_eq!(server_flags & CLIENT_HELLO, 0);
    assert_ne!(client_flags & HANDSHAKE_DONE, 0);
    assert!(server.client_alpn_wire().is_none());
}

#[test]
fn close_notify_reaches_the_peer() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    let mut client = Session::new(client_context(Some(&identity)), false);
    client.set_servername("localhost");
    pump(&mut client, &mut server);
    client.shutdown();
    let flags = server.feed(&client.take_output());
    assert_ne!(flags & PEER_CLOSED, 0);
}

#[test]
fn plain_text_on_a_tls_server_fails_with_wrong_version_number() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    let flags = server.feed(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_ne!(flags & FAILED, 0);
    assert_eq!(
        server.failure().map(|failure| failure.code.as_str()),
        Some("ERR_SSL_WRONG_VERSION_NUMBER")
    );
}

#[test]
fn cipher_list_restricts_the_suites() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    let mut client_data = ContextData::new();
    client_data
        .add_ca(identity.certificate.as_bytes())
        .expect("trusted");
    client_data.set_versions(None, Some(0x0303));
    client_data.set_cipher_list("ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES128-GCM-SHA256");
    let mut client = Session::new(Rc::new(RefCell::new(client_data)), false);
    client.set_servername("localhost");
    pump(&mut client, &mut server);
    assert_eq!(client.protocol(), Some("TLSv1.2"));
    let cipher = client.cipher().expect("a negotiated suite");
    assert!(
        cipher.0.ends_with("AES128-GCM-SHA256"),
        "negotiated {cipher:?}"
    );
}

/// The key exchange of a TLS 1.2 handshake is an elliptic curve that Node.js
/// names, with its size in bits; there is none before the handshake.
#[test]
fn the_key_exchange_of_a_handshake_is_described_like_node() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    let mut client_data = ContextData::new();
    client_data
        .add_ca(identity.certificate.as_bytes())
        .expect("trusted");
    client_data.set_versions(None, Some(0x0303));
    let mut client = Session::new(Rc::new(RefCell::new(client_data)), false);
    client.set_servername("localhost");
    assert_eq!(client.key_exchange(), None);
    pump(&mut client, &mut server);
    let (kind, name, size) = client.key_exchange().expect("a negotiated group");
    assert_eq!(kind, "ECDH");
    assert!(
        matches!(name, Some("X25519" | "prime256v1" | "secp384r1")),
        "{name:?}"
    );
    assert!(size >= 253);
}

/// The length of exported keying material is an integer from 1 to 65535; a
/// fraction, `NaN`, an infinity, zero, a negative number and a larger number
/// are refused before any memory is reserved.
#[test]
fn keying_material_length_is_bounded() {
    use crate::tls::engine::{LengthError, MAX_KEYING_MATERIAL, check_keying_length};

    assert_eq!(check_keying_length(1.0), Ok(1));
    assert_eq!(check_keying_length(32.0), Ok(32));
    assert_eq!(check_keying_length(MAX_KEYING_MATERIAL), Ok(65_535));
    for refused in [0.0, -1.0, 65_536.0, 4_294_967_296.0] {
        assert_eq!(check_keying_length(refused), Err(LengthError::OutOfRange));
    }
    for refused in [1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(check_keying_length(refused), Err(LengthError::NotInteger));
    }
}

/// Both sides of an established session derive the same keying material, and
/// a session without a finished handshake derives none.
#[test]
fn keying_material_is_equal_on_both_sides_after_the_handshake() {
    let identity = identity(&["localhost"]);
    let mut server = Session::new(server_context(&identity), true);
    let mut client = Session::new(client_context(Some(&identity)), false);
    client.set_servername("localhost");
    assert_eq!(client.export_keying_material(32, b"label", None), None);
    pump(&mut client, &mut server);
    let from_client = client.export_keying_material(32, b"EXPERIMENTAL label", Some(b"context"));
    let from_server = server.export_keying_material(32, b"EXPERIMENTAL label", Some(b"context"));
    assert_eq!(from_client.as_ref().map(Vec::len), Some(32));
    assert_eq!(from_client, from_server);
    let other = client.export_keying_material(32, b"EXPERIMENTAL label", None);
    assert_ne!(from_client, other);
}

/// A PKCS#12 bundle gives a context the key and the certificate of a server
/// that a client trusts, and a wrong passphrase ends as a MAC failure.
#[test]
fn a_pkcs12_bundle_sets_the_identity_of_a_server() {
    use p12_keystore::{Certificate, KeyStore, KeyStoreEntry, PrivateKey, PrivateKeyChain};

    let generated = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
        .expect("a self-signed certificate");
    let key = PrivateKey::from_der(&generated.signing_key.serialize_der()).expect("a key");
    let certificate = Certificate::from_der(generated.cert.der()).expect("a certificate");
    let mut store = KeyStore::new();
    store.add_entry(
        "server",
        KeyStoreEntry::PrivateKeyChain(PrivateKeyChain::new(b"id".as_slice(), key, [certificate])),
    );
    let bundle = store.writer("secret").write().expect("a bundle");

    let wrong = crate::tls::pkcs12::parse(&bundle, "other")
        .err()
        .expect("a failure");
    assert_eq!(wrong.code, "ERR_OSSL_PKCS12_MAC_VERIFY_FAILURE");
    let mut data = ContextData::new();
    data.set_bundle(crate::tls::pkcs12::parse(&bundle, "secret").expect("the bundle opens"))
        .expect("the bundle loads");
    let identity = Identity {
        certificate: generated.cert.pem(),
        key: generated.signing_key.serialize_pem(),
    };
    let mut server = Session::new(Rc::new(RefCell::new(data)), true);
    let mut client = Session::new(client_context(Some(&identity)), false);
    client.set_servername("localhost");
    let (client_flags, _) = pump(&mut client, &mut server);
    assert_ne!(client_flags & HANDSHAKE_DONE, 0);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
