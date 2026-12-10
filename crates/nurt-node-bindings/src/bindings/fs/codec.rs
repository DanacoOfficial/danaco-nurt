// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/codec.rs
// Responsibility:   Text encodings, Buffer creation and argument readers of the fs binding.
// Dependencies:     std, nurt_js, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Encodings, buffers and argument readers shared by the functions of the
//! `fs` binding.
//!
//! The binding receives paths as strings or as `Buffer` objects, names of
//! encodings as strings and numbers as JavaScript numbers or bigints. This
//! module turns them into Rust values and turns the bytes of a result back
//! into a string or a `Buffer` in the encoding that the caller asked for.

use std::path::PathBuf;

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, TypedArrayKind, Value, ValueKind};

use crate::errors;

/// Encoding of the names that a function returns, `ParseEncoding` of Node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8 text.
    Utf8,
    /// UTF-16 little endian text.
    Ucs2,
    /// ISO-8859-1 text.
    Latin1,
    /// 7-bit ASCII text.
    Ascii,
    /// Base64 text.
    Base64,
    /// Base64 text with the URL alphabet and no padding.
    Base64Url,
    /// Hexadecimal text.
    Hex,
    /// A `Buffer` holding the raw bytes.
    Buffer,
}

impl Encoding {
    /// Encoding with the given name, case-insensitive; `None` for an unknown
    /// name.
    pub fn parse(name: &str) -> Option<Encoding> {
        match name.to_ascii_lowercase().as_str() {
            "utf8" | "utf-8" => Some(Encoding::Utf8),
            "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => Some(Encoding::Ucs2),
            "latin1" | "binary" => Some(Encoding::Latin1),
            "ascii" => Some(Encoding::Ascii),
            "base64" => Some(Encoding::Base64),
            "base64url" => Some(Encoding::Base64Url),
            "hex" => Some(Encoding::Hex),
            "buffer" => Some(Encoding::Buffer),
            _ => None,
        }
    }
}

/// Reads an encoding argument; an absent, non-string or unknown value is
/// UTF-8.
pub(crate) fn encoding_arg(scope: &mut dyn Scope, value: Value) -> Encoding {
    if scope.kind(value) != ValueKind::String {
        return Encoding::Utf8;
    }
    scope
        .as_string(value)
        .and_then(|name| Encoding::parse(&name))
        .unwrap_or(Encoding::Utf8)
}

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
const BASE64_STANDARD: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Returns the character of `table` at `index`, or NUL when the index is out of range.
fn symbol(table: &[u8], index: usize) -> char {
    char::from(table.get(index).copied().unwrap_or_default())
}

/// Lower case hexadecimal text of the bytes.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(symbol(HEX_DIGITS, usize::from(byte >> 4)));
        text.push(symbol(HEX_DIGITS, usize::from(byte & 0x0f)));
    }
    text
}

/// Returns the value of the hexadecimal digit.
fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// Bytes of hexadecimal text; decoding stops at the first invalid pair, as
/// Node does.
pub fn hex_decode(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().as_chunks::<2>().0 {
        match (hex_value(pair[0]), hex_value(pair[1])) {
            (Some(high), Some(low)) => bytes.push((high << 4) | low),
            _ => break,
        }
    }
    bytes
}

/// Base64 text of the bytes; with `url` the URL alphabet is used and the
/// padding is left out.
pub fn base64_encode(bytes: &[u8], url: bool) -> String {
    let alphabet = if url { BASE64_URL } else { BASE64_STANDARD };
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk.first().map_or(0, |byte| u32::from(*byte));
        let second = chunk.get(1).map_or(0, |byte| u32::from(*byte));
        let third = chunk.get(2).map_or(0, |byte| u32::from(*byte));
        let group = (first << 16) | (second << 8) | third;
        text.push(symbol(alphabet, ((group >> 18) & 0x3f) as usize));
        text.push(symbol(alphabet, ((group >> 12) & 0x3f) as usize));
        if chunk.len() > 1 {
            text.push(symbol(alphabet, ((group >> 6) & 0x3f) as usize));
        } else if !url {
            text.push('=');
        }
        if chunk.len() > 2 {
            text.push(symbol(alphabet, (group & 0x3f) as usize));
        } else if !url {
            text.push('=');
        }
    }
    text
}

/// Returns the value of the base64 symbol.
fn base64_value(symbol: u8) -> Option<u32> {
    match symbol {
        b'A'..=b'Z' => Some(u32::from(symbol - b'A')),
        b'a'..=b'z' => Some(u32::from(symbol - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(symbol - b'0') + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// Bytes of base64 text in either alphabet; characters outside the alphabets
/// are skipped and decoding ends at the first `=`.
pub fn base64_decode(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let mut group = 0u32;
    let mut count = 0u32;
    for symbol in text.bytes() {
        if symbol == b'=' {
            break;
        }
        let Some(value) = base64_value(symbol) else {
            continue;
        };
        group = (group << 6) | value;
        count += 1;
        if count == 4 {
            bytes.push(num_traits::AsPrimitive::<u8>::as_(group >> 16));
            bytes.push(num_traits::AsPrimitive::<u8>::as_(group >> 8));
            bytes.push(num_traits::AsPrimitive::<u8>::as_(group));
            group = 0;
            count = 0;
        }
    }
    match count {
        2 => bytes.push(num_traits::AsPrimitive::<u8>::as_(group >> 4)),
        3 => {
            bytes.push(num_traits::AsPrimitive::<u8>::as_(group >> 10));
            bytes.push(num_traits::AsPrimitive::<u8>::as_(group >> 2));
        }
        _ => {}
    }
    bytes
}

/// Creates a `Buffer` that owns `bytes`.
///
/// The `Buffer` class lives in the library layer, so the function reaches it
/// through `globalThis.Buffer.from(arrayBuffer)`, which shares the memory of
/// the array buffer. When the global does not exist yet, the result is a
/// plain `Uint8Array`.
pub(crate) fn make_buffer(scope: &mut dyn Scope, bytes: Vec<u8>) -> JsResult<Value> {
    let length = bytes.len();
    let buffer = scope.new_array_buffer_from_vec(bytes)?;
    let global = scope.global();
    let constructor = scope.get_named(global, "Buffer")?;
    if scope.is_callable(constructor) {
        let from = scope.get_named(constructor, "from")?;
        if scope.is_callable(from) {
            return scope.call(from, constructor, &[buffer]);
        }
    }
    scope.new_typed_array(TypedArrayKind::Uint8, buffer, 0, length)
}

/// Turns the bytes of a name or of a text result into the value that the
/// caller asked for.
pub(crate) fn encode_bytes(
    scope: &mut dyn Scope,
    bytes: &[u8],
    encoding: Encoding,
) -> JsResult<Value> {
    match encoding {
        Encoding::Utf8 => {
            let text = String::from_utf8_lossy(bytes);
            scope.string(&text)
        }
        Encoding::Latin1 => scope.string_from_latin1(bytes),
        Encoding::Ascii => {
            let masked: Vec<u8> = bytes.iter().map(|byte| byte & 0x7f).collect();
            scope.string_from_latin1(&masked)
        }
        Encoding::Ucs2 => {
            let units: Vec<u16> = bytes
                .as_chunks::<2>().0.iter()
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            scope.string_from_utf16(&units)
        }
        Encoding::Hex => scope.string(&hex_encode(bytes)),
        Encoding::Base64 => scope.string(&base64_encode(bytes, false)),
        Encoding::Base64Url => scope.string(&base64_encode(bytes, true)),
        Encoding::Buffer => make_buffer(scope, bytes.to_vec()),
    }
}

/// Bytes of a string argument in the given encoding, the input of
/// `writeString`.
pub(crate) fn decode_string(
    scope: &mut dyn Scope,
    value: Value,
    encoding: Encoding,
) -> JsResult<Vec<u8>> {
    match encoding {
        Encoding::Utf8 | Encoding::Buffer => Ok(scope.to_rust_string(value)?.into_bytes()),
        Encoding::Latin1 | Encoding::Ascii => {
            let units = scope.as_utf16(value).unwrap_or_default();
            Ok(units.iter().map(|unit| (*unit & 0xff) as u8).collect())
        }
        Encoding::Ucs2 => {
            let units = scope.as_utf16(value).unwrap_or_default();
            Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
        }
        Encoding::Hex => Ok(hex_decode(&scope.to_rust_string(value)?)),
        Encoding::Base64 | Encoding::Base64Url => Ok(base64_decode(&scope.to_rust_string(value)?)),
    }
}

/// A path argument: the native path and the text that errors report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathArg {
    /// Native path.
    pub path: PathBuf,
    /// The path as the caller wrote it, for error messages.
    pub text: String,
}

impl PathArg {
    /// Path argument from text.
    pub fn from_text(text: &str) -> PathArg {
        PathArg {
            path: PathBuf::from(text),
            text: text.to_owned(),
        }
    }
}

/// Native path of the bytes of a name.
#[cfg(unix)]
pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}

/// Native path of the bytes of a name.
#[cfg(not(unix))]
pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}

/// Bytes of a native path or name.
#[cfg(unix)]
pub fn path_bytes(path: &std::path::Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

/// Bytes of a native path or name.
#[cfg(not(unix))]
pub fn path_bytes(path: &std::path::Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

impl PathArg {
    /// Path argument from a native path; the text is the lossy form.
    pub fn from_path(path: &std::path::Path) -> PathArg {
        PathArg {
            path: path.to_path_buf(),
            text: path.to_string_lossy().into_owned(),
        }
    }
}

/// The bytes of a `Buffer`, a typed array or a `DataView`; `None` for any
/// other value.
pub(crate) fn read_view(scope: &mut dyn Scope, value: Value) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let found = scope.with_bytes(value, &mut |bytes: &mut [u8]| {
        out.extend_from_slice(bytes);
    });
    found.then_some(out)
}

/// Reads a path given as a string or a `Buffer`; the name is the argument
/// name of the error.
pub(crate) fn path_arg(scope: &mut dyn Scope, value: Value, name: &str) -> JsResult<PathArg> {
    let arg = match scope.kind(value) {
        ValueKind::String => {
            let text = scope.as_string(value).unwrap_or_default();
            PathArg {
                path: PathBuf::from(&text),
                text,
            }
        }
        ValueKind::Object => match read_view(scope, value) {
            Some(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                PathArg {
                    path: path_from_bytes(bytes),
                    text,
                }
            }
            None => {
                return Err(errors::invalid_arg_type(
                    scope,
                    name,
                    &["string", "Buffer", "URL"],
                    value,
                ));
            }
        },
        _ => {
            return Err(errors::invalid_arg_type(
                scope,
                name,
                &["string", "Buffer", "URL"],
                value,
            ));
        }
    };
    if arg.text.contains('\0') {
        return Err(errors::invalid_arg_value(
            name,
            Some("must be a string, Uint8Array, or URL without null bytes"),
            &format!("'{}'", arg.text.replace('\0', "\\x00")),
        ));
    }
    Ok(arg)
}

/// Reads the path argument at `index` of a call.
pub(crate) fn path_at(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    name: &str,
) -> JsResult<PathArg> {
    let value = call.arg(scope, index);
    path_arg(scope, value, name)
}

/// Reads a number argument as an integer; fractional parts are dropped and
/// values outside the range of `i64` saturate.
pub(crate) fn int_at(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    name: &str,
) -> JsResult<i64> {
    let value = call.arg(scope, index);
    match scope.as_number(value) {
        Some(number) if number.is_finite() => Ok(num_traits::AsPrimitive::<i64>::as_(number)),
        _ => Err(errors::invalid_arg_type(scope, name, &["number"], value)),
    }
}

/// Reads a number argument as an integer, or the default when the argument
/// is absent, `undefined` or `null`.
pub(crate) fn int_or(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    index: usize,
    default: i64,
) -> i64 {
    let value = call.arg(scope, index);
    match scope.as_number(value) {
        Some(number) if number.is_finite() => num_traits::AsPrimitive::<i64>::as_(number),
        _ => default,
    }
}

/// Reads a descriptor argument; it has to be an integer in the range of a
/// 32-bit signed integer.
pub(crate) fn fd_at(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> JsResult<i32> {
    let value = call.arg(scope, index);
    match scope.as_number(value) {
        Some(number)
            if number.is_finite()
                && number.fract() == 0.0
                && number >= 0.0
                && number <= f64::from(i32::MAX) =>
        {
            Ok(num_traits::AsPrimitive::<i32>::as_(number))
        }
        Some(number) => Err(errors::out_of_range(
            "fd",
            ">= 0 && <= 2147483647",
            &format!("{number}"),
        )),
        None => Err(errors::invalid_arg_type(scope, "fd", &["number"], value)),
    }
}

/// Reads a boolean argument; anything but `true` is `false`.
pub(crate) fn flag_at(scope: &mut dyn Scope, call: &CallInfo<'_>, index: usize) -> bool {
    let value = call.arg(scope, index);
    scope.as_bool(value).unwrap_or(false)
}

/// Reads a file position: a non-negative number or bigint is the position,
/// anything else (`-1`, `null`, `undefined`) means the current position.
pub(crate) fn position_of(scope: &mut dyn Scope, value: Value) -> Option<u64> {
    match scope.kind(value) {
        ValueKind::Number => {
            let number = scope.as_number(value)?;
            if number.is_finite() && number >= 0.0 {
                Some(num_traits::AsPrimitive::<u64>::as_(number))
            } else {
                None
            }
        }
        ValueKind::BigInt => {
            let (number, _lossless) = scope.as_bigint_i64(value)?;
            u64::try_from(number).ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Encoding, base64_decode, base64_encode, hex_decode, hex_encode};

    /// Covers the case: encodings are found by name.
    #[test]
    fn encodings_are_found_by_name() {
        assert_eq!(Encoding::parse("UTF-8"), Some(Encoding::Utf8));
        assert_eq!(Encoding::parse("buffer"), Some(Encoding::Buffer));
        assert_eq!(Encoding::parse("binary"), Some(Encoding::Latin1));
        assert_eq!(Encoding::parse("klingon"), None);
    }

    /// Covers the case: hex round trips and stops at a bad pair.
    #[test]
    fn hex_round_trips_and_stops_at_a_bad_pair() {
        assert_eq!(hex_encode(&[0, 15, 255]), "000fff");
        assert_eq!(hex_decode("000fFF"), vec![0, 15, 255]);
        assert_eq!(hex_decode("0aZZ0b"), vec![10]);
    }

    /// Covers the case: base64 round trips in both alphabets.
    #[test]
    fn base64_round_trips_in_both_alphabets() {
        assert_eq!(base64_encode(b"fo", false), "Zm8=");
        assert_eq!(base64_encode(b"fo", true), "Zm8");
        assert_eq!(base64_decode("Zm9vYg=="), b"foob".to_vec());
        assert_eq!(base64_decode("_-8"), vec![0xff, 0xef]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
