// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/ml_dsa.rs
// Responsibility:   ML-DSA signatures and their verification with a context string of FIPS 204 through the EVP interface of AWS-LC.
// Dependencies:     aws-lc-sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! ML-DSA signatures with a context string.
//!
//! FIPS 204 (sections 5.2 and 5.3) signs the message together with a context
//! string of up to 255 bytes. The safe interface of `aws-lc-rs` signs with
//! the empty context only, so a signature with a context goes through the EVP
//! interface of AWS-LC (`aws-lc-sys`): the key is made from its seed or its
//! public key, `EVP_PKEY_CTX_set1_signature_context_string` sets the context,
//! and `EVP_DigestSign` or `EVP_DigestVerify` signs or verifies the message.
//! The key, the context and the message are only read; every object of AWS-LC
//! is freed when the call returns, and a failure clears the error queue of the
//! thread.

use std::ptr;

use aws_lc_sys::{EVP_MD_CTX, EVP_PKEY, EVP_PKEY_CTX};

/// The longest context string of FIPS 204.
pub(crate) const MAX_CONTEXT: usize = 255;

/// The NID of the parameter set of ML-DSA at `level` (44, 65 or 87).
fn nid(level: u16) -> i32 {
    match level {
        44 => aws_lc_sys::NID_MLDSA44,
        65 => aws_lc_sys::NID_MLDSA65,
        _ => aws_lc_sys::NID_MLDSA87,
    }
}

/// A key of AWS-LC, freed when dropped.
struct Key(*mut EVP_PKEY);

impl Drop for Key {
    /// Frees the key when the value is dropped.
    #[allow(unsafe_code, reason = "EVP_PKEY_free releases the key that EVP_PKEY_pqdsa_new_raw_* allocated")]
    fn drop(&mut self) {
        // SAFETY: the pointer is a key that this module allocated and owns, or
        // null, which EVP_PKEY_free accepts.
        unsafe { aws_lc_sys::EVP_PKEY_free(self.0) }
    }
}

/// A message digest context of AWS-LC, freed when dropped.
struct Digest(*mut EVP_MD_CTX);

impl Drop for Digest {
    /// Frees the context when the value is dropped.
    #[allow(unsafe_code, reason = "EVP_MD_CTX_free releases the context that EVP_MD_CTX_new allocated")]
    fn drop(&mut self) {
        // SAFETY: the pointer is a context that this module allocated and owns,
        // or null, which EVP_MD_CTX_free accepts.
        unsafe { aws_lc_sys::EVP_MD_CTX_free(self.0) }
    }
}

/// Clears the error queue of AWS-LC after a failed call and returns `None`.
#[allow(unsafe_code, reason = "ERR_clear_error empties the error queue of the calling thread")]
fn failed<T>() -> Option<T> {
    // SAFETY: ERR_clear_error takes no argument and only touches the error
    // queue of the calling thread.
    unsafe { aws_lc_sys::ERR_clear_error() };
    None
}

/// A new message digest context, or `None` when AWS-LC cannot allocate one.
#[allow(unsafe_code, reason = "EVP_MD_CTX_new allocates a context owned by the returned guard")]
fn digest() -> Option<Digest> {
    // SAFETY: EVP_MD_CTX_new takes no argument; the result is owned by the guard.
    let context = Digest(unsafe { aws_lc_sys::EVP_MD_CTX_new() });
    if context.0.is_null() { failed() } else { Some(context) }
}

/// Sets `context` as the context string of the signature operation `operation`.
#[allow(unsafe_code, reason = "the context string is copied by AWS-LC from a slice that outlives the call")]
fn set_context(operation: *mut EVP_PKEY_CTX, context: &[u8]) -> Option<()> {
    // SAFETY: `operation` is the operation context that EVP_DigestSignInit or
    // EVP_DigestVerifyInit returned for a live digest context, and the context
    // string is valid for `context.len()` bytes; AWS-LC copies it.
    let status = unsafe {
        aws_lc_sys::EVP_PKEY_CTX_set1_signature_context_string(operation, context.as_ptr(), context.len())
    };
    if status == 1 { Some(()) } else { failed() }
}

/// The ML-DSA signature of `message` with the context string `context`, made
/// with the private key of the 32-byte `seed` at `level`; `length` is the
/// signature length of the parameter set. `None` when the context is longer
/// than 255 bytes or AWS-LC refuses the key or the operation.
#[allow(unsafe_code, reason = "the EVP interface of AWS-LC signs with a context string")]
pub(crate) fn sign(level: u16, seed: &[u8], context: &[u8], message: &[u8], length: usize) -> Option<Vec<u8>> {
    if context.len() > MAX_CONTEXT {
        return None;
    }
    // SAFETY: the seed is valid for `seed.len()` bytes and only read; the
    // result is owned by the guard.
    let key = Key(unsafe { aws_lc_sys::EVP_PKEY_pqdsa_new_raw_private_key(nid(level), seed.as_ptr(), seed.len()) });
    if key.0.is_null() {
        return failed();
    }
    let digest = digest()?;
    let mut operation: *mut EVP_PKEY_CTX = ptr::null_mut();
    // SAFETY: the digest context and the key are live and owned by their
    // guards; ML-DSA takes no digest and no engine, so both are null. The
    // operation context written to `operation` belongs to the digest context.
    let status = unsafe {
        aws_lc_sys::EVP_DigestSignInit(digest.0, &mut operation, ptr::null(), ptr::null_mut(), key.0)
    };
    if status != 1 || operation.is_null() {
        return failed();
    }
    set_context(operation, context)?;
    let mut signature = vec![0_u8; length];
    let mut written = signature.len();
    // SAFETY: the signature buffer is writable for `written` bytes, the
    // message is valid for `message.len()` bytes, and the digest context was
    // initialized for signing above.
    let status = unsafe {
        aws_lc_sys::EVP_DigestSign(digest.0, signature.as_mut_ptr(), &mut written, message.as_ptr(), message.len())
    };
    if status != 1 || written > signature.len() {
        return failed();
    }
    signature.truncate(written);
    Some(signature)
}

/// Whether `signature` is the ML-DSA signature of `message` with the context
/// string `context` under the public key `public` at `level`. `false` also when
/// the context is longer than 255 bytes or AWS-LC refuses the key.
#[allow(unsafe_code, reason = "the EVP interface of AWS-LC verifies with a context string")]
pub(crate) fn verify(level: u16, public: &[u8], context: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if context.len() > MAX_CONTEXT {
        return false;
    }
    // SAFETY: the public key is valid for `public.len()` bytes and only read;
    // the result is owned by the guard.
    let key = Key(unsafe { aws_lc_sys::EVP_PKEY_pqdsa_new_raw_public_key(nid(level), public.as_ptr(), public.len()) });
    if key.0.is_null() {
        return failed::<()>().is_some();
    }
    let Some(digest) = digest() else { return false };
    let mut operation: *mut EVP_PKEY_CTX = ptr::null_mut();
    // SAFETY: the digest context and the key are live and owned by their
    // guards; ML-DSA takes no digest and no engine, so both are null.
    let status = unsafe {
        aws_lc_sys::EVP_DigestVerifyInit(digest.0, &mut operation, ptr::null(), ptr::null_mut(), key.0)
    };
    if status != 1 || operation.is_null() || set_context(operation, context).is_none() {
        return failed::<()>().is_some();
    }
    // SAFETY: the signature and the message are valid for their lengths and
    // only read; the digest context was initialized for verification above.
    let status = unsafe {
        aws_lc_sys::EVP_DigestVerify(digest.0, signature.as_ptr(), signature.len(), message.as_ptr(), message.len())
    };
    if status == 1 { true } else { failed::<()>().is_some() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed seed of a test key.
    const SEED: [u8; 32] = [7; 32];

    /// The public key of `SEED` at `level`, through the safe interface.
    fn public(level: u16) -> Vec<u8> {
        use aws_lc_rs::signature::KeyPair;
        let algorithm = match level {
            44 => &aws_lc_rs::signature::ML_DSA_44_SIGNING,
            65 => &aws_lc_rs::signature::ML_DSA_65_SIGNING,
            _ => &aws_lc_rs::signature::ML_DSA_87_SIGNING,
        };
        let pair = aws_lc_rs::signature::PqdsaKeyPair::from_seed(algorithm, &SEED);
        pair.map(|pair| pair.public_key().as_ref().to_vec()).unwrap_or_default()
    }

    /// The signature length of the parameter set at `level`.
    fn length(level: u16) -> usize {
        match level {
            44 => 2420,
            65 => 3309,
            _ => 4627,
        }
    }

    /// Covers the case: a signature with a context verifies only with that context.
    #[test]
    fn a_signature_with_a_context_verifies_only_with_that_context() {
        for level in [44, 65, 87] {
            let signature = sign(level, &SEED, b"context", b"message", length(level)).unwrap_or_default();
            assert_eq!(signature.len(), length(level));
            let key = public(level);
            assert!(verify(level, &key, b"context", b"message", &signature));
            assert!(!verify(level, &key, b"other", b"message", &signature));
            assert!(!verify(level, &key, b"", b"message", &signature));
            assert!(!verify(level, &key, b"context", b"other", &signature));
        }
    }

    /// Covers the case: the empty context agrees with the safe interface.
    #[test]
    fn the_empty_context_agrees_with_the_safe_interface() {
        let signature = sign(65, &SEED, b"", b"message", length(65)).unwrap_or_default();
        let verifier = aws_lc_rs::signature::UnparsedPublicKey::new(&aws_lc_rs::signature::ML_DSA_65, public(65));
        assert!(verifier.verify(b"message", &signature).is_ok());
    }

    /// Covers the case: a context of 255 bytes is accepted and a longer one is refused.
    #[test]
    fn a_context_of_255_bytes_is_accepted_and_a_longer_one_is_refused() {
        let longest = [1_u8; MAX_CONTEXT];
        let signature = sign(44, &SEED, &longest, b"message", length(44)).unwrap_or_default();
        assert!(verify(44, &public(44), &longest, b"message", &signature));
        let longer = [1_u8; MAX_CONTEXT + 1];
        assert_eq!(sign(44, &SEED, &longer, b"message", length(44)), None);
        assert!(!verify(44, &public(44), &longer, b"message", &signature));
    }

    /// Covers the case: a wrong public key is refused.
    #[test]
    fn a_wrong_public_key_is_refused() {
        assert!(!verify(44, &[0_u8; 3], b"context", b"message", &[0_u8; 2420]));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
