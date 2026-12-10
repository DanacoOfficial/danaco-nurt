// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats
// Responsibility:   Errors and warnings of known tools found in program output.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors and warnings of known tools found in program output.
//!
//! The lines of every stream pass through one [`Collector`], which offers
//! each line to the recognisers of the formats in turn. A recogniser is the
//! function `observe` of the module of its format: it takes the line and the
//! [`Tally`] of its tool and returns whether the line belonged to the format.
//! The result has the numbers of errors and warnings and the first distinct
//! errors of the tool with the most findings. Errors that differ only in
//! numbers, paths and addresses count as one cause (see [`cause_key`]); the
//! result also gives the number of distinct causes.
//!
//! | Module | Tool | Line |
//! |---|---|---|
//! | `cargo` | `cargo`, `rustc` | `error[E0308]: message` then `--> file:line:col` |
//! | `pytest` | `pytest` | `FAILED file::test - message` and the traceback |
//! | `tsc` | `tsc` | `file(line,col): error TS2322: message` |
//! | `gcc` | `gcc`, `clang` | `file:line:col: error: message` |
//! | `go` | `go` | `file.go:line:col: message` and `--- FAIL: TestName` |

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use nurt_contracts::record::{ExecDiagnostic, ExecDiagnostics};

mod cargo;
mod cause;
mod gcc;
mod go;
mod pytest;
mod tsc;

pub use cause::cause_key;

/// Distinct errors kept in the result.
pub(super) const MAX_ERRORS_LISTED: usize = 10;

/// Most causes that are told apart; beyond it the number of causes is a lower
/// bound.
const MAX_CAUSES_TRACKED: usize = 100_000;

/// Characters kept of the message and of the file of an error.
const MAX_FIELD_CHARS: usize = 200;

/// Bytes of the response one listed error takes besides its fields.
const RECORD_OVERHEAD_BYTES: usize = 24;

/// Tools whose output format is recognised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Cargo,
    Pytest,
    Tsc,
    Gcc,
    Go,
}

impl Tool {
    const ALL: [Self; 5] = [Self::Cargo, Self::Pytest, Self::Tsc, Self::Gcc, Self::Go];

    fn name(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Pytest => "pytest",
            Self::Tsc => "tsc",
            Self::Gcc => "gcc",
            Self::Go => "go",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|tool| *tool == self).unwrap_or(0)
    }
}

/// Counts and the first errors of one tool.
#[derive(Debug, Default)]
pub(super) struct Tally {
    seen: bool,
    errors: u64,
    /// Of the errors, the tests that failed; only `pytest` tells them from
    /// the errors outside a test.
    failed: u64,
    warnings: u64,
    listed: Vec<ExecDiagnostic>,
    /// Position in `listed` of each listed cause, by its key.
    index: HashMap<String, usize>,
    /// Hashes of the keys of all causes seen, up to [`MAX_CAUSES_TRACKED`].
    causes: HashSet<u64>,
}

impl Tally {
    /// Notes that the output has the format of the tool, even when it has no
    /// error or warning.
    pub(super) fn recognised(&mut self) {
        self.seen = true;
    }

    /// Counts a warning.
    pub(super) fn warning(&mut self) {
        self.seen = true;
        self.warnings += 1;
    }

    /// Counts an error. The first [`MAX_ERRORS_LISTED`] distinct causes, by
    /// [`cause_key`], are kept with the message of their first error; the same
    /// cause reported again only raises the count of the listed one.
    pub(super) fn error(&mut self, found: ExecDiagnostic) {
        self.seen = true;
        self.errors += 1;
        self.list(found);
    }

    /// Counts a failed test: an error that is also counted as a failure.
    pub(super) fn failure(&mut self, found: ExecDiagnostic) {
        self.seen = true;
        self.errors += 1;
        self.failed += 1;
        self.list(found);
    }

    /// Lists the error unless it is a repetition of a listed one, and notes
    /// its cause.
    fn list(&mut self, mut found: ExecDiagnostic) {
        found.message = one_line(&found.message);
        found.file = found.file.map(|file| one_line(&file));
        let key = cause_key(found.code.as_deref(), &found.message);
        self.note_cause(&key);
        if let Some(&at) = self.index.get(&key)
            && let Some(entry) = self.listed.get_mut(at)
        {
            entry.count = Some(entry.count.unwrap_or(1) + 1);
        } else if self.listed.len() < MAX_ERRORS_LISTED {
            self.index.insert(key, self.listed.len());
            self.listed.push(found);
        }
    }

    /// Notes the cause by the hash of its key while fewer than
    /// [`MAX_CAUSES_TRACKED`] causes are known.
    fn note_cause(&mut self, key: &str) {
        if self.causes.len() < MAX_CAUSES_TRACKED {
            let mut hasher = DefaultHasher::new();
            key.hash(&mut hasher);
            self.causes.insert(hasher.finish());
        }
    }

    /// Number of distinct causes when it exceeds the number of listed errors.
    fn distinct_beyond_listed(&self) -> Option<u64> {
        let distinct = u64::try_from(self.causes.len()).unwrap_or(u64::MAX);
        let listed = u64::try_from(self.listed.len()).unwrap_or(u64::MAX);
        (distinct > listed).then_some(distinct)
    }

    /// Replaces the counts the tool reports itself in a summary line.
    pub(super) fn totals(&mut self, errors: u64, failed: u64, warnings: Option<u64>) {
        self.errors = self.errors.max(errors);
        self.failed = self.failed.max(failed);
        if let Some(warnings) = warnings {
            self.warnings = warnings;
        }
    }
}

/// Collects errors and warnings from the lines of the output.
#[derive(Debug, Default)]
pub(super) struct Collector {
    tallies: [Tally; 5],
    cargo: cargo::State,
    pytest: pytest::State,
}

impl Collector {
    /// Looks at one cleaned line.
    pub(super) fn observe(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        // The tallies are in the order of `Tool::ALL`.
        let [cargo_tally, pytest_tally, tsc_tally, gcc_tally, go_tally] = &mut self.tallies;
        let _ = cargo::observe(&mut self.cargo, cargo_tally, line)
            || pytest::observe(&mut self.pytest, pytest_tally, line)
            || tsc::observe(tsc_tally, line)
            || gcc::observe(gcc_tally, line)
            || go::observe(go_tally, line);
    }

    /// The numbers and the first errors of the tool with the most findings,
    /// or `None` when no known format was seen.
    pub(super) fn finish(mut self) -> Option<ExecDiagnostics> {
        let [cargo_tally, pytest_tally, ..] = &mut self.tallies;
        cargo::finish(&mut self.cargo, cargo_tally);
        pytest::finish(&mut self.pytest, pytest_tally);
        let best = Tool::ALL
            .into_iter()
            .filter(|tool| {
                self.tallies
                    .get(tool.index())
                    .is_some_and(|tally| tally.seen)
            })
            .max_by_key(|tool| {
                let findings = self
                    .tallies
                    .get(tool.index())
                    .map_or(0, |tally| tally.errors + tally.warnings);
                (findings, std::cmp::Reverse(tool.index()))
            })?;
        let tally = std::mem::take(self.tallies.get_mut(best.index())?);
        Some(ExecDiagnostics {
            tool: best.name().to_owned(),
            errors: tally.errors,
            failed: (tally.failed > 0).then_some(tally.failed),
            warnings: tally.warnings,
            distinct_errors: tally.distinct_beyond_listed(),
            first: tally.listed,
        })
    }
}

/// Text of one line of at most [`MAX_FIELD_CHARS`] characters.
fn one_line(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = joined.chars().count();
    if length <= MAX_FIELD_CHARS {
        return joined;
    }
    let kept: String = joined.chars().take(MAX_FIELD_CHARS).collect();
    format!("{kept}\u{2026} [+{} characters]", length - MAX_FIELD_CHARS)
}

/// Bytes of the response one listed error takes.
pub(super) fn entry_bytes(entry: &ExecDiagnostic) -> usize {
    RECORD_OVERHEAD_BYTES
        + entry.message.len()
        + entry.file.as_ref().map_or(0, String::len)
        + entry.code.as_ref().map_or(0, String::len)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The result of the lines of `text`, which must be a recognised format.
    pub(super) fn collect(text: &str) -> ExecDiagnostics {
        let mut collector = Collector::default();
        for line in text.lines() {
            collector.observe(line);
        }
        collector.finish().expect("a format is recognised")
    }

    /// At most ten distinct errors are listed.
    #[test]
    fn lists_at_most_ten_distinct_errors() {
        let mut tally = Tally::default();
        for number in 0..30_u8 {
            let name = [char::from(b'a' + number / 26), char::from(b'a' + number % 26)];
            tally.error(ExecDiagnostic {
                message: format!("problem {}", name.iter().collect::<String>()),
                ..ExecDiagnostic::default()
            });
        }
        assert_eq!((tally.errors, tally.listed.len()), (30, 10));
    }

    #[test]
    fn collapses_the_same_error_reported_in_many_places() {
        let mut tally = Tally::default();
        for line in 1..=5 {
            tally.error(ExecDiagnostic {
                file: Some("a.rs".to_owned()),
                line: Some(line),
                code: Some("E0599".to_owned()),
                message: "no method named `go`".to_owned(),
                ..ExecDiagnostic::default()
            });
        }
        assert_eq!((tally.errors, tally.listed.len()), (5, 1));
        assert_eq!(tally.listed[0].count, Some(5));
    }

    /// Messages that differ in numbers and paths are one cause with a count.
    #[test]
    fn errors_that_differ_in_numbers_and_paths_are_one_cause() {
        let mut tally = Tally::default();
        for line in 1..=30 {
            tally.error(ExecDiagnostic {
                file: Some(format!("src/m{line}.rs")),
                line: Some(line),
                code: Some("E0308".to_owned()),
                message: format!("expected {line} items in src/m{line}.rs:{line}:5"),
                ..ExecDiagnostic::default()
            });
        }
        assert_eq!((tally.errors, tally.listed.len()), (30, 1));
        assert_eq!(tally.listed[0].count, Some(30));
        assert_eq!(tally.distinct_beyond_listed(), None);
    }

    /// Two identifiers between backticks are two causes.
    #[test]
    fn identifiers_in_backticks_are_distinct_causes() {
        let mut tally = Tally::default();
        for name in ["a1", "a2", "a1"] {
            tally.error(ExecDiagnostic {
                message: format!("no method named `{name}`"),
                ..ExecDiagnostic::default()
            });
        }
        assert_eq!((tally.errors, tally.listed.len()), (3, 2));
        assert_eq!(tally.listed[0].count, Some(2));
    }

    /// The number of causes is reported only when it exceeds the listed errors.
    #[test]
    fn the_number_of_distinct_causes_beyond_the_listed_errors_is_reported() {
        let text: String = ('a'..='o')
            .map(|name| {
                format!("error[E0308]: mismatched types of kind {name}\n --> src/{name}.rs:1:1\n")
            })
            .collect();
        let result = collect(&text);
        assert_eq!(result.errors, 15);
        assert_eq!(result.first.len(), MAX_ERRORS_LISTED);
        assert_eq!(result.distinct_errors, Some(15));
        let few = collect("error[E0308]: mismatched types\n --> src/a.rs:1:1\n");
        assert_eq!(few.distinct_errors, None);
    }

    #[test]
    fn long_messages_stay_on_one_line_and_are_marked() {
        let mut tally = Tally::default();
        tally.error(ExecDiagnostic {
            message: "word\n".repeat(100),
            ..ExecDiagnostic::default()
        });
        let text = &tally.listed[0].message;
        assert!(!text.contains('\n') && text.contains("characters]"));
        assert!(text.chars().count() < 230);
    }

    #[test]
    fn plain_text_is_not_recognised() {
        let mut collector = Collector::default();
        collector.observe("hello: world 1:2");
        collector.observe("note: nothing to see");
        assert!(collector.finish().is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
