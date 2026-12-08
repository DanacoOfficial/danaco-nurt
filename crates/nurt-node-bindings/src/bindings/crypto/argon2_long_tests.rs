// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/argon2_long_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (argon2_long_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use argon2::{Algorithm, Version};

use super::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The inputs of the test vectors of RFC 9106 with `data` bytes 0x04 of
/// associated data.
fn rfc_input(data: usize) -> Argon2Input {
    Argon2Input {
        algorithm: Algorithm::Argon2id,
        version: Version::V0x13,
        message: vec![0x01; 32],
        nonce: vec![0x02; 16],
        parallelism: 4,
        tag_length: 32,
        memory: 32,
        passes: 3,
        secret: vec![0x03; 8],
        associated_data: vec![0x04; data],
    }
}

fn tag(input: &Argon2Input, kind: u64, version: u32) -> String {
    hex(&derive(input, kind, version).unwrap_or_default())
}

#[test]
fn the_vectors_of_rfc_9106_match() {
    let input = rfc_input(12);
    assert_eq!(
        tag(&input, 0, 0x13),
        "512b391b6f1162975371d30919734294f868e3be3984f3c1a13a4db9fabe4acb"
    );
    assert_eq!(
        tag(&input, 1, 0x13),
        "c814d9d1dc7f37aa13f0d77f2494bda1c8de6b016dd388d29952a4c4672b6ce8"
    );
    assert_eq!(
        tag(&input, 2, 0x13),
        "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659"
    );
}

/// Values of OpenSSL 3.5 (`openssl kdf ARGON2*` with `hexad`).
#[test]
fn long_associated_data_matches_openssl() {
    let input = rfc_input(64);
    assert_eq!(
        tag(&input, 0, 0x13),
        "b5a17f828e10ea03e0049eee4f3d3ba9268d564d73f1addb52304d39a97bce97"
    );
    assert_eq!(
        tag(&input, 1, 0x13),
        "ff34e64d4d6d9b3ca9ef0cdb00fc6fde32378e520dc2eec493f24dab3d893281"
    );
    assert_eq!(
        tag(&input, 2, 0x13),
        "a54031ff76d3650dc949a358c4b621d5abab79c9560f159a73281249e3463973"
    );
    assert_eq!(
        tag(&rfc_input(33), 2, 0x13),
        "6d12d74fbd885195196d9605aa5646df57a7a27d367049471e7889038cae558a"
    );
    assert_eq!(
        tag(&rfc_input(1000), 2, 0x13),
        "616a0062c18306b3b15ea0e77bef7aeee94316769170fa2411341e692a7c06a7"
    );
    let version_10 = Argon2Input {
        algorithm: Algorithm::Argon2i,
        version: Version::V0x10,
        message: vec![0x01; 32],
        nonce: vec![0x02; 16],
        parallelism: 2,
        tag_length: 32,
        memory: 64,
        passes: 2,
        secret: Vec::new(),
        associated_data: vec![0x04; 64],
    };
    assert_eq!(
        tag(&version_10, 1, 0x10),
        "95c0a6434ea3184ead7dfbe8fd413d6ce381d130f621052aa485fcbedc759e94"
    );
}

/// The module agrees with the `argon2` crate wherever the crate accepts
/// the inputs, including tags longer than 64 bytes and memory that is not
/// a multiple of four times the lanes.
#[test]
fn short_associated_data_matches_the_crate() {
    for (kind, algorithm) in [
        (0, Algorithm::Argon2d),
        (1, Algorithm::Argon2i),
        (2, Algorithm::Argon2id),
    ] {
        for (version, number) in [(Version::V0x10, 0x10), (Version::V0x13, 0x13)] {
            for (lanes, memory, passes, tag_length) in
                [(1, 8, 1, 16), (3, 37, 2, 100), (2, 64, 3, 65)]
            {
                let input = Argon2Input {
                    algorithm,
                    version,
                    message: b"password".to_vec(),
                    nonce: b"somesalt".to_vec(),
                    parallelism: lanes,
                    tag_length,
                    memory,
                    passes,
                    secret: b"key".to_vec(),
                    associated_data: vec![0x05; 32],
                };
                let expected = super::super::argon2_job::derive(&input).unwrap_or_default();
                assert_eq!(derive(&input, kind, number).unwrap_or_default(), expected);
            }
        }
    }
}

#[test]
fn parameters_outside_rfc_9106_are_refused() {
    let mut input = rfc_input(40);
    input.memory = 31;
    assert!(derive(&input, 2, 0x13).is_none());
    let mut input = rfc_input(40);
    input.nonce = vec![0; 7];
    assert!(derive(&input, 2, 0x13).is_none());
    let mut input = rfc_input(40);
    input.passes = 0;
    assert!(derive(&input, 2, 0x13).is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
