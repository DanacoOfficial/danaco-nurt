// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::encoding
// Responsibility:   Decoding and encoding of text in the code pages of the Windows console.
// Dependencies:     codepage, encoding_rs, oem_cp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Decoding and encoding of text in the code pages of the Windows console.
//!
//! A batch file is read in the code page of the console (`GetConsoleCP`, an
//! OEM page such as 437, 850 or 852 by default). The pages 437, 850 and 852
//! come from `oem_cp`, the other single-byte and multi-byte pages from
//! `codepage` and `encoding_rs`, and 65001 is UTF-8. A byte order mark is
//! skipped only for 65001, as `cmd.exe` does.

use oem_cp::code_table::{
    DECODING_TABLE_CP437, DECODING_TABLE_CP850, DECODING_TABLE_CP852, ENCODING_TABLE_CP437,
    ENCODING_TABLE_CP850, ENCODING_TABLE_CP852,
};

/// Code page number of UTF-8.
pub const CODE_PAGE_UTF8: u16 = 65001;

/// Code page number of the default OEM page of the United States.
pub const CODE_PAGE_OEM_US: u16 = 437;

/// Whether `code_page` can be decoded and encoded by this module.
///
/// # Examples
///
/// ```
/// assert!(nurt_cmd::encoding::is_supported(852));
/// assert!(nurt_cmd::encoding::is_supported(1250));
/// assert!(!nurt_cmd::encoding::is_supported(1));
/// ```
/// The example shows the use of `is_supported`.
#[must_use]
pub fn is_supported(code_page: u16) -> bool {
    matches!(code_page, 437 | 850 | 852 | CODE_PAGE_UTF8)
        || codepage::to_encoding(code_page).is_some()
}

/// Decodes `bytes` in `code_page`.
///
/// A byte order mark is skipped for 65001 only. Invalid UTF-8 sequences
/// become U+FFFD. An unsupported code page is decoded as windows-1252.
///
/// # Examples
///
/// ```
/// use nurt_cmd::encoding::decode;
///
/// assert_eq!(decode(b"echo ok", 437), "echo ok");
/// assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a'], 65001), "a");
/// assert_eq!(decode(&[0x82], 852), "\u{e9}");
/// ```
/// The example shows the use of `decode`.
#[must_use]
pub fn decode(bytes: &[u8], code_page: u16) -> String {
    match code_page {
        CODE_PAGE_UTF8 => {
            let body = bytes.strip_prefix(&[0xEF_u8, 0xBB, 0xBF]).unwrap_or(bytes);
            String::from_utf8_lossy(body).into_owned()
        }
        437 => oem_cp::decode_string_complete_table(bytes, &DECODING_TABLE_CP437),
        850 => oem_cp::decode_string_complete_table(bytes, &DECODING_TABLE_CP850),
        852 => oem_cp::decode_string_complete_table(bytes, &DECODING_TABLE_CP852),
        other => {
            let encoding = codepage::to_encoding(other).unwrap_or(encoding_rs::WINDOWS_1252);
            encoding.decode_without_bom_handling(bytes).0.into_owned()
        }
    }
}

/// Encodes `text` in `code_page`. A character that the page cannot
/// represent becomes `?`. An unsupported code page is encoded as
/// windows-1252. The UTF-16 pages are not encoded here: output in UTF-16 is
/// produced by the writer of the interpreter.
///
/// # Examples
///
/// ```
/// use nurt_cmd::encoding::encode;
///
/// assert_eq!(encode("ok", 437), b"ok");
/// assert_eq!(encode("\u{e9}", 852), [0x82]);
/// assert_eq!(encode("\u{141}", 437), b"?");
/// ```
/// The example shows the use of `encode`.
#[must_use]
pub fn encode(text: &str, code_page: u16) -> Vec<u8> {
    if code_page == CODE_PAGE_UTF8 {
        return text.as_bytes().to_vec();
    }
    let mut bytes = Vec::with_capacity(text.len());
    for character in text.chars() {
        bytes.extend(encode_character(character, code_page));
    }
    bytes
}

/// Bytes of one character in `code_page`, or `?` when it has no
/// representation.
fn encode_character(character: char, code_page: u16) -> Vec<u8> {
    if character.is_ascii() {
        return vec![u8::try_from(character).unwrap_or(b'?')];
    }
    let single = character.to_string();
    let encoded = match code_page {
        437 => oem_cp::encode_string_checked(&single, &ENCODING_TABLE_CP437),
        850 => oem_cp::encode_string_checked(&single, &ENCODING_TABLE_CP850),
        852 => oem_cp::encode_string_checked(&single, &ENCODING_TABLE_CP852),
        other => encode_with_encoding_rs(&single, other),
    };
    encoded.unwrap_or_else(|| vec![b'?'])
}

/// Encodes `text` with the `encoding_rs` encoding of `code_page`; `None`
/// when the page is unknown or `text` has no representation in it.
fn encode_with_encoding_rs(text: &str, code_page: u16) -> Option<Vec<u8>> {
    let encoding = codepage::to_encoding(code_page).unwrap_or(encoding_rs::WINDOWS_1252);
    let (bytes, _, had_errors) = encoding.encode(text);
    if had_errors {
        None
    } else {
        Some(bytes.into_owned())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
