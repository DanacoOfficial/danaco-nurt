// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-syntax::lex::bytes
// Responsibility:   Bytes literal `b"…"`: scanning and decoding.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Bytes literal `b"…"`.
//!
//! The prefix `b` is written like the prefix `r` of a raw text. The content is
//! ASCII characters and the escapes `\\`, `\"`, `\n`, `\r`, `\t`, `\0` and
//! `\xNN` (two hexadecimal digits, one byte). A character outside ASCII is an
//! error whose `fix` writes the character as the escapes of its UTF-8 bytes.

use std::ops::Range;

use nurt_contracts::ast::Expr;
use nurt_contracts::value::Bytes;

use super::error::{Fault, LexError};
use super::scan::{Lexeme, Scanned};
use super::text::{not_literal, unterminated};
use super::token::TokenKind;

/// Whether a bytes literal starts at `start`: `b` directly followed by `"`.
pub(crate) fn starts_at(text: &str, start: usize) -> bool {
    let bytes = text.as_bytes();
    bytes.get(start) == Some(&b'b') && bytes.get(start + 1) == Some(&b'"')
}

/// Scans the bytes literal at `start`; [`starts_at`] tells whether one starts
/// there. The token ends after the closing quote; the escapes are checked
/// when the literal is decoded.
pub(crate) fn scan_bytes(text: &str, start: usize) -> Scanned {
    let bytes = text.as_bytes();
    let mut index = start + 2;
    loop {
        match bytes.get(index) {
            None => {
                return Err(unterminated(
                    text,
                    start,
                    "bytes literal is not closed; add the closing delimiter `\"`",
                ));
            }
            Some(b'"') => return Ok(Lexeme::new(index + 1, TokenKind::BytesText)),
            Some(b'\\') => index += 2,
            Some(_) => index += 1,
        }
    }
}

/// Decodes a bytes literal `b"…"` into the bytes it denotes.
///
/// # Examples
///
/// ```
/// use nurt_contracts::ast::Expr;
/// use nurt_contracts::value::Bytes;
/// use nurt_syntax::lex::decode_bytes;
///
/// let value = decode_bytes(r#"b"OK\x00\n""#)?;
/// assert_eq!(value, Expr::Bytes { v: Bytes::new(b"OK\0\n".to_vec()), span: None });
/// # Ok::<(), nurt_syntax::lex::LexError>(())
/// ```
///
/// # Errors
///
/// Returns `E_ESCAPE` for an escape that the literal does not have, for a
/// `\x` without two hexadecimal digits and for a character outside ASCII (with
/// the literal written with `\xNN` escapes in `fix`), and `E_LEXICAL` when
/// `src` is not exactly one closed bytes literal. Positions are relative to
/// `src`.
pub fn decode_bytes(src: &str) -> Result<Expr, LexError> {
    if !starts_at(src, 0) {
        return Err(not_literal(src, "bytes"));
    }
    match scan_bytes(src, 0) {
        Ok(lexeme) if lexeme.end == src.len() => {
            let body = src.get(2..src.len() - 1).unwrap_or_default();
            let value = unescape(src, body)?;
            Ok(Expr::Bytes {
                v: Bytes::new(value),
                span: None,
            })
        }
        Ok(_) => Err(not_literal(src, "bytes")),
        Err(rejected) => Err(rejected.fault.into_standalone(src)),
    }
}

/// The bytes of the body of a literal; `src` is the whole literal, whose body
/// starts at offset 2.
fn unescape(src: &str, body: &str) -> Result<Vec<u8>, LexError> {
    let mut value = Vec::with_capacity(body.len());
    let mut chars = body.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        let at = index + 2;
        if character == '\\' {
            let (len, byte) = read_escape(body, index).map_err(|range| escape_error(src, range))?;
            value.push(byte);
            for _ in 1..len {
                chars.next();
            }
        } else if character.is_ascii() {
            value.push(u8::try_from(character).unwrap_or_default());
        } else {
            return Err(non_ascii_error(src, at..at + character.len_utf8()));
        }
    }
    Ok(value)
}

/// Reads the escape at the backslash `at` of `body`; returns its length in
/// characters and the byte it denotes, or the range of the invalid escape,
/// relative to `body`.
fn read_escape(body: &str, at: usize) -> Result<(usize, u8), Range<usize>> {
    let rest = body.get(at + 1..).unwrap_or_default();
    let mut chars = rest.chars();
    let simple = |byte: u8| Ok((2, byte));
    match chars.next() {
        Some('\\') => simple(b'\\'),
        Some('"') => simple(b'"'),
        Some('n') => simple(b'\n'),
        Some('r') => simple(b'\r'),
        Some('t') => simple(b'\t'),
        Some('0') => simple(0),
        Some('x') => {
            let digits: String = chars.take(2).collect();
            match u8::from_str_radix(&digits, 16) {
                Ok(byte) if digits.len() == 2 && digits.chars().all(|c| c.is_ascii_hexdigit()) => {
                    Ok((4, byte))
                }
                _ => Err(at..at + 2 + digits.len()),
            }
        }
        Some(other) => Err(at..at + 1 + other.len_utf8()),
        None => Err(at..at + 1),
    }
}

/// `E_ESCAPE` for an invalid escape; `range` is relative to the body.
fn escape_error(src: &str, range: Range<usize>) -> LexError {
    let range = range.start + 2..range.end + 2;
    let escape = src.get(range.clone()).unwrap_or_default();
    Fault::escape(
        range,
        "unknown_escape",
        format!(
            "invalid escape `{escape}` in bytes; use one of \\\\ \\\" \\n \\r \\t \\0 or `\\xNN` with two hexadecimal digits"
        ),
    )
    .into_standalone(src)
}

/// `E_ESCAPE` for a character outside ASCII; `fix` holds the literal with the
/// UTF-8 bytes of every such character written as `\xNN`.
fn non_ascii_error(src: &str, range: Range<usize>) -> LexError {
    let character = src.get(range.clone()).unwrap_or_default();
    Fault::escape(
        range,
        "non_ascii_in_bytes",
        format!(
            "`{character}` is not ASCII and cannot be written in a bytes literal; write its UTF-8 bytes as `\\xNN` escapes"
        ),
    )
    .with_fix(with_escaped_non_ascii(src))
    .into_standalone(src)
}

/// The literal with every character outside ASCII written as the `\xNN`
/// escapes of its UTF-8 bytes.
fn with_escaped_non_ascii(src: &str) -> String {
    let mut written = String::with_capacity(src.len());
    for character in src.chars() {
        if character.is_ascii() {
            written.push(character);
        } else {
            let mut buffer = [0_u8; 4];
            for byte in character.encode_utf8(&mut buffer).bytes() {
                written.push_str(&format!("\\x{byte:02x}"));
            }
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Escapes and ASCII characters give their bytes.
    #[test]
    fn decodes_ascii_and_escapes() {
        let value = decode_bytes(r#"b"a\x00\xFF\"\\\n""#).unwrap();
        let Expr::Bytes { v, .. } = value else {
            panic!("bytes");
        };
        assert_eq!(v.as_slice(), b"a\0\xff\"\\\n");
    }

    /// A character outside ASCII is refused and `fix` writes its UTF-8 bytes.
    #[test]
    fn a_character_outside_ascii_is_refused_with_a_fix() {
        let error = decode_bytes("b\"z\u{142}\"").unwrap_err();
        assert_eq!(error.problem, "non_ascii_in_bytes");
        assert_eq!(error.fix, ["b\"z\\xc5\\x82\""]);
    }

    /// An escape the literal does not have and a short `\x` are refused.
    #[test]
    fn invalid_escapes_are_refused() {
        for source in [r#"b"\d""#, r#"b"\x4""#, r#"b"\xzz""#] {
            let error = decode_bytes(source).unwrap_err();
            assert_eq!(error.problem, "unknown_escape", "{source}");
        }
    }

    /// The scanner needs the prefix, the opening and the closing quote.
    #[test]
    fn the_prefix_and_the_closing_quote_are_required() {
        assert!(starts_at("b\"x\"", 0));
        assert!(!starts_at("b x", 0));
        assert!(scan_bytes("b\"x", 0).is_err());
        assert!(decode_bytes("\"x\"").is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
