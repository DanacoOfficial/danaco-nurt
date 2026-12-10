// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::text
// Responsibility:   Decoding and encoding of program input and output by console code page.
// Dependencies:     encoding_rs, oem_cp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Decoding and encoding of program input and output by console code page.
//!
//! Input that starts with a UTF-16 byte order mark is decoded as UTF-16, like
//! the Windows console programs do. Other input is decoded with the code page
//! of the console: the DOS pages 437, 850 and 852 use the tables of `oem_cp`,
//! UTF-8 is page 65001, the remaining Windows pages use `encoding_rs`, and an
//! unknown page decodes as Windows-1252.

use encoding_rs::{
    BIG5, EUC_KR, Encoding, GBK, IBM866, ISO_8859_2, ISO_8859_15, KOI8_R, SHIFT_JIS, UTF_16BE,
    UTF_16LE, WINDOWS_874, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252, WINDOWS_1253, WINDOWS_1254,
    WINDOWS_1255, WINDOWS_1256, WINDOWS_1257, WINDOWS_1258,
};
use oem_cp::code_table::{
    DECODING_TABLE_CP437, DECODING_TABLE_CP850, DECODING_TABLE_CP852, ENCODING_TABLE_CP437,
    ENCODING_TABLE_CP850, ENCODING_TABLE_CP852,
};

/// Code page number of UTF-8.
pub(crate) const UTF8_CODEPAGE: u32 = 65001;

/// One line of decoded text with the byte offset of its first character in the
/// source.
pub(crate) struct Line {
    /// Offset of the first byte of the line in the source.
    pub(crate) offset: usize,
    /// Text of the line without the line terminator.
    pub(crate) text: String,
}

/// Replaces every line feed of `text` with a carriage return and a line feed.
pub(crate) fn crlf(text: &str) -> String {
    text.replace('\n', "\r\n")
}

/// Returns the encoding of the bytes when they start with a UTF-16 mark.
fn utf16_encoding(bytes: &[u8]) -> Option<&'static Encoding> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        Some(UTF_16LE)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some(UTF_16BE)
    } else {
        None
    }
}

/// Returns the encoding of the code page.
fn encoding_for(codepage: u32) -> Option<&'static Encoding> {
    match codepage {
        874 => Some(WINDOWS_874),
        866 => Some(IBM866),
        932 => Some(SHIFT_JIS),
        936 => Some(GBK),
        949 => Some(EUC_KR),
        950 => Some(BIG5),
        1250 => Some(WINDOWS_1250),
        1251 => Some(WINDOWS_1251),
        1252 => Some(WINDOWS_1252),
        1253 => Some(WINDOWS_1253),
        1254 => Some(WINDOWS_1254),
        1255 => Some(WINDOWS_1255),
        1256 => Some(WINDOWS_1256),
        1257 => Some(WINDOWS_1257),
        1258 => Some(WINDOWS_1258),
        20866 => Some(KOI8_R),
        28592 => Some(ISO_8859_2),
        28605 => Some(ISO_8859_15),
        _ => None,
    }
}

/// Decodes the bytes of the code page into text.
fn decode_codepage(bytes: &[u8], codepage: u32) -> String {
    match codepage {
        UTF8_CODEPAGE => String::from_utf8_lossy(bytes).into_owned(),
        437 => oem_cp::decode_string_complete_table(bytes, &DECODING_TABLE_CP437),
        850 => oem_cp::decode_string_complete_table(bytes, &DECODING_TABLE_CP850),
        852 => oem_cp::decode_string_complete_table(bytes, &DECODING_TABLE_CP852),
        other => encoding_for(other)
            .unwrap_or(WINDOWS_1252)
            .decode_without_bom_handling(bytes)
            .0
            .into_owned(),
    }
}

/// Decodes `bytes` to text; a UTF-16 byte order mark selects UTF-16, any other
/// input is decoded with `codepage`.
pub(crate) fn decode_input(bytes: &[u8], codepage: u32) -> String {
    if let Some(encoding) = utf16_encoding(bytes) {
        return encoding
            .decode_without_bom_handling(bytes.get(2..).unwrap_or_default())
            .0
            .into_owned();
    }
    let body = if codepage == UTF8_CODEPAGE && bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes.get(3..).unwrap_or_default()
    } else {
        bytes
    };
    decode_codepage(body, codepage)
}

/// Encodes the text with the lookup of the single bytes.
fn encode_with(text: &str, lookup: impl Fn(char) -> Option<u8>) -> Vec<u8> {
    text.chars()
        .map(|character| {
            if character.is_ascii() {
                character as u8
            } else {
                lookup(character).unwrap_or(b'?')
            }
        })
        .collect()
}

/// Encodes the text with a single-byte encoding.
fn encode_single(encoding: &'static Encoding, text: &str) -> Vec<u8> {
    let mut output = Vec::with_capacity(text.len());
    let mut buffer = [0u8; 4];
    for character in text.chars() {
        if character.is_ascii() {
            output.push(character as u8);
            continue;
        }
        let piece = character.encode_utf8(&mut buffer);
        let (bytes, _, unmappable) = encoding.encode(piece);
        if unmappable {
            output.push(b'?');
        } else {
            output.extend_from_slice(&bytes);
        }
    }
    output
}

/// Encodes `text` for output in `codepage`; a character that the page cannot
/// represent becomes `?`.
pub(crate) fn encode_output(text: &str, codepage: u32) -> Vec<u8> {
    match codepage {
        UTF8_CODEPAGE => text.as_bytes().to_vec(),
        437 => encode_with(text, |character| {
            ENCODING_TABLE_CP437.get(&character).copied()
        }),
        850 => encode_with(text, |character| {
            ENCODING_TABLE_CP850.get(&character).copied()
        }),
        852 => encode_with(text, |character| {
            ENCODING_TABLE_CP852.get(&character).copied()
        }),
        other => encode_single(encoding_for(other).unwrap_or(WINDOWS_1252), text),
    }
}

/// Removes a trailing carriage return from the piece.
fn trim_carriage_return(piece: &[u8]) -> &[u8] {
    piece.strip_suffix(b"\r").unwrap_or(piece)
}

/// Splits the UTF-16 body into lines.
fn utf16_lines(body: &[u8], encoding: &'static Encoding) -> Vec<Line> {
    let decoded = encoding.decode_without_bom_handling(body).0;
    let pieces: Vec<&str> = decoded.split('\n').collect();
    let count = pieces.len();
    let mut lines = Vec::new();
    let mut offset = 2;
    for (index, piece) in pieces.into_iter().enumerate() {
        if index + 1 == count && piece.is_empty() {
            break;
        }
        let advance = (piece.encode_utf16().count() + 1) * 2;
        let text = piece.strip_suffix('\r').unwrap_or(piece);
        lines.push(Line {
            offset,
            text: text.to_owned(),
        });
        offset += advance;
    }
    lines
}

/// Splits `bytes` into decoded lines. Lines end with a line feed, an optional
/// carriage return before it is removed, and an unterminated last line counts
/// as a line. The offsets are byte offsets in `bytes`.
pub(crate) fn lines_of(bytes: &[u8], codepage: u32) -> Vec<Line> {
    if let Some(encoding) = utf16_encoding(bytes) {
        return utf16_lines(bytes.get(2..).unwrap_or_default(), encoding);
    }
    let base = if codepage == UTF8_CODEPAGE && bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    let pieces: Vec<&[u8]> = bytes
        .get(base..)
        .unwrap_or_default()
        .split(|&byte| byte == b'\n')
        .collect();
    let count = pieces.len();
    let mut lines = Vec::new();
    let mut offset = base;
    for (index, piece) in pieces.into_iter().enumerate() {
        if index + 1 == count && piece.is_empty() {
            break;
        }
        let advance = piece.len() + 1;
        lines.push(Line {
            offset,
            text: decode_codepage(trim_carriage_return(piece), codepage),
        });
        offset += advance;
    }
    lines
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use super::*;

    /// Covers the case: utf8 input decodes and drops the byte order mark.
    #[test]
    fn utf8_input_decodes_and_drops_the_byte_order_mark() {
        let bytes = [0xEF, 0xBB, 0xBF, b'a', 0xC5, 0x82];
        assert_eq!(decode_input(&bytes, 65001), "a\u{142}");
    }

    /// Covers the case: utf16 little endian input is detected by mark.
    #[test]
    fn utf16_little_endian_input_is_detected_by_mark() {
        let bytes = [0xFF, 0xFE, b'h', 0x00, b'i', 0x00];
        assert_eq!(decode_input(&bytes, 437), "hi");
    }

    /// Covers the case: utf16 big endian input is detected by mark.
    #[test]
    fn utf16_big_endian_input_is_detected_by_mark() {
        let bytes = [0xFE, 0xFF, 0x00, b'o', 0x00, b'k'];
        assert_eq!(decode_input(&bytes, 852), "ok");
    }

    /// Covers the case: code page 852 decodes central european letters.
    #[test]
    fn code_page_852_decodes_central_european_letters() {
        assert_eq!(decode_input(&[0x88, 0xA4], 852), "\u{142}\u{104}");
    }

    /// Covers the case: code page 437 decodes box characters.
    #[test]
    fn code_page_437_decodes_box_characters() {
        assert_eq!(decode_input(&[0xC4], 437), "\u{2500}");
    }

    /// Covers the case: windows 1250 decodes through encoding rs.
    #[test]
    fn windows_1250_decodes_through_encoding_rs() {
        assert_eq!(decode_input(&[0xB3], 1250), "\u{142}");
    }

    /// Covers the case: unknown code page decodes as windows 1252.
    #[test]
    fn unknown_code_page_decodes_as_windows_1252() {
        assert_eq!(decode_input(&[0xE9], 99999), "\u{e9}");
    }

    /// Covers the case: output encoding round trips code page 852.
    #[test]
    fn output_encoding_round_trips_code_page_852() {
        let bytes = encode_output("\u{142}\u{104}", 852);
        assert_eq!(bytes, [0x88, 0xA4]);
    }

    /// Covers the case: unmappable output character becomes question mark.
    #[test]
    fn unmappable_output_character_becomes_question_mark() {
        assert_eq!(encode_output("a\u{4e2d}", 852), b"a?");
        assert_eq!(encode_output("a\u{4e2d}", 1250), b"a?");
    }

    /// Covers the case: utf8 output is unchanged.
    #[test]
    fn utf8_output_is_unchanged() {
        assert_eq!(encode_output("a\u{142}", 65001), "a\u{142}".as_bytes());
    }

    /// Covers the case: lines strip carriage returns and track offsets.
    #[test]
    fn lines_strip_carriage_returns_and_track_offsets() {
        let lines = lines_of(b"ab\r\ncd\nef", 65001);
        let view: Vec<(usize, &str)> = lines
            .iter()
            .map(|line| (line.offset, line.text.as_str()))
            .collect();
        assert_eq!(view, [(0, "ab"), (4, "cd"), (7, "ef")]);
    }

    /// Covers the case: final line terminator does not add an empty line.
    #[test]
    fn final_line_terminator_does_not_add_an_empty_line() {
        assert_eq!(lines_of(b"a\nb\n", 65001).len(), 2);
        assert_eq!(lines_of(b"a\n\n", 65001).len(), 2);
        assert!(lines_of(b"", 65001).is_empty());
    }

    /// Covers the case: utf16 lines are split after the mark.
    #[test]
    fn utf16_lines_are_split_after_the_mark() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "a\r\nb".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let lines = lines_of(&bytes, 437);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "a");
        assert_eq!(lines[1].text, "b");
        assert_eq!(lines[1].offset, 2 + 6);
    }

    /// Covers the case: crlf converts line feeds.
    #[test]
    fn crlf_converts_line_feeds() {
        assert_eq!(crlf("a\nb\n"), "a\r\nb\r\n");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
