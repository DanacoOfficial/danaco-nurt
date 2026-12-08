// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-doc/src/sql/error_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (error_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_contracts::value::Fields;
use std::time::Duration;

fn request(params: SqlParams) -> SqlRequest {
    SqlRequest {
        path: "/home/user/app.db".into(),
        display: "/home/user/app.db".to_owned(),
        query: "insert into t values (?)\n".to_owned(),
        params,
        write: false,
        base: None,
        busy_timeout: Duration::from_secs(1),
    }
}

#[test]
fn fix_repeats_the_call_with_write() {
    let fix = write_fix(&request(SqlParams::List(vec![
        Value::Int(1),
        Value::Text("a\"b\u{1}".to_owned()),
        Value::Null,
        Value::Bool(true),
        Value::Number(1.5),
    ])));
    assert_eq!(
        fix.as_deref(),
        Some(
            "sql \"/home/user/app.db\" \"insert into t values (?)\\n\" \
                 params: [1, \"a\\\"b\\u{1}\", null, true, 1.5] write: true"
        )
    );
}

#[test]
fn fix_writes_a_map_of_parameters() {
    let mut fields = Fields::new();
    fields.insert("id".to_owned(), Value::Int(7));
    fields.insert("a\"b".to_owned(), Value::Text("x".to_owned()));
    let fix = write_fix(&request(SqlParams::Map(fields)));
    assert_eq!(
        fix.as_deref(),
        Some(
            "sql \"/home/user/app.db\" \"insert into t values (?)\\n\" \
                 params: {\"id\": 7, \"a\\\"b\": \"x\"} write: true"
        )
    );
}

#[test]
fn describes_parameter_and_authorizer_failures() {
    let cases = [
        (positional_with_map(2, "?"), "parameter_name"),
        (missing_name(1, ":a"), "parameter_name"),
        (unused_names(&["b", "c"]), "parameter_name"),
        (denied(&Denial::Extension, 1), "extension"),
        (denied(&Denial::Attach("ATTACH"), 1), "attach"),
        (denied(&Denial::Pragma("p".to_owned()), 1), "pragma"),
        (missing_params(1, 0), "parameter_count"),
        (extra_params(1, 2), "parameter_count"),
    ];
    for (error, problem) in cases {
        assert_eq!(error.problem.as_deref(), Some(problem));
    }
}

#[test]
fn fix_is_absent_for_values_without_literal() {
    let error = read_only(
        &request(SqlParams::List(vec![Value::List(Vec::new())])),
        Site::Statement(1),
    );
    assert!(error.fix.is_empty());
    assert_eq!(error.problem.as_deref(), Some("write_required"));
}

#[test]
fn maps_io_errors_by_kind() {
    let request = request(SqlParams::List(Vec::new()));
    let denied = io::Error::from(io::ErrorKind::PermissionDenied);
    assert_eq!(file_error(&denied, &request).code(), ErrorCode::Permission);
    let other = io::Error::other("Broken");
    let error = file_error(&other, &request);
    assert_eq!(error.code(), ErrorCode::Io);
    assert!(error.message.ends_with("broken"));
}

#[test]
fn maps_sqlite_codes() {
    let mut writing = request(SqlParams::List(Vec::new()));
    writing.write = true;
    let cases = [
        (SqliteCode::DiskFull, ErrorCode::NoSpace),
        (SqliteCode::SystemIoFailure, ErrorCode::Io),
        (SqliteCode::CannotOpen, ErrorCode::Io),
        (SqliteCode::ReadOnly, ErrorCode::Permission),
        (SqliteCode::OperationInterrupted, ErrorCode::Cancelled),
        (SqliteCode::ConstraintViolation, ErrorCode::Sql),
    ];
    for (code, expected) in cases {
        let failure = rusqlite::ffi::Error {
            code,
            extended_code: 0,
        };
        let error = rusqlite::Error::SqliteFailure(failure, None);
        assert_eq!(
            from_sqlite(&error, &writing, Site::Transaction).code(),
            expected
        );
    }
    let other = from_sqlite(&rusqlite::Error::InvalidQuery, &writing, Site::Open);
    assert_eq!(other.code(), ErrorCode::Sql);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
