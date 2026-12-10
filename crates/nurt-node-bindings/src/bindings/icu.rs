// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/icu.rs
// Responsibility:   The internalBinding('icu') binding: string width, transcoding and text decoding for UTF-8, UTF-16LE and Latin-1.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `icu` binding, the subset that the runtime implements without ICU.
//!
//! * `getStringWidth(text, ambiguousAsFullWidth, expandEmojiSequence)`: the
//!   number of terminal columns of a string. Control characters and combining
//!   marks take none, the wide East Asian ranges and emoji take two, everything
//!   else one;
//! * `icuErrName(code)`: the name of an ICU error code that `lib/` reports;
//! * `transcode(buffer, from, to)`: converts between `utf8`, `ucs2`, `utf16le`,
//!   `latin1`, `binary` and `ascii`; a character that the target cannot hold
//!   becomes `?`. The result is a `Buffer`;
//! * `hasConverter(name)`, `getConverter(name, flags)` and
//!   `decode(converter, input, flags, encoding)`: the converters behind
//!   `TextDecoder` for `utf-8`, `utf-16le` and `windows-1252` (the label
//!   `latin1`). A converter keeps the bytes of a character that is split between
//!   two chunks. The flags are those of `lib/internal/encoding.js`: `1` flush,
//!   `2` fatal, `4` ignore BOM. Another encoding makes `hasConverter` answer
//!   `false`, and `TextDecoder` reports `ERR_ENCODING_NOT_SUPPORTED`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nurt_js::{CallInfo, ErrorKind, JsResult, Scope, ScopeExt, Value, ValueKind};

use crate::environment::Environment;
use crate::errors;

const FLAG_FLUSH: u32 = 1;
const FLAG_FATAL: u32 = 2;
const FLAG_IGNORE_BOM: u32 = 4;

/// Code points `0x80..=0x9F` of windows-1252.
const WINDOWS_1252_HIGH: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Utf8,
    Utf16Le,
    Windows1252,
}

impl Encoding {
    /// Returns the encoding with the name.
    fn from_name(name: &str) -> Option<Encoding> {
        match name.to_ascii_lowercase().as_str() {
            "utf-8" | "utf8" => Some(Encoding::Utf8),
            "utf-16le" | "utf16le" | "ucs2" | "ucs-2" => Some(Encoding::Utf16Le),
            "windows-1252" | "latin1" | "iso-8859-1" => Some(Encoding::Windows1252),
            _ => None,
        }
    }
}

struct Converter {
    encoding: Encoding,
    fatal: bool,
    ignore_bom: bool,
    bom_checked: Cell<bool>,
    pending: RefCell<Vec<u8>>,
}

/// Defines the functions of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "getStringWidth", 3, get_string_width)?;
    scope.set_method(exports, "icuErrName", 1, icu_err_name)?;
    scope.set_method(exports, "transcode", 3, transcode)?;
    scope.set_method(exports, "hasConverter", 1, has_converter)?;
    scope.set_method(exports, "getConverter", 2, get_converter)?;
    scope.set_method(exports, "decode", 4, decode)?;
    Ok(())
}

/// Reports whether the code point has no width.
fn is_zero_width(code: u32) -> bool {
    matches!(code,
        0x0000..=0x001F | 0x007F..=0x009F | 0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD
        | 0x0610..=0x061A | 0x064B..=0x065F | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2064
        | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0xFEFF | 0xE0100..=0xE01EF)
}

/// Reports whether the code point is wide.
fn is_wide(code: u32) -> bool {
    matches!(code,
        0x1100..=0x115F | 0x231A..=0x231B | 0x2329..=0x232A | 0x23E9..=0x23EC | 0x23F0 | 0x23F3
        | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1
        | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA
        | 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C
        | 0x274E | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C
        | 0x2B50 | 0x2B55 | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF | 0xA960..=0xA97F | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE10..=0xFE19
        | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F004 | 0x1F0CF | 0x1F18E
        | 0x1F191..=0x1F19A | 0x1F200..=0x1F320 | 0x1F32D..=0x1F335 | 0x1F337..=0x1F37C
        | 0x1F37E..=0x1F393 | 0x1F3A0..=0x1F3CA | 0x1F3CF..=0x1F3D3 | 0x1F3E0..=0x1F3F0 | 0x1F3F4
        | 0x1F3F8..=0x1F43E | 0x1F440 | 0x1F442..=0x1F4FC | 0x1F4FF..=0x1F53D | 0x1F54B..=0x1F54E
        | 0x1F550..=0x1F567 | 0x1F57A | 0x1F595..=0x1F596 | 0x1F5A4 | 0x1F5FB..=0x1F64F
        | 0x1F680..=0x1F6C5 | 0x1F6CC | 0x1F6D0..=0x1F6D2 | 0x1F6D5..=0x1F6D7 | 0x1F6EB..=0x1F6EC
        | 0x1F6F4..=0x1F6FC | 0x1F7E0..=0x1F7EB | 0x1F90C..=0x1F93A | 0x1F93C..=0x1F945
        | 0x1F947..=0x1F9FF | 0x1FA70..=0x1FAFF | 0x20000..=0x3FFFD)
}

/// Returns the display width of the string.
fn get_string_width(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let text = call.arg(scope, 0);
    let text = scope.to_rust_string(text)?;
    let mut width = 0u32;
    for character in text.chars() {
        let code = character as u32;
        if is_zero_width(code) {
            continue;
        }
        width += if is_wide(code) { 2 } else { 1 };
    }
    Ok(scope.number(f64::from(width)))
}

/// Returns the name of the error code.
fn icu_err_name(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let code = call.arg(scope, 0);
    let code = num_traits::AsPrimitive::<i32>::as_(scope.as_number(code).unwrap_or(0.0));
    let name = match code {
        0 => "U_ZERO_ERROR",
        1 => "U_ILLEGAL_ARGUMENT_ERROR",
        2 => "U_MISSING_RESOURCE_ERROR",
        3 => "U_INVALID_FORMAT_ERROR",
        7 => "U_MEMORY_ALLOCATION_ERROR",
        10 => "U_INVALID_CHAR_FOUND",
        11 => "U_TRUNCATED_CHAR_FOUND",
        12 => "U_ILLEGAL_CHAR_FOUND",
        15 => "U_BUFFER_OVERFLOW_ERROR",
        _ => "U_UNKNOWN_ERROR",
    };
    scope.string(name)
}

/// Returns the bytes of the value, if it holds them.
fn bytes_of(scope: &mut dyn Scope, value: Value) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let found = scope.with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes));
    found.then_some(out)
}

/// Decodes the bytes in the encoding to text.
fn decode_text(encoding: Encoding, bytes: &[u8]) -> String {
    match encoding {
        Encoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Encoding::Utf16Le => {
            let units: Vec<u16> = bytes
                .as_chunks::<2>().0.iter()
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        Encoding::Windows1252 => bytes.iter().map(|byte| windows_1252(*byte)).collect(),
    }
}

/// Returns the character of the byte in the Windows-1252 encoding.
fn windows_1252(byte: u8) -> char {
    if (0x80..0xA0).contains(&byte) {
        WINDOWS_1252_HIGH
            .get(usize::from(byte - 0x80))
            .and_then(|unit| char::from_u32(u32::from(*unit)))
            .unwrap_or('\u{FFFD}')
    } else {
        char::from(byte)
    }
}

/// Transcodes the bytes between encodings.
fn transcode(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let source = call.arg(scope, 0);
    let from = call.arg(scope, 1);
    let to = call.arg(scope, 2);
    let from = scope.to_rust_string(from)?;
    let to = scope.to_rust_string(to)?;
    let Some(bytes) = bytes_of(scope, source) else {
        return Err(errors::invalid_arg_type(
            scope,
            "source",
            &["Buffer", "Uint8Array"],
            source,
        ));
    };
    let source_encoding = match from.as_str() {
        "utf8" | "utf-8" => Encoding::Utf8,
        "ucs2" | "utf16le" | "ucs-2" | "utf-16le" => Encoding::Utf16Le,
        "latin1" | "binary" | "ascii" => Encoding::Windows1252,
        _ => return Ok(scope.number(1.0)),
    };
    let text: String = if from == "ascii" {
        bytes.iter().map(|byte| char::from(byte & 0x7F)).collect()
    } else if source_encoding == Encoding::Windows1252 {
        bytes.iter().map(|byte| char::from(*byte)).collect()
    } else {
        decode_text(source_encoding, &bytes)
    };
    let encoded: Vec<u8> = match to.as_str() {
        "utf8" | "utf-8" => text.into_bytes(),
        "ucs2" | "utf16le" | "ucs-2" | "utf-16le" => {
            text.encode_utf16().flat_map(u16::to_le_bytes).collect()
        }
        "latin1" | "binary" => text
            .chars()
            .map(|character| u8::try_from(u32::from(character)).unwrap_or(b'?'))
            .collect(),
        "ascii" => text
            .chars()
            .map(|character| {
                if character.is_ascii() {
                    character as u8
                } else {
                    b'?'
                }
            })
            .collect(),
        _ => return Ok(scope.number(1.0)),
    };
    let buffer = scope.new_array_buffer_from_vec(encoded)?;
    let global = scope.global();
    let buffer_class = scope.get_named(global, "Buffer")?;
    let from_function = scope.get_named(buffer_class, "from")?;
    scope.call(from_function, buffer_class, &[buffer])
}

/// Reports whether the converter with the name exists.
fn has_converter(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    Ok(scope.boolean(Encoding::from_name(&name).is_some()))
}

/// Returns the converter with the name.
fn get_converter(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let name = call.arg(scope, 0);
    let name = scope.to_rust_string(name)?;
    let flags = call.arg(scope, 1);
    let flags = num_traits::AsPrimitive::<u32>::as_(scope.as_number(flags).unwrap_or(0.0));
    let Some(encoding) = Encoding::from_name(&name) else {
        return Ok(scope.undefined());
    };
    let converter = scope.new_object()?;
    scope.wrap(
        converter,
        Rc::new(Converter {
            encoding,
            fatal: flags & FLAG_FATAL != 0,
            ignore_bom: flags & FLAG_IGNORE_BOM != 0,
            bom_checked: Cell::new(false),
            pending: RefCell::new(Vec::new()),
        }),
    )?;
    Ok(converter)
}

/// The length of the prefix of `bytes` that ends on a character boundary; the
/// rest is the start of a character that the next chunk completes.
fn complete_prefix(encoding: Encoding, bytes: &[u8]) -> usize {
    match encoding {
        Encoding::Windows1252 => bytes.len(),
        Encoding::Utf16Le => {
            let even = bytes.len() & !1;
            if even >= 2
                && let Some(&last) = bytes.get(even - 2..even).and_then(<[u8]>::first_chunk::<2>)
                && (0xD800..0xDC00).contains(&u16::from_le_bytes(last))
            {
                return even - 2;
            }
            even
        }
        Encoding::Utf8 => match std::str::from_utf8(bytes) {
            Ok(_) => bytes.len(),
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => bytes.len(),
        },
    }
}

/// Reports whether the bytes are invalid in the encoding.
fn is_invalid(encoding: Encoding, bytes: &[u8]) -> bool {
    match encoding {
        Encoding::Windows1252 => false,
        Encoding::Utf8 => std::str::from_utf8(bytes).is_err(),
        Encoding::Utf16Le => {
            let units: Vec<u16> = bytes
                .as_chunks::<2>().0.iter()
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16(&units).is_err() || !bytes.len().is_multiple_of(2)
        }
    }
}

/// Decodes the bytes with the converter.
fn decode(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let handle = call.arg(scope, 0);
    let converter = scope
        .wrapped(handle)?
        .and_then(|data| data.downcast::<Converter>().ok())
        .ok_or_else(|| errors::invalid_this("TextDecoder converter"))?;
    let input = call.arg(scope, 1);
    let flags = call.arg(scope, 2);
    let flags = num_traits::AsPrimitive::<u32>::as_(scope.as_number(flags).unwrap_or(0.0));
    let chunk = if scope.kind(input) == ValueKind::Undefined {
        Vec::new()
    } else {
        bytes_of(scope, input).ok_or_else(|| {
            errors::invalid_arg_type(scope, "input", &["ArrayBuffer", "ArrayBufferView"], input)
        })?
    };
    let flush = flags & FLAG_FLUSH != 0;
    let mut data = std::mem::take(&mut *converter.pending.borrow_mut());
    data.extend_from_slice(&chunk);
    let usable = if flush {
        data.len()
    } else {
        complete_prefix(converter.encoding, &data)
    };
    let tail = data.split_off(usable);
    if flush {
        converter.pending.borrow_mut().clear();
    } else {
        *converter.pending.borrow_mut() = tail;
    }
    if converter.fatal && is_invalid(converter.encoding, &data) {
        converter.bom_checked.set(false);
        return Err(errors::node_error(
            ErrorKind::TypeError,
            "ERR_ENCODING_INVALID_ENCODED_DATA",
            format!(
                "The encoded data was not valid for encoding {}",
                name_of(converter.encoding)
            ),
        ));
    }
    let mut text = decode_text(converter.encoding, &data);
    if !converter.bom_checked.get() && !data.is_empty() {
        converter.bom_checked.set(true);
        if !converter.ignore_bom && converter.encoding != Encoding::Windows1252
            && let Some(stripped) = text.strip_prefix('\u{FEFF}') {
                text = stripped.to_string();
            }
    }
    if flush {
        converter.bom_checked.set(false);
    }
    scope.string(&text)
}

/// Returns the name of the encoding.
fn name_of(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Utf8 => "utf-8",
        Encoding::Utf16Le => "utf-16le",
        Encoding::Windows1252 => "windows-1252",
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
