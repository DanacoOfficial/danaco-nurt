// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-service/src/ipc/protocol_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (protocol_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_contracts::error::ErrorCode;

#[test]
fn requests_with_defects_are_rejected_with_bad_request() {
    for line in [
        &b"not json"[..],
        br#"[1,2]"#,
        br#"{"id":1,"op":"ping"}"#,
        br#"{"v":1,"id":1}"#,
        br#"{"v":1,"id":[1],"op":"ping"}"#,
        br#"{"v":1,"id":1,"op":"ping","body":3}"#,
    ] {
        let error = parse_request(line).unwrap_err();
        assert_eq!(error.error["code"], ERR_BAD_REQUEST, "{line:?}");
    }
    let request = parse_request(br#"{"v":1,"id":"a","op":"x","body":null}"#).unwrap();
    assert_eq!(request.body, json!({}));
}

#[test]
fn messages_roundtrip_between_encoder_and_parser() {
    let id = json!(9);
    let line = success_line(&id, &json!({"pid": 5}));
    assert_eq!(
        parse_message(&line[..line.len() - 1]),
        Some(Message::Response {
            id: id.clone(),
            outcome: Ok(json!({"pid": 5}))
        })
    );
    let error = language_error(&Error::new(ErrorCode::NotFound, "no schedule `s1`"));
    let line = failure_line(&id, &error);
    let Some(Message::Response {
        outcome: Err(error),
        ..
    }) = parse_message(&line)
    else {
        panic!("failure line must parse");
    };
    assert_eq!(error["code"], "E_NOT_FOUND");
    let line = event_line("schedule.finished", &json!({"x": 1}));
    assert!(
        matches!(parse_message(&line), Some(Message::Event { event, .. }) if event == "schedule.finished")
    );
    assert_eq!(parse_message(br#"{"v":7,"event":"x"}"#), None);
    assert_eq!(parse_message(br#"{"v":1,"id":1}"#), None);
    let request = request_line(&json!("r"), "status", &json!({}));
    assert_eq!(
        parse_request(&request[..request.len() - 1]).unwrap().op,
        "status"
    );
}

#[test]
fn read_line_does_not_count_the_carriage_return_of_the_terminator() {
    let mut input: &[u8] = b"abc\r\ndef\nabcd\r\nabcd\nabc\r";
    assert_eq!(
        read_line(&mut input, 3).unwrap(),
        LineRead::Line(b"abc".to_vec())
    );
    assert_eq!(
        read_line(&mut input, 3).unwrap(),
        LineRead::Line(b"def".to_vec())
    );
    assert_eq!(read_line(&mut input, 3).unwrap(), LineRead::TooLong);
    let mut input: &[u8] = b"abcd\nabc\r";
    assert_eq!(read_line(&mut input, 3).unwrap(), LineRead::TooLong);
    let mut input: &[u8] = b"abc\r";
    assert_eq!(read_line(&mut input, 3).unwrap(), LineRead::Eof);
}

#[test]
fn read_line_reports_eof_and_split_lines() {
    let mut reader = io::BufReader::with_capacity(4, &b"abcdefgh\npartial"[..]);
    assert_eq!(
        read_line(&mut reader, 64).unwrap(),
        LineRead::Line(b"abcdefgh".to_vec())
    );
    assert_eq!(read_line(&mut reader, 64).unwrap(), LineRead::Eof);
    let mut reader = io::BufReader::with_capacity(4, &b"abcdefgh\n"[..]);
    assert_eq!(read_line(&mut reader, 6).unwrap(), LineRead::TooLong);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
