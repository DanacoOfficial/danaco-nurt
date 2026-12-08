// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/output/decode_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (decode_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const POLISH: &str = "Za\u{17c}\u{f3}\u{142}\u{107} g\u{119}\u{15b}l\u{105} ja\u{17a}\u{144}";

fn utf16(text: &str, little: bool) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| {
            if little {
                unit.to_le_bytes()
            } else {
                unit.to_be_bytes()
            }
        })
        .collect()
}

#[test]
fn detects_utf8_and_empty_output() {
    assert_eq!(detect(POLISH.as_bytes(), true), TextEncoding::Utf8);
    assert_eq!(detect(b"", true), TextEncoding::Utf8);
    assert_eq!(detect(b"\xef\xbb\xbfa", true), TextEncoding::Utf8);
}

#[test]
fn accepts_sequence_cut_at_end_of_sample() {
    let bytes = "a\u{105}".as_bytes();
    let cut = &bytes[..bytes.len() - 1];
    assert_eq!(detect(cut, false), TextEncoding::Utf8);
    assert_ne!(detect(cut, true), TextEncoding::Utf8);
}

#[test]
fn detects_utf16_by_byte_order_mark_and_zero_bytes() {
    let mut le = vec![0xff, 0xfe];
    le.extend(utf16("x", true));
    assert_eq!(detect(&le, true), TextEncoding::Utf16Le);
    assert_eq!(detect(&[0xfe, 0xff, 0, b'x'], true), TextEncoding::Utf16Be);
    assert_eq!(
        detect(&utf16("plain text\n", true), true),
        TextEncoding::Utf16Le
    );
    assert_eq!(
        detect(&utf16("plain text\n", false), true),
        TextEncoding::Utf16Be
    );
    assert_eq!(TextEncoding::Utf16Le.decode(&utf16(POLISH, true)), POLISH);
    assert_eq!(TextEncoding::Utf16Be.decode(&utf16(POLISH, false)), POLISH);
}

#[test]
fn a_byte_order_mark_does_not_make_binary_data_utf16() {
    let lone_surrogate = [0xff, 0xfe, 0x00, 0xd8, 0x41, 0x00];
    assert_eq!(detect(&lone_surrogate, true), TextEncoding::Binary);
    assert_ne!(
        detect(&[0xff, 0xfe, b'a', b'b', b'c'], true),
        TextEncoding::Utf16Le
    );
    let mut cut = vec![0xff, 0xfe];
    cut.extend(utf16("a😀", true));
    cut.truncate(cut.len() - 2);
    assert_eq!(detect(&cut, false), TextEncoding::Utf16Le);
}

#[test]
fn detects_binary_by_zero_and_control_bytes() {
    assert_eq!(detect(b"ab\0cd\0\0\0x", true), TextEncoding::Binary);
    let controls: Vec<u8> = (1u8..=6).cycle().take(64).collect();
    assert_eq!(detect(&controls, true), TextEncoding::Binary);
    assert_eq!(
        detect(b"\x1b[31mred\x1b[0m\tx\r\n", true),
        TextEncoding::Utf8
    );
}

#[test]
fn decodes_cp852_and_cp1250() {
    let cp852 = [
        0x5a, 0x61, 0xbe, 0xa2, 0x88, 0x86, 0x20, 0x67, 0xa9, 0x98, 0x6c, 0xa5, 0x20, 0x6a, 0x61,
        0xab, 0xe4,
    ];
    assert_eq!(TextEncoding::Cp852.decode(&cp852), POLISH);
    let (cp1250, _, _) = encoding_rs::WINDOWS_1250.encode(POLISH);
    let requested = requested(Some("cp1250")).unwrap().unwrap();
    assert_eq!(requested.name(), "windows-1250");
    assert_eq!(requested.decode(&cp1250), POLISH);
}

#[test]
fn guesses_legacy_encoding_for_invalid_utf8() {
    let text = "Za\u{17c}\u{f3}\u{142}\u{107} g\u{119}\u{15b}l\u{105} ja\u{17a}\u{144} \
                    \u{15b}wi\u{119}ty \u{142}\u{105}ka \u{17c}\u{f3}\u{142}w";
    let (bytes, _, _) = encoding_rs::WINDOWS_1250.encode(text);
    let guessed = guess(&bytes, true);
    assert!(matches!(guessed, TextEncoding::Legacy(_)), "{guessed:?}");
    assert_eq!(guessed.decode(&bytes), text);
    // On Windows a console program writes in the code page of the
    // console, which takes precedence over the guess.
    let expected = console_encoding().unwrap_or(guessed);
    assert_eq!(detect(&bytes, true), expected);
}

#[test]
fn reads_requested_labels() {
    assert_eq!(requested(None).unwrap(), None);
    assert_eq!(requested(Some("auto")).unwrap(), None);
    assert_eq!(requested(Some("AUTO")).unwrap(), None);
    assert_eq!(requested(Some("UTF-8")).unwrap(), Some(TextEncoding::Utf8));
    assert_eq!(
        requested(Some("utf-16be")).unwrap(),
        Some(TextEncoding::Utf16Be)
    );
    assert_eq!(
        requested(Some("ibm852")).unwrap(),
        Some(TextEncoding::Cp852)
    );
    let error = requested(Some("klingon")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert!(requested(Some("iso-2022-kr")).is_err());
}

#[test]
fn maps_windows_code_pages() {
    let name = |page| code_page_encoding(page).map(TextEncoding::name);
    assert_eq!(name(852).as_deref(), Some("ibm852"));
    assert_eq!(name(1250).as_deref(), Some("windows-1250"));
    assert_eq!(name(866).as_deref(), Some("ibm866"));
    assert_eq!(name(28592).as_deref(), Some("iso-8859-2"));
    assert_eq!(name(932).as_deref(), Some("shift_jis"));
    assert_eq!(name(437), None);
    assert_eq!(name(65001), None);
}

#[test]
fn reports_line_units_and_names() {
    assert_eq!(TextEncoding::Utf16Le.unit(), LineUnit::Utf16Le);
    assert_eq!(TextEncoding::Utf16Be.unit(), LineUnit::Utf16Be);
    assert_eq!(TextEncoding::Cp852.unit(), LineUnit::Byte);
    assert_eq!(TextEncoding::Binary.name(), "binary");
    assert_eq!(TextEncoding::Utf8.decode(b"a\xffb"), "a\u{fffd}b");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
