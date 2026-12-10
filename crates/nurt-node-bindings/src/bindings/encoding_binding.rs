// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/encoding_binding.rs
// Responsibility:   The internalBinding('encoding_binding') binding: UTF-8 for TextEncoder and TextDecoder, IDNA for url.parse.
// Dependencies:     nurt_js, url, crate::environment, crate::errors, crate::bindings::buffer
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `encoding_binding` binding.
//!
//! * `encodeUtf8String(text)`: a `Uint8Array` with the UTF-8 of the text, lone
//!   surrogates as U+FFFD;
//! * `encodeInto(text, destination)`: writes the whole characters that fit
//!   and stores the UTF-16 units read and the bytes written in
//!   `encodeIntoResults`, a `Uint32Array` of two numbers;
//! * `decodeUTF8(bytes, ignoreBom, fatal)`: the text of UTF-8 bytes; a leading
//!   byte order mark is dropped unless `ignoreBom`; invalid bytes become
//!   U+FFFD, or throw `ERR_ENCODING_INVALID_ENCODED_DATA` when `fatal`;
//! * `toASCII(domain)`: the IDNA ASCII form of a host name, `url.parse` uses
//!   it.

use nurt_js::{CallInfo, ErrorKind, JsResult, Persistent, Scope, ScopeExt, TypedArrayKind, Value};

use crate::bindings::buffer::utf8_of_units;
use crate::environment::Environment;
use crate::errors;

/// Host data key of `encodeIntoResults`.
const RESULTS_KEY: &str = "encoding.results";

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let storage = scope.new_array_buffer(8)?;
    let results = scope.new_typed_array(TypedArrayKind::Uint32, storage, 0, 2)?;
    scope.set_named(exports, "encodeIntoResults", results)?;
    let kept = scope.persist(results, 1)?;
    scope.store_host_data(RESULTS_KEY, kept);
    scope.set_method(exports, "encodeUtf8String", 1, encode_utf8_string)?;
    scope.set_method(exports, "encodeInto", 2, encode_into)?;
    scope.set_method(exports, "decodeUTF8", 3, decode_utf8)?;
    scope.set_method(exports, "toASCII", 1, to_ascii)?;
    Ok(())
}

/// Returns the 16-bit units of the string.
fn units(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u16>> {
    if let Some(units) = scope.as_utf16(value) {
        return Ok(units);
    }
    let text = scope.to_string(value)?;
    Ok(scope.as_utf16(text).unwrap_or_default())
}

/// Encodes the string as UTF-8.
fn encode_utf8_string(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let units = units(scope, input)?;
    let bytes = utf8_of_units(&units);
    let length = bytes.len();
    let buffer = scope.new_array_buffer_from_vec(bytes)?;
    scope.new_typed_array(TypedArrayKind::Uint8, buffer, 0, length)
}

/// The UTF-8 of the whole characters of `units` that fit `room` bytes, and
/// the count of units they take.
#[must_use]
pub fn encode_prefix(units: &[u16], room: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(room.min(units.len() * 3));
    let mut read = 0;
    for item in char::decode_utf16(units.iter().copied()) {
        let (c, width) = match item {
            Ok(c) => (c, c.len_utf16()),
            Err(_) => (char::REPLACEMENT_CHARACTER, 1),
        };
        if out.len() + c.len_utf8() > room {
            break;
        }
        let mut buffer = [0_u8; 4];
        out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
        read += width;
    }
    (out, read)
}

/// Encodes the string into the buffer and returns the counts.
fn encode_into(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let units = units(scope, input)?;
    let destination = call.arg(scope, 1);
    let room = scope
        .view_info(destination)
        .map_or(0, |info| info.byte_length);
    let (bytes, read) = encode_prefix(&units, room);
    let written = bytes.len();
    scope.with_bytes(destination, &mut |target: &mut [u8]| {
        let amount = written.min(target.len());
        if let (Some(window), Some(source)) = (target.get_mut(..amount), bytes.get(..amount)) {
            window.copy_from_slice(source);
        }
    });
    if let Some(kept) = scope.host_data_as::<Persistent>(RESULTS_KEY)
        && let Some(results) = scope.persistent_get(*kept)
    {
        scope.with_bytes(results, &mut |slots: &mut [u8]| {
            if let Some((read_slot, rest)) = slots.split_first_chunk_mut::<4>()
                && let Some(written_slot) = rest.first_chunk_mut::<4>()
            {
                *read_slot = num_traits::AsPrimitive::<u32>::as_(read).to_ne_bytes();
                *written_slot = num_traits::AsPrimitive::<u32>::as_(written).to_ne_bytes();
            }
        });
    }
    Ok(scope.undefined())
}

/// Decodes UTF-8 bytes to a string.
fn decode_utf8(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let mut bytes = Vec::new();
    if !scope.with_bytes(input, &mut |data: &mut [u8]| bytes.extend_from_slice(data)) {
        return Err(errors::invalid_arg_type(
            scope,
            "input",
            &["ArrayBuffer", "ArrayBufferView"],
            input,
        ));
    }
    let ignore_bom = call.arg(scope, 1);
    let ignore_bom = scope.to_boolean(ignore_bom);
    let fatal = call.arg(scope, 2);
    let fatal = scope.to_boolean(fatal);
    let body = if !ignore_bom && bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        bytes.get(3..).unwrap_or_default()
    } else {
        &bytes[..]
    };
    match std::str::from_utf8(body) {
        Ok(text) => scope.string(text),
        Err(_) if fatal => Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_ENCODING_INVALID_ENCODED_DATA",
            "The encoded data was not valid for encoding utf-8",
        )),
        Err(_) => {
            let text = String::from_utf8_lossy(body);
            scope.string(&text)
        }
    }
}

/// Converts the domain name to ASCII.
fn to_ascii(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let input = scope.to_rust_string(input)?;
    scope.string(&::url::quirks::domain_to_ascii(&input))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: encode into keeps characters whole.
    #[test]
    fn encode_into_keeps_characters_whole() {
        let units: Vec<u16> = "a€\u{1F600}".encode_utf16().collect();
        assert_eq!(encode_prefix(&units, 3), (b"a".to_vec(), 1));
        assert_eq!(encode_prefix(&units, 4), ("a€".as_bytes().to_vec(), 2));
        assert_eq!(
            encode_prefix(&units, 8),
            ("a€\u{1F600}".as_bytes().to_vec(), 4)
        );
        assert_eq!(
            encode_prefix(&[0xdc00], 3),
            ("\u{fffd}".as_bytes().to_vec(), 1)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
