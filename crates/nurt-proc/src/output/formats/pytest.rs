// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::pytest
// Responsibility:   Output of `pytest`: the failure lines of the short summary, the traceback lines, the detail lines and the closing line.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `pytest`: the lines `FAILED file::test - message` and
//! `ERROR file::test - message` of the short summary, the traceback line
//! `file.py:line: Exception` and the detail lines `E   text` of each failure,
//! and the closing line `1 failed, 30 passed, 2 warnings in 0.17s`.

use std::collections::HashMap;
use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    result: Regex,
    header: Regex,
    location: Regex,
    detail: Regex,
    summary: Regex,
    count: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                result: Regex::new(r"^(FAILED|ERROR) (\S+?)(?:::(\S+))?(?: - (.*))?$").ok()?,
                header: Regex::new(r"^_{2,} (?:ERROR collecting )?(.+?) _{2,}$").ok()?,
                location: Regex::new(r"^(\S+\.py):(\d+): (\S.*)$").ok()?,
                detail: Regex::new(r"^E\s+(\S.*)$").ok()?,
                summary: Regex::new(r"^(?:=+ )?((?:\d+ [a-z]+(?:, )?)+) in [\d.]+s").ok()?,
                count: Regex::new(r"(\d+) (failed|errors?|warnings?|passed|skipped)").ok()?,
            })
        })
        .as_ref()
}

/// Where and why a test failed, from its traceback.
#[derive(Debug, Default, Clone)]
struct Failure {
    file: Option<String>,
    line: Option<u64>,
    code: Option<String>,
    detail: Option<String>,
}

/// What the recogniser remembers between lines.
#[derive(Debug, Default)]
pub(super) struct State {
    name: Option<String>,
    failures: HashMap<String, Failure>,
    summary_failed: u64,
    summary_errors: u64,
    summary_warnings: Option<u64>,
    summary_passed: u64,
    summary_skipped: u64,
    summarised: bool,
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(state: &mut State, tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(found) = patterns.result.captures(line) {
        settle_result(state, tally, &found);
        return true;
    }
    if let Some(found) = patterns.header.captures(line) {
        state.name = Some(found[1].to_owned());
        return true;
    }
    if let Some(found) = patterns.location.captures(line) {
        note_frame(state, &found);
        return true;
    }
    if let Some(found) = patterns.detail.captures(line) {
        if let Some(name) = state.name.clone() {
            let entry = state.failures.entry(name).or_default();
            entry.detail.get_or_insert_with(|| found[1].to_owned());
        }
        return true;
    }
    if let Some(found) = patterns.summary.captures(line) {
        tally.recognised();
        read_summary(state, patterns, &found[1]);
        return true;
    }
    false
}

/// Counts a line `FAILED file::test - message` or `ERROR file - message` with
/// the place and the exception that the traceback of the test gave.
fn settle_result(state: &State, tally: &mut Tally, found: &regex::Captures<'_>) {
    let path = found[2].to_owned();
    let name = found.get(3).map_or_else(
        || path.clone(),
        |name| name.as_str().rsplit("::").next().unwrap_or("").to_owned(),
    );
    let failure = state.failures.get(&name).cloned().unwrap_or_default();
    let message = found
        .get(4)
        .map(|text| text.as_str().to_owned())
        .or(failure.detail)
        .unwrap_or_else(|| format!("{} failed", found[1].to_lowercase()));
    let diagnostic = ExecDiagnostic {
        file: failure.file.or(Some(path)),
        line: failure.line,
        col: None,
        code: failure.code,
        message,
        severity: DiagnosticSeverity::Error,
        count: None,
    };
    if &found[1] == "FAILED" {
        tally.failure(diagnostic);
    } else {
        tally.error(diagnostic);
    }
}

/// Keeps the frame of a traceback as the place of the test that is being
/// described.
fn note_frame(state: &mut State, found: &regex::Captures<'_>) {
    if let Some(name) = state.name.clone()
        && !found[1].contains("site-packages")
    {
        let entry = state.failures.entry(name).or_default();
        let word = &found[3];
        let exception = word.chars().all(|c| c.is_alphanumeric() || c == '_')
            && word.starts_with(char::is_uppercase);
        // The frame that raised the exception, the line that ends with its
        // name, is where the test failed; the frames of the calls that led
        // to it, in the test and elsewhere, do not replace it.
        if exception || entry.code.is_none() {
            entry.file = Some(found[1].to_owned());
            entry.line = found[2].parse().ok();
            entry.code = exception.then(|| word.to_owned());
        }
    }
}

/// Reads the counts of the closing line: `1 failed, 30 passed, 2 warnings`.
fn read_summary(state: &mut State, patterns: &Patterns, counts: &str) {
    state.summarised = true;
    for count in patterns.count.captures_iter(counts) {
        let number: u64 = count[1].parse().unwrap_or(0);
        match &count[2] {
            "passed" => state.summary_passed += number,
            "skipped" => state.summary_skipped += number,
            "failed" => state.summary_failed += number,
            word if word.starts_with("warning") => state.summary_warnings = Some(number),
            _ => state.summary_errors += number,
        }
    }
}

/// Applies the counts of the closing line, which also cover the failures
/// the short summary did not list.
pub(super) fn finish(state: &mut State, tally: &mut Tally) {
    if state.summarised {
        tally.tests(state.summary_passed, state.summary_skipped);
    }
    tally.totals(
        state.summary_failed + state.summary_errors,
        state.summary_failed,
        state.summary_warnings,
    );
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// Covers the case: reads failures with the traceback line and counts warnings.
    #[test]
    fn reads_failures_with_the_traceback_line_and_counts_warnings() {
        let found = collect(
            "=== FAILURES ===\n___ test_bad ___\n\n    def test_bad():\n>       assert data['a'] == 2\nE       assert 1 == 2\n\ntest_fx.py:64: AssertionError\n=== short test summary info ===\nFAILED test_fx.py::test_bad - assert 1 == 2\n=== 1 failed, 30 passed, 2 warnings in 0.17s ===\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("pytest", 1, 2)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("test_fx.py"));
        assert_eq!(first.line, Some(64));
        assert_eq!(first.code.as_deref(), Some("AssertionError"));
        assert_eq!(first.message, "assert 1 == 2");
        assert_eq!(found.failed, Some(1));
    }

    /// Covers the case: the place of a failure is the frame that raised the exception.
    #[test]
    fn the_place_of_a_failure_is_the_frame_that_raised_the_exception() {
        let found = collect(concat!(
            "___ test_zero ___\n\n    def test_zero():\n>       assert div(1, 0) == 0\n\n",
            "test_calc.py:4: in test_zero\n_ _ _ _ _\n\n    def div(a, b):\n>       return a / b\n",
            "E       ZeroDivisionError: division by zero\n\nsrc/calc.py:2: ZeroDivisionError\n",
            "=== short test summary info ===\n",
            "FAILED test_calc.py::test_zero - ZeroDivisionError: division by zero\n",
            "=== 1 failed in 0.1s ===\n",
        ));
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/calc.py"));
        assert_eq!(first.line, Some(2));
        assert_eq!(first.code.as_deref(), Some("ZeroDivisionError"));
    }

    /// Covers the case: a call frame without an exception is the place when there is no other.
    #[test]
    fn a_call_frame_without_an_exception_is_the_place_when_there_is_no_other() {
        let found = collect(
            "___ test_a ___\ntest_a.py:7: in test_a\nFAILED test_a.py::test_a - boom\n1 failed in 0.1s\n",
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("test_a.py"));
        assert_eq!(first.line, Some(7));
    }

    /// Covers the case: failed tests and errors outside a test are counted apart.
    #[test]
    fn failed_tests_and_errors_outside_a_test_are_counted_apart() {
        let found = collect(
            "ERROR t.py - ImportError: no module\nFAILED t.py::a - x\n1 failed, 1 error in 0.2s\n",
        );
        assert_eq!((found.errors, found.failed), (2, Some(1)));
    }

    /// Covers the case: an error of collection alone is not a failed test.
    #[test]
    fn an_error_of_collection_alone_is_not_a_failed_test() {
        let found = collect("ERROR t.py - ImportError: no module\n1 error in 0.1s\n");
        assert_eq!((found.errors, found.failed), (1, None));
    }

    /// The closing line gives the tests that passed and were skipped.
    #[test]
    fn the_closing_line_gives_the_tests_that_passed_and_were_skipped() {
        let found = collect("=== 1 failed, 30 passed, 4 skipped, 2 warnings in 0.17s ===\n");
        assert_eq!(
            (found.failed, found.passed, found.skipped, found.warnings),
            (Some(1), Some(30), Some(4), 2)
        );
        let clean = collect("5 passed in 0.1s\n");
        assert_eq!(
            (clean.errors, clean.passed, clean.skipped),
            (0, Some(5), Some(0))
        );
    }

    /// Covers the case: the closing line alone gives the failed tests.
    #[test]
    fn the_closing_line_alone_gives_the_failed_tests() {
        let found = collect("2 failed, 1 passed in 0.2s\n");
        assert_eq!((found.errors, found.failed), (2, Some(2)));
    }

    /// Covers the case: takes the message from the detail line when the summary has none.
    #[test]
    fn takes_the_message_from_the_detail_line_when_the_summary_has_none() {
        let found = collect(
            "___ test_a ___\nE   ValueError: boom\ntest_a.py:3: ValueError\nFAILED test_a.py::test_a\n1 failed in 0.1s\n",
        );
        assert_eq!(found.first[0].message, "ValueError: boom");
    }

    /// Covers the case: the closing line covers failures the summary did not list.
    #[test]
    fn the_closing_line_covers_failures_the_summary_did_not_list() {
        let found = collect("FAILED t.py::a - x\n3 failed, 1 passed in 0.2s\n");
        assert_eq!((found.errors, found.first.len()), (3, 1));
    }

    /// Covers the case: a passing run is recognised with its warnings.
    #[test]
    fn a_passing_run_is_recognised_with_its_warnings() {
        let found = collect("31 passed, 4 warnings in 0.3s\n");
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("pytest", 0, 4)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
