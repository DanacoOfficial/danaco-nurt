// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/buffer.rs
// Responsibility:   The internalBinding('buffer') binding: encodings, comparison, search, fill and copy of Buffer bytes.
// Dependencies:     nurt_js, crate::environment, crate::errors, crate::bindings::fs::codec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `buffer` binding.
//!
//! `lib/buffer.js` and `lib/internal/buffer.js` keep the logic of `Buffer` in
//! JavaScript and call this binding for the work on bytes:
//!
//! * `<encoding>Slice(buffer, start, end)`: the text of a byte range in
//!   `ascii`, `latin1`, `hex`, `base64`, `base64url`, `ucs2` or `utf8`;
//!   invalid UTF-8 becomes U+FFFD per maximal subpart;
//! * `<encoding>Write(buffer, string, offset, length)` and
//!   `<encoding>WriteStatic`: writes the bytes of the text, never a partial
//!   UTF-8 or UTF-16 character, and returns the count of bytes written;
//! * `byteLengthUtf8`, `byteLengthUtf8Fast`, `stringLengthUtf8`;
//! * `compare`, `compareOffset`, `copy`, `fill`, `copyArrayBuffer`;
//! * `indexOfBuffer`, `indexOfString`, `indexOfNumber` with the offset rules
//!   of Node (negative offsets count from the end, `dir` false searches
//!   backwards, `end` bounds the searched bytes);
//! * `swap16`, `swap32`, `swap64`, `mask` (WebSocket masking);
//! * `isAscii`, `isUtf8`, `isLatin1`, `atob`, `btoa` with the result codes of
//!   Node (`atob`: -1 for a single remaining character, -2 for an invalid
//!   character; `btoa`: -1 for a character above U+00FF);
//! * `createUnsafeArrayBuffer`, `arrayBufferAlignedOffset`, `setDetachKey`,
//!   `setBufferPrototype`, `kMaxLength`, `kStringMaxLength`.

use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, ScopeExt, Thrown, Value, ValueKind};

use crate::bindings::fs::codec;
use crate::environment::Environment;
use crate::errors;

/// The largest `ArrayBuffer` the engine creates.
const MAX_LENGTH: f64 = 2_147_483_647.0;
/// The longest string the engine creates.
const STRING_MAX_LENGTH: f64 = 1_073_741_823.0;
/// Host data key of the prototype of `Buffer`.
const PROTOTYPE_KEY: &str = "buffer.prototype";

/// The numbers of the encodings, the order of `encodings` of `string_decoder`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EncodingId {
    Ascii,
    Utf8,
    Base64,
    Ucs2,
    Latin1,
    Hex,
    Buffer,
    Base64Url,
}

impl EncodingId {
    /// The encoding with the number `value`; UTF-8 for an unknown number.
    pub(crate) fn from_number(value: f64) -> EncodingId {
        match num_traits::AsPrimitive::<i64>::as_(value) {
            0 => EncodingId::Ascii,
            2 => EncodingId::Base64,
            3 => EncodingId::Ucs2,
            4 => EncodingId::Latin1,
            5 => EncodingId::Hex,
            6 => EncodingId::Buffer,
            7 => EncodingId::Base64Url,
            _ => EncodingId::Utf8,
        }
    }

    /// The names of the encodings in the order of their numbers.
    pub(crate) const NAMES: [&'static str; 8] = [
        "ascii",
        "utf8",
        "base64",
        "utf16le",
        "latin1",
        "hex",
        "buffer",
        "base64url",
    ];
}

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_number(exports, "kMaxLength", MAX_LENGTH)?;
    scope.set_number(exports, "kStringMaxLength", STRING_MAX_LENGTH)?;
    scope.set_method(exports, "setBufferPrototype", 1, set_buffer_prototype)?;
    scope.set_method(exports, "byteLengthUtf8", 1, byte_length_utf8)?;
    scope.set_method(exports, "byteLengthUtf8Fast", 1, byte_length_utf8)?;
    scope.set_method(exports, "stringLengthUtf8", 1, string_length_utf8)?;
    scope.set_method(exports, "compare", 2, compare)?;
    scope.set_method(exports, "compareOffset", 6, compare_offset)?;
    scope.set_method(exports, "copy", 5, copy)?;
    scope.set_method(exports, "copyArrayBuffer", 5, copy_array_buffer)?;
    scope.set_method(exports, "fill", 5, fill)?;
    scope.set_method(exports, "indexOfBuffer", 6, index_of_buffer)?;
    scope.set_method(exports, "indexOfString", 6, index_of_string)?;
    scope.set_method(exports, "indexOfNumber", 5, index_of_number)?;
    scope.set_method(exports, "swap16", 1, |scope, call| swap(scope, call, 2))?;
    scope.set_method(exports, "swap32", 1, |scope, call| swap(scope, call, 4))?;
    scope.set_method(exports, "swap64", 1, |scope, call| swap(scope, call, 8))?;
    scope.set_method(exports, "mask", 5, mask)?;
    scope.set_method(exports, "isAscii", 1, is_ascii)?;
    scope.set_method(exports, "isUtf8", 1, is_utf8)?;
    scope.set_method(exports, "isLatin1", 1, is_latin1)?;
    scope.set_method(exports, "atob", 1, atob)?;
    scope.set_method(exports, "btoa", 1, btoa)?;
    scope.set_method(
        exports,
        "createUnsafeArrayBuffer",
        1,
        create_unsafe_array_buffer,
    )?;
    scope.set_method(
        exports,
        "arrayBufferAlignedOffset",
        2,
        array_buffer_aligned_offset,
    )?;
    scope.set_method(exports, "setDetachKey", 2, |scope, _call| {
        Ok(scope.undefined())
    })?;
    scope.set_method(exports, "asciiSlice", 3, |scope, call| {
        slice(scope, call, EncodingId::Ascii)
    })?;
    scope.set_method(exports, "latin1Slice", 3, |scope, call| {
        slice(scope, call, EncodingId::Latin1)
    })?;
    scope.set_method(exports, "hexSlice", 3, |scope, call| {
        slice(scope, call, EncodingId::Hex)
    })?;
    scope.set_method(exports, "base64Slice", 3, |scope, call| {
        slice(scope, call, EncodingId::Base64)
    })?;
    scope.set_method(exports, "base64urlSlice", 3, |scope, call| {
        slice(scope, call, EncodingId::Base64Url)
    })?;
    scope.set_method(exports, "ucs2Slice", 3, |scope, call| {
        slice(scope, call, EncodingId::Ucs2)
    })?;
    scope.set_method(exports, "utf8Slice", 3, |scope, call| {
        slice(scope, call, EncodingId::Utf8)
    })?;
    for (name, encoding) in [
        ("asciiWriteStatic", EncodingId::Latin1),
        ("asciiWrite", EncodingId::Latin1),
        ("latin1WriteStatic", EncodingId::Latin1),
        ("latin1Write", EncodingId::Latin1),
        ("hexWrite", EncodingId::Hex),
        ("base64Write", EncodingId::Base64),
        ("base64urlWrite", EncodingId::Base64Url),
        ("ucs2Write", EncodingId::Ucs2),
        ("utf8WriteStatic", EncodingId::Utf8),
        ("utf8Write", EncodingId::Utf8),
    ] {
        scope.set_method(exports, name, 4, move |scope, call| {
            write(scope, call, encoding)
        })?;
    }
    Ok(())
}

/// Builds the error of an index out of range.
fn index_out_of_range() -> Thrown {
    errors::node_error(
        ErrorKind::RangeError,
        "ERR_OUT_OF_RANGE",
        "Index out of range",
    )
}

/// Builds the error of an access out of the bounds of the buffer.
fn buffer_out_of_bounds(name: &str) -> Thrown {
    errors::node_error(
        ErrorKind::RangeError,
        "ERR_BUFFER_OUT_OF_BOUNDS",
        format!("\"{name}\" is outside of buffer bounds"),
    )
}

/// Builds the error of a value that is not a view of a buffer.
fn not_a_view(scope: &mut dyn Scope, name: &str, value: Value) -> Thrown {
    errors::invalid_arg_type(scope, name, &["Buffer", "TypedArray", "DataView"], value)
}

/// The bytes of a view or an `ArrayBuffer`.
fn bytes_of(scope: &mut dyn Scope, value: Value, name: &str) -> JsResult<Vec<u8>> {
    let mut out = Vec::new();
    let found = scope.with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes));
    if found {
        Ok(out)
    } else {
        Err(not_a_view(scope, name, value))
    }
}

/// The length in bytes of a view or an `ArrayBuffer`; 0 for a detached one.
fn length_of(scope: &mut dyn Scope, value: Value) -> Option<usize> {
    if let Some(info) = scope.view_info(value) {
        return Some(if scope.is_detached(info.buffer) {
            0
        } else {
            info.byte_length
        });
    }
    scope.buffer_length(value)
}

/// Runs `edit` over the bytes of a view; `false` when the value has none.
fn edit_bytes(scope: &mut dyn Scope, value: Value, edit: &mut dyn FnMut(&mut [u8])) -> bool {
    scope.with_bytes(value, edit)
}

/// An integer argument; `default` when absent or not a number.
fn integer_arg(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    default: i64,
) -> JsResult<i64> {
    let value = call.arg(scope, index);
    if matches!(scope.kind(value), ValueKind::Undefined) {
        return Ok(default);
    }
    let number = scope.to_number(value)?;
    if number.is_nan() {
        Ok(default)
    } else {
        Ok(num_traits::AsPrimitive::<i64>::as_(
            number.clamp(i64::MIN as f64, i64::MAX as f64),
        ))
    }
}

/// The UTF-16 code units of a string argument.
fn units_of(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u16>> {
    if let Some(units) = scope.as_utf16(value) {
        return Ok(units);
    }
    let text = scope.to_string(value)?;
    Ok(scope.as_utf16(text).unwrap_or_default())
}

/// UTF-8 of UTF-16 code units; a lone surrogate becomes U+FFFD.
pub(crate) fn utf8_of_units(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len());
    for item in char::decode_utf16(units.iter().copied()) {
        let c = item.unwrap_or(char::REPLACEMENT_CHARACTER);
        let mut buffer = [0_u8; 4];
        out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
    }
    out
}

/// The UTF-8 length of UTF-16 code units, lone surrogates counting 3 bytes.
fn utf8_length(units: &[u16]) -> usize {
    char::decode_utf16(units.iter().copied())
        .map(|item| item.map_or(3, char::len_utf8))
        .sum()
}

/// The bytes of text in an encoding, the input of writes, fills and searches.
pub(crate) fn encode_units(units: &[u16], encoding: EncodingId) -> Vec<u8> {
    match encoding {
        EncodingId::Utf8 | EncodingId::Buffer => utf8_of_units(units),
        EncodingId::Ascii | EncodingId::Latin1 => {
            units.iter().map(|unit| (*unit & 0xff) as u8).collect()
        }
        EncodingId::Ucs2 => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
        EncodingId::Hex => hex_decode_prefix(&String::from_utf16_lossy(units)),
        EncodingId::Base64 | EncodingId::Base64Url => {
            codec::base64_decode(&String::from_utf16_lossy(units))
        }
    }
}

/// The bytes of the hexadecimal pairs up to the first invalid pair.
fn hex_decode_prefix(text: &str) -> Vec<u8> {
    let digits = text.as_bytes();
    let mut out = Vec::with_capacity(digits.len() / 2);
    for pair in digits.as_chunks::<2>().0 {
        let high = (pair[0] as char).to_digit(16);
        let low = (pair[1] as char).to_digit(16);
        match (high, low) {
            (Some(high), Some(low)) => {
                out.push(num_traits::AsPrimitive::<u8>::as_(high * 16 + low))
            }
            _ => break,
        }
    }
    out
}

/// The text of bytes in an encoding.
pub(crate) fn decode_bytes(
    scope: &mut dyn Scope,
    bytes: &[u8],
    encoding: EncodingId,
) -> JsResult<Value> {
    match encoding {
        EncodingId::Utf8 | EncodingId::Buffer => {
            let text = String::from_utf8_lossy(bytes);
            scope.string(&text)
        }
        EncodingId::Latin1 => scope.string_from_latin1(bytes),
        EncodingId::Ascii => {
            let masked: Vec<u8> = bytes.iter().map(|byte| byte & 0x7f).collect();
            scope.string_from_latin1(&masked)
        }
        EncodingId::Ucs2 => {
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            scope.string_from_utf16(&units)
        }
        EncodingId::Hex => scope.string(&codec::hex_encode(bytes)),
        EncodingId::Base64 => scope.string(&codec::base64_encode(bytes, false)),
        EncodingId::Base64Url => scope.string(&codec::base64_encode(bytes, true)),
    }
}

/// Sets the prototype of buffers.
fn set_buffer_prototype(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let prototype = call.arg(scope, 0);
    let kept = scope.persist(prototype, 1)?;
    scope.store_host_data(PROTOTYPE_KEY, kept);
    Ok(scope.undefined())
}

/// Returns the length of the string in UTF-8 bytes.
fn byte_length_utf8(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let units = units_of(scope, value)?;
    Ok(scope.number(utf8_length(&units) as f64))
}

/// Returns the length in characters of the UTF-8 bytes.
fn string_length_utf8(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let bytes = bytes_of(scope, value, "input")?;
    let count = String::from_utf8_lossy(&bytes).encode_utf16().count();
    Ok(scope.number(count as f64))
}

/// Converts the ordering to a number.
fn ordering_number(scope: &mut dyn Scope, ordering: std::cmp::Ordering) -> Value {
    scope.number(match ordering {
        std::cmp::Ordering::Less => -1.0,
        std::cmp::Ordering::Equal => 0.0,
        std::cmp::Ordering::Greater => 1.0,
    })
}

/// Compares two buffers.
fn compare(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let first = call.arg(scope, 0);
    let second = call.arg(scope, 1);
    let first = bytes_of(scope, first, "buf1")?;
    let second = bytes_of(scope, second, "buf2")?;
    Ok(ordering_number(scope, first.cmp(&second)))
}

/// Compares ranges of two buffers.
fn compare_offset(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let source = call.arg(scope, 0);
    let target = call.arg(scope, 1);
    let source = bytes_of(scope, source, "source")?;
    let target = bytes_of(scope, target, "target")?;
    let target_start =
        num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 2, 0)?.max(0));
    let source_start =
        num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 3, 0)?.max(0));
    let target_end = num_traits::AsPrimitive::<usize>::as_(
        integer_arg(
            scope,
            call,
            4,
            num_traits::AsPrimitive::<i64>::as_(target.len()),
        )?
        .max(0),
    )
    .min(target.len());
    let source_end = num_traits::AsPrimitive::<usize>::as_(
        integer_arg(
            scope,
            call,
            5,
            num_traits::AsPrimitive::<i64>::as_(source.len()),
        )?
        .max(0),
    )
    .min(source.len());
    if source_start > source.len() {
        return Err(errors::out_of_range(
            "sourceStart",
            &format!("<= {}", source.len()),
            &source_start.to_string(),
        ));
    }
    if target_start > target.len() {
        return Err(errors::out_of_range(
            "targetStart",
            &format!("<= {}", target.len()),
            &target_start.to_string(),
        ));
    }
    let source_part = source
        .get(source_start..source_end.max(source_start))
        .unwrap_or_default();
    let target_part = target
        .get(target_start..target_end.max(target_start))
        .unwrap_or_default();
    Ok(ordering_number(scope, source_part.cmp(target_part)))
}

/// Copies bytes between buffers.
fn copy(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let source = call.arg(scope, 0);
    let target = call.arg(scope, 1);
    let target_start =
        num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 2, 0)?.max(0));
    let source_start =
        num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 3, 0)?.max(0));
    let count = num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 4, 0)?.max(0));
    let source_bytes = bytes_of(scope, source, "source")?;
    if source_start >= source_bytes.len() || count == 0 {
        return Ok(scope.number(0.0));
    }
    let available = source_bytes.len() - source_start;
    let mut copied = 0_usize;
    let wrote = edit_bytes(scope, target, &mut |bytes: &mut [u8]| {
        if target_start >= bytes.len() {
            return;
        }
        let amount = count.min(available).min(bytes.len() - target_start);
        if let (Some(target_part), Some(source_part)) = (
            bytes.get_mut(target_start..target_start + amount),
            source_bytes.get(source_start..source_start + amount),
        ) {
            target_part.copy_from_slice(source_part);
            copied = amount;
        }
    });
    if !wrote {
        return Err(not_a_view(scope, "target", target));
    }
    Ok(scope.number(copied as f64))
}

/// Copies bytes from an array buffer.
fn copy_array_buffer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let destination = call.arg(scope, 0);
    let destination_offset =
        num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 1, 0)?.max(0));
    let source = call.arg(scope, 2);
    let source_offset =
        num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 3, 0)?.max(0));
    let count = num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 4, 0)?.max(0));
    let source_bytes = bytes_of(scope, source, "source")?;
    let end = source_offset.saturating_add(count).min(source_bytes.len());
    let part = source_bytes.get(source_offset..end).unwrap_or(&[]).to_vec();
    edit_bytes(scope, destination, &mut |bytes: &mut [u8]| {
        let amount = part
            .len()
            .min(bytes.len().saturating_sub(destination_offset));
        if amount > 0
            && let (Some(target_part), Some(source_part)) = (
                bytes.get_mut(destination_offset..destination_offset + amount),
                part.get(..amount),
            )
        {
            target_part.copy_from_slice(source_part);
        }
    });
    Ok(scope.undefined())
}

/// Fills the buffer with a value.
fn fill(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let value = call.arg(scope, 1);
    let Some(length) = length_of(scope, buffer) else {
        return Err(not_a_view(scope, "buf", buffer));
    };
    let start = integer_arg(scope, call, 2, 0)?;
    let end = integer_arg(scope, call, 3, num_traits::AsPrimitive::<i64>::as_(length))?;
    if start < 0 || end < start || num_traits::AsPrimitive::<usize>::as_(end) > length {
        return Ok(scope.number(-2.0));
    }
    let (start, end) = (
        num_traits::AsPrimitive::<usize>::as_(start),
        num_traits::AsPrimitive::<usize>::as_(end),
    );
    let pattern: Vec<u8> = match scope.kind(value) {
        ValueKind::String => {
            let encoding_value = call.arg(scope, 4);
            let encoding = codec::encoding_arg(scope, encoding_value);
            let encoding = match encoding {
                codec::Encoding::Utf8 | codec::Encoding::Buffer => EncodingId::Utf8,
                codec::Encoding::Ucs2 => EncodingId::Ucs2,
                codec::Encoding::Latin1 => EncodingId::Latin1,
                codec::Encoding::Ascii => EncodingId::Ascii,
                codec::Encoding::Base64 => EncodingId::Base64,
                codec::Encoding::Base64Url => EncodingId::Base64Url,
                codec::Encoding::Hex => EncodingId::Hex,
            };
            let units = units_of(scope, value)?;
            let bytes = encode_units(&units, encoding);
            if bytes.is_empty() && !units.is_empty() && encoding == EncodingId::Hex {
                return Ok(scope.number(-1.0));
            }
            if bytes.is_empty() { vec![0] } else { bytes }
        }
        ValueKind::Number => {
            let number = scope.to_number(value)?;
            vec![num_traits::AsPrimitive::<u8>::as_(
                num_traits::AsPrimitive::<i64>::as_(number) & 0xff,
            )]
        }
        _ => match bytes_of(scope, value, "value") {
            Ok(bytes) if !bytes.is_empty() => bytes,
            Ok(_) => return Ok(scope.number(-1.0)),
            Err(_) => {
                let number = scope.to_number(value)?;
                vec![num_traits::AsPrimitive::<u8>::as_(
                    num_traits::AsPrimitive::<i64>::as_(number) & 0xff,
                )]
            }
        },
    };
    edit_bytes(scope, buffer, &mut |bytes: &mut [u8]| {
        let end = end.min(bytes.len());
        let start = start.min(end);
        for (byte, value) in bytes
            .get_mut(start..end)
            .unwrap_or_default()
            .iter_mut()
            .zip(pattern.iter().cycle())
        {
            *byte = *value;
        }
    });
    Ok(scope.undefined())
}

/// The start of a search, `IndexOfOffset` of Node; `None` means not found.
fn search_offset(length: usize, offset: i64, needle_length: usize, forward: bool) -> Option<usize> {
    let length = num_traits::AsPrimitive::<i64>::as_(length);
    let needle = num_traits::AsPrimitive::<i64>::as_(needle_length);
    if offset < 0 {
        if offset + length >= 0 {
            Some(num_traits::AsPrimitive::<usize>::as_(length + offset))
        } else if forward || needle == 0 {
            Some(0)
        } else {
            None
        }
    } else if offset + needle <= length {
        Some(num_traits::AsPrimitive::<usize>::as_(offset))
    } else if needle == 0 {
        Some(num_traits::AsPrimitive::<usize>::as_(length))
    } else if forward {
        None
    } else {
        Some(num_traits::AsPrimitive::<usize>::as_((length - 1).max(0)))
    }
}

/// The position of `needle` in `haystack` from `offset`, forwards or
/// backwards; `step` 2 keeps UTF-16 positions even.
fn search(haystack: &[u8], needle: &[u8], offset: i64, forward: bool, step: usize) -> i64 {
    let Some(start) = search_offset(haystack.len(), offset, needle.len(), forward) else {
        return -1;
    };
    if needle.is_empty() {
        return num_traits::AsPrimitive::<i64>::as_(start);
    }
    if haystack.is_empty() || needle.len() > haystack.len() {
        return -1;
    }
    let last = haystack.len() - needle.len();
    if forward {
        let mut position = start;
        if step == 2 && position % 2 == 1 {
            position += 1;
        }
        while position <= last {
            if haystack
                .get(position..position + needle.len())
                .is_some_and(|window| window == needle)
            {
                return num_traits::AsPrimitive::<i64>::as_(position);
            }
            position += step;
        }
        -1
    } else {
        let mut position = start.min(last);
        if step == 2 && position % 2 == 1 {
            position -= 1;
        }
        loop {
            if haystack
                .get(position..position + needle.len())
                .is_some_and(|window| window == needle)
            {
                return num_traits::AsPrimitive::<i64>::as_(position);
            }
            if position < step {
                return -1;
            }
            position -= step;
        }
    }
}

/// Returns the bytes in which the search runs.
fn haystack(scope: &mut dyn Scope, call: &CallInfo<'_>, end_index: usize) -> JsResult<Vec<u8>> {
    let buffer = call.arg(scope, 0);
    let mut bytes = bytes_of(scope, buffer, "buffer")?;
    let end = call.arg(scope, end_index);
    if !matches!(scope.kind(end), ValueKind::Undefined) {
        let end = scope.to_number(end)?;
        if end.is_finite() && end >= 0.0 && num_traits::AsPrimitive::<usize>::as_(end) < bytes.len()
        {
            bytes.truncate(num_traits::AsPrimitive::<usize>::as_(end));
        }
    }
    Ok(bytes)
}

/// Returns the index of a buffer in the buffer.
fn index_of_buffer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let bytes = haystack(scope, call, 5)?;
    let needle = call.arg(scope, 1);
    let needle = bytes_of(scope, needle, "value")?;
    let offset = integer_arg(scope, call, 2, 0)?;
    let encoding_value = call.arg(scope, 3);
    let encoding = EncodingId::from_number(scope.to_number(encoding_value).unwrap_or(1.0));
    let forward_value = call.arg(scope, 4);
    let forward = scope.to_boolean(forward_value);
    let step = if encoding == EncodingId::Ucs2 { 2 } else { 1 };
    if step == 2 && (bytes.len() < 2 || needle.len() < 2) {
        return Ok(scope.number(-1.0));
    }
    Ok(scope.number(search(&bytes, &needle, offset, forward, step) as f64))
}

/// Returns the index of a string in the buffer.
fn index_of_string(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let bytes = haystack(scope, call, 5)?;
    let needle = call.arg(scope, 1);
    let units = units_of(scope, needle)?;
    let offset = integer_arg(scope, call, 2, 0)?;
    let encoding_value = call.arg(scope, 3);
    let encoding = EncodingId::from_number(scope.to_number(encoding_value).unwrap_or(1.0));
    let forward_value = call.arg(scope, 4);
    let forward = scope.to_boolean(forward_value);
    let needle = encode_units(&units, encoding);
    let step = if encoding == EncodingId::Ucs2 { 2 } else { 1 };
    if step == 2 && (bytes.len() < 2 || needle.len() < 2) {
        return Ok(scope.number(-1.0));
    }
    Ok(scope.number(search(&bytes, &needle, offset, forward, step) as f64))
}

/// Returns the index of a number in the buffer.
fn index_of_number(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let bytes = haystack(scope, call, 4)?;
    let number = call.arg(scope, 1);
    let needle = num_traits::AsPrimitive::<u8>::as_(
        num_traits::AsPrimitive::<i64>::as_(scope.to_number(number)?) & 0xff,
    );
    let offset = integer_arg(scope, call, 2, 0)?;
    let forward_value = call.arg(scope, 3);
    let forward = scope.to_boolean(forward_value);
    Ok(scope.number(search(&bytes, &[needle], offset, forward, 1) as f64))
}

/// Swaps the bytes of the elements of the size.
fn swap(scope: &mut dyn Scope, call: &CallInfo<'_>, size: usize) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let found = edit_bytes(scope, buffer, &mut |bytes: &mut [u8]| {
        for chunk in bytes.chunks_exact_mut(size) {
            chunk.reverse();
        }
    });
    if !found {
        return Err(not_a_view(scope, "buffer", buffer));
    }
    Ok(scope.undefined())
}

/// Applies the mask to the bytes.
fn mask(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let source = call.arg(scope, 0);
    let output = call.arg(scope, 1);
    let offset = num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 2, 0)?.max(0));
    let length = num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 3, 0)?.max(0));
    let key_value = call.arg(scope, 4);
    let key = num_traits::AsPrimitive::<u32>::as_(num_traits::AsPrimitive::<u64>::as_(
        scope.to_number(key_value)?,
    ))
    .to_le_bytes();
    let source = bytes_of(scope, source, "source")?;
    let length = length.min(source.len());
    let wrote = edit_bytes(scope, output, &mut |bytes: &mut [u8]| {
        let amount = length.min(bytes.len().saturating_sub(offset));
        let Some(window) = bytes.get_mut(offset..offset + amount) else {
            return;
        };
        for ((target, input), key_byte) in
            window.iter_mut().zip(source.iter()).zip(key.iter().cycle())
        {
            *target = input ^ key_byte;
        }
    });
    Ok(scope.boolean(wrote))
}

/// Reports whether the bytes are ASCII.
fn is_ascii(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let bytes = bytes_of(scope, input, "input")?;
    Ok(scope.boolean(bytes.is_ascii()))
}

/// Reports whether the bytes are valid UTF-8.
fn is_utf8(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    if let Some(info) = scope.view_info(input)
        && scope.is_detached(info.buffer)
    {
        return Err(errors::invalid_state(
            "Cannot validate on a detached buffer",
        ));
    }
    let bytes = bytes_of(scope, input, "input")?;
    Ok(scope.boolean(std::str::from_utf8(&bytes).is_ok()))
}

/// Reports whether the bytes are Latin-1.
fn is_latin1(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let units = units_of(scope, input)?;
    Ok(scope.boolean(units.iter().all(|unit| *unit <= 0xff)))
}

/// Forgiving base64 of the HTML standard: the bytes, or -1 for a single
/// remaining character and -2 for an invalid character.
pub(crate) fn forgiving_base64(units: &[u16]) -> Result<Vec<u8>, i32> {
    let mut text: Vec<u8> = Vec::with_capacity(units.len());
    for unit in units {
        match *unit {
            0x09 | 0x0a | 0x0c | 0x0d | 0x20 => {}
            unit if unit < 0x80 => text.push(num_traits::AsPrimitive::<u8>::as_(unit)),
            _ => return Err(-2),
        }
    }
    if text.len().is_multiple_of(4) {
        if text.ends_with(b"==") {
            text.truncate(text.len() - 2);
        } else if text.ends_with(b"=") {
            text.truncate(text.len() - 1);
        }
    }
    if text.len() % 4 == 1 {
        return Err(-1);
    }
    if text
        .iter()
        .any(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'+' || *byte == b'/'))
    {
        return Err(-2);
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut group = 0_u32;
    let mut count = 0;
    for byte in text {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        group = (group << 6) | u32::from(value);
        count += 1;
        if count == 4 {
            out.extend_from_slice(&[
                num_traits::AsPrimitive::<u8>::as_(group >> 16),
                num_traits::AsPrimitive::<u8>::as_(group >> 8),
                num_traits::AsPrimitive::<u8>::as_(group),
            ]);
            group = 0;
            count = 0;
        }
    }
    match count {
        2 => out.push(num_traits::AsPrimitive::<u8>::as_(group >> 4)),
        3 => out.extend_from_slice(&[
            num_traits::AsPrimitive::<u8>::as_(group >> 10),
            num_traits::AsPrimitive::<u8>::as_(group >> 2),
        ]),
        _ => {}
    }
    Ok(out)
}

/// Decodes the base64 text.
fn atob(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let units = units_of(scope, input)?;
    match forgiving_base64(&units) {
        Ok(bytes) => scope.string_from_latin1(&bytes),
        Err(code) => Ok(scope.number(f64::from(code))),
    }
}

/// Encodes the text as base64.
fn btoa(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let input = call.arg(scope, 0);
    let units = units_of(scope, input)?;
    if units.iter().any(|unit| *unit > 0xff) {
        return Ok(scope.number(-1.0));
    }
    let bytes: Vec<u8> = units
        .iter()
        .map(|unit| num_traits::AsPrimitive::<u8>::as_(*unit))
        .collect();
    scope.string(&codec::base64_encode(&bytes, false))
}

/// Creates an array buffer that is not initialized.
fn create_unsafe_array_buffer(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let size = integer_arg(scope, call, 0, 0)?;
    if size < 0 || size as f64 > MAX_LENGTH {
        return Err(errors::node_error(
            ErrorKind::RangeError,
            "ERR_BUFFER_TOO_LARGE",
            format!("Cannot create a Buffer larger than {MAX_LENGTH} bytes"),
        ));
    }
    scope.new_array_buffer(num_traits::AsPrimitive::<usize>::as_(size))
}

/// Returns the aligned offset of the array buffer.
fn array_buffer_aligned_offset(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let alignment = num_traits::AsPrimitive::<usize>::as_(integer_arg(scope, call, 1, 1)?.max(1));
    let address = scope.raw_bytes(buffer).map_or(0, |raw| raw.ptr as usize);
    let offset = (alignment - address % alignment) % alignment;
    Ok(scope.number(offset as f64))
}

/// Returns the text of a slice of the buffer in the encoding.
fn slice(scope: &mut dyn Scope, call: &CallInfo<'_>, encoding: EncodingId) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let bytes = bytes_of(scope, buffer, "buffer")?;
    let start = integer_arg(scope, call, 1, 0)?;
    let end = integer_arg(
        scope,
        call,
        2,
        num_traits::AsPrimitive::<i64>::as_(bytes.len()),
    )?;
    if start < 0 || end < 0 {
        return Err(index_out_of_range());
    }
    let start = num_traits::AsPrimitive::<usize>::as_(start);
    let end = num_traits::AsPrimitive::<usize>::as_(end).max(start);
    if end > bytes.len() {
        return Err(index_out_of_range());
    }
    decode_bytes(scope, bytes.get(start..end).unwrap_or_default(), encoding)
}

/// The longest prefix of the UTF-8 of `units` that fits `room` bytes without
/// cutting a character.
fn utf8_prefix(units: &[u16], room: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(room.min(units.len() * 3));
    for item in char::decode_utf16(units.iter().copied()) {
        let c = item.unwrap_or(char::REPLACEMENT_CHARACTER);
        if out.len() + c.len_utf8() > room {
            break;
        }
        let mut buffer = [0_u8; 4];
        out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
    }
    out
}

/// Writes the text to the buffer in the encoding.
fn write(scope: &mut dyn Scope, call: &CallInfo<'_>, encoding: EncodingId) -> JsResult<Value> {
    let buffer = call.arg(scope, 0);
    let Some(length) = length_of(scope, buffer) else {
        return Err(not_a_view(scope, "buffer", buffer));
    };
    let text = call.arg(scope, 1);
    if !matches!(scope.kind(text), ValueKind::String) {
        return Err(errors::invalid_arg_type(
            scope,
            "argument",
            &["string"],
            text,
        ));
    }
    let offset = integer_arg(scope, call, 2, 0)?;
    if offset < 0 || num_traits::AsPrimitive::<usize>::as_(offset) > length {
        return Err(buffer_out_of_bounds("offset"));
    }
    let offset = num_traits::AsPrimitive::<usize>::as_(offset);
    let room = length - offset;
    let wanted = num_traits::AsPrimitive::<usize>::as_(
        integer_arg(scope, call, 3, num_traits::AsPrimitive::<i64>::as_(room))?.max(0),
    );
    let room = room.min(wanted);
    let units = units_of(scope, text)?;
    let bytes = match encoding {
        EncodingId::Utf8 | EncodingId::Buffer => utf8_prefix(&units, room),
        EncodingId::Ucs2 => {
            let mut bytes = encode_units(&units, EncodingId::Ucs2);
            bytes.truncate(room - room % 2);
            bytes
        }
        other => {
            let mut bytes = encode_units(&units, other);
            bytes.truncate(room);
            bytes
        }
    };
    let count = bytes.len();
    edit_bytes(scope, buffer, &mut |target: &mut [u8]| {
        let amount = count.min(target.len().saturating_sub(offset));
        if let (Some(window), Some(source)) =
            (target.get_mut(offset..offset + amount), bytes.get(..amount))
        {
            window.copy_from_slice(source);
        }
    });
    Ok(scope.number(count as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: search offsets follow node.
    #[test]
    fn search_offsets_follow_node() {
        assert_eq!(search_offset(10, -3, 1, true), Some(7));
        assert_eq!(search_offset(10, -20, 1, true), Some(0));
        assert_eq!(search_offset(10, -20, 1, false), None);
        assert_eq!(search_offset(10, 12, 0, true), Some(10));
        assert_eq!(search_offset(10, 12, 1, false), Some(9));
        assert_eq!(search_offset(10, 12, 1, true), None);
    }

    /// Covers the case: searches go both ways.
    #[test]
    fn searches_go_both_ways() {
        let text = b"abcabc";
        assert_eq!(search(text, b"bc", 0, true, 1), 1);
        assert_eq!(search(text, b"bc", 2, true, 1), 4);
        assert_eq!(search(text, b"bc", 5, false, 1), 4);
        assert_eq!(search(text, b"bc", 3, false, 1), 1);
        assert_eq!(search(text, b"x", 0, true, 1), -1);
        assert_eq!(search(text, b"", 2, true, 1), 2);
        let wide = [b'a', 0, b'b', 0];
        assert_eq!(search(&wide, &[b'b', 0], 0, true, 2), 2);
        // An odd byte position is never a UTF-16 position.
        assert_eq!(search(&[0, b'a', 0, b'a'], &[b'a', 0], 0, true, 2), -1);
        assert_eq!(search(&[0, b'a', b'a', 0], &[b'a', 0], 0, true, 2), 2);
    }

    /// Covers the case: utf8 lengths and prefixes keep characters whole.
    #[test]
    fn utf8_lengths_and_prefixes_keep_characters_whole() {
        let units: Vec<u16> = "aé€\u{1F600}".encode_utf16().collect();
        assert_eq!(utf8_length(&units), 1 + 2 + 3 + 4);
        assert_eq!(utf8_prefix(&units, 5), "aé".as_bytes());
        assert_eq!(utf8_length(&[0xd800]), 3);
        assert_eq!(utf8_of_units(&[0xd800]), "\u{fffd}".as_bytes());
    }

    /// Covers the case: forgiving base64 reports the codes of node.
    #[test]
    fn forgiving_base64_reports_the_codes_of_node() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(forgiving_base64(&units("aGk=")).unwrap(), b"hi");
        assert_eq!(forgiving_base64(&units(" aG k ")).unwrap(), b"hi");
        assert_eq!(forgiving_base64(&units("a")), Err(-1));
        assert_eq!(forgiving_base64(&units("a*==")), Err(-2));
    }

    /// Covers the case: hex stops at the first invalid pair.
    #[test]
    fn hex_stops_at_the_first_invalid_pair() {
        assert_eq!(hex_decode_prefix("41zz42"), b"A");
        assert_eq!(hex_decode_prefix("414"), b"A");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
