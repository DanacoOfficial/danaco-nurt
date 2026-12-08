// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-conformance/src/report_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (report_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use serde_json::json;

fn result(id: &str, class: &str, status: Status) -> CaseResult {
    CaseResult {
        id: id.to_owned(),
        kind: "golden".to_owned(),
        class: class.to_owned(),
        status,
        reason: (status == Status::Skip).then(|| "feature testkit missing".to_owned()),
        duration_ms: 1,
        failures: if status == Status::Fail {
            vec![Failure {
                step: Some(2),
                check: Some("expect".to_owned()),
                path: Some("/report/status".to_owned()),
                message: "values differ".to_owned(),
                expected: Some(json!("ok")),
                actual: Some(json!("failed")),
            }]
        } else {
            Vec::new()
        },
    }
}

fn report(results: Vec<CaseResult>, complete: bool) -> ConformanceReport {
    let summary = Summary::from_results(&results, complete);
    ConformanceReport {
        format: FORMAT.to_owned(),
        suite: SuiteInfo {
            version: "1.0.0".to_owned(),
            digest: format!("sha256:{}", "0".repeat(64)),
            cases: results.len(),
            filter: Vec::new(),
        },
        implementation: Implementation {
            command: "nurt serve --stdio".to_owned(),
            executable_digest: None,
            initialize: Some(json!({})),
            info: None,
        },
        system: System::current(),
        started: "2026-01-01T00:00:00Z".to_owned(),
        duration_ms: 5,
        results,
        summary,
    }
}

#[test]
fn summary_counts_classes_and_kinds() {
    let results = vec![
        result("a", "mandatory", Status::Pass),
        result("b", "mandatory", Status::Skip),
        result("c", "optional:testkit", Status::Fail),
        result("d", "optional:testkit", Status::Skip),
    ];
    let summary = Summary::from_results(&results, true);
    assert_eq!(
        summary.mandatory,
        Counts {
            total: 2,
            passed: 1,
            failed: 0,
            skipped: 1
        }
    );
    assert_eq!(
        summary.optional,
        Counts {
            total: 2,
            passed: 0,
            failed: 1,
            skipped: 1
        }
    );
    assert_eq!(summary.kinds["golden"].total, 4);
    assert!(summary.conformant);
    assert!(!Summary::from_results(&results, false).conformant);
    assert!(!Summary::from_results(&[], true).conformant);
}

#[test]
fn report_is_valid_under_its_schema_and_round_trips() {
    let report = report(vec![result("a", "mandatory", Status::Fail)], true);
    let value = serde_json::to_value(&report).unwrap();
    let schemas = crate::schemas::SchemaSet::new().unwrap();
    assert_eq!(schemas.validate("conformance-report", &value), Ok(()));
    let back: ConformanceReport = serde_json::from_value(value).unwrap();
    assert_eq!(back, report);
    assert!(!report.mandatory_passed());
}

#[test]
fn text_lists_cases_failures_and_the_verdict() {
    let failing = report(
        vec![
            result("a", "mandatory", Status::Pass),
            result("b", "mandatory", Status::Fail),
            result("c", "optional:x", Status::Skip),
        ],
        true,
    );
    let text = failing.to_text(false);
    assert!(text.contains("pass a [mandatory]"));
    assert!(text.contains("FAIL b [mandatory]"));
    assert!(text.contains("skip c [optional:x] (feature testkit missing)"));
    assert!(text.contains(
        "step 2: expect: /report/status: values differ; expected \"ok\"; actual \"failed\""
    ));
    assert!(text.ends_with("result: not conformant\n"));
    let quiet = failing.to_text(true);
    assert!(!quiet.contains("pass a"));
    assert!(quiet.contains("FAIL b"));

    let passing = report(vec![result("a", "mandatory", Status::Pass)], true);
    assert!(passing.to_text(true).ends_with("result: conformant\n"));
    let skipping = report(
        vec![
            result("a", "mandatory", Status::Pass),
            result("b", "mandatory", Status::Skip),
            result("c", "mandatory", Status::Skip),
        ],
        true,
    );
    assert!(
        skipping
            .to_text(true)
            .ends_with("result: conformant (2 mandatory case(s) skipped)\n")
    );
    let filtered = report(vec![result("a", "mandatory", Status::Pass)], false);
    assert!(filtered.to_text(true).contains("the run was filtered"));
    assert_eq!(describe(&Failure::new("m")), "m");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
