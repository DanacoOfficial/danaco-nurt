// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::progress::test
// Responsibility:   Progress of a running test run, read from the output of the framework.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Progress of a running test run, read from the output of the framework.
//!
//! Three frameworks write their results while they run, and the reader counts
//! them as they come: the harness of cargo (a line `test name ... ok`), `go
//! test -json` (an event stream) and the script runners that print the Test
//! Anything Protocol or lines marked `(pass)` and `(fail)`. The other
//! frameworks write their report only when they end (a JUnit file or a JSON
//! file), so for them the progress is the elapsed time and the estimate.
//!
//! The number of all tests is not known to a runner before it starts, so it
//! is taken from the history: the number of tests of the last run of the same
//! command in the same project that passed.

use std::time::Duration;

use nurt_contracts::record::{Progress, TestStatus};
use nurt_contracts::stage::OutputStream;
use nurt_proc::{ToolProgress, ToolProgressReport};

use super::history::Expectation;
use crate::test::Framework;
use crate::test::frameworks::{cargo, custom, go};

/// Phase named in the progress events of a test run.
const PHASE: &str = "tests";

/// Reader of the results a framework writes while it runs.
enum Source {
    /// The framework reports only when it ends.
    Silent,
    /// The harness of cargo.
    Cargo,
    /// `go test -json`.
    Go(go::Stream),
    /// Test Anything Protocol or marked lines.
    Lines,
}

/// Tests that ended, by outcome.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counts {
    /// Tests that passed.
    pub(crate) passed: u64,
    /// Tests that failed.
    pub(crate) failed: u64,
    /// Tests that were skipped or are marked as not yet written.
    pub(crate) skipped: u64,
}

impl Counts {
    /// Tests that ended.
    pub(crate) fn done(self) -> u64 {
        self.passed + self.failed + self.skipped
    }

    /// Adds the status to the counters.
    fn add(&mut self, status: TestStatus) {
        match status {
            TestStatus::Passed => self.passed += 1,
            TestStatus::Failed | TestStatus::Error => self.failed += 1,
            _ => self.skipped += 1,
        }
    }
}

/// Reads the output of a test framework while it runs.
pub(crate) struct TestReader {
    command: String,
    source: Source,
    counts: Counts,
    expected: Expectation,
}

impl TestReader {
    /// Reader of a run of `framework` for the command `command`.
    pub(crate) fn new(command: &str, framework: Framework, expected: Expectation) -> Self {
        let source = match framework {
            Framework::Cargo => Source::Cargo,
            Framework::Go => Source::Go(go::Stream::default()),
            Framework::Npm | Framework::Custom => Source::Lines,
            Framework::Bun | Framework::Vitest | Framework::Jest | Framework::Pytest => {
                Source::Silent
            }
        };
        Self {
            command: command.to_owned(),
            source,
            counts: Counts::default(),
            expected,
        }
    }

    /// Whether the framework reports results while it runs.
    pub(crate) fn counts_tests(&self) -> bool {
        !matches!(self.source, Source::Silent)
    }

    /// The counts and the estimate as the progress record of the run; its
    /// `line` is the counts without times.
    pub(crate) fn progress(&self) -> Progress {
        let mut progress = Progress {
            estimate: self
                .expected
                .estimate
                .and_then(nurt_contracts::value::Duration::from_std),
            ..Progress::default()
        };
        if !self.counts_tests() {
            return progress;
        }
        let counts = self.counts;
        let done = counts.done();
        // A number of tests that the run already passed is out of date.
        let total = self.expected.tests.filter(|total| *total >= done);
        progress.done = Some(done);
        progress.total = total;
        progress.passed = Some(counts.passed);
        progress.failed = Some(counts.failed);
        let line = match total {
            Some(total) => format!("{done}/{total} tests"),
            None if done == 1 => "1 test".to_owned(),
            None => format!("{done} tests"),
        };
        progress.line = if counts.failed > 0 {
            format!("{line} · {} failed", counts.failed)
        } else {
            line
        };
        progress
    }

    /// Returns the status of a test from the line of output.
    fn status_of(&mut self, line: &str) -> Option<TestStatus> {
        match &mut self.source {
            Source::Silent => None,
            Source::Cargo => cargo::line_status(line),
            Source::Go(stream) => stream.observe(line),
            Source::Lines => custom::line_status(line),
        }
    }
}

impl ToolProgress for TestReader {
    /// Observes the lines of the output of the test run.
    fn observe(&mut self, _stream: OutputStream, lines: &[String]) {
        for line in lines {
            if let Some(status) = self.status_of(line) {
                self.counts.add(status);
            }
        }
    }

    /// Returns the progress report of the test run.
    fn report(&self, _elapsed: Duration) -> Option<ToolProgressReport> {
        Some(ToolProgressReport {
            command: self.command.clone(),
            phase: PHASE.to_owned(),
            progress: self.progress(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Converts the text into lines for the tests.
    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    /// Creates the expectation for the tests.
    fn expected(tests: Option<u64>, seconds: Option<u64>) -> Expectation {
        Expectation {
            estimate: seconds.map(Duration::from_secs),
            tests,
        }
    }

    /// Covers the case: cargo results are counted as they come.
    #[test]
    fn cargo_results_are_counted_as_they_come() {
        let mut reader =
            TestReader::new("test.run", Framework::Cargo, expected(Some(118), Some(30)));
        reader.observe(
            OutputStream::Stdout,
            &lines(&[
                "running 3 tests",
                "test a ... ok",
                "test b ... FAILED",
                "test c ... ignored",
                "test d ...",
                "test result: FAILED. 1 passed; 1 failed; 1 ignored",
            ]),
        );
        let progress = reader.progress();
        assert_eq!(progress.done, Some(3));
        assert_eq!(progress.passed, Some(1));
        assert_eq!(progress.failed, Some(1));
        assert_eq!(progress.total, Some(118));
        assert_eq!(progress.line, "3/118 tests · 1 failed");
        assert_eq!(progress.estimate.map(|time| time.as_millis()), Some(30_000));
    }

    /// Covers the case: the total is dropped when the run has more tests than the history.
    #[test]
    fn the_total_is_dropped_when_the_run_has_more_tests_than_the_history() {
        let mut reader = TestReader::new("test.run", Framework::Cargo, expected(Some(1), None));
        reader.observe(
            OutputStream::Stdout,
            &lines(&["test a ... ok", "test b ... ok"]),
        );
        let progress = reader.progress();
        assert_eq!(progress.total, None);
        assert_eq!(progress.line, "2 tests");
    }

    /// Covers the case: go events count subtests and not their parents.
    #[test]
    fn go_events_count_subtests_and_not_their_parents() {
        let mut reader = TestReader::new("test.run", Framework::Go, Expectation::default());
        let event = |action: &str, test: &str| {
            format!(r#"{{"Action":"{action}","Package":"p","Test":"{test}"}}"#)
        };
        reader.observe(
            OutputStream::Stdout,
            &[
                event("run", "TestA"),
                event("run", "TestA/one"),
                event("pass", "TestA/one"),
                event("fail", "TestA/two"),
                event("fail", "TestA"),
                event("pass", "TestB"),
                event("skip", "TestC"),
                r#"{"Action":"fail","Package":"p"}"#.to_owned(),
                "not json".to_owned(),
            ],
        );
        let counts = reader.counts;
        assert_eq!(
            (counts.passed, counts.failed, counts.skipped),
            (2, 1, 1),
            "{counts:?}"
        );
    }

    /// Covers the case: script runners are counted from points and marked lines.
    #[test]
    fn script_runners_are_counted_from_points_and_marked_lines() {
        let mut reader = TestReader::new("test.run", Framework::Custom, Expectation::default());
        reader.observe(
            OutputStream::Stdout,
            &lines(&[
                "1..4",
                "ok 1 - one",
                "not ok 2 - two",
                "    ok 1 - nested",
                "ok 3 - three # SKIP",
                "(pass) four [3.00ms]",
            ]),
        );
        let counts = reader.counts;
        assert_eq!(
            (counts.passed, counts.failed, counts.skipped),
            (2, 1, 1),
            "{counts:?}"
        );
    }

    /// Covers the case: a framework that reports at the end gives only the time.
    #[test]
    fn a_framework_that_reports_at_the_end_gives_only_the_time() {
        let mut reader = TestReader::new("test.run", Framework::Pytest, expected(Some(9), Some(4)));
        reader.observe(OutputStream::Stdout, &lines(&["test a ... ok", "...."]));
        assert!(!reader.counts_tests());
        let progress = reader.progress();
        assert_eq!(progress.done, None);
        assert_eq!(progress.total, None);
        assert_eq!(progress.line, "");
        assert_eq!(progress.estimate.map(|time| time.as_millis()), Some(4000));
        let report = reader.report(Duration::from_secs(1)).unwrap();
        assert_eq!(report.command, "test.run");
        assert_eq!(report.phase, "tests");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
