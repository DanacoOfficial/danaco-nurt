// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings::bindings::crypto::keys::tests
// Responsibility:   Tests of keys.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Covers the case: pem blocks keep their headers.
#[test]
fn pem_blocks_keep_their_headers() {
    let text = "x\n-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nAAEC\n-----END RSA PRIVATE KEY-----\n";
    let block = parse_pem(text).unwrap();
    assert_eq!(block.label, "RSA PRIVATE KEY");
    assert_eq!(block.headers.len(), 2);
    assert_eq!(block.bytes, vec![0, 1, 2]);
}

/// Covers the case: ed25519 keys round trip through pkcs8 and spki.
#[test]
fn ed25519_keys_round_trip_through_pkcs8_and_spki() {
    let key = ed25519_from_seed([7; 32]);
    let private = pkcs8_der(&key).unwrap();
    let parsed = parse_pkcs8_der(&private).unwrap();
    assert_eq!(spki_der(&parsed), spki_der(&key));
    let public = parse_spki_der(&spki_der(&key)).unwrap();
    assert!(!public.is_private());
}

/// Covers the case: ec keys round trip through sec1.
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

/// Covers the case: pbes2 round trips.
#[test]
fn pbes2_round_trips() {
    let key = ed25519_from_seed([9; 32]);
    let info = pkcs8_der(&key).unwrap();
    let encrypted = pbes2_encrypt(&info, "aes-256-cbc", b"top secret").unwrap();
    assert_eq!(pbes2_decrypt(&encrypted, b"top secret").unwrap(), info);
    assert!(pbes2_decrypt(&encrypted, b"wrong").is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
