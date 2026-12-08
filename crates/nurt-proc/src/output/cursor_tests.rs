// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/output/cursor_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (cursor_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::Write;

use super::*;

fn lines(path: &Path, from: Position, unit: LineUnit, ended: bool) -> (Vec<String>, Position) {
    let mut reader = LineReader::open(path, from, unit, ended).unwrap();
    let mut out = Vec::new();
    while let Some(line) = reader.next_line(true).unwrap() {
        out.push(String::from_utf8_lossy(&line.bytes).into_owned());
    }
    (out, reader.position())
}

#[test]
fn round_trips_cursor_text() {
    let tag = spool_tag("j7");
    let cursor = Cursor {
        stdout: Position {
            offset: 120,
            line: 4,
        },
        stderr: Position { offset: 9, line: 1 },
    };
    let text = cursor.encode(&tag);
    assert!(text.starts_with("c_"));
    assert_eq!(Cursor::parse(&text, &tag).unwrap(), cursor);
}

#[test]
fn rejects_cursor_of_other_spool_or_malformed() {
    let text = Cursor {
        stdout: Position::default(),
        stderr: Position::default(),
    }
    .encode(&spool_tag("j1"));
    for bad in [
        text.as_str(),
        "c_",
        "x",
        &format!("c_{}.1.2.3", spool_tag("j2")),
        &format!("c_{}.1.2.3.x", spool_tag("j2")),
    ] {
        let error = Cursor::parse(bad, &spool_tag("j2")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{bad}");
    }
}

#[test]
fn holds_back_unterminated_line_until_stream_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out");
    std::fs::write(&path, b"one\ntwo\nthr").unwrap();
    let (running, position) = lines(&path, Position::default(), LineUnit::Byte, false);
    assert_eq!(running, ["one", "two"]);
    assert_eq!(position, Position { offset: 8, line: 2 });
    let (ended, end) = lines(&path, position, LineUnit::Byte, true);
    assert_eq!(ended, ["thr"]);
    assert_eq!(
        end,
        Position {
            offset: 11,
            line: 3
        }
    );
}

#[test]
fn splits_utf16_lines_across_buffer_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out");
    let long = "x".repeat(READ_BUFFER_BYTES / 2 - 1);
    let text = format!("{long}\nshort\n\u{a0a}tail");
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::write(&path, &bytes).unwrap();
    let (out, end) = lines(&path, Position::default(), LineUnit::Utf16Le, true);
    assert_eq!(out.len(), 3);
    assert_eq!(end.offset, bytes.len() as u64);
    let be: Vec<u8> = "a\nb".encode_utf16().flat_map(u16::to_be_bytes).collect();
    std::fs::write(&path, &be).unwrap();
    let (_, end) = lines(&path, Position::default(), LineUnit::Utf16Be, false);
    assert_eq!(end, Position { offset: 4, line: 1 });
}

#[test]
fn shortens_long_lines_and_skips_without_keeping() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out");
    let mut file = File::create(&path).unwrap();
    file.write_all(&vec![b'a'; MAX_LINE_BYTES + 10]).unwrap();
    file.write_all(b"\nb\n").unwrap();
    let mut reader = LineReader::open(&path, Position::default(), LineUnit::Byte, true).unwrap();
    let first = reader.next_line(true).unwrap().unwrap();
    assert!(first.shortened);
    assert_eq!(first.bytes.len(), MAX_LINE_BYTES);
    let second = reader.next_line(false).unwrap().unwrap();
    assert!(second.bytes.is_empty());
    assert!(reader.next_line(true).unwrap().is_none());
    assert_eq!(reader.position().line, 2);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
