// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-bindings/src/bindings/crypto/argon2_long.rs
// Responsibility:   Argon2d, Argon2i and Argon2id of RFC 9106 for associated data longer than the argon2 crate accepts.
// Dependencies:     blake2, crate::bindings::crypto::argon2_job
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Argon2 with associated data of any length.
//!
//! The `argon2` crate keeps the associated data in a buffer of 32 bytes, while
//! RFC 9106 allows up to 2^32 - 1 bytes. This module computes the whole
//! function of RFC 9106 (section 3): the initial hash `H0` over all inputs, the
//! variable-length hash `H'`, the first two blocks of every lane, the passes
//! over the memory with data-dependent (Argon2d), data-independent (Argon2i)
//! or mixed (Argon2id) indexing, the compression function `G` with the
//! multiplication of BlaMka, and the final XOR of the last blocks. Versions
//! 0x10 and 0x13 are supported. The lanes run one after another within each
//! slice, which gives the same result as running them in parallel.

use blake2::Blake2bVarCore;
use blake2::digest::block_api::{UpdateCore, VariableOutputCore};
use blake2::digest::block_buffer::LazyBuffer;

use super::argon2_job::Argon2Input;

/// The number of 64-bit words of a block of 1024 bytes.
const WORDS: usize = 128;
/// The number of slices of a lane.
const SYNC_POINTS: usize = 4;
/// The largest number of lanes.
const MAX_LANES: u32 = 0x00FF_FFFF;

/// A block of the memory.
type Block = [u64; WORDS];

/// BLAKE2b of the concatenation of `parts` with an output of `length` bytes,
/// from 1 to 64; `None` for another length.
fn blake2b(length: usize, parts: &[&[u8]]) -> Option<Vec<u8>> {
    let mut core = Blake2bVarCore::new(length).ok()?;
    let mut buffer = LazyBuffer::new(&[]);
    for part in parts {
        buffer.digest_blocks(part, |blocks| core.update_blocks(blocks));
    }
    let mut full = Default::default();
    core.finalize_variable_core(&mut buffer, &mut full);
    full.get(..length).map(<[u8]>::to_vec)
}

/// The variable-length hash `H'` of RFC 9106 (section 3.3) with an output of
/// `length` bytes over the concatenation of `parts`.
fn h_prime(length: usize, parts: &[&[u8]]) -> Option<Vec<u8>> {
    let prefix = u32::try_from(length).ok()?.to_le_bytes();
    let mut input: Vec<&[u8]> = Vec::with_capacity(parts.len() + 1);
    input.push(&prefix);
    input.extend_from_slice(parts);
    if length <= 64 {
        return blake2b(length, &input);
    }
    let rounds = length.div_ceil(32) - 2;
    let mut out = Vec::with_capacity(length);
    let mut last = blake2b(64, &input)?;
    out.extend_from_slice(last.get(..32)?);
    for _ in 1..rounds {
        last = blake2b(64, &[&last])?;
        out.extend_from_slice(last.get(..32)?);
    }
    out.extend(blake2b(length - 32 * rounds, &[&last])?);
    Some(out)
}

/// The block of the 1024 bytes `bytes`, read as little-endian words.
fn block_of(bytes: &[u8]) -> Block {
    let mut block = [0_u64; WORDS];
    for (word, chunk) in block.iter_mut().zip(bytes.as_chunks::<8>().0) {
        *word = u64::from_le_bytes(*chunk);
    }
    block
}

/// The 1024 bytes of `block` as little-endian words.
fn bytes_of(block: &Block) -> Vec<u8> {
    block.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// The multiplication-hardened addition of BlaMka: `x + y + 2 * xl * yl`,
/// with `xl` and `yl` the low 32 bits.
fn blamka(x: u64, y: u64) -> u64 {
    let product = (x & 0xFFFF_FFFF).wrapping_mul(y & 0xFFFF_FFFF);
    x.wrapping_add(y).wrapping_add(product.wrapping_mul(2))
}

/// Returns the word at `index` of `words`, or 0 when the index is out of range.
fn word_at(words: &[u64], index: usize) -> u64 {
    words.get(index).copied().unwrap_or_default()
}

/// Stores `value` as the word at `index` of `words`; an index out of range is ignored.
fn set_word(words: &mut [u64], index: usize, value: u64) {
    if let Some(slot) = words.get_mut(index) {
        *slot = value;
    }
}

/// The function `GB` of RFC 9106 (section 3.6) on the words `a`, `b`, `c`, `d`.
fn gb(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize) {
    let (mut wa, mut wb, mut wc, mut wd) = (word_at(v, a), word_at(v, b), word_at(v, c), word_at(v, d));
    wa = blamka(wa, wb);
    wd = (wd ^ wa).rotate_right(32);
    wc = blamka(wc, wd);
    wb = (wb ^ wc).rotate_right(24);
    wa = blamka(wa, wb);
    wd = (wd ^ wa).rotate_right(16);
    wc = blamka(wc, wd);
    wb = (wb ^ wc).rotate_right(63);
    set_word(v, a, wa);
    set_word(v, b, wb);
    set_word(v, c, wc);
    set_word(v, d, wd);
}

/// The permutation `P` of RFC 9106 (section 3.6) on sixteen words.
fn permute(v: &mut [u64; 16]) {
    gb(v, 0, 4, 8, 12);
    gb(v, 1, 5, 9, 13);
    gb(v, 2, 6, 10, 14);
    gb(v, 3, 7, 11, 15);
    gb(v, 0, 5, 10, 15);
    gb(v, 1, 6, 11, 12);
    gb(v, 2, 7, 8, 13);
    gb(v, 3, 4, 9, 14);
}

/// The compression function `G` of RFC 9106 (section 3.5): `P` over the rows
/// and then the columns of `X xor Y`, XORed with `X xor Y`.
fn compress(x: &Block, y: &Block) -> Block {
    let mut r = [0_u64; WORDS];
    for ((out, a), b) in r.iter_mut().zip(x).zip(y) {
        *out = a ^ b;
    }
    let mut q = r;
    for row in q.as_chunks_mut::<16>().0 {
        permute(row);
    }
    for column in 0..8 {
        let mut v = [0_u64; 16];
        for (k, pair) in v.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let base = 2 * column + 16 * k;
            *pair = [word_at(&q, base), word_at(&q, base + 1)];
        }
        permute(&mut v);
        for (k, pair) in v.as_chunks::<2>().0.iter().enumerate() {
            let base = 2 * column + 16 * k;
            let [low, high] = *pair;
            set_word(&mut q, base, low);
            set_word(&mut q, base + 1, high);
        }
    }
    for (out, value) in q.iter_mut().zip(&r) {
        *out ^= value;
    }
    q
}

/// The shape of the memory and the constants of one derivation.
struct Shape {
    lanes: usize,
    lane_length: usize,
    segment_length: usize,
    total: usize,
    passes: usize,
    kind: u64,
    version: u32,
}

/// The position of the segment that [`fill_segment`] fills.
struct Position {
    pass: usize,
    slice: usize,
    lane: usize,
}

/// The index within the reference lane of the block that block `index` of
/// the segment at `at` refers to (RFC 9106, section 3.4.2).
fn reference_index(shape: &Shape, at: &Position, index: usize, random: u64, same_lane: bool) -> usize {
    let segment = shape.segment_length;
    let first = usize::from(index == 0);
    let area = if at.pass == 0 {
        if at.slice == 0 {
            index - 1
        } else if same_lane {
            at.slice * segment + index - 1
        } else {
            at.slice * segment - first
        }
    } else if same_lane {
        shape.lane_length - segment + index - 1
    } else {
        shape.lane_length - segment - first
    };
    let area = area as u64;
    let relative = (random * random) >> 32;
    let relative = area - 1 - ((area * relative) >> 32);
    let start = if at.pass != 0 && at.slice != SYNC_POINTS - 1 { (at.slice + 1) * segment } else { 0 };
    num_traits::AsPrimitive::<usize>::as_((start as u64 + relative) % shape.lane_length as u64)
}

/// The next block of addresses of data-independent indexing.
fn next_addresses(input: &mut Block) -> Block {
    input[6] += 1;
    let zero = [0_u64; WORDS];
    let once = compress(&zero, input);
    compress(&zero, &once)
}

/// Fills one segment of the memory (RFC 9106, section 3.4).
fn fill_segment(memory: &mut [Block], shape: &Shape, at: &Position) -> Option<()> {
    let independent = shape.kind == 1 || (shape.kind == 2 && at.pass == 0 && at.slice < SYNC_POINTS / 2);
    let mut input = [0_u64; WORDS];
    let mut addresses = [0_u64; WORDS];
    if independent {
        input[0] = at.pass as u64;
        input[1] = at.lane as u64;
        input[2] = at.slice as u64;
        input[3] = shape.total as u64;
        input[4] = shape.passes as u64;
        input[5] = shape.kind;
    }
    let start = if at.pass == 0 && at.slice == 0 { 2 } else { 0 };
    if start == 2 && independent {
        addresses = next_addresses(&mut input);
    }
    let first = at.lane * shape.lane_length + at.slice * shape.segment_length;
    let mut previous = if (first + start).is_multiple_of(shape.lane_length) {
        first + start + shape.lane_length - 1
    } else {
        first + start - 1
    };
    for index in start..shape.segment_length {
        let current = first + index;
        if current % shape.lane_length == 1 {
            previous = current - 1;
        }
        let random = if independent {
            if index % WORDS == 0 {
                addresses = next_addresses(&mut input);
            }
            word_at(&addresses, index % WORDS)
        } else {
            memory.get(previous)?[0]
        };
        let reference_lane =
            if at.pass == 0 && at.slice == 0 { at.lane } else { ((random >> 32) % shape.lanes as u64) as usize };
        let same_lane = reference_lane == at.lane;
        let reference = reference_lane * shape.lane_length
            + reference_index(shape, at, index, random & 0xFFFF_FFFF, same_lane);
        let next = compress(memory.get(previous)?, memory.get(reference)?);
        let slot = memory.get_mut(current)?;
        if at.pass == 0 || shape.version == 0x10 {
            *slot = next;
        } else {
            for (word, value) in slot.iter_mut().zip(&next) {
                *word ^= value;
            }
        }
        previous += 1;
    }
    Some(())
}

/// The initial hash `H0` of RFC 9106 (section 3.2) over the parameters and
/// all inputs; `None` when an input is longer than 2^32 - 1 bytes.
fn initial_hash(input: &Argon2Input, kind: u64, version: u32) -> Option<Vec<u8>> {
    let length = |bytes: &[u8]| u32::try_from(bytes.len()).ok().map(u32::to_le_bytes);
    blake2b(
        64,
        &[
            &input.parallelism.to_le_bytes(),
            &u32::try_from(input.tag_length).ok()?.to_le_bytes(),
            &input.memory.to_le_bytes(),
            &input.passes.to_le_bytes(),
            &version.to_le_bytes(),
            &u32::try_from(kind).ok()?.to_le_bytes(),
            &length(&input.message)?,
            &input.message,
            &length(&input.nonce)?,
            &input.nonce,
            &length(&input.secret)?,
            &input.secret,
            &length(&input.associated_data)?,
            &input.associated_data,
        ],
    )
}

/// Derives the tag of RFC 9106 for `input`; `None` when a parameter is
/// outside the ranges of RFC 9106 or the memory cannot be allocated.
pub(super) fn derive(input: &Argon2Input, kind: u64, version: u32) -> Option<Vec<u8>> {
    if input.parallelism == 0 || input.parallelism > MAX_LANES || input.passes == 0 {
        return None;
    }
    if input.tag_length < 4 || input.nonce.len() < 8 || u64::from(input.memory) < 8 * u64::from(input.parallelism) {
        return None;
    }
    let lanes = usize::try_from(input.parallelism).ok()?;
    let segment_length = usize::try_from(input.memory).ok()? / (SYNC_POINTS * lanes);
    let lane_length = segment_length * SYNC_POINTS;
    let shape = Shape {
        lanes,
        lane_length,
        segment_length,
        total: lane_length * lanes,
        passes: usize::try_from(input.passes).ok()?,
        kind,
        version,
    };
    let h0 = initial_hash(input, kind, version)?;
    let mut memory: Vec<Block> = Vec::new();
    memory.try_reserve_exact(shape.total).ok()?;
    memory.resize(shape.total, [0_u64; WORDS]);
    for lane in 0..lanes {
        let lane_number = u32::try_from(lane).ok()?.to_le_bytes();
        for first in 0_u32..2 {
            let bytes = h_prime(1024, &[&h0, &first.to_le_bytes(), &lane_number])?;
            *memory.get_mut(lane * lane_length + first as usize)? = block_of(&bytes);
        }
    }
    for pass in 0..shape.passes {
        for slice in 0..SYNC_POINTS {
            for lane in 0..lanes {
                fill_segment(&mut memory, &shape, &Position { pass, slice, lane })?;
            }
        }
    }
    let mut last = *memory.get(lane_length - 1)?;
    for lane in 1..lanes {
        for (word, value) in last.iter_mut().zip(memory.get(lane * lane_length + lane_length - 1)?) {
            *word ^= value;
        }
    }
    h_prime(input.tag_length, &[&bytes_of(&last)])
}

#[cfg(test)]
mod tests {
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
        assert_eq!(tag(&input, 0, 0x13), "512b391b6f1162975371d30919734294f868e3be3984f3c1a13a4db9fabe4acb");
        assert_eq!(tag(&input, 1, 0x13), "c814d9d1dc7f37aa13f0d77f2494bda1c8de6b016dd388d29952a4c4672b6ce8");
        assert_eq!(tag(&input, 2, 0x13), "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
    }

    /// Values of OpenSSL 3.5 (`openssl kdf ARGON2*` with `hexad`).
    #[test]
    fn long_associated_data_matches_openssl() {
        let input = rfc_input(64);
        assert_eq!(tag(&input, 0, 0x13), "b5a17f828e10ea03e0049eee4f3d3ba9268d564d73f1addb52304d39a97bce97");
        assert_eq!(tag(&input, 1, 0x13), "ff34e64d4d6d9b3ca9ef0cdb00fc6fde32378e520dc2eec493f24dab3d893281");
        assert_eq!(tag(&input, 2, 0x13), "a54031ff76d3650dc949a358c4b621d5abab79c9560f159a73281249e3463973");
        assert_eq!(tag(&rfc_input(33), 2, 0x13), "6d12d74fbd885195196d9605aa5646df57a7a27d367049471e7889038cae558a");
        assert_eq!(tag(&rfc_input(1000), 2, 0x13), "616a0062c18306b3b15ea0e77bef7aeee94316769170fa2411341e692a7c06a7");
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
        assert_eq!(tag(&version_10, 1, 0x10), "95c0a6434ea3184ead7dfbe8fd413d6ce381d130f621052aa485fcbedc759e94");
    }

    /// The module agrees with the `argon2` crate wherever the crate accepts
    /// the inputs, including tags longer than 64 bytes and memory that is not
    /// a multiple of four times the lanes.
    #[test]
    fn short_associated_data_matches_the_crate() {
        for (kind, algorithm) in [(0, Algorithm::Argon2d), (1, Algorithm::Argon2i), (2, Algorithm::Argon2id)] {
            for (version, number) in [(Version::V0x10, 0x10), (Version::V0x13, 0x13)] {
                for (lanes, memory, passes, tag_length) in [(1, 8, 1, 16), (3, 37, 2, 100), (2, 64, 3, 65)] {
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
