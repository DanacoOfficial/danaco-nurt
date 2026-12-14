// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::cargo
// Responsibility:   Output of `cargo` and `rustc`: `error[E0308]: message` or `warning: message`, followed by the line `--> file:line:col`.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Output of `cargo` and `rustc`: `error[E0308]: message` or
//! `warning: message`, followed by the line `--> file:line:col`.

use std::sync::OnceLock;

use nurt_contracts::record::{DiagnosticSeverity, ExecDiagnostic};
use regex::Regex;

use super::Tally;

struct Patterns {
    head: Regex,
    location: Regex,
    finished: Regex,
    step: Regex,
    lint: Regex,
}

/// The patterns; `None` when one does not compile, which the tests rule out.
fn patterns() -> Option<&'static Patterns> {
    static PATTERNS: OnceLock<Option<Patterns>> = OnceLock::new();
    PATTERNS
        .get_or_init(|| {
            Some(Patterns {
                head: Regex::new(r"^(error|warning)(?:\[([A-Za-z]\d+)\])?: (.+)$").ok()?,
                location: Regex::new(r"^\s*--> (.+?):(\d+):(\d+)\s*$").ok()?,
                finished: Regex::new(r"^\s+Finished `?\w+`? ").ok()?,
                step: Regex::new(r"^\s+(?:Compiling|Checking) \S+ v\d").ok()?,
                lint: Regex::new(
                    r"^\s*= help: for further information visit \S+/rust-clippy/\S*#(\w+)",
                )
                .ok()?,
            })
        })
        .as_ref()
}

/// Error or warning waiting for its `-->` line.
#[derive(Debug)]
struct Pending {
    error: bool,
    code: Option<String>,
    message: String,
}

/// Place named by a `-->` line.
type Place = (String, Option<u64>, Option<u64>);

/// What the recogniser remembers between lines.
///
/// A line `error: message` or `warning: message` is also printed by many
/// other tools, so one without a location counts only when the output
/// shows another mark of `cargo`: an error code, a `-->` line, a step line
/// or one of the closing lines. An error with its place waits in `held`
/// until the next finding or the end, because a `clippy` lint names itself
/// in a `= help:` line after the place.
#[derive(Debug, Default)]
pub(super) struct State {
    pending: Option<Pending>,
    held: Option<(Pending, Place)>,
    loose: Vec<Pending>,
    evidence: bool,
}

/// Takes one line; returns whether it belongs to the format.
pub(super) fn observe(state: &mut State, tally: &mut Tally, line: &str) -> bool {
    let Some(patterns) = patterns() else {
        return false;
    };
    if let Some(found) = patterns.location.captures(line) {
        state.evidence = true;
        if let Some(pending) = state.pending.take() {
            release(state, tally);
            let place = (
                found[1].to_owned(),
                found[2].parse().ok(),
                found[3].parse().ok(),
            );
            state.held = Some((pending, place));
        }
        return true;
    }
    if let Some(found) = patterns.lint.captures(line) {
        if let Some((pending, _)) = state.held.as_mut() {
            pending
                .code
                .get_or_insert_with(|| format!("clippy::{}", &found[1]));
        }
        return true;
    }
    if let Some(found) = patterns.head.captures(line) {
        release(state, tally);
        flush(state);
        let message = found[3].to_owned();
        state.evidence |= found.get(2).is_some() || is_summary(&message);
        if !is_summary(&message) {
            state.pending = Some(Pending {
                error: &found[1] == "error",
                code: found.get(2).map(|code| code.as_str().to_owned()),
                message,
            });
        }
        return true;
    }
    if patterns.finished.is_match(line) {
        state.evidence = true;
        tally.recognised();
        return true;
    }
    if patterns.step.is_match(line) {
        state.evidence = true;
        return true;
    }
    false
}

/// Settles the errors and warnings that no `-->` line followed.
pub(super) fn finish(state: &mut State, tally: &mut Tally) {
    release(state, tally);
    flush(state);
    for pending in std::mem::take(&mut state.loose) {
        if state.evidence {
            settle(tally, pending, None);
        }
    }
}

/// Settles the error that waits with its place.
fn release(state: &mut State, tally: &mut Tally) {
    if let Some((pending, place)) = state.held.take() {
        settle(tally, pending, Some(place));
    }
}

/// Keeps the error that no `-->` line followed until the end.
fn flush(state: &mut State) {
    if let Some(pending) = state.pending.take() {
        state.loose.push(pending);
    }
}

/// Counts the finding as an error or a warning, with its place when known.
fn settle(tally: &mut Tally, pending: Pending, place: Option<Place>) {
    if !pending.error {
        tally.warning();
        return;
    }
    let (file, line, col) = match place {
        Some((file, line, col)) => (Some(file), line, col),
        None => (None, None, None),
    };
    tally.error(ExecDiagnostic {
        file,
        line,
        col,
        code: pending.code,
        message: pending.message,
        severity: DiagnosticSeverity::Error,
        count: None,
    });
}

/// Summary lines of `cargo` and `rustc` that are not findings themselves.
fn is_summary(message: &str) -> bool {
    message.starts_with("could not compile")
        || message.starts_with("aborting due to")
        || message.starts_with("test failed")
        || message.starts_with("test run failed")
        || message.starts_with("process didn't exit successfully")
        || message.starts_with("build failed")
        || message.starts_with("some errors have")
        || (message.contains(" generated ") && message.contains("warning"))
        || (message.ends_with(" emitted") && message.contains("warning"))
}

#[cfg(test)]
mod tests {
    use super::super::tests::collect;

    /// Covers the case: reads errors with locations and counts warnings.
    #[test]
    fn reads_errors_with_locations_and_counts_warnings() {
        let found = collect(
            "warning: unused variable: `x`\n  --> src/main.rs:3:9\nerror[E0308]: mismatched types\n  --> src/main.rs:41:21\n   |\nerror[E0425]: cannot find value `m`\n --> src/lib.rs:7:5\nwarning: `fx` (bin \"fx\") generated 1 warning\nerror: could not compile `fx` (bin \"fx\") due to 2 previous errors; 1 warning emitted\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("cargo", 2, 1)
        );
        let first = &found.first[0];
        assert_eq!(first.file.as_deref(), Some("src/main.rs"));
        assert_eq!((first.line, first.col), (Some(41), Some(21)));
        assert_eq!(first.code.as_deref(), Some("E0308"));
        assert_eq!(found.first[1].file.as_deref(), Some("src/lib.rs"));
    }

    /// The `= help:` line of `clippy` gives the lint as the code of the error.
    #[test]
    fn names_the_lint_of_a_clippy_error() {
        let found = collect(
            "error: this `return` statement is unnecessary\n --> src/lib.rs:9:5\n  |\n9 |     return 1;\n  |\n  = help: for further information visit https://rust-lang.github.io/rust-clippy/master/index.html#needless_return\n  = note: `-D clippy::needless-return` implied by `-D warnings`\nerror: could not compile `fx` (lib) due to 1 previous error\n",
        );
        assert_eq!((found.tool.as_str(), found.errors), ("cargo", 1));
        assert_eq!(
            found.first[0].code.as_deref(),
            Some("clippy::needless_return")
        );
        assert_eq!(found.first[0].line, Some(9));
    }

    /// Covers the case: an error without a location is counted and listed.
    #[test]
    fn an_error_without_a_location_is_counted_and_listed() {
        let found = collect("error: linker `cc` not found\nerror: could not compile `fx`\n");
        assert_eq!((found.errors, found.first.len()), (1, 1));
        assert_eq!(found.first[0].file, None);
    }

    /// Covers the case: a run without findings is still recognised.
    #[test]
    fn a_run_without_findings_is_still_recognised() {
        let found = collect(
            "   Compiling a v0.1.0\n    Finished `dev` profile [unoptimized] target(s) in 1.2s\n",
        );
        assert_eq!(
            (found.tool.as_str(), found.errors, found.warnings),
            ("cargo", 0, 0)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
