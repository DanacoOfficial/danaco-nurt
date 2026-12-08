// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/common/text_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (text_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;

use nurt_contracts::config::Config;
use nurt_contracts::journal::JournalStore;
use nurt_contracts::stage::Limits;
use nurt_testkit::ctx::TestContext;
use nurt_testkit::fixtures::begin_request;
use nurt_testkit::journal::JournalCall;
use nurt_text::codec::Codec;

use super::*;
use crate::common::fixture::{abs, with_file};

/// Windows-1250 text with Polish letters and CRLF line endings.
const CP1250_CRLF: &[u8] = b"Zielona \xb3\xb9ka i \xbf\xf3\xb3ty \x9cwierszcz\r\nkoniec\r\n";

fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn rewrite(test: &TestContext, file: &TextFile, new_text: &str) -> Result<Applied> {
    let mut tx = test.journal().begin(begin_request("replace"));
    let declared = tx.preserve(&[file.target()])?;
    let applied = write_text_preserving(tx.as_mut(), declared[0].index, new_text, file)?;
    tx.commit()?;
    Ok(applied)
}

#[test]
fn detected_text_keeps_encoding_and_line_endings() {
    let (test, path) = with_file("/data/legacy.txt", CP1250_CRLF);
    let file = read_text(&test.ctx(), &path, EncodingParam::Auto).unwrap();
    assert_eq!(file.encoding, Codec::Windows1250.text_encoding(false));
    assert_eq!(file.line_ending, LineEnding::CrLf);
    assert!(file.text.starts_with("Zielona \u{142}\u{105}ka"));
    assert_eq!(file.size, 40);

    let new_text = file.text.replace("koniec", "\u{17c}\u{f3}\u{142}w");
    rewrite(&test, &file, &new_text.replace("\r\n", "\n")).unwrap();
    let written = test.fs().read_file(&path).unwrap();
    assert_eq!(
        written,
        b"Zielona \xb3\xb9ka i \xbf\xf3\xb3ty \x9cwierszcz\r\n\xbf\xf3\xb3w\r\n"
    );
}

#[test]
fn byte_order_mark_and_crlf_are_restored() {
    let (test, path) = with_file("/data/bom.txt", b"\xef\xbb\xbfone\r\ntwo\r\n");
    let file = read_text(&test.ctx(), &path, EncodingParam::Auto).unwrap();
    assert_eq!(file.encoding, Codec::Utf8.text_encoding(true));
    assert_eq!(file.text, "one\r\ntwo\r\n");
    let bytes = encode_preserving("one\nTWO\nthree\n", &file).unwrap();
    assert_eq!(bytes, b"\xef\xbb\xbfone\r\nTWO\r\nthree\r\n");

    let change = text_change(&file, &bytes);
    assert_eq!(change.action, ChangeAction::Modify);
    assert_eq!(change.path.as_str(), path.to_language_string());
    assert_eq!(change.size_before, Some(Size::from_bytes(13)));
    assert_eq!(
        change.size_after,
        Some(Size::from_bytes(bytes.len() as u64))
    );
    assert_eq!(change.encoding_after.as_deref(), Some("utf-8"));
    assert_eq!(change.line_ending_before, Some(record::LineEnding::Crlf));
    assert_eq!(change.line_ending_after, Some(record::LineEnding::Crlf));
    assert_eq!(change.bom_after, Some(true));
}

#[test]
fn utf16_files_are_decoded_and_encoded() {
    let mut content = vec![0xff, 0xfe];
    content.extend(utf16le("a\r\nb"));
    let (test, path) = with_file("/data/wide.txt", &content);
    let file = read_text(&test.ctx(), &path, EncodingParam::Auto).unwrap();
    assert_eq!(file.encoding, Codec::Utf16Le.text_encoding(true));
    assert_eq!(file.line_ending, LineEnding::CrLf);
    assert_eq!(file.text, "a\r\nb");
    let mut expected = vec![0xff, 0xfe];
    expected.extend(utf16le("a\r\nc"));
    assert_eq!(encode_preserving("a\nc", &file).unwrap(), expected);
}

#[test]
fn named_encoding_is_used_without_detection() {
    let (test, path) = with_file("/data/named.txt", b"\xef\xbb\xbfa\n");
    let as_utf8 = read_text(&test.ctx(), &path, EncodingParam::Codec(Codec::Utf8)).unwrap();
    assert_eq!(as_utf8.encoding, Codec::Utf8.text_encoding(true));
    assert_eq!(as_utf8.text, "a\n");
    let as_latin = read_text(&test.ctx(), &path, EncodingParam::Codec(Codec::Windows1252)).unwrap();
    assert_eq!(as_latin.encoding, Codec::Windows1252.text_encoding(false));
    assert_eq!(as_latin.text.chars().count(), 5);
}

#[test]
fn invalid_content_in_a_named_encoding_fails() {
    let (test, path) = with_file("/data/bad.txt", b"ok \xff\n");
    let error = read_text(&test.ctx(), &path, EncodingParam::Codec(Codec::Utf8)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Encoding);
    assert_eq!(
        error
            .location
            .as_ref()
            .map(|location| location.path.clone()),
        Some(path.to_language_string())
    );
}

#[test]
fn binary_files_are_rejected() {
    let (test, path) = with_file("/data/image.bin", b"\x7fELF\x00\x01\x02\x00");
    let error = read_text(&test.ctx(), &path, EncodingParam::Auto).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Binary);
}

#[test]
fn files_above_the_text_limit_are_rejected() {
    let (test, path) = with_file("/data/large.txt", b"0123456789");
    let limits = Limits {
        max_file_bytes_text: 4,
        ..Limits::default()
    };
    let ctx = test.builder().limits(limits).build();
    let error = read_text(&ctx, &path, EncodingParam::Auto).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Limit);
    assert_eq!(error.actual, Some(serde_json::json!(10)));
}

#[test]
fn missing_files_fail_with_not_found() {
    let test = TestContext::new();
    let error = read_text(&test.ctx(), &abs("/data/none.txt"), EncodingParam::Auto).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
}

#[test]
fn configured_legacy_encodings_drive_detection() {
    let text =
        "\u{179}r\u{f3}d\u{142}o: \u{17c}\u{f3}\u{142}w, g\u{119}\u{15b} i \u{142}\u{105}ka.\n";
    let bytes = encode(text, &Codec::Ibm852.text_encoding(false)).unwrap();
    let (test, path) = with_file("/data/dos.txt", &bytes);
    let mut config = Config::default();
    config.text.legacy_encodings = vec!["ibm852".to_owned()];
    let ctx = test.builder().config(Arc::new(config)).build();
    let file = read_text(&ctx, &path, EncodingParam::Auto).unwrap();
    assert_eq!(file.encoding.label, "ibm852");
    assert_eq!(file.text, text);
}

#[test]
fn unrepresentable_text_is_not_written() {
    let (test, path) = with_file("/data/legacy.txt", CP1250_CRLF);
    let file = read_text(&test.ctx(), &path, EncodingParam::Auto).unwrap();
    let error = rewrite(&test, &file, "\u{4e2d}\n").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Encoding);
    assert_eq!(error.fix.len(), 1);
    assert_eq!(test.fs().read_file(&path).unwrap(), CP1250_CRLF);
    let applied = test
        .journal()
        .calls()
        .into_iter()
        .filter(|call| matches!(call, JournalCall::Apply { .. }))
        .count();
    assert_eq!(applied, 0);
}

#[test]
fn changed_files_are_not_overwritten() {
    let (test, path) = with_file("/data/a.txt", b"first\n");
    let file = read_text(&test.ctx(), &path, EncodingParam::Auto).unwrap();
    test.fs().write_file(&path, b"changed meanwhile\n").unwrap();
    let error = rewrite(&test, &file, "second\n").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"changed meanwhile\n");
}

#[test]
fn targets_expect_the_tag_read() {
    let (test, path) = with_file("/data/a.txt", b"x");
    let file = read_text(&test.ctx(), &path, EncodingParam::Auto).unwrap();
    let target = file.target();
    assert_eq!(target.path, TargetPath::Fs(path));
    assert_eq!(target.action, TargetAction::Modify);
    assert_eq!(target.expect, Expect::Etag(file.etag()));
    assert_eq!(target.size_hint, Some(1));
}

#[test]
fn line_endings_map_to_record_values() {
    assert_eq!(record_line_ending(LineEnding::Lf), record::LineEnding::Lf);
    assert_eq!(record_line_ending(LineEnding::Cr), record::LineEnding::Cr);
    assert_eq!(
        record_line_ending(LineEnding::Mixed),
        record::LineEnding::Mixed
    );
    assert_eq!(
        record_line_ending(LineEnding::None),
        record::LineEnding::None
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
