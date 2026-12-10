// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::go
// Responsibility:   Output of `go`: the lines `file.go:line:col: message`, `--- FAIL: TestName` and the package lines `ok` and `FAIL`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `go build`, `go vet` and `go test`: the lines
//! `file.go:line:col: message` of the compiler and of the vet checks, the
//! lines `--- FAIL: TestName (0.00s)` of the failed tests (the indented lines of the subtests are not counted again) and the package
//! lines `ok  <tab>package` and `FAIL<tab>package`, which Go separates by a tab.
//!
//! A line of a failed test that names a file (`    x_test.go:12: message`)
//! is indented and has no column, so it is not counted a second time as a
//! compiler error.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    compiler: Regex,
    failed_test: Regex,
    package: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                compiler: Regex::new(r"^(?:vet: )?(\S+\.go):(\d+):(\d+): (.+)$").ok()?,
                failed_test: Regex::new(r"^--- FAIL: (\S+)").ok()?,
                package: Regex::new(r"^(?:ok  |FAIL)\t\S+").ok()?,
            })
        })
        .as_ref()
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(found) = patterns.compiler.captures(line) {
        tally.error(ExecDiagnostic {
            file: Some(found[1].to_owned()),
            line: found[2].parse().ok(),
            col: found[3].parse().ok(),
            code: None,
            message: found[4].to_owned(),
            severity: DiagnosticSeverity::Error,
            count: None,
        });
        return true;
    }
    if let Some(found) = patterns.failed_test.captures(line) {
        tally.failure(ExecDiagnostic {
            file: None,
            line: None,
            col: None,
            code: None,
            message: format!("test {} failed", &found[1]),
            severity: DiagnosticSeverity::Error,
            count: None,
        });
        return true;
    }
    if patterns.package.is_match(line) {
        tally.recognised();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    #[test]
    fn reads_compiler_errors_with_locations() {
        let found = collect(
            "# example.com/app\n./main.go:5:2: undefined: helper\n./main.go:9:14: cannot use x (variable of type int) as string value\nFAIL\texample.com/app [build failed]\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.failed),
            ("go", 2, None)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("./main.go"));
        assert_eq!((first.line, first.col), (Some(5), Some(2)));
        assert_eq!(first.message, "undefined: helper");
    }

    #[test]
    fn counts_failed_tests_once_and_not_the_lines_of_their_output() {
        let found = collect(
            "=== RUN   TestSum\n    sum_test.go:12: got 3, want 4\n--- FAIL: TestSum (0.00s)\nFAIL\nFAIL\texample.com/app\t0.004s\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.failed),
            ("go", 1, Some(1))
        );
        assert_eq!(found.first[0].message, "test TestSum failed");
    }

    /// A failed test with two failed subtests counts once: the indented lines of the subtests are not tests of their own.
    #[test]
    fn a_failed_test_with_failed_subtests_counts_once() {
        let found = collect(
            "--- FAIL: TestSum (0.00s)\n    --- FAIL: TestSum/a (0.00s)\n    --- FAIL: TestSum/b (0.00s)\nFAIL\nFAIL\texample.com/app\t0.004s\n",
        );
        assert_eq!(found.failed, Some(1));
    }

    #[test]
    fn a_passing_package_is_recognised_without_findings() {
        let found = collect("ok  \texample.com/app\t0.004s\n");
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("go", 0, 0)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
