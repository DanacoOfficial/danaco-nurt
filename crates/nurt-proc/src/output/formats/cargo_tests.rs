// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::cargo_tests
// Responsibility:   Test results of `cargo test` and `cargo nextest`: the counts of the tests, each failed test with the place of its panic.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Test results of `cargo test` and `cargo nextest`.
//!
//! The libtest lines are `test name ... FAILED`, `---- name stdout ----`,
//! `thread 'name' panicked at file:line:col:` with the message on the next
//! line, and `test result: FAILED. 1 passed; 2 failed; 0 ignored; ...`, one
//! for each test binary. The lines of `nextest` are `FAIL [ 0.010s] crate
//! name` and `Summary [ 0.5s] 3 tests run: 2 passed, 1 failed, 1 skipped`.
//! The tests count as the tool `cargo`, next to the errors of the compiler.

use std::collections::HashMap;
use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

/// Most tests whose place and message are remembered.
const MAX_REMEMBERED: usize = 10_000;

struct Patterns {
    result: Regex,
    failed: Regex,
    header: Regex,
    panic: Regex,
    old_panic: Regex,
    nextest_failed: Regex,
    nextest_summary: Regex,
    count: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                result: Regex::new(
                    r"^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;",
                )
                .ok()?,
                failed: Regex::new(r"^test (.+?) \.\.\. FAILED\s*$").ok()?,
                header: Regex::new(r"^---- (.+?) stdout ----$").ok()?,
                panic: Regex::new(
                    r"^\s*thread '(.*?)'(?: \(\d+\))? panicked at (.+?):(\d+):(\d+):?\s*$",
                )
                .ok()?,
                old_panic: Regex::new(
                    r"^\s*thread '(.*?)'(?: \(\d+\))? panicked at '(.*)', (.+?):(\d+):(\d+)\s*$",
                )
                .ok()?,
                nextest_failed: Regex::new(
                    r"^\s*(?:FAIL|SIGABRT|SIGSEGV|TIMEOUT|LEAK-FAIL)\s+\[\s*[\d.]+s\]\s+(\S.*)$",
                )
                .ok()?,
                nextest_summary: Regex::new(r"^\s*Summary \[\s*[\d.]+s\] \d+ tests? run: (.*)$")
                    .ok()?,
                count: Regex::new(r"(\d+) (passed|failed|skipped|timed out)").ok()?,
            })
        })
        .as_ref()
}

/// Where a test panicked and what it said.
#[derive(Debug, Default, Clone)]
struct Panic {
    file: String,
    line: Option<u64>,
    col: Option<u64>,
    message: Option<String>,
}

/// What the recogniser remembers between lines.
#[derive(Debug, Default)]
pub(super) struct State {
    /// Names of the failed tests in the order they were reported.
    failed: Vec<String>,
    panics: HashMap<String, Panic>,
    /// Test whose panic line was read and whose message is the next line.
    awaiting: Option<String>,
    passed: u64,
    skipped: u64,
    failed_total: u64,
    reported: bool,
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(state: &mut State, tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(name) = state.awaiting.take()
        && !line.trim().is_empty()
    {
        if let Some(found) = state.panics.get_mut(&name) {
            found.message = Some(line.trim().to_owned());
        }
        return true;
    }
    if observe_counts(state, tally, patterns, line) {
        return true;
    }
    observe_failure(state, patterns, line)
}

/// Takes the lines that count tests: a `test result:` line of libtest and the
/// `Summary` line of nextest.
fn observe_counts(state: &mut State, tally: &mut Tally, patterns: &Patterns, line: &str) -> bool {
    if let Some(found) = patterns.result.captures(line) {
        let number = |at: usize| found[at].parse::<u64>().unwrap_or(0);
        state.passed += number(1);
        state.failed_total += number(2);
        state.skipped += number(3);
        state.reported = true;
        tally.recognised();
        return true;
    }
    let Some(found) = patterns.nextest_summary.captures(line) else {
        return false;
    };
    for count in patterns.count.captures_iter(&found[1]) {
        let number: u64 = count[1].parse().unwrap_or(0);
        match &count[2] {
            "passed" => state.passed += number,
            "skipped" => state.skipped += number,
            _ => state.failed_total += number,
        }
    }
    state.reported = true;
    tally.recognised();
    true
}

/// Takes the lines that name a failed test or the place of a panic.
fn observe_failure(state: &mut State, patterns: &Patterns, line: &str) -> bool {
    if let Some(found) = patterns.failed.captures(line) {
        note_failed(state, &found[1]);
        return true;
    }
    if let Some(found) = patterns.nextest_failed.captures(line) {
        let name = found[1].split_whitespace().last().unwrap_or("");
        note_failed(state, name);
        return true;
    }
    if let Some(found) = patterns.old_panic.captures(line) {
        let place = Panic {
            file: found[3].to_owned(),
            line: found[4].parse().ok(),
            col: found[5].parse().ok(),
            message: Some(found[2].to_owned()),
        };
        remember(state, &found[1], place);
        return true;
    }
    if let Some(found) = patterns.panic.captures(line) {
        let place = Panic {
            file: found[2].to_owned(),
            line: found[3].parse().ok(),
            col: found[4].parse().ok(),
            message: None,
        };
        remember(state, &found[1], place);
        state.awaiting = Some(found[1].to_owned());
        return true;
    }
    patterns.header.is_match(line)
}

/// Notes a failed test once, however often the output names it.
fn note_failed(state: &mut State, name: &str) {
    if !name.is_empty() && !state.failed.iter().any(|known| known == name) {
        state.failed.push(name.to_owned());
    }
}

/// Keeps the place of a panic by the name of the thread, which is the name of
/// the test.
fn remember(state: &mut State, name: &str, place: Panic) {
    if state.panics.len() < MAX_REMEMBERED || state.panics.contains_key(name) {
        state.panics.insert(name.to_owned(), place);
    }
}

/// Lists the failed tests with the places of their panics and applies the
/// counts of the closing lines, which also cover the failures not listed.
pub(super) fn finish(state: &mut State, tally: &mut Tally) {
    for name in std::mem::take(&mut state.failed) {
        let found = state.panics.get(&name).cloned().unwrap_or_default();
        let message = found.message.as_deref().unwrap_or("test failed");
        tally.failure(ExecDiagnostic {
            file: (!found.file.is_empty()).then_some(found.file),
            line: found.line,
            col: found.col,
            code: None,
            message: format!("`{name}`: {message}"),
            severity: DiagnosticSeverity::Error,
            count: None,
        });
    }
    if state.reported {
        tally.tests(state.passed, state.skipped);
        tally.totals(state.failed_total, state.failed_total, None);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    const LIBTEST: &str = "running 3 tests\ntest tests::adds ... ok\ntest tests::splits ... FAILED\ntest tests::skips ... ignored\n\nfailures:\n\n---- tests::splits stdout ----\nthread 'tests::splits' (4242) panicked at src/lib.rs:12:9:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: run with `RUST_BACKTRACE=1`\n\nfailures:\n    tests::splits\n\ntest result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\nerror: test failed, to rerun pass `-p fx --lib`\n";

    /// The counts of the test binaries and of nextest are added up, and a failed test has the place of its panic.
    #[test]
    fn reads_the_tests_of_cargo_test_and_nextest() {
        let found = collect(LIBTEST);
        assert_eq!(found.tool, "cargo");
        assert_eq!(
            (found.errors, found.failed, found.passed, found.skipped),
            (1, Some(1), Some(1), Some(1))
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/lib.rs"));
        assert_eq!((first.line, first.col), (Some(12), Some(9)));
        assert_eq!(
            first.message,
            "`tests::splits`: assertion `left == right` failed"
        );
        let two = collect(
            "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\ntest result: ok. 6 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out\n",
        );
        assert_eq!(
            (two.errors, two.passed, two.skipped),
            (0, Some(10), Some(2))
        );
        let nextest = collect(
            "        FAIL [   0.010s] fx tests::it_fails\n  stderr ───\n    thread 'tests::it_fails' panicked at src/lib.rs:5:9:\n    boom\n────────────\n        FAIL [   0.010s] fx tests::it_fails\n     Summary [   0.015s] 4 tests run: 2 passed, 1 failed, 1 skipped\n",
        );
        assert_eq!(
            (
                nextest.errors,
                nextest.failed,
                nextest.passed,
                nextest.skipped
            ),
            (1, Some(1), Some(2), Some(1))
        );
        assert_eq!(nextest.first[0].message, "`tests::it_fails`: boom");
        assert_eq!(nextest.first[0].line, Some(5));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
