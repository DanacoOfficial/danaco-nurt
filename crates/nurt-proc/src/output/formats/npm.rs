// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::npm
// Responsibility:   Output of `npm` and of the test runners that it starts: the lines `npm error code E404`, `npm warn`, the counts of jest, vitest, mocha and node:test and the failed tests of jest.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `npm` and of the test runners that `npm test` starts.
//!
//! `npm` writes `npm error code ELIFECYCLE` (`npm ERR!` before npm 7) and the
//! message in the next line, and `npm warn` (`npm WARN`) for a warning. The
//! runners write their own closing lines: `Tests:  1 failed, 9 passed, 10
//! total` (jest), `Tests  1 failed | 9 passed (10)` (vitest), `9 passing` and
//! `1 failing` (mocha), `# pass 9` and `# fail 1` (node:test). A failed test
//! of jest is the line `● suite › test`, the first line of its message and
//! the first line `at ... (file:line:col)` that is not in `node_modules`.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    code: Regex,
    line: Regex,
    warn: Regex,
    jest_total: Regex,
    mocha: Regex,
    node_test: Regex,
    count: Regex,
    heading: Regex,
    frame: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                code: Regex::new(r"^npm (?:ERR!|error) code (\S+)\s*$").ok()?,
                line: Regex::new(r"^npm (?:ERR!|error) (\S.*)$").ok()?,
                warn: Regex::new(r"^npm (?:WARN|warn) ").ok()?,
                jest_total: Regex::new(r"^\s*Tests:?\s+(.+?)\s*(?:,\s*\d+ total|\(\d+\))\s*$")
                    .ok()?,
                mocha: Regex::new(r"^\s+(\d+) (passing|failing|pending)\b").ok()?,
                node_test: Regex::new(r"^# (pass|fail|skipped) (\d+)$").ok()?,
                count: Regex::new(r"(\d+) (failed|passed|skipped|todo)").ok()?,
                heading: Regex::new(r"^\s+\u{25cf} (\S.*)$").ok()?,
                frame: Regex::new(r"^\s+at .*?\(?([^\s()]+):(\d+):(\d+)\)?\s*$").ok()?,
            })
        })
        .as_ref()
}

/// A failed test of jest that waits for its message and its place.
#[derive(Debug, Default)]
struct Failed {
    name: String,
    message: Option<String>,
}

/// What the recogniser remembers between lines.
#[derive(Debug, Default)]
pub(super) struct State {
    /// Error of `npm` with its code, waiting for the line with its message.
    code: Option<String>,
    failed_test: Option<Failed>,
    passed: u64,
    failed: u64,
    skipped: u64,
    counted: bool,
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(state: &mut State, tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if observe_npm(state, tally, patterns, line) {
        return true;
    }
    if observe_counts(state, tally, patterns, line) {
        return true;
    }
    observe_jest(state, tally, patterns, line)
}

/// Takes the lines that `npm` itself writes: an error with its code and
/// message, and a warning.
fn observe_npm(state: &mut State, tally: &mut Tally, patterns: &Patterns, line: &str) -> bool {
    if let Some(found) = patterns.code.captures(line) {
        settle(state, tally, "npm failed");
        state.code = Some(found[1].to_owned());
        return true;
    }
    if patterns.warn.is_match(line) {
        tally.warning();
        return true;
    }
    let Some(found) = patterns.line.captures(line) else {
        return false;
    };
    let text = found[1].trim();
    if state.code.is_some() && !text.starts_with("errno ") {
        settle(state, tally, text);
    } else if let Some(script) = text.strip_prefix("Missing script: ") {
        state.code = Some("missing-script".to_owned());
        settle(state, tally, &format!("missing script {script}"));
    }
    true
}

/// Lists the error that waits for its message.
fn settle(state: &mut State, tally: &mut Tally, message: &str) {
    if let Some(code) = state.code.take() {
        tally.error(ExecDiagnostic {
            code: Some(code),
            message: message.to_owned(),
            severity: DiagnosticSeverity::Error,
            ..ExecDiagnostic::default()
        });
    }
}

/// Takes the closing lines of the test runners and adds their counts.
fn observe_counts(state: &mut State, tally: &mut Tally, patterns: &Patterns, line: &str) -> bool {
    if let Some(found) = patterns.jest_total.captures(line) {
        for count in patterns.count.captures_iter(&found[1]) {
            add(state, &count[2], count[1].parse().unwrap_or(0));
        }
        state.counted = true;
        tally.recognised();
        return true;
    }
    if let Some(found) = patterns.mocha.captures(line) {
        let word = match &found[2] {
            "passing" => "passed",
            "failing" => "failed",
            _ => "skipped",
        };
        add(state, word, found[1].parse().unwrap_or(0));
        state.counted = true;
        tally.recognised();
        return true;
    }
    if let Some(found) = patterns.node_test.captures(line) {
        let word = match &found[1] {
            "pass" => "passed",
            "fail" => "failed",
            _ => "skipped",
        };
        add(state, word, found[2].parse().unwrap_or(0));
        state.counted = true;
        tally.recognised();
        return true;
    }
    false
}

/// Adds a count of tests that a runner reported.
fn add(state: &mut State, word: &str, number: u64) {
    match word {
        "passed" => state.passed += number,
        "failed" => state.failed += number,
        _ => state.skipped += number,
    }
}

/// Takes the lines of a failed test of jest: its heading, the first line of
/// its message and the frame of the test.
fn observe_jest(state: &mut State, tally: &mut Tally, patterns: &Patterns, line: &str) -> bool {
    if let Some(found) = patterns.heading.captures(line) {
        let name = found[1].trim();
        if name.starts_with("Console") || name.starts_with("Test suite failed") {
            return false;
        }
        flush_test(state, tally, None);
        state.failed_test = Some(Failed {
            name: name.to_owned(),
            message: None,
        });
        return true;
    }
    let Some(failed) = state.failed_test.as_mut() else {
        return false;
    };
    if let Some(found) = patterns.frame.captures(line) {
        if found[1].contains("node_modules") {
            return true;
        }
        let place = (
            found[1].to_owned(),
            found[2].parse().ok(),
            found[3].parse().ok(),
        );
        flush_test(state, tally, Some(place));
        return true;
    }
    if failed.message.is_none() && !line.trim().is_empty() {
        failed.message = Some(line.trim().to_owned());
        return true;
    }
    false
}

/// Counts the failed test of jest that waits, with its place when known.
fn flush_test(
    state: &mut State,
    tally: &mut Tally,
    place: Option<(String, Option<u64>, Option<u64>)>,
) {
    let Some(failed) = state.failed_test.take() else {
        return;
    };
    let (file, line, col) = place.map_or((None, None, None), |(file, line, col)| {
        (Some(file), line, col)
    });
    let message = failed.message.as_deref().unwrap_or("test failed");
    tally.failure(ExecDiagnostic {
        file,
        line,
        col,
        code: None,
        message: format!("`{}`: {message}", failed.name),
        severity: DiagnosticSeverity::Error,
        count: None,
    });
}

/// Lists what still waits and applies the counts of the runners.
pub(super) fn finish(state: &mut State, tally: &mut Tally) {
    settle(state, tally, "npm failed");
    flush_test(state, tally, None);
    if state.counted {
        tally.tests(state.passed, state.skipped);
        tally.totals(state.failed, state.failed, None);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// A failed test of jest has its place and message, the closing lines give the counts, and the error of npm has its code and message.
    #[test]
    fn reads_npm_errors_and_the_tests_of_jest_mocha_and_vitest() {
        let found = collect(
            " FAIL  src/a.test.js\n  \u{25cf} sum \u{203a} adds\n\n    expect(received).toBe(expected)\n\n    Expected: 4\n    Received: 3\n\n      at Object.<anonymous> (src/a.test.js:5:19)\n\nTests:       1 failed, 9 passed, 10 total\nnpm error code ELIFECYCLE\nnpm error errno 1\nnpm error app@1.0.0 test: `jest`\nnpm warn deprecated x@1.0.0: no longer supported\n",
        );
        assert_eq!(found.tool, "npm");
        assert_eq!(
            (
                found.errors,
                found.failed,
                found.passed,
                found.skipped,
                found.warnings
            ),
            (2, Some(1), Some(9), Some(0), 1)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/a.test.js"));
        assert_eq!((first.line, first.col), (Some(5), Some(19)));
        assert_eq!(
            first.message,
            "`sum \u{203a} adds`: expect(received).toBe(expected)"
        );
        assert_eq!(found.first[1].code.as_deref(), Some("ELIFECYCLE"));
        assert_eq!(found.first[1].message, "app@1.0.0 test: `jest`");
        let mocha = collect("  9 passing (40ms)\n  2 failing\n  1 pending\n");
        assert_eq!(
            (mocha.failed, mocha.passed, mocha.skipped),
            (Some(2), Some(9), Some(1))
        );
        let vitest = collect(" Tests  1 failed | 9 passed (10)\n");
        assert_eq!((vitest.failed, vitest.passed), (Some(1), Some(9)));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
