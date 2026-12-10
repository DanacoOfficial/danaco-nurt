// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/string_decoder.rs
// Responsibility:   The internalBinding('string_decoder') binding: streaming decoding of bytes split between chunks.
// Dependencies:     nurt_js, crate::environment, crate::bindings::buffer
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `string_decoder` binding.
//!
//! `StringDecoder` of `lib/string_decoder.js` keeps its state in a `Buffer` of
//! `kSize` (7) bytes: bytes 0 to 3 hold the bytes of an incomplete character,
//! byte `kMissingBytes` (4) the count of bytes the character still needs, byte
//! `kBufferedBytes` (5) the count of bytes held, byte `kEncodingField` (6) the
//! number of the encoding in `encodings`.
//!
//! * `decode(state, chunk)` returns the text of the held bytes and the chunk,
//!   holding back the bytes of an incomplete UTF-8 character, an odd byte or a
//!   high surrogate of UTF-16, or the bytes of base64 that do not fill a group
//!   of three;
//! * `flush(state)` returns the text of the held bytes (U+FFFD for an
//!   incomplete UTF-8 character) and empties the state.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::bindings::buffer::{EncodingId, decode_bytes};
use crate::environment::Environment;
use crate::errors;

const MISSING: usize = 4;
const BUFFERED: usize = 5;
const ENCODING: usize = 6;
const SIZE: usize = 7;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_number(exports, "kIncompleteCharactersStart", 0.0)?;
    scope.set_number(exports, "kIncompleteCharactersEnd", 4.0)?;
    scope.set_number(exports, "kMissingBytes", MISSING as f64)?;
    scope.set_number(exports, "kBufferedBytes", BUFFERED as f64)?;
    scope.set_number(exports, "kEncodingField", ENCODING as f64)?;
    scope.set_number(exports, "kNumFields", SIZE as f64)?;
    scope.set_number(exports, "kSize", SIZE as f64)?;
    let mut names = Vec::with_capacity(EncodingId::NAMES.len());
    for name in EncodingId::NAMES {
        names.push(scope.string(name)?);
    }
    let encodings = scope.new_array_from(&names)?;
    scope.set_named(exports, "encodings", encodings)?;
    scope.set_method(exports, "decode", 2, decode)?;
    scope.set_method(exports, "flush", 1, flush)?;
    Ok(())
}

/// The state of a decoder read from its `Buffer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    held: Vec<u8>,
    missing: u8,
    encoding: u8,
}

impl State {
    /// Reads the decoder state from the given bytes.
    fn read(bytes: &[u8]) -> State {
        let buffered = usize::from(bytes.get(BUFFERED).copied().unwrap_or(0)).min(4);
        State {
            held: bytes.get(..buffered).unwrap_or(&[]).to_vec(),
            missing: bytes.get(MISSING).copied().unwrap_or(0),
            encoding: bytes.get(ENCODING).copied().unwrap_or(1),
        }
    }

    /// Writes the decoder state into the given bytes.
    fn write(&self, bytes: &mut [u8]) {
        if bytes.len() < SIZE {
            return;
        }
        if let Some(head) = bytes.get_mut(..4) {
            head.fill(0);
            if let Some(window) = head.get_mut(..self.held.len()) {
                window.copy_from_slice(&self.held);
            }
        }
        if let Some(slot) = bytes.get_mut(MISSING) {
            *slot = self.missing;
        }
        if let Some(slot) = bytes.get_mut(BUFFERED) {
            *slot = num_traits::AsPrimitive::<u8>::as_(self.held.len());
        }
    }
}

/// The count of trailing bytes of `data` that start a UTF-8 character not yet
/// complete, and the count of bytes that character still needs.
fn utf8_tail(data: &[u8]) -> (usize, u8) {
    for back in 1..=data.len().min(3) {
        let Some(&byte) = data.get(data.len() - back) else {
            continue;
        };
        if byte & 0xc0 == 0x80 {
            continue;
        }
        let needed = match byte {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return (0, 0),
        };
        return if needed > back {
            (back, num_traits::AsPrimitive::<u8>::as_(needed - back))
        } else {
            (0, 0)
        };
    }
    (0, 0)
}

/// Splits `data` into the bytes decoded now and the bytes held back.
fn split(encoding: EncodingId, data: &[u8]) -> (usize, u8) {
    match encoding {
        EncodingId::Utf8 => {
            let (held, missing) = utf8_tail(data);
            (data.len() - held, missing)
        }
        EncodingId::Ucs2 => {
            let mut ready = data.len() - data.len() % 2;
            let mut missing = if data.len() % 2 == 1 { 1 } else { 0 };
            if ready >= 2
                && let Some(&pair) = data
                    .get(ready - 2..ready)
                    .and_then(<[u8]>::first_chunk::<2>)
                && (0xd800..=0xdbff).contains(&u16::from_le_bytes(pair))
            {
                ready -= 2;
                missing = 2;
            }
            (ready, missing)
        }
        EncodingId::Base64 | EncodingId::Base64Url => {
            let rest = data.len() % 3;
            (
                data.len() - rest,
                if rest == 0 {
                    0
                } else {
                    num_traits::AsPrimitive::<u8>::as_(3 - rest)
                },
            )
        }
        _ => (data.len(), 0),
    }
}

/// Returns the state buffer and the data chunk given as the arguments of the call.
fn state_and_chunk(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<(Value, State)> {
    let state = call.arg(scope, 0);
    let mut raw = Vec::new();
    let found = scope.with_bytes(state, &mut |bytes: &mut [u8]| raw.extend_from_slice(bytes));
    if !found || raw.len() < SIZE {
        return Err(errors::invalid_this("StringDecoder"));
    }
    Ok((state, State::read(&raw)))
}

/// Decodes the given chunk and returns the decoded string.
fn decode(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let (state_value, mut state) = state_and_chunk(scope, call)?;
    let chunk = call.arg(scope, 1);
    let mut data = Vec::new();
    if !scope.with_bytes(chunk, &mut |bytes: &mut [u8]| data.extend_from_slice(bytes)) {
        return Err(errors::invalid_arg_type(
            scope,
            "buf",
            &["Buffer", "TypedArray", "DataView"],
            chunk,
        ));
    }
    let encoding = EncodingId::from_number(f64::from(state.encoding));
    let mut combined = std::mem::take(&mut state.held);
    combined.extend_from_slice(&data);
    let (ready, missing) = split(encoding, &combined);
    state.held = combined.get(ready..).unwrap_or_default().to_vec();
    state.missing = if state.held.is_empty() { 0 } else { missing };
    scope.with_bytes(state_value, &mut |bytes: &mut [u8]| state.write(bytes));
    decode_bytes(scope, combined.get(..ready).unwrap_or_default(), encoding)
}

/// Flushes the buffered bytes of the decoder and returns the remaining string.
fn flush(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let (state_value, mut state) = state_and_chunk(scope, call)?;
    let encoding = EncodingId::from_number(f64::from(state.encoding));
    let held = std::mem::take(&mut state.held);
    state.missing = 0;
    scope.with_bytes(state_value, &mut |bytes: &mut [u8]| state.write(bytes));
    if held.is_empty() {
        return scope.string("");
    }
    match encoding {
        EncodingId::Utf8 => scope.string("\u{fffd}"),
        EncodingId::Ucs2 => {
            let even = held.len() - held.len() % 2;
            decode_bytes(scope, held.get(..even).unwrap_or_default(), encoding)
        }
        _ => decode_bytes(scope, &held, encoding),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: incomplete utf8 characters are held.
    #[test]
    fn incomplete_utf8_characters_are_held() {
        assert_eq!(utf8_tail(b"a\xe2\x82"), (2, 1));
        assert_eq!(utf8_tail(b"a\xf0"), (1, 3));
        assert_eq!(utf8_tail("a€".as_bytes()), (0, 0));
        assert_eq!(utf8_tail(b"a\xff"), (0, 0));
    }

    /// Covers the case: utf16 and base64 hold their partial units.
    #[test]
    fn utf16_and_base64_hold_their_partial_units() {
        assert_eq!(split(EncodingId::Ucs2, &[0x61, 0x00, 0x62]), (2, 1));
        assert_eq!(split(EncodingId::Ucs2, &[0x3d, 0xd8]), (0, 2));
        assert_eq!(split(EncodingId::Base64, b"abcd"), (3, 2));
        assert_eq!(split(EncodingId::Hex, b"abc"), (3, 0));
    }

    /// Covers the case: the state round trips through its bytes.
    #[test]
    fn the_state_round_trips_through_its_bytes() {
        let state = State {
            held: vec![0xe2, 0x82],
            missing: 1,
            encoding: 1,
        };
        let mut bytes = [0_u8; SIZE];
        bytes[ENCODING] = 1;
        state.write(&mut bytes);
        assert_eq!(State::read(&bytes), state);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
