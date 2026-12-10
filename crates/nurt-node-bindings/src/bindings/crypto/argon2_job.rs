// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/argon2_job.rs
// Responsibility:   The Argon2Job of the crypto binding: Argon2d, Argon2i and Argon2id for crypto.argon2 and crypto.subtle.
// Dependencies:     nurt_js, argon2, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Argon2Job`.
//!
//! The job derives the tag of RFC 9106 with the `argon2` crate. The crate keeps
//! the associated data in a fixed buffer of [`MAX_ASSOCIATED_DATA`] bytes, so
//! longer associated data is derived by [`super::argon2_long`], which computes
//! the same function without that limit.

use argon2::{Algorithm, Argon2, AssociatedData, ParamsBuilder, Version};
use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, Value};

use super::jobs::NativeWork;
use super::{data_bytes, keys};
use crate::errors;

/// The longest associated data in bytes that the `argon2` crate accepts.
const MAX_ASSOCIATED_DATA: usize = argon2::Params::MAX_DATA_LEN;

/// `kTypeArgon2d`, `kTypeArgon2i` and `kTypeArgon2id`.
const TYPE_ARGON2D: u32 = 0;
const TYPE_ARGON2I: u32 = 1;

/// The inputs of one derivation.
pub(super) struct Argon2Input {
    pub(super) algorithm: Algorithm,
    pub(super) version: Version,
    pub(super) message: Vec<u8>,
    pub(super) nonce: Vec<u8>,
    pub(super) parallelism: u32,
    pub(super) tag_length: usize,
    pub(super) memory: u32,
    pub(super) passes: u32,
    pub(super) secret: Vec<u8>,
    pub(super) associated_data: Vec<u8>,
}

/// Builds the error of a failed job.
fn failed(message: &str) -> nurt_js::Thrown {
    errors::node_error(ErrorKind::Error, "ERR_CRYPTO_OPERATION_FAILED", message)
}

/// Derives the tag; the error is the message of the failed job.
pub(super) fn derive(input: &Argon2Input) -> Result<Vec<u8>, &'static str> {
    if input.associated_data.len() > MAX_ASSOCIATED_DATA {
        let kind = match input.algorithm {
            Algorithm::Argon2d => 0,
            Algorithm::Argon2i => 1,
            _ => 2,
        };
        let version = match input.version {
            Version::V0x10 => 0x10,
            _ => 0x13,
        };
        return super::argon2_long::derive(input, kind, version).ok_or("Argon2 failed");
    }
    let data = AssociatedData::new(&input.associated_data).map_err(|_| "Argon2 failed")?;
    let mut builder = ParamsBuilder::new();
    builder
        .m_cost(input.memory)
        .t_cost(input.passes)
        .p_cost(input.parallelism)
        .output_len(input.tag_length)
        .data(data);
    let params = builder.build().map_err(|_| "Argon2 failed")?;
    let context = Argon2::new_with_secret(&input.secret, input.algorithm, input.version, params)
        .map_err(|_| "Argon2 failed")?;
    let mut out = Vec::new();
    out.try_reserve_exact(input.tag_length).map_err(|_| "Argon2 failed")?;
    out.resize(input.tag_length, 0);
    context
        .hash_password_into(&input.message, &input.nonce, &mut out)
        .map_err(|_| "Argon2 failed")?;
    Ok(out)
}

/// Converts the value to a 32-bit number.
fn number(scope: &mut dyn Scope, value: Value) -> u32 {
    num_traits::AsPrimitive::<u32>::as_(scope.as_number(value).unwrap_or(0.0))
}

/// Returns the bytes of the value.
fn bytes(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    let undefined = scope.undefined();
    data_bytes(scope, value, undefined)
}

/// `new Argon2Job(mode, message, nonce, parallelism, tagLength, memory,
/// passes, secret, associatedData, type[, version])`; `message` is a
/// `KeyObjectHandle` for `crypto.subtle`.
pub(super) fn argon2_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let message = call.arg(scope, 1);
    let message = match keys::handle_data(scope, message)? {
        Some(data) => data.secret_bytes().to_vec(),
        None => bytes(scope, message)?,
    };
    let nonce = call.arg(scope, 2);
    let nonce = bytes(scope, nonce)?;
    let parallelism = call.arg(scope, 3);
    let parallelism = number(scope, parallelism);
    let tag_length = call.arg(scope, 4);
    let tag_length = number(scope, tag_length) as usize;
    let memory = call.arg(scope, 5);
    let memory = number(scope, memory);
    let passes = call.arg(scope, 6);
    let passes = number(scope, passes);
    let secret = call.arg(scope, 7);
    let secret = bytes(scope, secret)?;
    let associated_data = call.arg(scope, 8);
    let associated_data = bytes(scope, associated_data)?;
    let kind = call.arg(scope, 9);
    let algorithm = match number(scope, kind) {
        TYPE_ARGON2D => Algorithm::Argon2d,
        TYPE_ARGON2I => Algorithm::Argon2i,
        _ => Algorithm::Argon2id,
    };
    let version = call.arg(scope, 10);
    let version = if number(scope, version) == 0x10 { Version::V0x10 } else { Version::V0x13 };
    let input = Argon2Input {
        algorithm,
        version,
        message,
        nonce,
        parallelism,
        tag_length,
        memory,
        passes,
        secret,
        associated_data,
    };
    Ok(Box::new(move |scope| match derive(&input) {
        Ok(out) => scope.new_array_buffer_from_vec(out),
        Err(message) => Err(failed(message)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the hexadecimal text of the bytes for the tests.
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Returns the hash of the test vector of RFC 9106 for the algorithm.
    fn rfc_9106(algorithm: Algorithm) -> String {
        let input = Argon2Input {
            algorithm,
            version: Version::V0x13,
            message: vec![0x01; 32],
            nonce: vec![0x02; 16],
            parallelism: 4,
            tag_length: 32,
            memory: 32,
            passes: 3,
            secret: vec![0x03; 8],
            associated_data: vec![0x04; 12],
        };
        hex(&derive(&input).unwrap())
    }

    /// Covers the case: argon2d matches rfc 9106.
    #[test]
    fn argon2d_matches_rfc_9106() {
        assert_eq!(rfc_9106(Algorithm::Argon2d), "512b391b6f1162975371d30919734294f868e3be3984f3c1a13a4db9fabe4acb");
    }

    /// Covers the case: argon2i matches rfc 9106.
    #[test]
    fn argon2i_matches_rfc_9106() {
        assert_eq!(rfc_9106(Algorithm::Argon2i), "c814d9d1dc7f37aa13f0d77f2494bda1c8de6b016dd388d29952a4c4672b6ce8");
    }

    /// Covers the case: argon2id matches rfc 9106.
    #[test]
    fn argon2id_matches_rfc_9106() {
        assert_eq!(rfc_9106(Algorithm::Argon2id), "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
    }

    /// The value of OpenSSL 3.5 (`openssl kdf ARGON2ID` with 64 bytes of `hexad`).
    #[test]
    fn long_associated_data_is_derived() {
        let input = Argon2Input {
            algorithm: Algorithm::Argon2id,
            version: Version::V0x13,
            message: vec![0x01; 32],
            nonce: vec![0x02; 16],
            parallelism: 4,
            tag_length: 32,
            memory: 32,
            passes: 3,
            secret: vec![0x03; 8],
            associated_data: vec![0x04; 64],
        };
        assert_eq!(hex(&derive(&input).unwrap()), "a54031ff76d3650dc949a358c4b621d5abab79c9560f159a73281249e3463973");
    }

    /// Covers the case: tag may be longer than a digest.
    #[test]
    fn tag_may_be_longer_than_a_digest() {
        let input = Argon2Input {
            algorithm: Algorithm::Argon2id,
            version: Version::V0x13,
            message: b"password".to_vec(),
            nonce: b"somesalt".to_vec(),
            parallelism: 1,
            tag_length: 100,
            memory: 16,
            passes: 1,
            secret: Vec::new(),
            associated_data: Vec::new(),
        };
        let tag = derive(&input).unwrap();
        assert_eq!(tag.len(), 100);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
