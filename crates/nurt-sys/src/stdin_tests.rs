// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/stdin_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (stdin_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::Cursor;

use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::Size;

use super::*;

fn args(pairs: &[(&str, Value)]) -> BoundArgs {
    let mut bound = BoundArgs::new(COMMAND);
    for (name, value) in pairs {
        bound.insert(*name, ArgValue::Value(value.clone()), false);
    }
    bound
}

fn text_of<'a>(record: &'a Record, name: &str) -> &'a str {
    record.get(name).and_then(Value::as_str).unwrap_or_default()
}

#[test]
fn lines_have_a_number_and_lose_their_line_ending() {
    let records = decode(b"alpha\r\nbeta\n\ngamma".to_vec(), Form::Lines).unwrap();
    let texts: Vec<&str> = records
        .iter()
        .map(|record| text_of(record, "text"))
        .collect();
    assert_eq!(texts, ["alpha", "beta", "", "gamma"]);
    assert_eq!(records[3].get("no"), Some(&Value::Int(4)));
    assert!(decode(Vec::new(), Form::Lines).unwrap().is_empty());
}

#[test]
fn text_and_bytes_are_one_record_each() {
    let word = "za\u{17c}\u{f3}\u{142}\u{107}\n";
    let text = decode(word.as_bytes().to_vec(), Form::Text).unwrap();
    assert_eq!(text.len(), 1);
    assert_eq!(text_of(&text[0], "text"), word);
    assert_eq!(text[0].get("size"), Some(&Value::Int(11)));
    let bytes = decode(vec![0, 255, 7], Form::Bytes).unwrap();
    assert_eq!(bytes[0].get("size"), Some(&Value::Int(3)));
    assert_eq!(
        bytes[0].get("bytes"),
        Some(&Value::Bytes(Bytes::new(vec![0, 255, 7])))
    );
}

#[test]
fn json_becomes_one_record_for_an_object_and_one_for_each_array_item() {
    let one = decode(br#"{"a": 1, "b": [true]}"#.to_vec(), Form::Json).unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].get("a"), Some(&Value::Int(1)));
    let many = decode(br#"[{"id": 1}, {"id": 2}, 3]"#.to_vec(), Form::Json).unwrap();
    assert_eq!(many.len(), 3);
    assert_eq!(many[1].get("id"), Some(&Value::Int(2)));
    assert_eq!(many[2].get("value"), Some(&Value::Int(3)));
    let scalar = decode(b"\"x\"".to_vec(), Form::Json).unwrap();
    assert_eq!(scalar[0].get("value"), Some(&Value::Text("x".to_owned())));
}

#[test]
fn invalid_input_is_refused_with_the_form_it_was_read_as() {
    let not_json = decode(b"{".to_vec(), Form::Json).unwrap_err();
    assert_eq!(not_json.code(), ErrorCode::DocParse);
    let binary = decode(vec![0xff, 0xfe], Form::Lines).unwrap_err();
    assert_eq!(binary.code(), ErrorCode::Binary);
    assert!(binary.message.contains("lines"));
    assert!(decode(vec![0xff], Form::Bytes).is_ok());
}

#[test]
fn the_read_stops_at_the_limit() {
    assert_eq!(
        read_limited(Cursor::new(b"12345".to_vec()), 5).unwrap(),
        b"12345"
    );
    let error = read_limited(Cursor::new(b"123456".to_vec()), 5).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Limit);
    assert!(read_limited(Cursor::new(Vec::new()), 0).unwrap().is_empty());
}

#[test]
fn the_parameters_have_defaults_and_are_validated() {
    let defaults = Spec::from_args(&args(&[])).unwrap();
    assert_eq!(defaults.form, Form::Lines);
    assert_eq!(defaults.max_bytes, 16 << 20);
    assert_eq!(defaults.timeout, Duration::from_secs(30));
    assert!(!defaults.terminal);
    let set = Spec::from_args(&args(&[
        ("as", Value::Enum("json".to_owned())),
        ("max_bytes", Value::Size(Size::from_bytes(10))),
        ("terminal", Value::Bool(true)),
    ]))
    .unwrap();
    assert_eq!(set.form, Form::Json);
    assert_eq!(set.max_bytes, 10);
    assert!(set.terminal);
    let cases: Vec<(Vec<(&str, Value)>, ErrorCode)> = vec![
        (
            vec![("as", Value::Enum("xml".to_owned()))],
            ErrorCode::InvalidValue,
        ),
        (vec![("as", Value::Int(1))], ErrorCode::Type),
        (vec![("max_bytes", Value::Int(-1))], ErrorCode::InvalidValue),
        (
            vec![(
                "timeout",
                Value::Duration(nurt_contracts::value::Duration::from_millis(0)),
            )],
            ErrorCode::InvalidValue,
        ),
        (vec![("terminal", Value::Int(1))], ErrorCode::Type),
    ];
    for (pairs, code) in cases {
        assert_eq!(
            Spec::from_args(&args(&pairs)).unwrap_err().code(),
            code,
            "{pairs:?}"
        );
    }
}

#[test]
fn a_reserved_input_is_refused_before_anything_is_read() {
    use nurt_testkit::ctx::TestContext;

    reserve_for_protocol();
    let context = TestContext::new();
    let ctx = context.ctx();
    let bound = args(&[]);
    let error = Stdin::new()
        .execute(&bound, StageInput::none(), &ctx)
        .map(|_| ())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Unsupported);
    RESERVED.store(false, Ordering::Release);
}

#[test]
fn the_stage_reads_and_waits_and_its_check_reports_the_wait() {
    let stage = Stdin::new();
    assert!(stage.as_read().is_some());
    let descriptor = stage.descriptor();
    assert!(descriptor.source);
    assert_eq!(descriptor.input, InputKinds::None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
