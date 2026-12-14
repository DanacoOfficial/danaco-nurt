// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::ntlm
// Responsibility:   The client side of NTLM version 2 authentication of an HTTP connection.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The client side of NTLM version 2 authentication of an HTTP connection.
//!
//! The exchange has three messages (`[MS-NLMP]`): the client sends a
//! negotiate message, the server answers with a challenge, and the client
//! answers with an authenticate message that proves knowledge of the password
//! without sending it. The messages travel in the header `Authorization:
//! Negotiate` and `WWW-Authenticate: Negotiate`, base64 encoded. The messages
//! of this module carry no signing and no sealing, so the connection must be
//! protected by TLS.

use md5::{Digest, Md5};
use nurt_contracts::error::{Error, ErrorCode, Result};

/// Signature that starts every NTLM message.
const SIGNATURE: &[u8; 8] = b"NTLMSSP\0";

const FLAG_UNICODE: u32 = 0x0000_0001;
const FLAG_REQUEST_TARGET: u32 = 0x0000_0004;
const FLAG_NTLM: u32 = 0x0000_0200;
const FLAG_ALWAYS_SIGN: u32 = 0x0000_8000;
const FLAG_EXTENDED_SESSION_SECURITY: u32 = 0x0008_0000;
const FLAG_TARGET_INFO: u32 = 0x0080_0000;
const FLAG_128: u32 = 0x2000_0000;
const FLAG_56: u32 = 0x8000_0000;

/// The flags that the client offers and keeps from the challenge.
const OFFERED: u32 = FLAG_UNICODE
    | FLAG_REQUEST_TARGET
    | FLAG_NTLM
    | FLAG_ALWAYS_SIGN
    | FLAG_EXTENDED_SESSION_SECURITY
    | FLAG_TARGET_INFO
    | FLAG_128
    | FLAG_56;

/// Seconds between 1601-01-01 and 1970-01-01.
const EPOCH_DIFFERENCE_SECONDS: u64 = 11_644_473_600;

/// The challenge of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Challenge {
    /// Flags that the server chose.
    pub(crate) flags: u32,
    /// Eight bytes that the client has to answer.
    pub(crate) server_challenge: [u8; 8],
    /// The list of attributes of the server (`AV_PAIR`s), with its end mark.
    pub(crate) target_info: Vec<u8>,
}

/// MD4 of `input` (RFC 1320).
///
/// ```
/// let digest = nurt_remote::ntlm::md4(b"abc");
/// assert_eq!(digest[0], 0xa4);
/// assert_eq!(digest[15], 0x9d);
/// ```
#[must_use]
pub fn md4(input: &[u8]) -> [u8; 16] {
    const SHIFTS_1: [u32; 4] = [3, 7, 11, 19];
    const SHIFTS_2: [u32; 4] = [3, 5, 9, 13];
    const SHIFTS_3: [u32; 4] = [3, 9, 11, 15];
    const ORDER_2: [usize; 16] = [0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15];
    const ORDER_3: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut data = input.to_vec();
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&(input.len() as u64).wrapping_mul(8).to_le_bytes());
    for chunk in data.chunks(64) {
        let mut x = [0_u32; 16];
        for (word, bytes) in x.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let [mut a, mut b, mut c, mut d] = state;
        for (word, shift) in x.iter().zip(SHIFTS_1.iter().cycle()) {
            let f = (b & c) | (!b & d);
            let t = a.wrapping_add(f).wrapping_add(*word).rotate_left(*shift);
            (a, d, c, b) = (d, c, b, t);
        }
        for (index, shift) in ORDER_2.iter().zip(SHIFTS_2.iter().cycle()) {
            let g = (b & c) | (b & d) | (c & d);
            let t = a
                .wrapping_add(g)
                .wrapping_add(x.get(*index).copied().unwrap_or_default())
                .wrapping_add(0x5a82_7999)
                .rotate_left(*shift);
            (a, d, c, b) = (d, c, b, t);
        }
        for (index, shift) in ORDER_3.iter().zip(SHIFTS_3.iter().cycle()) {
            let h = b ^ c ^ d;
            let t = a
                .wrapping_add(h)
                .wrapping_add(x.get(*index).copied().unwrap_or_default())
                .wrapping_add(0x6ed9_eba1)
                .rotate_left(*shift);
            (a, d, c, b) = (d, c, b, t);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }
    let mut out = [0_u8; 16];
    for (bytes, word) in out.chunks_mut(4).zip(state) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    out
}

/// Encodes the text as UTF-16 little endian bytes.
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// The NT hash of a password: MD4 of the password in UTF-16 little endian.
///
/// ```
/// let hash = nurt_remote::ntlm::nt_hash("Password");
/// assert_eq!(hash[0], 0xa4);
/// assert_eq!(hash[15], 0x52);
/// ```
#[must_use]
pub fn nt_hash(password: &str) -> [u8; 16] {
    md4(&utf16(password))
}

/// HMAC-MD5 (RFC 2104) of the parts joined, with a key of at most 64 bytes.
fn hmac_md5(key: &[u8], parts: &[&[u8]]) -> [u8; 16] {
    let mut block = [0_u8; 64];
    for (target, byte) in block.iter_mut().zip(key) {
        *target = *byte;
    }
    let mut inner = Md5::new();
    inner.update(block.map(|byte| byte ^ 0x36));
    for part in parts {
        inner.update(part);
    }
    let mut outer = Md5::new();
    outer.update(block.map(|byte| byte ^ 0x5c));
    outer.update(inner.finalize());
    let mut out = [0_u8; 16];
    out.copy_from_slice(&outer.finalize());
    out
}

/// The negotiate message, the first of the exchange.
#[must_use]
pub(crate) fn negotiate_message() -> Vec<u8> {
    let mut message = Vec::with_capacity(32);
    message.extend_from_slice(SIGNATURE);
    message.extend_from_slice(&1_u32.to_le_bytes());
    message.extend_from_slice(&OFFERED.to_le_bytes());
    message.extend_from_slice(&[0; 8]);
    message.extend_from_slice(&[0; 8]);
    message
}

/// Builds the error for an NTLM challenge that is not valid.
fn malformed(what: &str) -> Error {
    Error::new(
        ErrorCode::Network,
        format!("the NTLM challenge of the server is not valid: {what}"),
    )
}

/// Reads the field whose header of eight bytes is at the position.
fn field(message: &[u8], at: usize) -> Result<&[u8]> {
    let header: [u8; 8] = message
        .get(at..at + 8)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| malformed("it is too short"))?;
    let length = usize::from(u16::from_le_bytes([header[0], header[1]]));
    let offset = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    message
        .get(offset..offset.saturating_add(length))
        .ok_or_else(|| malformed("a field is outside the message"))
}

/// Reads the challenge message.
///
/// # Errors
///
/// `E_NETWORK` when the bytes are not a challenge message.
pub(crate) fn parse_challenge(message: &[u8]) -> Result<Challenge> {
    let head: [u8; 32] = match message
        .get(..32)
        .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
    {
        Some(head) if message.len() >= 48 && head.starts_with(SIGNATURE) => head,
        _ => return Err(malformed("it does not start with the NTLM signature")),
    };
    if u32::from_le_bytes([head[8], head[9], head[10], head[11]]) != 2 {
        return Err(malformed("it is not a challenge message"));
    }
    let flags = u32::from_le_bytes([head[20], head[21], head[22], head[23]]);
    let mut server_challenge = [0_u8; 8];
    server_challenge.copy_from_slice(&head[24..32]);
    let target_info = if message.len() >= 48 {
        field(message, 40)?.to_vec()
    } else {
        Vec::new()
    };
    Ok(Challenge {
        flags,
        server_challenge,
        target_info,
    })
}

/// The inputs of the authenticate message that are not secret.
#[derive(Debug, Clone)]
pub(crate) struct Identity<'a> {
    /// Account name.
    pub(crate) user: &'a str,
    /// Domain of the account; empty for a local account.
    pub(crate) domain: &'a str,
    /// Name of this computer.
    pub(crate) workstation: &'a str,
}

/// The authenticate message, the third of the exchange.
///
/// `client_challenge` is eight bytes chosen by the client and `filetime` the
/// time in units of 100 ns since 1601-01-01.
#[must_use]
pub(crate) fn authenticate_message(
    challenge: &Challenge,
    identity: &Identity<'_>,
    password: &str,
    client_challenge: [u8; 8],
    filetime: u64,
) -> Vec<u8> {
    let key = hmac_md5(
        &nt_hash(password),
        &[
            &utf16(&identity.user.to_uppercase()),
            &utf16(identity.domain),
        ],
    );
    let mut blob = Vec::with_capacity(32 + challenge.target_info.len());
    blob.extend_from_slice(&[1, 1, 0, 0, 0, 0, 0, 0]);
    blob.extend_from_slice(&filetime.to_le_bytes());
    blob.extend_from_slice(&client_challenge);
    blob.extend_from_slice(&[0; 4]);
    blob.extend_from_slice(&challenge.target_info);
    blob.extend_from_slice(&[0; 4]);
    let proof = hmac_md5(&key, &[&challenge.server_challenge, &blob]);
    let mut nt_response = proof.to_vec();
    nt_response.extend_from_slice(&blob);
    let lm_response = [0_u8; 24];
    let domain = utf16(identity.domain);
    let user = utf16(identity.user);
    let workstation = utf16(identity.workstation);
    let flags = challenge.flags & OFFERED;
    let payload: [&[u8]; 6] = [
        &lm_response,
        &nt_response,
        &domain,
        &user,
        &workstation,
        &[],
    ];
    let mut message = Vec::new();
    message.extend_from_slice(SIGNATURE);
    message.extend_from_slice(&3_u32.to_le_bytes());
    let mut offset = 64_u32;
    for part in payload {
        let length = u16::try_from(part.len()).unwrap_or(u16::MAX);
        message.extend_from_slice(&length.to_le_bytes());
        message.extend_from_slice(&length.to_le_bytes());
        message.extend_from_slice(&offset.to_le_bytes());
        offset += u32::from(length);
    }
    message.extend_from_slice(&flags.to_le_bytes());
    for part in payload {
        message.extend_from_slice(part);
    }
    message
}

/// The time `unix_nanos` since 1970 as a time of Windows: units of 100 ns
/// since 1601-01-01.
#[must_use]
pub(crate) fn filetime_of(unix_nanos: i128) -> u64 {
    let seconds = u64::try_from(unix_nanos.max(0) / 1_000_000_000).unwrap_or(0);
    let hundreds = u64::try_from((unix_nanos.max(0) % 1_000_000_000) / 100).unwrap_or(0);
    seconds
        .saturating_add(EPOCH_DIFFERENCE_SECONDS)
        .saturating_mul(10_000_000)
        .saturating_add(hundreds)
}

#[cfg(test)]
#[path = "tests/ntlm.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
