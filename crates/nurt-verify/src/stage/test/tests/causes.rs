// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::tests::causes
// Responsibility:   Tests of the causes in the header of a finished test run.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the causes in the header of a finished test run.

use super::*;

/// Output of `go test -json` with `count` failed tests that fail with the
/// same message but for the number.
fn go_failures(count: usize) -> String {
    let mut out = String::new();
    for number in 0..count {
        out.push_str(&format!(
            "{{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"Test{number}\"}}\n"
        ));
        out.push_str(&format!(
            "{{\"Action\":\"output\",\"Package\":\"p\",\"Test\":\"Test{number}\",\"Output\":\"    x_test.go:{number}: expected {number}, got 7\\n\"}}\n"
        ));
        out.push_str(&format!(
            "{{\"Action\":\"fail\",\"Package\":\"p\",\"Test\":\"Test{number}\",\"Elapsed\":0.1}}\n"
        ));
    }
    out
}

/// The header of a run with many failures lists their causes.
#[test]
fn failures_beyond_the_detail_limit_keep_their_causes_in_the_header() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let outcome = tool_result(project.path(), 1, &go_failures(25));
    let finished = finish(
        &ctx(state.path()),
        &spec("run-1", "go", project.path()),
        &outcome,
    )
    .unwrap();
    let causes = finished
        .header
        .get("causes")
        .and_then(Value::as_list)
        .unwrap();
    assert_eq!(causes.len(), 1);
    let Value::Map(cause) = &causes[0] else {
        panic!("a cause is a map");
    };
    assert_eq!(cause.get("count"), Some(&Value::Int(25)));
    assert_eq!(cause.get("example"), Some(&text("p::Test0")));
    assert!(finished.header.get("causes_more").is_none());
}

/// The header of a run whose failures are all shown has no causes.
#[test]
fn a_run_whose_failures_are_all_shown_has_no_causes() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let outcome = tool_result(project.path(), 1, &go_failures(10));
    let finished = finish(
        &ctx(state.path()),
        &spec("run-1", "go", project.path()),
        &outcome,
    )
    .unwrap();
    assert!(finished.header.get("causes").is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
