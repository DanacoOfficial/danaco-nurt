// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/keccak.rs
// Responsibility:   The Keccak sponge and the functions built on it: SHA-3, SHAKE, cSHAKE, KMAC, TurboSHAKE and KangarooTwelve.
// Dependencies:     keccak
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Keccak-based functions.
//!
//! The permutation comes from the `keccak` crate; this module supplies the
//! sponge construction around it and the functions of FIPS 202, NIST
//! SP 800-185 (cSHAKE and KMAC) and RFC 9861 (TurboSHAKE and KangarooTwelve).

use keccak::Keccak;

/// The number of 64-bit lanes of the Keccak-p[1600] state.
const LANES: usize = 25;

/// The size in bytes of a chunk of KangarooTwelve.
const CHUNK_SIZE: usize = 8192;

/// The domain separation suffix of SHA-3.
const SUFFIX_SHA3: u8 = 0x06;

/// The domain separation suffix of SHAKE.
const SUFFIX_SHAKE: u8 = 0x1f;

/// The domain separation suffix of cSHAKE with a non-empty name or customization.
const SUFFIX_CSHAKE: u8 = 0x04;

/// The domain separation byte of a KangarooTwelve message of a single chunk.
const SUFFIX_KT_SINGLE: u8 = 0x07;

/// The domain separation byte of the final node of a KangarooTwelve tree.
const SUFFIX_KT_FINAL: u8 = 0x06;

/// The domain separation byte of a leaf of a KangarooTwelve tree.
const SUFFIX_KT_LEAF: u8 = 0x0b;

/// The number of rounds of the permutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rounds {
    /// The 24 rounds of Keccak-f[1600].
    Full,
    /// The 12 rounds of TurboSHAKE and KangarooTwelve.
    Reduced,
}

/// Applies the Keccak permutation to the state.
fn permute(state: &mut [u64; LANES], rounds: Rounds) {
    let backend = Keccak::new();
    match rounds {
        Rounds::Full => backend.with_p1600::<24>(|function| function(state)),
        Rounds::Reduced => backend.with_p1600::<12>(|function| function(state)),
    }
}

/// XORs `data` into the state starting at the byte `offset`.
fn xor_into(state: &mut [u64; LANES], offset: usize, data: &[u8]) {
    let mut position = offset;
    let mut rest = data;
    while !rest.is_empty() {
        let skip = position % 8;
        let count = (8 - skip).min(rest.len());
        let Some((chunk, remaining)) = rest.split_at_checked(count) else {
            break;
        };
        let mut word = [0_u8; 8];
        for (target, source) in word.iter_mut().skip(skip).zip(chunk) {
            *target = *source;
        }
        if let Some(lane) = state.get_mut(position / 8) {
            *lane ^= u64::from_le_bytes(word);
        }
        position += count;
        rest = remaining;
    }
}

/// Copies bytes of the state starting at the byte `offset` into `out`.
fn read_from(state: &[u64; LANES], offset: usize, out: &mut [u8]) {
    let mut position = offset;
    let mut written = 0;
    while written < out.len() {
        let skip = position % 8;
        let count = (8 - skip).min(out.len() - written);
        let word = state.get(position / 8).copied().unwrap_or_default().to_le_bytes();
        let Some(target) = out.get_mut(written..written + count) else {
            break;
        };
        for (byte, source) in target.iter_mut().zip(word.iter().skip(skip)) {
            *byte = *source;
        }
        position += count;
        written += count;
    }
}

/// The sponge construction over Keccak-p[1600].
#[derive(Clone)]
pub(crate) struct Sponge {
    state: [u64; LANES],
    rate: usize,
    rounds: Rounds,
    offset: usize,
}

impl Sponge {
    /// A sponge with the given rate in bytes.
    pub(crate) fn new(rate: usize, rounds: Rounds) -> Sponge {
        Sponge { state: [0; LANES], rate, rounds, offset: 0 }
    }

    /// Absorbs data; it must not be called after [`Sponge::pad`].
    pub(crate) fn absorb(&mut self, data: &[u8]) {
        let mut rest = data;
        while !rest.is_empty() {
            let count = (self.rate - self.offset).min(rest.len());
            let Some((chunk, remaining)) = rest.split_at_checked(count) else {
                break;
            };
            xor_into(&mut self.state, self.offset, chunk);
            self.offset += count;
            rest = remaining;
            if self.offset == self.rate {
                permute(&mut self.state, self.rounds);
                self.offset = 0;
            }
        }
    }

    /// Ends the absorbing phase with the domain separation byte `suffix` and the
    /// final padding bit.
    pub(crate) fn pad(&mut self, suffix: u8) {
        xor_into(&mut self.state, self.offset, &[suffix]);
        xor_into(&mut self.state, self.rate - 1, &[0x80]);
        permute(&mut self.state, self.rounds);
        self.offset = 0;
    }

    /// Fills `out` with output; it must be called after [`Sponge::pad`].
    pub(crate) fn squeeze(&mut self, out: &mut [u8]) {
        let mut written = 0;
        while written < out.len() {
            if self.offset == self.rate {
                permute(&mut self.state, self.rounds);
                self.offset = 0;
            }
            let count = (self.rate - self.offset).min(out.len() - written);
            let Some(target) = out.get_mut(written..written + count) else {
                break;
            };
            read_from(&self.state, self.offset, target);
            self.offset += count;
            written += count;
        }
    }
}

/// The big-endian bytes of `value` without leading zeros, at least one byte.
fn minimal_bytes(value: u64) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let skip = bytes.iter().take(7).take_while(|byte| **byte == 0).count();
    bytes.get(skip..).unwrap_or_default().to_vec()
}

/// `left_encode` of NIST SP 800-185.
fn left_encode(value: u64) -> Vec<u8> {
    let mut out = minimal_bytes(value);
    out.insert(0, num_traits::AsPrimitive::<u8>::as_(out.len()));
    out
}

/// `right_encode` of NIST SP 800-185.
fn right_encode(value: u64) -> Vec<u8> {
    let mut out = minimal_bytes(value);
    out.push(num_traits::AsPrimitive::<u8>::as_(out.len()));
    out
}

/// `encode_string` of NIST SP 800-185.
fn encode_string(text: &[u8]) -> Vec<u8> {
    let mut out = left_encode(text.len() as u64 * 8);
    out.extend_from_slice(text);
    out
}

/// `bytepad` of NIST SP 800-185 over the concatenation of `parts`.
fn bytepad(parts: &[&[u8]], width: usize) -> Vec<u8> {
    let mut out = left_encode(width as u64);
    for part in parts {
        out.extend_from_slice(part);
    }
    while !out.len().is_multiple_of(width) {
        out.push(0);
    }
    out
}

/// The members of the Keccak family that `createHash` offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// SHA3-224.
    Sha3_224,
    /// SHA3-256.
    Sha3_256,
    /// SHA3-384.
    Sha3_384,
    /// SHA3-512.
    Sha3_512,
    /// SHAKE128.
    Shake128,
    /// SHAKE256.
    Shake256,
}

impl Kind {
    /// The kind named `name` in lower case; `None` for any other name.
    pub(crate) fn parse(name: &str) -> Option<Kind> {
        Some(match name {
            "sha3-224" => Kind::Sha3_224,
            "sha3-256" => Kind::Sha3_256,
            "sha3-384" => Kind::Sha3_384,
            "sha3-512" => Kind::Sha3_512,
            "shake128" | "shake-128" | "cshake128" => Kind::Shake128,
            "shake256" | "shake-256" | "cshake256" => Kind::Shake256,
            _ => return None,
        })
    }

    /// The rate of the sponge in bytes, which is also the block size of HMAC.
    pub(crate) fn rate(self) -> usize {
        match self {
            Kind::Sha3_224 => 144,
            Kind::Sha3_256 | Kind::Shake256 => 136,
            Kind::Sha3_384 => 104,
            Kind::Sha3_512 => 72,
            Kind::Shake128 => 168,
        }
    }

    /// The default size of the output in bytes.
    pub(crate) fn output_size(self) -> usize {
        match self {
            Kind::Sha3_224 => 28,
            Kind::Shake128 => 16,
            Kind::Sha3_256 | Kind::Shake256 => 32,
            Kind::Sha3_384 => 48,
            Kind::Sha3_512 => 64,
        }
    }

    /// Whether the output length is free.
    pub(crate) fn is_xof(self) -> bool {
        matches!(self, Kind::Shake128 | Kind::Shake256)
    }
}

/// A running SHA-3, SHAKE or cSHAKE digest.
#[derive(Clone)]
pub(crate) struct KeccakHash {
    kind: Kind,
    sponge: Sponge,
    suffix: u8,
}

impl KeccakHash {
    /// A digest of `kind`.
    pub(crate) fn new(kind: Kind) -> KeccakHash {
        let suffix = if kind.is_xof() { SUFFIX_SHAKE } else { SUFFIX_SHA3 };
        KeccakHash { kind, sponge: Sponge::new(kind.rate(), Rounds::Full), suffix }
    }

    /// A SHAKE digest customized with a function name and a customization
    /// string; with both empty it is the plain SHAKE.
    pub(crate) fn new_customized(kind: Kind, function_name: &[u8], customization: &[u8]) -> KeccakHash {
        let mut hash = KeccakHash::new(kind);
        if kind.is_xof() && !(function_name.is_empty() && customization.is_empty()) {
            let header = bytepad(&[&encode_string(function_name), &encode_string(customization)], kind.rate());
            hash.sponge.absorb(&header);
            hash.suffix = SUFFIX_CSHAKE;
        }
        hash
    }

    /// The kind of the digest.
    pub(crate) fn kind(&self) -> Kind {
        self.kind
    }

    /// Absorbs data.
    pub(crate) fn update(&mut self, data: &[u8]) {
        self.sponge.absorb(data);
    }

    /// The output of `length` bytes; `None` when the memory for it is not
    /// available.
    pub(crate) fn finish(mut self, length: usize) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        out.try_reserve_exact(length).ok()?;
        out.resize(length, 0);
        self.sponge.pad(self.suffix);
        self.sponge.squeeze(&mut out);
        Some(out)
    }
}

/// The strength of a function that exists in two sizes: 128 or 256 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strength {
    /// The 128-bit variant.
    Bits128,
    /// The 256-bit variant.
    Bits256,
}

impl Strength {
    /// Returns the rate of the strength in bytes.
    fn rate(self) -> usize {
        match self {
            Strength::Bits128 => 168,
            Strength::Bits256 => 136,
        }
    }

    /// The size in bytes of a KangarooTwelve chaining value.
    fn chaining_value_size(self) -> usize {
        match self {
            Strength::Bits128 => 32,
            Strength::Bits256 => 64,
        }
    }
}

/// Allocates the output of the length, if the allocation succeeds.
fn allocate(length: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(length).ok()?;
    out.resize(length, 0);
    Some(out)
}

/// KMAC of NIST SP 800-185 with a fixed output of `length` bytes.
pub(crate) fn kmac(
    strength: Strength,
    key: &[u8],
    data: &[u8],
    customization: &[u8],
    length: usize,
) -> Option<Vec<u8>> {
    let mut out = allocate(length)?;
    let rate = strength.rate();
    let mut sponge = Sponge::new(rate, Rounds::Full);
    sponge.absorb(&bytepad(&[&encode_string(b"KMAC"), &encode_string(customization)], rate));
    sponge.absorb(&bytepad(&[&encode_string(key)], rate));
    sponge.absorb(data);
    sponge.absorb(&right_encode(length as u64 * 8));
    sponge.pad(SUFFIX_CSHAKE);
    sponge.squeeze(&mut out);
    Some(out)
}

/// TurboSHAKE of RFC 9861 with the domain separation byte `domain`, which must
/// lie in `0x01..=0x7f`.
pub(crate) fn turboshake(strength: Strength, data: &[u8], domain: u8, length: usize) -> Option<Vec<u8>> {
    let mut out = allocate(length)?;
    let mut sponge = Sponge::new(strength.rate(), Rounds::Reduced);
    sponge.absorb(data);
    sponge.pad(domain);
    sponge.squeeze(&mut out);
    Some(out)
}

/// `length_encode` of RFC 9861.
fn length_encode(value: u64) -> Vec<u8> {
    if value == 0 {
        return vec![0];
    }
    right_encode(value)
}

/// KangarooTwelve of RFC 9861.
pub(crate) fn kangaroo_twelve(
    strength: Strength,
    message: &[u8],
    customization: &[u8],
    length: usize,
) -> Option<Vec<u8>> {
    let mut input = Vec::with_capacity(message.len() + customization.len() + 9);
    input.extend_from_slice(message);
    input.extend_from_slice(customization);
    input.extend_from_slice(&length_encode(customization.len() as u64));
    if input.len() <= CHUNK_SIZE {
        return turboshake(strength, &input, SUFFIX_KT_SINGLE, length);
    }
    let mut chunks = input.chunks(CHUNK_SIZE);
    let first = chunks.next().unwrap_or(&[]);
    let mut node = Vec::with_capacity(first.len() + 8);
    node.extend_from_slice(first);
    node.extend_from_slice(&[3, 0, 0, 0, 0, 0, 0, 0]);
    let mut leaves = 0_u64;
    for chunk in chunks {
        node.extend_from_slice(&turboshake(strength, chunk, SUFFIX_KT_LEAF, strength.chaining_value_size())?);
        leaves += 1;
    }
    node.extend_from_slice(&length_encode(leaves));
    node.extend_from_slice(&[0xff, 0xff]);
    turboshake(strength, &node, SUFFIX_KT_FINAL, length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the hexadecimal text of the bytes for the tests.
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Returns the hexadecimal digest of the data for the tests.
    fn digest(kind: Kind, data: &[u8], length: usize) -> String {
        let mut hash = KeccakHash::new(kind);
        hash.update(data);
        hex(&hash.finish(length).unwrap())
    }

    /// Returns the test pattern of the length.
    fn pattern(length: usize) -> Vec<u8> {
        (0..length).map(|index| num_traits::AsPrimitive::<u8>::as_(index % 251)).collect()
    }

    /// Covers the case: sha3 matches fips 202.
    #[test]
    fn sha3_matches_fips_202() {
        assert_eq!(digest(Kind::Sha3_224, b"", 28), "6b4e03423667dbb73b6e15454f0eb1abd4597f9a1b078e3f5b5a6bc7");
        assert_eq!(digest(Kind::Sha3_256, b"", 32), "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a");
        assert_eq!(digest(Kind::Sha3_256, b"abc", 32), "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532");
        assert_eq!(
            digest(Kind::Sha3_384, b"abc", 48),
            "ec01498288516fc926459f58e2c6ad8df9b473cb0fc08c2596da7cf0e49be4b298d88cea927ac7f539f1edf228376d25"
        );
        assert_eq!(
            digest(Kind::Sha3_512, b"abc", 64),
            "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0"
        );
    }

    /// Covers the case: sha3 input may arrive in pieces.
    #[test]
    fn sha3_input_may_arrive_in_pieces() {
        let data = pattern(1000);
        let mut split = KeccakHash::new(Kind::Sha3_256);
        for piece in data.chunks(7) {
            split.update(piece);
        }
        assert_eq!(hex(&split.finish(32).unwrap()), digest(Kind::Sha3_256, &data, 32));
    }

    /// Covers the case: shake matches fips 202.
    #[test]
    fn shake_matches_fips_202() {
        assert_eq!(digest(Kind::Shake128, b"", 32), "7f9c2ba4e88f827d616045507605853ed73b8093f6efbc88eb1a6eacfa66ef26");
        assert_eq!(digest(Kind::Shake128, b"abc", 32), "5881092dd818bf5cf8a3ddb793fbcba74097d5c526a6d35f97b83351940f2cc8");
        assert_eq!(digest(Kind::Shake256, b"", 32), "46b9dd2b0ba88d13233b3feb743eeb243fcd52ea62b81b82b50c27646ed5762f");
        assert_eq!(digest(Kind::Shake128, b"", 0), "");
    }

    /// Covers the case: shake output extends across blocks.
    #[test]
    fn shake_output_extends_across_blocks() {
        let long = digest(Kind::Shake128, b"abc", 400);
        assert_eq!(long.len(), 800);
        assert!(long.starts_with(&digest(Kind::Shake128, b"abc", 169)));
    }

    /// Covers the case: cshake matches sp 800 185.
    #[test]
    fn cshake_matches_sp_800_185() {
        let mut sample = KeccakHash::new_customized(Kind::Shake128, b"", b"Email Signature");
        sample.update(&[0, 1, 2, 3]);
        assert_eq!(
            hex(&sample.finish(32).unwrap()),
            "c1c36925b6409a04f1b504fcbca9d82b4017277cb5ed2b2065fc1d3814d5aaf5"
        );
        let mut second = KeccakHash::new_customized(Kind::Shake256, b"", b"Email Signature");
        second.update(&[0, 1, 2, 3]);
        assert_eq!(
            hex(&second.finish(64).unwrap()),
            "d008828e2b80ac9d2218ffee1d070c48b8e4c87bff32c9699d5b6896eee0edd164020e2be0560858d9c00c037e34a96937c561a74c412bb4c746469527281c8c"
        );
    }

    /// Covers the case: cshake with empty parameters is shake.
    #[test]
    fn cshake_with_empty_parameters_is_shake() {
        let mut plain = KeccakHash::new_customized(Kind::Shake256, b"", b"");
        plain.update(b"abc");
        assert_eq!(hex(&plain.finish(40).unwrap()), digest(Kind::Shake256, b"abc", 40));
    }

    /// Covers the case: kmac matches sp 800 185.
    #[test]
    fn kmac_matches_sp_800_185() {
        let key: Vec<u8> = (0x40..0x60).collect();
        let data = [0_u8, 1, 2, 3];
        assert_eq!(
            hex(&kmac(Strength::Bits128, &key, &data, b"", 32).unwrap()),
            "e5780b0d3ea6f7d3a429c5706aa43a00fadbd7d49628839e3187243f456ee14e"
        );
        assert_eq!(
            hex(&kmac(Strength::Bits128, &key, &data, b"My Tagged Application", 32).unwrap()),
            "3b1fba963cd8b0b59e8c1a6d71888b7143651af8ba0a7070c0979e2811324aa5"
        );
        let long: Vec<u8> = (0..200).map(num_traits::AsPrimitive::<u8>::as_).collect();
        assert_eq!(
            hex(&kmac(Strength::Bits256, &key, &long, b"My Tagged Application", 64).unwrap()),
            "b58618f71f92e1d56c1b8c55ddd7cd188b97b4ca4d99831eb2699a837da2e4d970fbacfde50033aea585f1a2708510c32d07880801bd182898fe476876fc8965"
        );
        assert_eq!(
            hex(&kmac(Strength::Bits256, &key, &long, b"", 64).unwrap()),
            "75358cf39e41494e949707927cee0af20a3ff553904c86b08f21cc414bcfd691589d27cf5e15369cbbff8b9a4c2eb17800855d0235ff635da82533ec6b759b69"
        );
    }

    /// Covers the case: turboshake matches rfc 9861.
    #[test]
    fn turboshake_matches_rfc_9861() {
        assert_eq!(
            hex(&turboshake(Strength::Bits128, b"", 0x1f, 32).unwrap()),
            "1e415f1c5983aff2169217277d17bb538cd945a397ddec541f1ce41af2c1b74c"
        );
        assert_eq!(
            hex(&turboshake(Strength::Bits256, b"", 0x1f, 64).unwrap()),
            "367a329dafea871c7802ec67f905ae13c57695dc2c6663c61035f59a18f8e7db11edc0e12e91ea60eb6b32df06dd7f002fbafabb6e13ec1cc20d995547600db0"
        );
    }

    /// Covers the case: kangaroo twelve matches rfc 9861.
    #[test]
    fn kangaroo_twelve_matches_rfc_9861() {
        assert_eq!(
            hex(&kangaroo_twelve(Strength::Bits128, b"", b"", 32).unwrap()),
            "1ac2d450fc3b4205d19da7bfca1b37513c0803577ac7167f06fe2ce1f0ef39e5"
        );
        assert_eq!(
            hex(&kangaroo_twelve(Strength::Bits256, b"", b"", 64).unwrap()),
            "b23d2e9cea9f4904e02bec06817fc10ce38ce8e93ef4c89e6537076af8646404e3e8b68107b8833a5d30490aa33482353fd4adc7148ecb782855003aaebde4a9"
        );
        assert_eq!(
            hex(&kangaroo_twelve(Strength::Bits128, &pattern(1), b"", 32).unwrap()),
            "2bda92450e8b147f8a7cb629e784a058efca7cf7d8218e02d345dfaa65244a1f"
        );
        assert_eq!(
            hex(&kangaroo_twelve(Strength::Bits128, b"", &pattern(1), 32).unwrap()),
            "fab658db63e94a246188bf7af69a133045f46ee984c56e3c3328caaf1aa1a583"
        );
    }

    /// Covers the case: length encoding follows the specifications.
    #[test]
    fn length_encoding_follows_the_specifications() {
        assert_eq!(left_encode(0), vec![1, 0]);
        assert_eq!(left_encode(168), vec![1, 168]);
        assert_eq!(left_encode(256), vec![2, 1, 0]);
        assert_eq!(right_encode(0), vec![0, 1]);
        assert_eq!(right_encode(65536), vec![1, 0, 0, 3]);
        assert_eq!(length_encode(0), vec![0]);
        assert_eq!(length_encode(12), vec![12, 1]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
