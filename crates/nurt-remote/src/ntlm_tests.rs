// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-remote/src/ntlm_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (ntlm_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn md4_matches_the_vectors_of_rfc_1320() {
    assert_eq!(hex(&md4(b"")), "31d6cfe0d16ae931b73c59d7e0c089c0");
    assert_eq!(hex(&md4(b"a")), "bde52cb31de33e46245e05fbdbd6fb24");
    assert_eq!(hex(&md4(b"abc")), "a448017aaf21d8525fc10ae87aa6729d");
    assert_eq!(
        hex(&md4(b"message digest")),
        "d9130a8164549fe818874806e1c7014b"
    );
}

#[test]
fn hmac_md5_matches_the_vector_of_rfc_2202() {
    let key = [0x0b_u8; 16];
    assert_eq!(
        hex(&hmac_md5(&key, &[b"Hi ", b"There"])),
        "9294727a3638bb1c13f48ef8158bfc9d"
    );
}

#[test]
fn the_nt_hash_of_password_is_the_known_value() {
    assert_eq!(
        hex(&nt_hash("Password")),
        "a4f49c406510bdcab6824ee7c30fd852"
    );
}

#[test]
fn the_negotiate_message_has_the_signature_and_type_one() {
    let message = negotiate_message();
    assert_eq!(&message[..8], SIGNATURE);
    assert_eq!(message.len(), 32);
    assert_eq!(
        u32::from_le_bytes([message[8], message[9], message[10], message[11]]),
        1
    );
}

fn challenge_message(target_info: &[u8]) -> Vec<u8> {
    let mut message = Vec::new();
    message.extend_from_slice(SIGNATURE);
    message.extend_from_slice(&2_u32.to_le_bytes());
    message.extend_from_slice(&[0; 8]);
    message.extend_from_slice(&OFFERED.to_le_bytes());
    message.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    message.extend_from_slice(&[0; 8]);
    let length = u16::try_from(target_info.len()).unwrap();
    message.extend_from_slice(&length.to_le_bytes());
    message.extend_from_slice(&length.to_le_bytes());
    message.extend_from_slice(&48_u32.to_le_bytes());
    message.extend_from_slice(target_info);
    message
}

#[test]
fn reads_a_challenge_and_refuses_other_bytes() {
    let info = [2, 0, 4, 0, b'D', 0, b'M', 0, 0, 0, 0, 0];
    let challenge = parse_challenge(&challenge_message(&info)).unwrap();
    assert_eq!(challenge.server_challenge, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(challenge.target_info, info);
    assert!(challenge.flags & FLAG_UNICODE != 0);
    assert_eq!(
        parse_challenge(b"short").unwrap_err().code(),
        ErrorCode::Network
    );
    let mut wrong = challenge_message(&info);
    wrong[8] = 3;
    assert!(parse_challenge(&wrong).is_err());
}

#[test]
fn the_authenticate_message_has_the_fields_in_place() {
    let info = [0_u8; 4];
    let challenge = parse_challenge(&challenge_message(&info)).unwrap();
    let identity = Identity {
        user: "User",
        domain: "Domain",
        workstation: "PC",
    };
    let message = authenticate_message(&challenge, &identity, "Password", [0xaa; 8], 0);
    assert_eq!(&message[..8], SIGNATURE);
    assert_eq!(
        u32::from_le_bytes([message[8], message[9], message[10], message[11]]),
        3
    );
    assert_eq!(field(&message, 12).unwrap().len(), 24);
    let nt_response = field(&message, 20).unwrap();
    assert_eq!(nt_response.len(), 16 + 32 + info.len());
    assert_eq!(&nt_response[16..18], &[1, 1]);
    assert_eq!(field(&message, 28).unwrap(), utf16("Domain"));
    assert_eq!(field(&message, 36).unwrap(), utf16("User"));
    assert_eq!(field(&message, 44).unwrap(), utf16("PC"));
    assert!(field(&message, 52).unwrap().is_empty());
}

#[test]
fn the_proof_depends_on_the_password_and_the_challenge() {
    let challenge = parse_challenge(&challenge_message(&[0; 4])).unwrap();
    let identity = Identity {
        user: "u",
        domain: "",
        workstation: "w",
    };
    let first = authenticate_message(&challenge, &identity, "one", [1; 8], 5);
    let second = authenticate_message(&challenge, &identity, "two", [1; 8], 5);
    let again = authenticate_message(&challenge, &identity, "one", [1; 8], 5);
    assert_ne!(first, second);
    assert_eq!(first, again);
}

#[test]
fn converts_the_unix_time_to_the_time_of_windows() {
    assert_eq!(filetime_of(0), 116_444_736_000_000_000);
    assert_eq!(filetime_of(1_000_000_000), 116_444_736_010_000_000);
    assert_eq!(filetime_of(-5), 116_444_736_000_000_000);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
