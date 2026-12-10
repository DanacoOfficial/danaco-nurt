// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::integrity
// Responsibility:   Subresource integrity strings of tarballs: computation and verification.
// Dependencies:     sha1, sha2, base64, hex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Integrity of tarballs.
//!
//! The registry gives `dist.integrity` as `sha512-<base64>` (several hashes
//! separated by blanks are allowed) and the older `dist.shasum` as hexadecimal
//! SHA-1. A tarball is accepted when the strongest given hash matches.

use base64::Engine as _;
use sha1::Digest as _;

/// The integrity `sha512-<base64>` of `data`.
#[must_use]
pub fn sha512(data: &[u8]) -> String {
    let digest = sha2::Sha512::digest(data);
    format!(
        "sha512-{}",
        base64::engine::general_purpose::STANDARD.encode(digest)
    )
}

/// The hexadecimal SHA-1 of `data`, the `shasum` of npm.
#[must_use]
pub fn sha1_hex(data: &[u8]) -> String {
    hex::encode(sha1::Sha1::digest(data))
}

/// Returns the digest of the data in base64 for the algorithm, or `None` for an unknown algorithm.
fn digest_of(algorithm: &str, data: &[u8]) -> Option<String> {
    let engine = base64::engine::general_purpose::STANDARD;
    match algorithm {
        "sha512" => Some(engine.encode(sha2::Sha512::digest(data))),
        "sha384" => Some(engine.encode(sha2::Sha384::digest(data))),
        "sha256" => Some(engine.encode(sha2::Sha256::digest(data))),
        "sha1" => Some(engine.encode(sha1::Sha1::digest(data))),
        _ => None,
    }
}

/// Returns the rank of the algorithm, where a stronger one is greater.
fn strength(algorithm: &str) -> u8 {
    match algorithm {
        "sha512" => 4,
        "sha384" => 3,
        "sha256" => 2,
        "sha1" => 1,
        _ => 0,
    }
}

/// Whether `data` matches the integrity string `integrity` or, without it,
/// the hexadecimal SHA-1 `shasum`. Neither given accepts the data.
#[must_use]
pub fn verify(data: &[u8], integrity: Option<&str>, shasum: Option<&str>) -> bool {
    if let Some(integrity) = integrity.filter(|text| !text.trim().is_empty()) {
        let strongest = integrity
            .split_whitespace()
            .filter_map(|entry| entry.split_once('-'))
            .filter(|(algorithm, _)| strength(algorithm) > 0)
            .max_by_key(|(algorithm, _)| strength(algorithm));
        if let Some((algorithm, expected)) = strongest {
            let expected = expected.split('?').next().unwrap_or(expected);
            return digest_of(algorithm, data).is_some_and(|actual| actual == expected);
        }
    }
    match shasum.filter(|text| !text.is_empty()) {
        Some(expected) => sha1_hex(data).eq_ignore_ascii_case(expected),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: strongest hash decides.
    #[test]
    fn strongest_hash_decides() {
        let data = b"package";
        let good = sha512(data);
        assert!(verify(data, Some(&good), None));
        assert!(!verify(b"other", Some(&good), None));
        let mixed = format!("sha1-AAAA {good}");
        assert!(verify(data, Some(&mixed), None));
        assert!(verify(data, None, Some(&sha1_hex(data))));
        assert!(!verify(data, None, Some("00")));
        assert!(verify(data, None, None));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
