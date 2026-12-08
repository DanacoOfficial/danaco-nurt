// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/serve/framing_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (framing_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::Cursor;

use super::*;

fn frames(framing: Framing, input: &[u8], max_bytes: usize) -> Vec<Frame> {
    let mut input = Cursor::new(input.to_vec());
    let mut frames = Vec::new();
    loop {
        let frame = read_frame(&mut input, framing, max_bytes).unwrap();
        let end = frame == Frame::End;
        frames.push(frame);
        if end {
            return frames;
        }
    }
}

fn message(text: &str) -> Frame {
    Frame::Message(text.as_bytes().to_vec())
}

#[test]
fn lines_are_messages_and_blank_lines_are_skipped() {
    let input = b"{\"a\":1}\r\n\n  \n{\"b\":2}\n{\"c\":3}";
    assert_eq!(
        frames(Framing::Ndjson, input, 64),
        vec![
            message("{\"a\":1}"),
            message("{\"b\":2}"),
            message("{\"c\":3}"),
            Frame::End
        ]
    );
}

#[test]
fn long_lines_are_skipped_and_reading_continues() {
    let input = b"0123456789abcdef\n{}\n0123456\r\n";
    assert_eq!(
        frames(Framing::Ndjson, input, 6),
        vec![Frame::TooLarge, message("{}"), Frame::TooLarge, Frame::End]
    );
    assert_eq!(
        frames(Framing::Ndjson, b"123456\r\n", 6),
        vec![message("123456"), Frame::End]
    );
}

#[test]
fn content_length_frames_carry_exact_bodies() {
    let input = b"Content-Length: 7\r\nContent-Type: application/json\r\n\r\n{\"a\":1}\r\ncontent-length:2\r\n\r\n{}";
    assert_eq!(
        frames(Framing::ContentLength, input, 64),
        vec![message("{\"a\":1}"), message("{}"), Frame::End]
    );
}

#[test]
fn broken_headers_are_malformed() {
    let missing = frames(Framing::ContentLength, b"Content-Type: x\r\n\r\n", 64);
    assert!(matches!(&missing[0], Frame::Malformed(reason) if reason.contains("missing")));
    let invalid = frames(Framing::ContentLength, b"Content-Length: ten\r\n\r\n", 64);
    assert!(matches!(&invalid[0], Frame::Malformed(reason) if reason.contains("`ten`")));
    let no_colon = frames(Framing::ContentLength, b"Content-Length 2\r\n\r\n{}", 64);
    assert!(matches!(&no_colon[0], Frame::Malformed(reason) if reason.contains("no `:`")));
}

#[test]
fn unreadable_header_lines_are_malformed() {
    let not_text = frames(Framing::ContentLength, b"\xff: 2\r\n\r\n", 64);
    assert!(matches!(&not_text[0], Frame::Malformed(reason) if reason.contains("UTF-8")));
    let mut long = vec![b'x'; MAX_HEADER_LINE + 10];
    long.extend_from_slice(b"\r\nContent-Length: 2\r\n\r\n{}");
    let long = frames(Framing::ContentLength, &long, 64);
    assert!(matches!(&long[0], Frame::Malformed(reason) if reason.contains("longer")));
}

#[test]
fn oversized_and_truncated_bodies() {
    let input = b"Content-Length: 10\r\n\r\n0123456789Content-Length: 2\r\n\r\n{}";
    assert_eq!(
        frames(Framing::ContentLength, input, 4),
        vec![Frame::TooLarge, message("{}"), Frame::End]
    );
    assert_eq!(
        frames(Framing::ContentLength, b"Content-Length: 10\r\n\r\n01", 64),
        vec![Frame::End]
    );
    assert_eq!(
        frames(Framing::ContentLength, b"Content-Length: 10\r\n\r\n01", 4),
        vec![Frame::End]
    );
    assert_eq!(
        frames(Framing::ContentLength, b"Content-Length: 2\r\n", 4),
        vec![Frame::End]
    );
    assert_eq!(
        frames(Framing::ContentLength, b"Content-Len", 4),
        vec![Frame::End]
    );
}

#[test]
fn the_limit_counts_bytes_not_characters() {
    let text = "{\"a\":\"\u{142}\u{1f600}\"}";
    let bytes = text.len();
    assert!(bytes > text.chars().count());
    let line = format!("{text}\n");
    assert_eq!(
        frames(Framing::Ndjson, line.as_bytes(), bytes),
        vec![message(text), Frame::End]
    );
    assert_eq!(
        frames(Framing::Ndjson, line.as_bytes(), bytes - 1),
        vec![Frame::TooLarge, Frame::End]
    );
    let framed = format!("Content-Length: {bytes}\r\n\r\n{text}");
    assert_eq!(
        frames(Framing::ContentLength, framed.as_bytes(), bytes),
        vec![message(text), Frame::End]
    );
    assert_eq!(
        frames(Framing::ContentLength, framed.as_bytes(), bytes - 1),
        vec![Frame::TooLarge, Frame::End]
    );
}

#[test]
fn a_body_of_zero_bytes_is_an_empty_message() {
    assert_eq!(
        frames(Framing::ContentLength, b"Content-Length: 0\r\n\r\n", 8),
        vec![message(""), Frame::End]
    );
}

#[test]
fn blank_lines_before_the_headers_and_repeated_lengths_are_tolerated() {
    let input = b"\r\n\r\nContent-Length: 5\r\nContent-Length: 2\r\n\r\n{}";
    assert_eq!(
        frames(Framing::ContentLength, input, 8),
        vec![message("{}"), Frame::End]
    );
}

#[test]
fn header_names_are_compared_without_regard_to_case_and_white_space() {
    let input = b"CONTENT-length :  2 \r\n\r\n{}";
    assert_eq!(
        frames(Framing::ContentLength, input, 8),
        vec![message("{}"), Frame::End]
    );
}

#[test]
fn lines_with_bytes_that_are_not_utf8_are_passed_on() {
    assert_eq!(
        frames(Framing::Ndjson, b"\xff\xfe\n", 8),
        vec![Frame::Message(vec![0xff, 0xfe]), Frame::End]
    );
}

#[test]
fn a_line_without_a_line_feed_at_the_end_of_the_input_is_a_message() {
    assert_eq!(
        frames(Framing::Ndjson, b"{}", 8),
        vec![message("{}"), Frame::End]
    );
    assert_eq!(frames(Framing::Ndjson, b"", 8), vec![Frame::End]);
    assert_eq!(frames(Framing::Ndjson, b"\n\r\n  \n", 8), vec![Frame::End]);
}

#[test]
fn a_header_that_ends_the_input_is_the_end_of_the_input() {
    assert_eq!(frames(Framing::ContentLength, b"", 8), vec![Frame::End]);
    assert_eq!(
        frames(Framing::ContentLength, b"\r\n\r\n", 8),
        vec![Frame::End]
    );
}

#[test]
fn the_content_length_header_is_written_with_the_byte_length() {
    let mut output = Vec::new();
    write_frame(&mut output, Framing::ContentLength, "\u{142}".as_bytes()).unwrap();
    assert_eq!(output, b"Content-Length: 2\r\n\r\n\xc5\x82");
    let mut line = Vec::new();
    write_frame(&mut line, Framing::Ndjson, b"{}").unwrap();
    assert_eq!(line, b"{}\n");
}

#[test]
fn written_frames_are_read_back() {
    for framing in Framing::ALL {
        let mut output = Vec::new();
        write_frame(&mut output, *framing, b"{\"x\":1}").unwrap();
        write_frame(&mut output, *framing, b"[]").unwrap();
        assert_eq!(
            frames(*framing, &output, 64),
            vec![message("{\"x\":1}"), message("[]"), Frame::End]
        );
        assert_eq!(Framing::from_name(framing.name()), Some(*framing));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
