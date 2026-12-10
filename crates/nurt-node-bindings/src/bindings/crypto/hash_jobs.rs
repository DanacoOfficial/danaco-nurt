// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/hash_jobs.rs
// Responsibility:   The digest jobs of the crypto binding: HashJob, KmacJob, TurboShakeJob and KangarooTwelveJob.
// Dependencies:     nurt_js, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Digest jobs of `crypto.subtle`.
//!
//! | Job | Arguments after the mode |
//! |---|---|
//! | `HashJob` | name, data, output length in bits, function name, customization |
//! | `KmacJob` | sign mode, key, name, customization, output length in bits, data, signature |
//! | `TurboShakeJob` | name, domain separation, output length in bytes, data |
//! | `KangarooTwelveJob` | name, customization, output length in bytes, data |

use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, Value, ValueKind};

use super::jobs::NativeWork;
use super::keccak::{self, Strength};
use super::{Digest, allocation_failed, check_output_length, cipher, data_bytes, finish_digest, keys};
use crate::errors;

/// The bytes of an optional buffer argument; `undefined` and `null` give an
/// empty list.
pub(super) fn optional_bytes(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    if matches!(scope.kind(value), ValueKind::Undefined | ValueKind::Null) {
        return Ok(Vec::new());
    }
    let undefined = scope.undefined();
    data_bytes(scope, value, undefined)
}

/// Returns the bytes of the value.
fn bytes(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    let undefined = scope.undefined();
    data_bytes(scope, value, undefined)
}

/// Returns the number of the value, if it is one.
fn number(scope: &mut dyn Scope, value: Value) -> Option<f64> {
    match scope.kind(value) {
        ValueKind::Number => scope.as_number(value),
        _ => None,
    }
}

/// The length in bytes of an output length given in bits.
fn bytes_of_bits(bits: f64) -> usize {
    num_traits::AsPrimitive::<usize>::as_((bits.max(0.0) / 8.0).ceil())
}

/// Returns the strength of the algorithm with the prefix.
fn strength_of(name: &str, prefix: &str) -> Option<Strength> {
    let lower = name.to_ascii_lowercase();
    match lower.strip_prefix(prefix)? {
        "128" => Some(Strength::Bits128),
        "256" => Some(Strength::Bits256),
        _ => None,
    }
}

/// Builds the error of an unsupported algorithm.
fn unsupported_algorithm(name: &str) -> nurt_js::Thrown {
    errors::node_error(ErrorKind::Error, "ERR_CRYPTO_INVALID_DIGEST", format!("Invalid digest: {name}"))
}

/// `new HashJob(mode, algorithm, data[, outputLength, functionName,
/// customization])`; the output length is in bits.
pub(super) fn hash_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let data = call.arg(scope, 2);
    let data = bytes(scope, data)?;
    let length = call.arg(scope, 3);
    let length = number(scope, length).map(bytes_of_bits);
    let function_name = call.arg(scope, 4);
    let function_name = optional_bytes(scope, function_name)?;
    let customization = call.arg(scope, 5);
    let customization = optional_bytes(scope, customization)?;
    let Some(mut digest) = Digest::new_customized(&name, &function_name, &customization) else {
        return Err(errors::node_error(ErrorKind::Error, "ERR_OSSL_EVP_UNSUPPORTED", "Digest method not supported"));
    };
    check_output_length(&digest, length)?;
    Ok(Box::new(move |scope| {
        digest.update(&data);
        scope.new_array_buffer_from_vec(finish_digest(digest, length)?)
    }))
}

/// `new KmacJob(mode, signMode, key, algorithm, customization, outputLength,
/// data[, signature])`; the output length is in bits.
pub(super) fn kmac_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let sign_mode = call.arg(scope, 1);
    let verify = scope.as_number(sign_mode) == Some(1.0);
    let key = call.arg(scope, 2);
    let key = keys::handle_data(scope, key)?
        .ok_or_else(|| errors::invalid_arg_type(scope, "key", &["KeyObjectHandle"], key))?
        .secret_bytes()
        .to_vec();
    let name = call.arg(scope, 3);
    let name = scope.to_rust_string(name)?;
    let Some(strength) = strength_of(&name, "kmac") else {
        return Err(unsupported_algorithm(&name));
    };
    let customization = call.arg(scope, 4);
    let customization = optional_bytes(scope, customization)?;
    let length = call.arg(scope, 5);
    let length = number(scope, length).map_or(0, bytes_of_bits);
    let data = call.arg(scope, 6);
    let data = bytes(scope, data)?;
    let signature = call.arg(scope, 7);
    let signature = match scope.kind(signature) {
        ValueKind::Undefined | ValueKind::Null => None,
        _ => Some(bytes(scope, signature)?),
    };
    Ok(Box::new(move |scope| {
        let tag = keccak::kmac(strength, &key, &data, &customization, length).ok_or_else(allocation_failed)?;
        if verify {
            let valid = !tag.is_empty()
                && signature.is_some_and(|signature| cipher::constant_time_equal(&signature, &tag));
            Ok(scope.boolean(valid))
        } else {
            scope.new_array_buffer_from_vec(tag)
        }
    }))
}

/// `new TurboShakeJob(mode, algorithm, domainSeparation, outputLength, data)`;
/// the output length is in bytes.
pub(super) fn turboshake_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let Some(strength) = strength_of(&name, "turboshake") else {
        return Err(unsupported_algorithm(&name));
    };
    let domain = call.arg(scope, 2);
    let domain = number(scope, domain).unwrap_or(f64::from(0x1f_u8));
    if !(1.0..=127.0).contains(&domain) {
        return Err(errors::node_error(
            ErrorKind::RangeError,
            "ERR_OUT_OF_RANGE",
            "TurboShakeParams.domainSeparation must be in range 0x01-0x7f",
        ));
    }
    let domain = num_traits::AsPrimitive::<u8>::as_(domain);
    let length = call.arg(scope, 3);
    let length = number(scope, length).map_or(0, |length| num_traits::AsPrimitive::<usize>::as_(length.max(0.0)));
    let data = call.arg(scope, 4);
    let data = bytes(scope, data)?;
    Ok(Box::new(move |scope| {
        let out = keccak::turboshake(strength, &data, domain, length).ok_or_else(allocation_failed)?;
        scope.new_array_buffer_from_vec(out)
    }))
}

/// `new KangarooTwelveJob(mode, algorithm, customization, outputLength,
/// data)`; the output length is in bytes.
pub(super) fn kangaroo_twelve_job(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<NativeWork> {
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let strength = match name.to_ascii_lowercase().as_str() {
        "kt128" => Strength::Bits128,
        "kt256" => Strength::Bits256,
        _ => return Err(unsupported_algorithm(&name)),
    };
    let customization = call.arg(scope, 2);
    let customization = optional_bytes(scope, customization)?;
    let length = call.arg(scope, 3);
    let length = number(scope, length).map_or(0, |length| num_traits::AsPrimitive::<usize>::as_(length.max(0.0)));
    let data = call.arg(scope, 4);
    let data = bytes(scope, data)?;
    Ok(Box::new(move |scope| {
        let out = keccak::kangaroo_twelve(strength, &data, &customization, length).ok_or_else(allocation_failed)?;
        scope.new_array_buffer_from_vec(out)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: output lengths in bits round up to bytes.
    #[test]
    fn output_lengths_in_bits_round_up_to_bytes() {
        assert_eq!(bytes_of_bits(0.0), 0);
        assert_eq!(bytes_of_bits(7.0), 1);
        assert_eq!(bytes_of_bits(8.0), 1);
        assert_eq!(bytes_of_bits(256.0), 32);
        assert_eq!(bytes_of_bits(-8.0), 0);
    }

    /// Covers the case: strengths follow the algorithm names.
    #[test]
    fn strengths_follow_the_algorithm_names() {
        assert_eq!(strength_of("KMAC128", "kmac"), Some(Strength::Bits128));
        assert_eq!(strength_of("kmac256", "kmac"), Some(Strength::Bits256));
        assert_eq!(strength_of("TurboSHAKE256", "turboshake"), Some(Strength::Bits256));
        assert_eq!(strength_of("KMAC512", "kmac"), None);
        assert_eq!(strength_of("HMAC", "kmac"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
