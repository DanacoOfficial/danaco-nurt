// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt/src/response_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (response_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

fn response(report: Value) -> Response {
    Response::from_value(json!({"nurt": "1.0", "report": report})).unwrap()
}

#[test]
fn rejects_value_without_report_object() {
    for value in [json!({}), json!({"report": "ok"}), json!([1]), json!(null)] {
        let error = Response::from_value(value).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Protocol);
    }
}

#[test]
fn rejects_text_that_is_not_json() {
    let error = Response::from_json("{\"report\":").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Protocol);
    assert!(error.message().starts_with("response is not valid JSON"));
}

#[test]
fn successful_report_has_no_error() {
    let response = response(json!({"nurt": "1.0", "status": "ok", "kind": "find"}));
    assert!(response.is_ok());
    assert!(response.error().is_none());
    assert_eq!(response.status(), Some("ok"));
    assert!(response.clone().into_result().is_ok());
}

#[test]
fn null_error_counts_as_no_error() {
    let response = response(json!({"status": "ok", "error": null}));
    assert!(response.is_ok());
    assert!(response.error().is_none());
}

#[test]
fn language_error_exposes_its_fields() {
    let response = response(json!({
        "status": "failed",
        "error": {
            "code": "E_SYNTAX",
            "message": "unclosed list",
            "stage": "0",
            "at": {"line": 1, "column": 27, "length": 1},
            "fix": ["a", "b"],
            "help": "lists"
        }
    }));
    assert!(!response.is_ok());
    let error = response.clone().into_result().unwrap_err();
    assert_eq!(error.code(), "E_SYNTAX");
    assert_eq!(error.message(), "unclosed list");
    assert_eq!(error.stage(), Some("0"));
    assert_eq!(
        error.at(),
        Some(&json!({"line": 1, "column": 27, "length": 1}))
    );
    assert_eq!(error.fix(), ["a", "b"]);
    assert_eq!(error.help(), Some("lists"));
    assert_eq!(error.to_string(), "E_SYNTAX: unclosed list");
    assert_eq!(error.raw()["code"], "E_SYNTAX");
}

#[test]
fn stage_is_read_from_the_position_of_the_error() {
    let error = response(json!({
        "status": "failed",
        "error": {
            "code": "E_STALE",
            "message": "changed",
            "at": {"stage": "5"}
        }
    }))
    .error()
    .unwrap();
    assert_eq!(error.stage(), Some("5"));
    let positioned = response(json!({
        "error": {
            "code": "E_SYNTAX",
            "message": "m",
            "at": {"line": 1, "column": 2, "length": 1, "stage": "0"},
            "stage": "9"
        }
    }))
    .error()
    .unwrap();
    assert_eq!(positioned.stage(), Some("0"));
    let without_stage = response(json!({
        "error": {"code": "E_SYNTAX", "message": "m", "at": {"line": 1, "column": 2}}
    }))
    .error()
    .unwrap();
    assert_eq!(without_stage.stage(), None);
}

#[test]
fn error_without_text_fields_reads_as_empty() {
    let error = response(json!({"error": {"code": 5, "message": []}}))
        .error()
        .unwrap();
    assert_eq!(error.code(), "");
    assert_eq!(error.message(), "");
    assert_eq!(error.to_string(), ": ");
    assert!(response(json!({"error": "text"})).is_ok());
    assert!(response(json!({"error": "text"})).error().is_none());
}

#[test]
fn language_error_without_optional_fields_is_empty() {
    let error = response(json!({"error": {"code": "E_ARG", "message": "m"}}))
        .error()
        .unwrap();
    assert!(error.fix().is_empty());
    assert_eq!(error.help(), None);
    assert_eq!(error.stage(), None);
    assert_eq!(error.at(), None);
}

#[test]
fn rendered_text_and_cursor_are_read_from_the_envelope() {
    let response = Response::from_value(json!({
        "nurt": "1.0",
        "report": {"status": "ok", "next_cursor": "c_91fe"},
        "rendered": {"format": "text", "text": "3 files"}
    }))
    .unwrap();
    assert_eq!(response.text(), Some("3 files"));
    assert_eq!(response.next_cursor(), Some("c_91fe"));
    assert!(response.has_more());
    assert_eq!(response.raw()["rendered"]["format"], "text");
    assert_eq!(response.into_raw()["nurt"], "1.0");
}

#[test]
fn response_without_rendered_text_has_no_text() {
    let response = response(json!({"status": "ok"}));
    assert_eq!(response.text(), None);
    assert!(!response.has_more());
}

#[test]
fn event_exposes_type_sequence_and_job() {
    let event = Event::from_value(json!({
        "t": "job.progress", "seq": 4, "id": "j-2", "done": 3, "total": 9
    }));
    assert_eq!(event.kind(), "job.progress");
    assert_eq!(event.seq(), Some(4));
    assert_eq!(event.job_id(), Some("j-2"));
    let other = Event::from_value(json!({"t": "progress", "id": "x"}));
    assert_eq!(other.job_id(), None);
    assert_eq!(event.raw()["total"], 9);
    assert_eq!(event.into_raw()["done"], 3);
}

#[test]
fn event_without_fields_has_empty_type() {
    let event = Event::from_value(json!({}));
    assert_eq!(event.kind(), "");
    assert_eq!(event.seq(), None);
    assert_eq!(event.job_id(), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
