// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::go
// Responsibility:   Output of `go`: the lines `file.go:line:col: message`, `--- FAIL: TestName` and the package lines `ok` and `FAIL`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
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
    finished_test: Regex,
    test_line: Regex,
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
                finished_test: Regex::new(r"^--- (PASS|SKIP): ").ok()?,
                test_line: Regex::new(r"^\s+(\S+\.go):(\d+): (.*)$").ok()?,
                package: Regex::new(r"^(?:ok  |FAIL)\t\S+").ok()?,
            })
        })
        .as_ref()
}

/// Place and text of a line that a test wrote with `t.Errorf`.
type Place = (String, Option<u64>, String);

/// What the recogniser remembers between lines: the line of a test that was
/// written before its `--- FAIL` line (with `-v`) and the failure that still
/// waits for the line after it (without `-v`).
#[derive(Debug, Default)]
pub(super) struct State {
    before: Option<Place>,
    pending: Option<(String, Option<Place>)>,
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(state: &mut State, tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(found) = patterns.test_line.captures(line) {
        let place = (
            found[1].to_owned(),
            found[2].parse().ok(),
            found[3].to_owned(),
        );
        match state.pending.as_mut() {
            Some((_, slot @ None)) => *slot = Some(place),
            _ => state.before = Some(place),
        }
        return true;
    }
    release(state, tally);
    if line.starts_with("=== ") {
        state.before = None;
    }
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
        state.pending = Some((found[1].to_owned(), state.before.take()));
        return true;
    }
    if let Some(found) = patterns.finished_test.captures(line) {
        let skipped = u64::from(&found[1] == "SKIP");
        tally.tests(1 - skipped, skipped);
        return true;
    }
    if patterns.package.is_match(line) {
        tally.recognised();
        return true;
    }
    false
}

/// Counts the failed test that waits, with the place of its first line of
/// output when there is one.
fn release(state: &mut State, tally: &mut Tally) {
    let Some((name, place)) = state.pending.take() else {
        return;
    };
    let (file, line, text) = match place {
        Some((file, line, text)) => (Some(file), line, format!("`{name}`: {text}")),
        None => (None, None, format!("test `{name}` failed")),
    };
    tally.failure(ExecDiagnostic {
        file,
        line,
        col: None,
        code: None,
        message: text,
        severity: DiagnosticSeverity::Error,
        count: None,
    });
}

/// Counts the failed test that no line followed.
pub(super) fn finish(state: &mut State, tally: &mut Tally) {
    release(state, tally);
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// Covers the case: reads compiler errors with locations.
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

    /// Covers the case: counts failed tests once and not the lines of their output.
    #[test]
    fn counts_failed_tests_once_and_not_the_lines_of_their_output() {
        let found = collect(
            "=== RUN   TestSum\n    sum_test.go:12: got 3, want 4\n--- FAIL: TestSum (0.00s)\nFAIL\nFAIL\texample.com/app\t0.004s\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.failed),
            ("go", 1, Some(1))
        );
        assert_eq!(found.first[0].message, "`TestSum`: got 3, want 4");
        assert_eq!(found.first[0].file.as_deref(), Some("sum_test.go"));
        assert_eq!(found.first[0].line, Some(12));
    }

    /// The tests of `go test -v` are counted, and a failure has the line that follows it when the test wrote it after.
    #[test]
    fn counts_the_tests_of_a_verbose_run_and_places_a_failure_after_its_line() {
        let found = collect(
            "=== RUN   TestA\n--- PASS: TestA (0.00s)\n=== RUN   TestB\n--- SKIP: TestB (0.00s)\n--- FAIL: TestC (0.00s)\n    c_test.go:7: boom\n    --- FAIL: TestC/sub (0.00s)\nFAIL\nFAIL\texample.com/app\t0.004s\n",
        );
        assert_eq!(
            (found.errors, found.failed, found.passed, found.skipped),
            (1, Some(1), Some(1), Some(1))
        );
        assert_eq!(found.first[0].message, "`TestC`: boom");
        assert_eq!(found.first[0].line, Some(7));
    }

    /// A failed test with two failed subtests counts once: the indented lines of the subtests are not tests of their own.
    #[test]
    fn a_failed_test_with_failed_subtests_counts_once() {
        let found = collect(
            "--- FAIL: TestSum (0.00s)\n    --- FAIL: TestSum/a (0.00s)\n    --- FAIL: TestSum/b (0.00s)\nFAIL\nFAIL\texample.com/app\t0.004s\n",
        );
        assert_eq!(found.failed, Some(1));
    }

    /// Covers the case: a passing package is recognised without findings.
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
