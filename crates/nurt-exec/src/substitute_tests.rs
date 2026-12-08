// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/substitute_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (substitute_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn text(value: &str) -> BoundExpr {
    BoundExpr::Text {
        v: value.to_owned(),
    }
}

fn output_call() -> BoundExpr {
    BoundExpr::Call {
        function: OUTPUT_OF.to_owned(),
        args: vec![BoundExpr::Sub {
            p: BoundPipeline {
                head: BoundHead::Ref(BoundRef {
                    name: "x".to_owned(),
                    fields: Vec::new(),
                }),
                stages: Vec::new(),
                span: None,
            },
        }],
    }
}

fn scratch(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("nurt-substitute-{}-{name}", std::process::id()))
}

#[test]
fn a_call_of_output_of_is_found_inside_lists_and_operations() {
    assert!(holds_output(&BoundExpr::List {
        items: vec![text("a"), output_call()],
    }));
    assert!(holds_output(&BoundExpr::Bin {
        op: nurt_contracts::ast::BinOp::Eq,
        l: Box::new(text("a")),
        r: Box::new(output_call()),
    }));
    assert!(!holds_output(&BoundExpr::List {
        items: vec![text("a")],
    }));
}

#[test]
fn a_stage_without_a_pipeline_in_parentheses_binds_as_before() {
    assert!(!holds_output(&text("plain")));
    assert!(!holds_output(&BoundExpr::Null));
}

#[test]
fn the_line_breaks_at_the_end_of_an_output_are_removed() {
    let record = Record::new(RecordKind::Exec)
        .with("exit_code", Value::Int(0))
        .with("stdout", Value::Text("abc\r\n\n".to_owned()));
    assert_eq!(output_text(&record).unwrap(), Value::Text("abc".to_owned()));
}

#[test]
fn the_output_of_a_failed_program_is_not_a_value() {
    let record = Record::new(RecordKind::Exec)
        .with("exit_code", Value::Int(2))
        .with(
            "command",
            Value::List(vec![Value::Text("false".to_owned())]),
        )
        .with("stdout", Value::Text("x".to_owned()));
    let error = output_text(&record).unwrap_err();
    assert_eq!(error.code(), ErrorCode::StageFailed);
}

#[test]
fn the_output_is_read_from_the_file_of_the_run() {
    let path = scratch("whole.txt");
    std::fs::write(&path, "line one\nline two\n").unwrap();
    let record = Record::new(RecordKind::Exec)
        .with("exit_code", Value::Int(0))
        .with("stdout", Value::Text("line one\n".to_owned()))
        .with(
            "stdout_file",
            Value::Path(path.to_string_lossy().into_owned()),
        );
    let value = output_text(&record).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(value, Value::Text("line one\nline two".to_owned()));
}

#[test]
fn a_file_that_cannot_be_read_is_an_io_error() {
    let record = Record::new(RecordKind::Exec)
        .with("exit_code", Value::Int(0))
        .with(
            "stdout_file",
            Value::Path(scratch("missing.txt").to_string_lossy().into_owned()),
        );
    assert_eq!(output_text(&record).unwrap_err().code(), ErrorCode::Io);
}

#[test]
fn the_only_field_of_the_only_record_is_the_value() {
    let record = Record::new(RecordKind::Value).with("value", Value::Int(7));
    assert_eq!(single_field(&record), Value::Int(7));
    let many = Record::new(RecordKind::Exec)
        .with("a", Value::Int(1))
        .with("b", Value::Int(2));
    assert_eq!(single_field(&many), Value::Record(many.clone()));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
