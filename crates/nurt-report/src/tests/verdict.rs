// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/src/tests/verdict.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (verdict).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::value::RecordKind;

use super::*;

fn entry(file: &str, line: i64, message: &str) -> Value {
    let mut fields = Fields::new();
    fields.insert("file".to_owned(), Value::Text(file.to_owned()));
    fields.insert("line".to_owned(), Value::Int(line));
    fields.insert("col".to_owned(), Value::Int(5));
    fields.insert("code".to_owned(), Value::Text("E0308".to_owned()));
    fields.insert("message".to_owned(), Value::Text(message.to_owned()));
    Value::Map(fields)
}

fn record(errors: i64, warnings: i64, first: Vec<Value>) -> Record {
    let mut fields = Fields::new();
    fields.insert("tool".to_owned(), Value::Text("cargo".to_owned()));
    fields.insert("errors".to_owned(), Value::Int(errors));
    fields.insert("warnings".to_owned(), Value::Int(warnings));
    fields.insert("first".to_owned(), Value::List(first));
    Record::new(RecordKind::Exec).with(DIAGNOSTICS_FIELD, Value::Map(fields))
}

#[test]
fn reads_the_field_of_a_record_and_writes_its_lines() {
    let record = record(3, 1, vec![entry("src/a.rs", 12, "mismatched types"); 2]);
    let found = Diagnostics::of(&record).unwrap();
    assert_eq!(found.counters(), "cargo: 3 errors, 1 warning");
    assert_eq!(
        lines(&found, "  ", MAX_ENTRIES),
        [
            "cargo: 3 errors, 1 warning",
            "  src/a.rs:12:5  E0308  mismatched types",
            "  src/a.rs:12:5  E0308  mismatched types",
            "  \u{2026} 1 more error",
        ]
    );
}

#[test]
fn a_limit_counts_the_entries_left_out_among_the_remaining_errors() {
    let record = record(3, 0, vec![entry("a.rs", 1, "x"), entry("b.rs", 2, "y")]);
    let found = Diagnostics::of(&record).unwrap();
    assert_eq!(
        lines(&found, "", 1),
        [
            "cargo: 3 errors, 0 warnings",
            "a.rs:1:5  E0308  x",
            "\u{2026} 2 more errors"
        ]
    );
}

#[test]
fn a_record_without_the_field_has_no_verdict() {
    assert!(Diagnostics::of(&Record::new(RecordKind::Job)).is_none());
    assert!(digest_of(&Record::new(RecordKind::Job)).is_none());
    let broken = Record::new(RecordKind::Job).with(DIAGNOSTICS_FIELD, Value::Int(1));
    assert!(Diagnostics::of(&broken).is_none());
    let empty = Record::new(RecordKind::Job).with(DIGEST_FIELD, Value::Text(String::new()));
    assert!(digest_of(&empty).is_none());
}

#[test]
fn an_entry_without_a_place_or_a_code_is_its_message() {
    let found = Diagnostics {
        tool: "pytest".to_owned(),
        errors: 1,
        failed: None,
        passed: None,
        skipped: None,
        warnings: 0,
        distinct: None,
        first: vec![Entry {
            place: String::new(),
            code: None,
            message: "test_a failed".to_owned(),
            count: Some(2),
        }],
    };
    assert_eq!(found.first[0].line(), "test_a failed (\u{d7}2)");
    assert_eq!(found.more_line(1), None);
}

#[test]
fn pytest_counts_the_failed_tests_apart_from_the_errors() {
    let mut found = Diagnostics {
        tool: "pytest".to_owned(),
        errors: 3,
        failed: Some(2),
        passed: None,
        skipped: None,
        warnings: 0,
        distinct: None,
        first: Vec::new(),
    };
    assert_eq!(found.counters(), "pytest: 2 failed, 1 error, 0 warnings");
    found.errors = 2;
    assert_eq!(found.counters(), "pytest: 2 failed, 0 warnings");
    assert_eq!(
        found.more_line(0).as_deref(),
        Some("\u{2026} 2 more failed")
    );
    found.failed = None;
    assert_eq!(found.counters(), "pytest: 2 errors, 0 warnings");
    let json = serde_json::json!({"tool": "pytest", "errors": 2, "failed": 1, "warnings": 1});
    assert_eq!(
        Diagnostics::of_json(&json).unwrap().counters(),
        "pytest: 1 failed, 1 error, 1 warning"
    );
}

#[test]
fn the_counters_of_a_test_run_tell_the_tests_that_passed_and_were_skipped() {
    let json = serde_json::json!({
        "tool": "cargo", "errors": 2, "failed": 2, "passed": 116, "skipped": 3, "warnings": 0,
    });
    let found = Diagnostics::of_json(&json).unwrap();
    assert_eq!(
        found.counters(),
        "cargo: 2 failed, 116 passed, 3 skipped, 0 warnings"
    );
    let clean = serde_json::json!({"tool": "pytest", "errors": 0, "passed": 5, "skipped": 0, "warnings": 1});
    assert_eq!(
        Diagnostics::of_json(&clean).unwrap().counters(),
        "pytest: 0 errors, 5 passed, 1 warning"
    );
}

#[test]
fn reads_the_json_of_an_error_detail() {
    let json = serde_json::json!({
        "tool": "cargo", "errors": 2, "warnings": 0,
        "first": [{"file": "a.rs", "line": 1, "message": "boom"}],
    });
    let found = Diagnostics::of_json(&json).unwrap();
    assert_eq!(found.first[0].line(), "a.rs:1  boom");
    assert_eq!(found.more_line(1).as_deref(), Some("\u{2026} 1 more error"));
}

#[test]
fn finds_the_counters_of_a_tool_in_a_digest() {
    let digest = "exit 0 in 3.2 s; 120 lines, 3000 bytes of output; cargo: 0 errors, 3 warnings";
    assert_eq!(digest_counters(digest), Some("cargo: 0 errors, 3 warnings"));
    assert_eq!(
        digest_counters("exit 0 in 4 ms; 1 lines, 3 bytes of output"),
        None
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
