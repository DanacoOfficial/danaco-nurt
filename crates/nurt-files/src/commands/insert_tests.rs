// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/commands/insert_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (insert_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::journal::JournalStore;
use nurt_contracts::record::Change;
use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::{self, Record};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::fixtures::begin_request;

use super::*;
use crate::commands::edit::fixture::{abs, with_file};
use crate::common::etag::etag_text;

fn args(text: &str, extra: &[(&str, Value)]) -> BoundArgs {
    let mut args =
        BoundArgs::new(COMMAND).with(TEXT, ArgValue::Value(Value::Text(text.to_owned())), false);
    for (name, value) in extra {
        args.insert(*name, ArgValue::Value(value.clone()), false);
    }
    args
}

fn file_arg(path: &AbsPath) -> (&'static str, Value) {
    (IN, Value::Path(path.to_language_string()))
}

fn position(name: &str) -> (&'static str, Value) {
    (super::super::edit::POSITION, Value::Enum(name.to_owned()))
}

fn run(test: &TestContext, args: &BoundArgs, input: StageInput<'_>) -> Result<Vec<Change>> {
    let ctx = test.ctx();
    let plan = Insert.plan(args, input, &ctx)?;
    let mut tx = test.journal().begin(begin_request(COMMAND));
    let outcome = Insert.apply(args, plan, tx.as_mut(), &ctx)?;
    tx.commit()?;
    Ok(outcome.changes)
}

#[test]
fn source_form_inserts_before_and_after_a_line() {
    let (test, path) = with_file("/data/a.txt", b"one\ntwo\n");
    run(
        &test,
        &args(
            "zero",
            &[file_arg(&path), (LINE, Value::Int(1)), position("before")],
        ),
        StageInput::none(),
    )
    .unwrap();
    run(
        &test,
        &args("three", &[file_arg(&path), (LINE, Value::Int(3))]),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        b"zero\none\ntwo\nthree\n"
    );
}

#[test]
fn source_form_without_a_line_uses_the_start_or_end() {
    let (test, path) = with_file("/data/a.txt", b"body");
    run(
        &test,
        &args("head", &[file_arg(&path), position("before")]),
        StageInput::none(),
    )
    .unwrap();
    run(&test, &args("tail", &[file_arg(&path)]), StageInput::none()).unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"head\nbody\ntail");
    run(
        &test,
        &args(
            "end",
            &[
                file_arg(&path),
                position("end"),
                (ENSURE_NEWLINE, Value::Bool(true)),
            ],
        ),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        b"head\nbody\ntail\nend\n"
    );
}

#[test]
fn source_form_accepts_a_list_of_paths() {
    let (test, first) = with_file("/data/a.txt", b"one\n");
    let second = abs("/data/b.txt");
    test.fs().write_file(&second, b"two\n").unwrap();
    let list = Value::List(vec![
        Value::Path(first.to_language_string()),
        Value::Path(second.to_language_string()),
        Value::Path(first.to_language_string()),
    ]);
    run(
        &test,
        &args(
            "x",
            &[(IN, list), (LINE, Value::Int(1)), position("before")],
        ),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(test.fs().read_file(&first).unwrap(), b"x\none\n");
    assert_eq!(test.fs().read_file(&second).unwrap(), b"x\ntwo\n");
}

#[test]
fn a_list_of_paths_changes_nothing_when_one_line_is_outside() {
    let (test, first) = with_file("/data/a.txt", b"one\ntwo\n");
    let second = abs("/data/b.txt");
    test.fs().write_file(&second, b"one\n").unwrap();
    let list = Value::List(vec![
        Value::Path(first.to_language_string()),
        Value::Path(second.to_language_string()),
    ]);
    let error = run(
        &test,
        &args("x", &[(IN, list), (LINE, Value::Int(2))]),
        StageInput::none(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::OutOfRange);
    assert_eq!(test.fs().read_file(&first).unwrap(), b"one\ntwo\n");
    assert_eq!(test.fs().read_file(&second).unwrap(), b"one\n");
}

#[test]
fn an_empty_list_of_paths_is_a_missing_parameter() {
    let test = TestContext::new();
    let ctx = test.ctx();
    let error = Insert
        .plan(
            &args("x", &[(IN, Value::List(Vec::new()))]),
            StageInput::none(),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::MissingParam);
}

#[test]
fn crlf_files_receive_crlf_lines() {
    let (test, path) = with_file("/data/a.txt", b"a\r\nb\r\n");
    let changes = run(
        &test,
        &args("x\ny", &[file_arg(&path), (LINE, Value::Int(1))]),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"a\r\nx\r\ny\r\nb\r\n");
    assert_eq!(changes[0].added, Some(2));
    assert_eq!(changes[0].replacements, None);
}

#[test]
fn a_line_outside_the_file_changes_nothing() {
    let (test, path) = with_file("/data/a.txt", b"one\n");
    let error = run(
        &test,
        &args("x", &[file_arg(&path), (LINE, Value::Int(5))]),
        StageInput::none(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::OutOfRange);
    assert_eq!(error.actual, Some(serde_json::json!(5)));
    assert_eq!(test.fs().read_file(&path).unwrap(), b"one\n");
}

fn line(path: &AbsPath, no: u64, etag: &str) -> Record {
    Record::from(record::Line {
        path: value::Path::new(path.to_language_string()),
        no,
        etag: etag.to_owned(),
        ..record::Line::default()
    })
}

#[test]
fn line_records_insert_at_every_line_of_the_text_read() {
    let (test, path) = with_file("/data/a.txt", b"a\nb\nc\n");
    let records = vec![line(&path, 1, ""), line(&path, 3, ""), line(&path, 3, "")];
    run(
        &test,
        &args("--", &[]),
        StageInput::records(RecordStream::from_records(records)),
    )
    .unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"a\n--\nb\nc\n--\n");
}

#[test]
fn match_and_entry_records_are_accepted() {
    let (test, path) = with_file("/data/a.txt", b"x\ny\n");
    let found = Record::from(record::Match {
        path: value::Path::new(path.to_language_string()),
        no: 2,
        column: 1,
        text: "y".to_owned(),
        ..record::Match::default()
    });
    run(
        &test,
        &args("before y", &[position("before")]),
        StageInput::records(RecordStream::once(found)),
    )
    .unwrap();
    let entry = Record::new(RecordKind::Entry).with("path", Value::Path(path.to_language_string()));
    run(
        &test,
        &args("first", &[position("before")]),
        StageInput::records(RecordStream::once(entry)),
    )
    .unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        b"first\nx\nbefore y\ny\n"
    );
}

#[test]
fn start_and_end_with_line_records_apply_once_per_file() {
    let (test, path) = with_file("/data/a.txt", b"a\nb\n");
    let records = vec![line(&path, 1, ""), line(&path, 2, "")];
    run(
        &test,
        &args("end", &[position("end")]),
        StageInput::records(RecordStream::from_records(records)),
    )
    .unwrap();
    assert_eq!(test.fs().read_file(&path).unwrap(), b"a\nb\nend\n");
}

#[test]
fn stale_records_are_rejected() {
    let (test, path) = with_file("/data/a.txt", b"a\n");
    let ctx = test.ctx();
    let file = read_checked(&ctx, &path, None).unwrap();
    let mut tag = file.etag();
    tag.size += 1;
    let error = Insert
        .plan(
            &args("x", &[]),
            StageInput::records(RecordStream::once(line(&path, 1, &etag_text(&tag)))),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
}

#[test]
fn empty_input_and_other_records() {
    let test = TestContext::new();
    let ctx = test.ctx();
    let plan = Insert
        .plan(
            &args("x", &[]),
            StageInput::records(RecordStream::empty()),
            &ctx,
        )
        .unwrap();
    assert!(plan.changes.is_empty());
    assert_eq!(plan.notable[0].code, Notable::NothingMatched);
    let row =
        Record::new(RecordKind::Row).with("path", Value::Path(abs("/a").to_language_string()));
    let error = Insert
        .plan(
            &args("x", &[]),
            StageInput::records(RecordStream::once(row)),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    let missing = Insert
        .plan(&args("x", &[]), StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(missing.code(), ErrorCode::MissingParam);
    let wrong = BoundArgs::new(COMMAND).with(TEXT, ArgValue::Value(Value::Int(1)), false);
    assert_eq!(text_param(&wrong).unwrap_err().code(), ErrorCode::Type);
}

#[test]
fn insertion_keeps_the_byte_order_mark_and_multibyte_text() {
    let (test, path) = with_file(
        "/data/a.txt",
        "\u{feff}za\u{17c}\u{f3}\u{142}\u{107}\r\nx\r\n".as_bytes(),
    );
    run(
        &test,
        &args("gl\u{105}", &[file_arg(&path), (LINE, Value::Int(1))]),
        StageInput::none(),
    )
    .unwrap();
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        "\u{feff}za\u{17c}\u{f3}\u{142}\u{107}\r\ngl\u{105}\r\nx\r\n".as_bytes()
    );
}

#[test]
fn a_line_below_the_first_fails_with_out_of_range() {
    let (test, path) = with_file("/data/a.txt", b"one\n");
    let error = run(
        &test,
        &args(
            "x",
            &[file_arg(&path), (LINE, Value::Int(0)), position("before")],
        ),
        StageInput::none(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::OutOfRange);
    assert_eq!(test.fs().read_file(&path).unwrap(), b"one\n");
}

#[test]
fn binary_files_are_not_changed() {
    let (test, path) = with_file("/data/a.bin", b"\x7fELF\x00\x01\x02\x00");
    let error = run(
        &test,
        &args("x", &[file_arg(&path), position("end")]),
        StageInput::none(),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Binary);
    assert_eq!(
        test.fs().read_file(&path).unwrap(),
        b"\x7fELF\x00\x01\x02\x00"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
