// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/cipher.rs
// Responsibility:   The symmetric ciphers of the crypto binding: AES in the modes ECB, CBC, CFB, CFB8, OFB, CTR and GCM, ChaCha20 and ChaCha20-Poly1305, AES-KW and the CipherBase class.
// Dependencies:     nurt_js, aes, chacha20, ghash, poly1305, crate::bindings::crypto
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Symmetric ciphers.
//!
//! [`Cipher`] is the streaming state behind `CipherBase`, the handle of
//! `crypto.createCipheriv` and `crypto.createDecipheriv`. The names of
//! [`CIPHERS`] are the names that `crypto.getCiphers()` reports; every name
//! is matched without regard to case, as OpenSSL does. The one-shot helpers
//! ([`aes_cbc_encrypt`], [`gcm_seal`], [`aes_ctr`], [`aes_kw_wrap`] and their
//! inverses) serve the key encryption of PKCS#8 and PEM and the jobs of
//! `crypto.subtle`.

use std::cell::RefCell;
use std::rc::Rc;

use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit, KeyIvInit, StreamCipher, StreamCipherSeek};
use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, ScopeExt, Thrown, Value, ValueKind};
use poly1305::universal_hash::UniversalHash;

use super::keys::KeyHandle;
use super::{data_bytes, wrapped};
use crate::bindings::fs::codec;
use crate::errors;

/// The mode of a cipher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Ecb,
    Cbc,
    Cfb,
    Cfb8,
    Ofb,
    Ctr,
    Gcm,
    ChaCha20,
    ChaCha20Poly1305,
}

/// A cipher of the binding: its OpenSSL name, its NID, its mode and its key
/// length in bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CipherInfo {
    pub(crate) name: &'static str,
    pub(crate) nid: u32,
    pub(crate) mode: Mode,
    pub(crate) key_length: usize,
}

impl CipherInfo {
    /// The IV length that the cipher expects; 0 for ECB.
    pub(crate) fn iv_length(&self) -> usize {
        match self.mode {
            Mode::Ecb => 0,
            Mode::Gcm | Mode::ChaCha20Poly1305 => 12,
            _ => 16,
        }
    }

    /// The block size that `getCipherInfo` reports.
    pub(crate) fn block_size(&self) -> Option<usize> {
        match self.mode {
            Mode::Ecb | Mode::Cbc => Some(16),
            Mode::ChaCha20Poly1305 | Mode::ChaCha20 => None,
            _ => Some(1),
        }
    }

    /// Returns the name of the mode.
    fn mode_name(&self) -> &'static str {
        match self.mode {
            Mode::Ecb => "ecb",
            Mode::Cbc => "cbc",
            Mode::Cfb | Mode::Cfb8 => "cfb",
            Mode::Ofb => "ofb",
            Mode::Ctr => "ctr",
            Mode::Gcm => "gcm",
            Mode::ChaCha20 | Mode::ChaCha20Poly1305 => "stream",
        }
    }

    /// Reports whether the cipher is authenticated.
    fn is_aead(&self) -> bool {
        matches!(self.mode, Mode::Gcm | Mode::ChaCha20Poly1305)
    }
}

/// Builds the description of a cipher.
const fn info(name: &'static str, nid: u32, mode: Mode, key_length: usize) -> CipherInfo {
    CipherInfo { name, nid, mode, key_length }
}

/// The ciphers of the binding.
pub(crate) const CIPHERS: [CipherInfo; 23] = [
    info("aes-128-ecb", 418, Mode::Ecb, 16),
    info("aes-128-cbc", 419, Mode::Cbc, 16),
    info("aes-128-ofb", 420, Mode::Ofb, 16),
    info("aes-128-cfb", 421, Mode::Cfb, 16),
    info("aes-128-cfb8", 653, Mode::Cfb8, 16),
    info("aes-128-ctr", 904, Mode::Ctr, 16),
    info("id-aes128-gcm", 895, Mode::Gcm, 16),
    info("aes-192-ecb", 422, Mode::Ecb, 24),
    info("aes-192-cbc", 423, Mode::Cbc, 24),
    info("aes-192-ofb", 424, Mode::Ofb, 24),
    info("aes-192-cfb", 425, Mode::Cfb, 24),
    info("aes-192-cfb8", 654, Mode::Cfb8, 24),
    info("aes-192-ctr", 905, Mode::Ctr, 24),
    info("id-aes192-gcm", 898, Mode::Gcm, 24),
    info("aes-256-ecb", 426, Mode::Ecb, 32),
    info("aes-256-cbc", 427, Mode::Cbc, 32),
    info("aes-256-ofb", 428, Mode::Ofb, 32),
    info("aes-256-cfb", 429, Mode::Cfb, 32),
    info("aes-256-cfb8", 655, Mode::Cfb8, 32),
    info("aes-256-ctr", 906, Mode::Ctr, 32),
    info("id-aes256-gcm", 901, Mode::Gcm, 32),
    info("chacha20", 1019, Mode::ChaCha20, 32),
    info("chacha20-poly1305", 1018, Mode::ChaCha20Poly1305, 32),
];

/// The names that `crypto.getCiphers()` reports, sorted.
pub(crate) const CIPHER_NAMES: [&str; 29] = [
    "aes-128-cbc",
    "aes-128-cfb",
    "aes-128-cfb8",
    "aes-128-ctr",
    "aes-128-ecb",
    "aes-128-gcm",
    "aes-128-ofb",
    "aes-192-cbc",
    "aes-192-cfb",
    "aes-192-cfb8",
    "aes-192-ctr",
    "aes-192-ecb",
    "aes-192-gcm",
    "aes-192-ofb",
    "aes-256-cbc",
    "aes-256-cfb",
    "aes-256-cfb8",
    "aes-256-ctr",
    "aes-256-ecb",
    "aes-256-gcm",
    "aes-256-ofb",
    "aes128",
    "aes192",
    "aes256",
    "chacha20",
    "chacha20-poly1305",
    "id-aes128-gcm",
    "id-aes192-gcm",
    "id-aes256-gcm",
];

/// The cipher of an OpenSSL name or alias, matched without regard to case.
pub(crate) fn find_cipher(name: &str) -> Option<CipherInfo> {
    let lower = name.to_ascii_lowercase();
    let canonical = match lower.as_str() {
        "aes128" => "aes-128-cbc",
        "aes192" => "aes-192-cbc",
        "aes256" => "aes-256-cbc",
        "aes-128-gcm" => "id-aes128-gcm",
        "aes-192-gcm" => "id-aes192-gcm",
        "aes-256-gcm" => "id-aes256-gcm",
        other => other,
    };
    CIPHERS.iter().find(|cipher| cipher.name == canonical).copied()
}

/// Returns the cipher with the numeric identifier.
fn find_nid(nid: u32) -> Option<CipherInfo> {
    CIPHERS.iter().find(|cipher| cipher.nid == nid).copied()
}

// The AES block cipher follows.

/// An AES key schedule of any of the three key lengths.
#[derive(Clone)]
pub(crate) enum Aes {
    A128(aes::Aes128),
    A192(aes::Aes192),
    A256(aes::Aes256),
}

impl Aes {
    /// The key schedule of a key of 16, 24 or 32 bytes.
    pub(crate) fn new(key: &[u8]) -> Option<Aes> {
        Some(match key.len() {
            16 => Aes::A128(aes::Aes128::new_from_slice(key).ok()?),
            24 => Aes::A192(aes::Aes192::new_from_slice(key).ok()?),
            32 => Aes::A256(aes::Aes256::new_from_slice(key).ok()?),
            _ => return None,
        })
    }

    /// Encrypts the block.
    pub(crate) fn encrypt(&self, block: &mut [u8; 16]) {
        let mut data = aes::Block::from(*block);
        match self {
            Aes::A128(cipher) => cipher.encrypt_block(&mut data),
            Aes::A192(cipher) => cipher.encrypt_block(&mut data),
            Aes::A256(cipher) => cipher.encrypt_block(&mut data),
        }
        block.copy_from_slice(&data);
    }

    /// Decrypts the block.
    pub(crate) fn decrypt(&self, block: &mut [u8; 16]) {
        let mut data = aes::Block::from(*block);
        match self {
            Aes::A128(cipher) => cipher.decrypt_block(&mut data),
            Aes::A192(cipher) => cipher.decrypt_block(&mut data),
            Aes::A256(cipher) => cipher.decrypt_block(&mut data),
        }
        block.copy_from_slice(&data);
    }
}

fn block_of(bytes: &[u8]) -> [u8; 16] {
    bytes.first_chunk::<16>().copied().unwrap_or_default()
}

fn join_blocks(left: [u8; 8], right: [u8; 8]) -> [u8; 16] {
    let mut block = [0_u8; 16];
    for (target, source) in block.iter_mut().zip(left.iter().chain(&right)) {
        *target = *source;
    }
    block
}

/// XORs the other bytes into the target.
fn xor_into(target: &mut [u8], other: &[u8]) {
    for (byte, mask) in target.iter_mut().zip(other) {
        *byte ^= mask;
    }
}

/// Increments the last `bits` bits of a counter block, big-endian, wrapping
/// within those bits.
fn increment(counter: &mut [u8; 16], bits: u32) {
    let bits = bits.clamp(1, 128);
    let value = u128::from_be_bytes(*counter);
    let mask = if bits == 128 { u128::MAX } else { (1_u128 << bits) - 1 };
    let next = (value & !mask) | (value.wrapping_add(1) & mask);
    *counter = next.to_be_bytes();
}

/// AES-CBC encryption with PKCS#7 padding.
pub(crate) fn aes_cbc_encrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Vec<u8> {
    let Some(aes) = Aes::new(key) else { return Vec::new() };
    let mut previous = block_of(iv);
    let pad = 16 - data.len() % 16;
    let mut padded = data.to_vec();
    padded.extend(std::iter::repeat_n(num_traits::AsPrimitive::<u8>::as_(pad), pad));
    let mut out = Vec::with_capacity(padded.len());
    for chunk in padded.chunks(16) {
        let mut block = block_of(chunk);
        xor_into(&mut block, &previous);
        aes.encrypt(&mut block);
        out.extend_from_slice(&block);
        previous = block;
    }
    out
}

/// AES-CBC decryption with the check of the PKCS#7 padding; `None` for a
/// wrong key, a wrong length or a wrong padding.
pub(crate) fn aes_cbc_decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let aes = Aes::new(key)?;
    if data.is_empty() || !data.len().is_multiple_of(16) || iv.len() != 16 {
        return None;
    }
    let mut previous = block_of(iv);
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(16) {
        let cipher_block = block_of(chunk);
        let mut block = cipher_block;
        aes.decrypt(&mut block);
        xor_into(&mut block, &previous);
        out.extend_from_slice(&block);
        previous = cipher_block;
    }
    strip_padding(&mut out)?;
    Some(out)
}

/// Removes the padding from the output.
fn strip_padding(out: &mut Vec<u8>) -> Option<()> {
    let pad = usize::from(*out.last()?);
    if pad == 0 || pad > 16 || pad > out.len() {
        return None;
    }
    if !out
        .get(out.len() - pad..)
        .is_some_and(|tail| tail.iter().all(|byte| usize::from(*byte) == pad))
    {
        return None;
    }
    out.truncate(out.len() - pad);
    Some(())
}

/// AES-CTR of Web Crypto: the counter block `counter` whose last `length`
/// bits count.
pub(crate) fn aes_ctr(key: &[u8], counter: &[u8], length: u32, data: &[u8]) -> Option<Vec<u8>> {
    let aes = Aes::new(key)?;
    if counter.len() != 16 {
        return None;
    }
    let mut block_counter = block_of(counter);
    let mut out = data.to_vec();
    for chunk in out.chunks_mut(16) {
        let mut stream = block_counter;
        aes.encrypt(&mut stream);
        xor_into(chunk, &stream);
        increment(&mut block_counter, length);
    }
    Some(out)
}

/// AES-KW of RFC 3394.
pub(crate) fn aes_kw_wrap(key: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let aes = Aes::new(key)?;
    if data.len() < 16 || !data.len().is_multiple_of(8) {
        return None;
    }
    let n = data.len() / 8;
    let mut a = [0xa6_u8; 8];
    let mut r: Vec<[u8; 8]> = data.chunks(8).map(|chunk| chunk.try_into().unwrap_or([0; 8])).collect();
    for j in 0..6 {
        for (i, item) in r.iter_mut().enumerate() {
            let mut block = [0_u8; 16];
            block[..8].copy_from_slice(&a);
            block[8..].copy_from_slice(item);
            aes.encrypt(&mut block);
            let t = (n * j + i + 1) as u64;
            a.copy_from_slice(&block[..8]);
            xor_into(&mut a, &t.to_be_bytes());
            item.copy_from_slice(&block[8..]);
        }
    }
    let mut out = a.to_vec();
    for item in r {
        out.extend_from_slice(&item);
    }
    Some(out)
}

/// The inverse of [`aes_kw_wrap`]; `None` when the integrity check fails.
pub(crate) fn aes_kw_unwrap(key: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let aes = Aes::new(key)?;
    if data.len() < 24 || !data.len().is_multiple_of(8) {
        return None;
    }
    let n = data.len() / 8 - 1;
    let (head, body) = data.split_first_chunk::<8>()?;
    let mut a: [u8; 8] = *head;
    let mut r: Vec<[u8; 8]> = body.as_chunks::<8>().0.to_vec();
    for j in (0..6).rev() {
        for i in (0..n).rev() {
            let t = (n * j + i + 1) as u64;
            let mut masked = a;
            xor_into(&mut masked, &t.to_be_bytes());
            let item = r.get_mut(i)?;
            let mut block = join_blocks(masked, *item);
            aes.decrypt(&mut block);
            let [left, right] = block.as_chunks::<8>().0 else {
                return None;
            };
            a = *left;
            *item = *right;
        }
    }
    if a != [0xa6; 8] {
        return None;
    }
    Some(r.concat())
}

// The GCM mode follows.

/// The streaming GHASH of GCM, with the partial block of the ciphertext.
struct Ghash {
    hash: ghash::GHash,
    partial: Vec<u8>,
}

impl Ghash {
    /// Creates the GHASH state with the subkey.
    fn new(subkey: &[u8; 16]) -> Ghash {
        let key = ghash::Key::from(*subkey);
        Ghash { hash: <ghash::GHash as KeyInit>::new(&key), partial: Vec::new() }
    }

    /// Updates the hash with the data padded to a block.
    fn padded(&mut self, data: &[u8]) {
        self.hash.update_padded(data);
    }

    /// Updates the hash with a stream of data.
    fn stream(&mut self, data: &[u8]) {
        self.partial.extend_from_slice(data);
        let full = self.partial.len() / 16 * 16;
        if full > 0 {
            let blocks: Vec<u8> = self.partial.drain(..full).collect();
            self.hash.update_padded(&blocks);
        }
    }

    fn finish(mut self, aad_length: u64, text_length: u64) -> [u8; 16] {
        let rest = std::mem::take(&mut self.partial);
        self.hash.update_padded(&rest);
        let mut lengths = [0_u8; 16];
        lengths[..8].copy_from_slice(&(aad_length * 8).to_be_bytes());
        lengths[8..].copy_from_slice(&(text_length * 8).to_be_bytes());
        self.hash.update_padded(&lengths);
        let tag = self.hash.finalize();
        block_of(&tag)
    }
}

/// The state of GCM: the hash subkey, the first counter block and the
/// running counter.
struct Gcm {
    aes: Aes,
    j0: [u8; 16],
    counter: [u8; 16],
    stream: [u8; 16],
    used: usize,
    ghash: Ghash,
    aad_length: u64,
    text_length: u64,
}

impl Gcm {
    /// Creates the GCM state with the cipher and the initialization vector.
    fn new(aes: Aes, iv: &[u8]) -> Gcm {
        let mut subkey = [0_u8; 16];
        aes.encrypt(&mut subkey);
        let j0 = if iv.len() == 12 {
            let mut j0 = [0_u8; 16];
            j0[..12].copy_from_slice(iv);
            j0[15] = 1;
            j0
        } else {
            let mut hash = Ghash::new(&subkey);
            hash.padded(iv);
            let mut lengths = [0_u8; 16];
            lengths[8..].copy_from_slice(&((iv.len() as u64) * 8).to_be_bytes());
            hash.padded(&lengths);
            block_of(&hash.hash.finalize())
        };
        let mut counter = j0;
        increment(&mut counter, 32);
        Gcm {
            aes,
            j0,
            counter,
            stream: [0; 16],
            used: 16,
            ghash: Ghash::new(&subkey),
            aad_length: 0,
            text_length: 0,
        }
    }

    /// Adds additional authenticated data.
    fn aad(&mut self, data: &[u8]) {
        self.ghash.padded(data);
        self.aad_length += data.len() as u64;
    }

    /// Applies the key stream to the data.
    fn keystream(&mut self, data: &mut [u8]) {
        for byte in data.iter_mut() {
            if self.used == 16 {
                self.stream = self.counter;
                self.aes.encrypt(&mut self.stream);
                increment(&mut self.counter, 32);
                self.used = 0;
            }
            *byte ^= self.stream.get(self.used).copied().unwrap_or_default();
            self.used += 1;
        }
    }

    /// Encrypts the data.
    fn encrypt(&mut self, data: &mut [u8]) {
        self.keystream(data);
        self.ghash.stream(data);
        self.text_length += data.len() as u64;
    }

    /// Decrypts the data.
    fn decrypt(&mut self, data: &mut [u8]) {
        self.ghash.stream(data);
        self.text_length += data.len() as u64;
        self.keystream(data);
    }

    fn tag(self) -> [u8; 16] {
        let mut tag = self.ghash.finish(self.aad_length, self.text_length);
        let mut mask = self.j0;
        self.aes.encrypt(&mut mask);
        xor_into(&mut tag, &mask);
        tag
    }
}

/// AES-GCM encryption: the ciphertext followed by a tag of `tag_length` bytes.
pub(crate) fn gcm_seal(key: &[u8], iv: &[u8], aad: &[u8], data: &[u8], tag_length: usize) -> Option<Vec<u8>> {
    let aes = Aes::new(key)?;
    if iv.is_empty() {
        return None;
    }
    let mut gcm = Gcm::new(aes, iv);
    gcm.aad(aad);
    let mut out = data.to_vec();
    gcm.encrypt(&mut out);
    let tag = gcm.tag();
    out.extend_from_slice(tag.get(..tag_length.min(16)).unwrap_or_default());
    Some(out)
}

/// AES-GCM decryption of a ciphertext followed by its tag; `None` when the
/// tag does not match.
pub(crate) fn gcm_open(key: &[u8], iv: &[u8], aad: &[u8], data: &[u8], tag_length: usize) -> Option<Vec<u8>> {
    let aes = Aes::new(key)?;
    if data.len() < tag_length || iv.is_empty() {
        return None;
    }
    let (body, expected) = data.split_at(data.len() - tag_length);
    let mut gcm = Gcm::new(aes, iv);
    gcm.aad(aad);
    let mut out = body.to_vec();
    gcm.decrypt(&mut out);
    let tag = gcm.tag();
    constant_time_equal(tag.get(..tag_length).unwrap_or_default(), expected).then_some(out)
}

/// Compares two byte strings in constant time.
pub(crate) fn constant_time_equal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0_u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// The ChaCha20-Poly1305 construction follows.

/// The state of ChaCha20-Poly1305 of RFC 8439.
struct ChaChaPoly {
    stream: chacha20::ChaCha20,
    mac: poly1305::Poly1305,
    partial: Vec<u8>,
    aad: Vec<u8>,
    aad_done: bool,
    aad_length: u64,
    text_length: u64,
}

impl ChaChaPoly {
    /// Creates the ChaCha20-Poly1305 state with the key and the nonce.
    fn new(key: &[u8], nonce: &[u8]) -> Option<ChaChaPoly> {
        let mut stream = chacha20::ChaCha20::new_from_slices(key, nonce).ok()?;
        let mut mac_key = [0_u8; 64];
        stream.apply_keystream(&mut mac_key);
        let mac = <poly1305::Poly1305 as KeyInit>::new_from_slice(&mac_key[..32]).ok()?;
        stream.seek(64_u64);
        Some(ChaChaPoly {
            stream,
            mac,
            partial: Vec::new(),
            aad: Vec::new(),
            aad_done: false,
            aad_length: 0,
            text_length: 0,
        })
    }

    /// Adds additional authenticated data.
    fn add_aad(&mut self, data: &[u8]) {
        self.aad.extend_from_slice(data);
        self.aad_length += data.len() as u64;
    }

    /// Closes the additional authenticated data.
    fn close_aad(&mut self) {
        if !self.aad_done {
            let aad = std::mem::take(&mut self.aad);
            self.mac.update_padded(&aad);
            self.aad_done = true;
        }
    }

    /// Feeds the data to the state after closing the additional data.
    fn feed(&mut self, data: &[u8]) {
        self.close_aad();
        self.partial.extend_from_slice(data);
        let full = self.partial.len() / 16 * 16;
        if full > 0 {
            let blocks: Vec<u8> = self.partial.drain(..full).collect();
            self.mac.update_padded(&blocks);
        }
        self.text_length += data.len() as u64;
    }

    /// Encrypts the data.
    fn encrypt(&mut self, data: &mut [u8]) {
        self.stream.apply_keystream(data);
        self.feed(data);
    }

    /// Decrypts the data.
    fn decrypt(&mut self, data: &mut [u8]) {
        self.feed(data);
        self.stream.apply_keystream(data);
    }

    fn tag(mut self) -> [u8; 16] {
        self.close_aad();
        let rest = std::mem::take(&mut self.partial);
        self.mac.update_padded(&rest);
        let mut lengths = [0_u8; 16];
        lengths[..8].copy_from_slice(&self.aad_length.to_le_bytes());
        lengths[8..].copy_from_slice(&self.text_length.to_le_bytes());
        self.mac.update_padded(&lengths);
        block_of(&self.mac.finalize())
    }
}

/// ChaCha20-Poly1305 encryption: the ciphertext followed by the 16-byte tag.
pub(crate) fn chacha_seal(key: &[u8], nonce: &[u8], aad: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let mut state = ChaChaPoly::new(key, nonce)?;
    state.add_aad(aad);
    let mut out = data.to_vec();
    state.encrypt(&mut out);
    let tag = state.tag();
    out.extend_from_slice(&tag);
    Some(out)
}

/// ChaCha20-Poly1305 decryption of a ciphertext followed by its 16-byte tag.
pub(crate) fn chacha_open(key: &[u8], nonce: &[u8], aad: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 16 {
        return None;
    }
    let (body, expected) = data.split_at(data.len() - 16);
    let mut state = ChaChaPoly::new(key, nonce)?;
    state.add_aad(aad);
    let mut out = body.to_vec();
    state.decrypt(&mut out);
    let tag = state.tag();
    constant_time_equal(&tag, expected).then_some(out)
}

// The streaming cipher of CipherBase follows.

#[allow(clippy::large_enum_variant, reason = "one value lives per cipher handle")]
enum Engine {
    Block { aes: Aes, previous: [u8; 16] },
    Feedback { aes: Aes, register: [u8; 16], used: usize },
    Counter { aes: Aes, counter: [u8; 16], stream: [u8; 16], used: usize },
    Gcm(Gcm),
    ChaCha(chacha20::ChaCha20),
    ChaChaPoly(ChaChaPoly),
}

/// The state of a `CipherBase` handle.
pub(crate) struct Cipher {
    info: CipherInfo,
    encrypt: bool,
    padding: bool,
    engine: Option<Engine>,
    pending: Vec<u8>,
    tag_length: usize,
    tag: Option<Vec<u8>>,
    tag_set: bool,
    started: bool,
}

/// The errors of the ciphers as Node reports them.
fn invalid_state(message: &str) -> Thrown {
    errors::node_error(ErrorKind::Error, "ERR_CRYPTO_INVALID_STATE", message)
}

/// Builds the error of an invalid key length.
fn invalid_key_length() -> Thrown {
    errors::node_error(ErrorKind::RangeError, "ERR_CRYPTO_INVALID_KEYLEN", "Invalid key length")
}

/// Builds the error of an invalid initialization vector.
fn invalid_iv() -> Thrown {
    errors::node_error(ErrorKind::TypeError, "ERR_CRYPTO_INVALID_IV", "Invalid initialization vector")
}

/// Builds the error of an invalid length of the tag.
fn invalid_tag_length(length: usize) -> Thrown {
    errors::node_error(
        ErrorKind::TypeError,
        "ERR_CRYPTO_INVALID_AUTH_TAG",
        format!("Invalid authentication tag length: {length}"),
    )
}

/// Builds the error of a failed authentication.
fn authentication_failed() -> Thrown {
    Thrown::Error(nurt_js::ErrorSpec::new(ErrorKind::Error, "Unsupported state or unable to authenticate data"))
}

/// Builds an error of the cryptography library with the code.
fn openssl(code: &str, message: &str) -> Thrown {
    super::keys::ossl_error(code, message)
}

/// Reports whether the length of the tag is valid for the mode.
fn valid_tag_length(mode: Mode, length: usize) -> bool {
    match mode {
        Mode::Gcm => matches!(length, 4 | 8 | 12..=16),
        Mode::ChaCha20Poly1305 => (1..=16).contains(&length),
        _ => false,
    }
}

impl Cipher {
    /// A cipher of `info` with `key` and `iv`; `tag_length` is -1 when the
    /// option `authTagLength` is absent.
    pub(crate) fn new(info: CipherInfo, encrypt: bool, key: &[u8], iv: Option<&[u8]>, tag_length: i64) -> JsResult<Cipher> {
        if key.len() != info.key_length {
            return Err(invalid_key_length());
        }
        let iv = iv.unwrap_or_default();
        match info.mode {
            Mode::Ecb => {}
            Mode::Gcm => {
                if iv.is_empty() {
                    return Err(invalid_iv());
                }
            }
            Mode::ChaCha20Poly1305 => {
                if iv.len() != 12 {
                    return Err(invalid_iv());
                }
            }
            _ => {
                if iv.len() != 16 {
                    return Err(invalid_iv());
                }
            }
        }
        let mut tag_length_value = 16;
        if info.is_aead() {
            if tag_length >= 0 {
                let length = num_traits::AsPrimitive::<usize>::as_(tag_length);
                if !valid_tag_length(info.mode, length) {
                    return Err(invalid_tag_length(length));
                }
                tag_length_value = length;
            }
        } else if tag_length >= 0 {
            return Err(invalid_tag_length(num_traits::AsPrimitive::<usize>::as_(tag_length)));
        }
        let aes = || Aes::new(key).ok_or_else(invalid_key_length);
        let engine = match info.mode {
            Mode::Ecb | Mode::Cbc => {
                Engine::Block { aes: aes()?, previous: if iv.len() == 16 { block_of(iv) } else { [0; 16] } }
            }
            Mode::Cfb | Mode::Cfb8 | Mode::Ofb => Engine::Feedback { aes: aes()?, register: block_of(iv), used: 16 },
            Mode::Ctr => Engine::Counter { aes: aes()?, counter: block_of(iv), stream: [0; 16], used: 16 },
            Mode::Gcm => Engine::Gcm(Gcm::new(aes()?, iv)),
            Mode::ChaCha20 => {
                let Some((counter_bytes, nonce)) = iv.split_first_chunk::<4>() else {
                    return Err(invalid_iv());
                };
                let counter = u32::from_le_bytes(*counter_bytes);
                let mut stream = chacha20::ChaCha20::new_from_slices(key, nonce).map_err(|_| invalid_iv())?;
                stream.seek(u64::from(counter) * 64);
                Engine::ChaCha(stream)
            }
            Mode::ChaCha20Poly1305 => Engine::ChaChaPoly(ChaChaPoly::new(key, iv).ok_or_else(invalid_iv)?),
        };
        Ok(Cipher {
            info,
            encrypt,
            padding: true,
            engine: Some(engine),
            pending: Vec::new(),
            tag_length: tag_length_value,
            tag: None,
            tag_set: tag_length < 0,
            started: false,
        })
    }

    /// Processes the data in blocks and returns the output.
    fn block_step(&mut self, data: &[u8]) -> Vec<u8> {
        let encrypt = self.encrypt;
        let mode = self.info.mode;
        let Some(Engine::Block { aes, previous }) = self.engine.as_mut() else { return Vec::new() };
        self.pending.extend_from_slice(data);
        let mut keep = self.pending.len() % 16;
        if !encrypt && self.padding && keep == 0 && !self.pending.is_empty() {
            keep = 16;
        }
        let take = self.pending.len() - keep;
        let blocks: Vec<u8> = self.pending.drain(..take).collect();
        let mut out = Vec::with_capacity(blocks.len());
        for chunk in blocks.chunks(16) {
            let mut block = block_of(chunk);
            if encrypt {
                if mode == Mode::Cbc {
                    xor_into(&mut block, previous);
                }
                aes.encrypt(&mut block);
                *previous = block;
            } else {
                let cipher_block = block;
                aes.decrypt(&mut block);
                if mode == Mode::Cbc {
                    xor_into(&mut block, previous);
                }
                *previous = cipher_block;
            }
            out.extend_from_slice(&block);
        }
        out
    }

    /// `update(data)`: the output for `data`.
    pub(crate) fn update(&mut self, data: &[u8]) -> JsResult<Vec<u8>> {
        if self.engine.is_none() {
            return Err(invalid_state("Trying to add data in unsupported state"));
        }
        self.started = true;
        let encrypt = self.encrypt;
        let mode = self.info.mode;
        if matches!(mode, Mode::Ecb | Mode::Cbc) {
            return Ok(self.block_step(data));
        }
        let mut out = data.to_vec();
        match self.engine.as_mut() {
            Some(Engine::Feedback { aes, register, used }) => {
                for byte in out.iter_mut() {
                    match mode {
                        Mode::Cfb8 => {
                            let mut stream = *register;
                            aes.encrypt(&mut stream);
                            let input = *byte;
                            *byte ^= stream[0];
                            let shifted = if encrypt { *byte } else { input };
                            register.copy_within(1.., 0);
                            register[15] = shifted;
                        }
                        Mode::Ofb => {
                            if *used == 16 {
                                aes.encrypt(register);
                                *used = 0;
                            }
                            *byte ^= register.get(*used).copied().unwrap_or_default();
                            *used += 1;
                        }
                        _ => {
                            if *used == 16 {
                                aes.encrypt(register);
                                *used = 0;
                            }
                            let input = *byte;
                            if let Some(slot) = register.get_mut(*used) {
                                *byte ^= *slot;
                                *slot = if encrypt { *byte } else { input };
                            }
                            *used += 1;
                        }
                    }
                }
            }
            Some(Engine::Counter { aes, counter, stream, used }) => {
                for byte in out.iter_mut() {
                    if *used == 16 {
                        *stream = *counter;
                        aes.encrypt(stream);
                        increment(counter, 128);
                        *used = 0;
                    }
                    *byte ^= stream.get(*used).copied().unwrap_or_default();
                    *used += 1;
                }
            }
            Some(Engine::Gcm(gcm)) => {
                if encrypt {
                    gcm.encrypt(&mut out);
                } else {
                    gcm.decrypt(&mut out);
                }
            }
            Some(Engine::ChaCha(stream)) => stream.apply_keystream(&mut out),
            Some(Engine::ChaChaPoly(state)) => {
                if encrypt {
                    state.encrypt(&mut out);
                } else {
                    state.decrypt(&mut out);
                }
            }
            _ => {}
        }
        Ok(out)
    }

    /// `final()`: the last output; for decryption with AEAD the check of the tag.
    pub(crate) fn finish(&mut self) -> JsResult<Vec<u8>> {
        let Some(engine) = self.engine.take() else {
            return Err(invalid_state("Unsupported state"));
        };
        match engine {
            Engine::Block { aes, previous } => {
                self.engine = Some(Engine::Block { aes, previous });
                let mut out = Vec::new();
                if self.encrypt && self.padding {
                    let pad = 16 - self.pending.len() % 16;
                    let padding = vec![num_traits::AsPrimitive::<u8>::as_(pad); pad];
                    out = self.block_step(&padding);
                } else if !self.pending.is_empty() && !self.pending.len().is_multiple_of(16) {
                    self.engine = None;
                    return Err(openssl(
                        "ERR_OSSL_WRONG_FINAL_BLOCK_LENGTH",
                        "error:1C80006B:Provider routines::wrong final block length",
                    ));
                } else if !self.encrypt && self.padding {
                    let mode = self.info.mode;
                    let pending = std::mem::take(&mut self.pending);
                    if pending.len() != 16 {
                        self.engine = None;
                        return Err(openssl(
                            "ERR_OSSL_WRONG_FINAL_BLOCK_LENGTH",
                            "error:1C80006B:Provider routines::wrong final block length",
                        ));
                    }
                    if let Some(Engine::Block { aes, previous }) = self.engine.as_mut() {
                        let mut block = block_of(&pending);
                        aes.decrypt(&mut block);
                        if mode == Mode::Cbc {
                            xor_into(&mut block, previous);
                        }
                        out = block.to_vec();
                    }
                    if strip_padding(&mut out).is_none() {
                        self.engine = None;
                        return Err(openssl("ERR_OSSL_BAD_DECRYPT", "error:1C800064:Provider routines::bad decrypt"));
                    }
                }
                self.engine = None;
                Ok(out)
            }
            Engine::Gcm(gcm) => self.finish_aead(gcm.tag()),
            Engine::ChaChaPoly(state) => self.finish_aead(state.tag()),
            _ => Ok(Vec::new()),
        }
    }

    /// Finishes the authenticated mode with the tag.
    fn finish_aead(&mut self, tag: [u8; 16]) -> JsResult<Vec<u8>> {
        if self.encrypt {
            self.tag = Some(tag.get(..self.tag_length).unwrap_or_default().to_vec());
            return Ok(Vec::new());
        }
        match &self.tag {
            Some(expected) if self.tag_set && constant_time_equal(tag.get(..expected.len()).unwrap_or_default(), expected) => Ok(Vec::new()),
            _ => Err(authentication_failed()),
        }
    }

    /// `setAutoPadding(enabled)`: `false` after `final()`.
    pub(crate) fn set_auto_padding(&mut self, enabled: bool) -> bool {
        if self.engine.is_none() {
            return false;
        }
        self.padding = enabled;
        true
    }

    /// `getAuthTag()`: the tag after `final()` of an encryption.
    pub(crate) fn auth_tag(&self) -> Option<Vec<u8>> {
        if self.encrypt && self.engine.is_none() { self.tag.clone() } else { None }
    }

    /// `setAuthTag(tag)`: `false` when the state does not allow it.
    pub(crate) fn set_auth_tag(&mut self, tag: &[u8]) -> JsResult<bool> {
        if self.encrypt || !self.info.is_aead() || self.engine.is_none() || self.tag.is_some() {
            return Ok(false);
        }
        let explicit = !self.tag_set;
        if !valid_tag_length(self.info.mode, tag.len()) || (explicit && tag.len() != self.tag_length) {
            return Err(invalid_tag_length(tag.len()));
        }
        self.tag = Some(tag.to_vec());
        self.tag_set = true;
        Ok(true)
    }

    /// `setAAD(data)`: `false` after the first update.
    pub(crate) fn set_aad(&mut self, data: &[u8]) -> bool {
        if self.started {
            return false;
        }
        match self.engine.as_mut() {
            Some(Engine::Gcm(gcm)) => {
                gcm.aad(data);
                true
            }
            Some(Engine::ChaChaPoly(state)) => {
                state.add_aad(data);
                true
            }
            _ => false,
        }
    }
}

// The CipherBase class follows.

/// The handle of `CipherBase`.
pub(crate) struct CipherHandle {
    cipher: RefCell<Cipher>,
}

/// Returns the cipher of the call.
fn this_cipher(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<CipherHandle>> {
    wrapped::<CipherHandle>(scope, call.this)?.ok_or_else(|| errors::invalid_this("CipherBase"))
}

/// Builds the error of an unknown cipher.
fn unknown_cipher() -> Thrown {
    errors::node_error(ErrorKind::Error, "ERR_CRYPTO_UNKNOWN_CIPHER", "Unknown cipher")
}

/// `new CipherBase(isEncrypt, cipher, credential, iv, authTagLength)`.
pub(crate) fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let encrypt = call.arg(scope, 0);
    let encrypt = scope.to_boolean(encrypt);
    let name = call.arg(scope, 1);
    let name = scope.to_rust_string(name)?;
    let info = find_cipher(&name).ok_or_else(unknown_cipher)?;
    let credential = call.arg(scope, 2);
    let key = match wrapped::<KeyHandle>(scope, credential)? {
        Some(handle) => handle.data.borrow().secret_bytes().to_vec(),
        None => {
            let undefined = scope.undefined();
            data_bytes(scope, credential, undefined)?
        }
    };
    let iv = call.arg(scope, 3);
    let iv = if matches!(scope.kind(iv), ValueKind::Null | ValueKind::Undefined) {
        None
    } else {
        let undefined = scope.undefined();
        Some(data_bytes(scope, iv, undefined)?)
    };
    let tag_length = call.arg(scope, 4);
    let tag_length = num_traits::AsPrimitive::<i64>::as_(scope.as_number(tag_length).unwrap_or(-1.0));
    if info.mode == Mode::Ecb && iv.as_ref().is_some_and(|iv| !iv.is_empty()) {
        return Err(invalid_iv());
    }
    let cipher = Cipher::new(info, encrypt, &key, iv.as_deref(), tag_length)?;
    scope.wrap(call.this, Rc::new(CipherHandle { cipher: RefCell::new(cipher) }))?;
    Ok(call.this)
}

/// `update(data, encoding)`.
pub(crate) fn update(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_cipher(scope, call)?;
    let data = call.arg(scope, 0);
    let encoding = call.arg(scope, 1);
    let bytes = data_bytes(scope, data, encoding)?;
    let out = handle.cipher.borrow_mut().update(&bytes)?;
    codec::make_buffer(scope, out)
}

/// `final()`.
pub(crate) fn finish(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_cipher(scope, call)?;
    let out = handle.cipher.borrow_mut().finish()?;
    codec::make_buffer(scope, out)
}

/// `setAutoPadding(enabled)`.
pub(crate) fn set_auto_padding(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_cipher(scope, call)?;
    let enabled = call.arg(scope, 0);
    let enabled = scope.to_boolean(enabled);
    let done = handle.cipher.borrow_mut().set_auto_padding(enabled);
    Ok(scope.boolean(done))
}

/// `getAuthTag()`.
pub(crate) fn get_auth_tag(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_cipher(scope, call)?;
    let tag = handle.cipher.borrow().auth_tag();
    match tag {
        Some(tag) => codec::make_buffer(scope, tag),
        None => Ok(scope.undefined()),
    }
}

/// `setAuthTag(tag)`.
pub(crate) fn set_auth_tag(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_cipher(scope, call)?;
    let tag = call.arg(scope, 0);
    let undefined = scope.undefined();
    let tag = data_bytes(scope, tag, undefined)?;
    let done = handle.cipher.borrow_mut().set_auth_tag(&tag)?;
    Ok(scope.boolean(done))
}

/// `setAAD(data, plaintextLength)`.
pub(crate) fn set_aad(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = this_cipher(scope, call)?;
    let data = call.arg(scope, 0);
    let undefined = scope.undefined();
    let data = data_bytes(scope, data, undefined)?;
    let done = handle.cipher.borrow_mut().set_aad(&data);
    Ok(scope.boolean(done))
}

/// `getCipherInfo(nameOrNid, keyLength, ivLength)`.
pub(crate) fn get_cipher_info(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let selector = call.arg(scope, 0);
    let info = match scope.as_number(selector) {
        Some(nid) => find_nid(num_traits::AsPrimitive::<u32>::as_(nid)),
        None => {
            let name = scope.to_rust_string(selector)?;
            find_cipher(&name)
        }
    };
    let Some(info) = info else { return Ok(scope.undefined()) };
    let key_length = call.arg(scope, 1);
    if let Some(length) = scope.as_number(key_length)
        && num_traits::AsPrimitive::<usize>::as_(length) != info.key_length
    {
        return Ok(scope.undefined());
    }
    let iv_length = call.arg(scope, 2);
    if let Some(length) = scope.as_number(iv_length) {
        let length = num_traits::AsPrimitive::<usize>::as_(length);
        let accepted = match info.mode {
            Mode::Gcm => length > 0,
            Mode::ChaCha20Poly1305 => length == 12,
            _ => length == info.iv_length(),
        };
        if !accepted {
            return Ok(scope.undefined());
        }
    }
    let result = scope.new_object()?;
    scope.set_string(result, "mode", info.mode_name())?;
    scope.set_string(result, "name", info.name)?;
    scope.set_number(result, "nid", f64::from(info.nid))?;
    scope.set_number(result, "keyLength", info.key_length as f64)?;
    if let Some(block_size) = info.block_size() {
        scope.set_number(result, "blockSize", block_size as f64)?;
    }
    let iv_length = scope.as_number(iv_length).map_or(info.iv_length(), num_traits::AsPrimitive::<usize>::as_);
    if iv_length > 0 {
        scope.set_number(result, "ivLength", iv_length as f64)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes the hexadecimal text for the tests.
    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap()).collect()
    }

    /// Covers the case: gcm matches the test case 4 of the gcm specification.
    #[test]
    fn gcm_matches_the_test_case_4_of_the_gcm_specification() {
        let key = hex("feffe9928665731c6d6a8f9467308308");
        let iv = hex("cafebabefacedbaddecaf888");
        let plain = hex(
            "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39",
        );
        let aad = hex("feedfacedeadbeeffeedfacedeadbeefabaddad2");
        let sealed = gcm_seal(&key, &iv, &aad, &plain, 16).unwrap();
        let (body, tag) = sealed.split_at(plain.len());
        assert_eq!(
            body,
            hex("42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e091")
        );
        assert_eq!(tag, hex("5bc94fbc3221a5db94fae95ae7121a47"));
        assert_eq!(gcm_open(&key, &iv, &aad, &sealed, 16).unwrap(), plain);
    }

    /// Covers the case: chacha20 poly1305 matches rfc 8439.
    #[test]
    fn chacha20_poly1305_matches_rfc_8439() {
        let key = hex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f");
        let nonce = hex("070000004041424344454647");
        let aad = hex("50515253c0c1c2c3c4c5c6c7");
        let plain = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let sealed = chacha_seal(&key, &nonce, &aad, plain).unwrap();
        assert_eq!(&sealed[sealed.len() - 16..], hex("1ae10b594f09e26a7e902ecbd0600691"));
        assert_eq!(chacha_open(&key, &nonce, &aad, &sealed).unwrap(), plain);
    }

    /// Covers the case: aes kw matches rfc 3394.
    #[test]
    fn aes_kw_matches_rfc_3394() {
        let key = hex("000102030405060708090a0b0c0d0e0f");
        let data = hex("00112233445566778899aabbccddeeff");
        let wrapped = aes_kw_wrap(&key, &data).unwrap();
        assert_eq!(wrapped, hex("1fa68b0a8112b447aef34bd8fb5a7b829d3e862371d2cfe5"));
        assert_eq!(aes_kw_unwrap(&key, &wrapped).unwrap(), data);
    }

    /// Covers the case: cbc round trips and streams.
    #[test]
    fn cbc_round_trips_and_streams() {
        let key = [7_u8; 32];
        let iv = [9_u8; 16];
        let data = b"a message that is longer than one block";
        let sealed = aes_cbc_encrypt(&key, &iv, data);
        assert_eq!(aes_cbc_decrypt(&key, &iv, &sealed).unwrap(), data);
        let info = find_cipher("aes-256-cbc").unwrap();
        let mut cipher = Cipher::new(info, true, &key, Some(&iv), -1).unwrap();
        let mut streamed = cipher.update(&data[..5]).unwrap();
        streamed.extend(cipher.update(&data[5..]).unwrap());
        streamed.extend(cipher.finish().unwrap());
        assert_eq!(streamed, sealed);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
