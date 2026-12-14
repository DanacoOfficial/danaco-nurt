// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::repeat
// Responsibility:   Repetitions of a test run that find the tests whose results differ (`test.run repetitions`).
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Repetitions of a test run that find the tests whose results differ
//! (`test.run repetitions: n`).
//!
//! The command of the framework runs `n` times, one run after another, each
//! within the time limit of a run. The call waits for the runs up to `wait` in
//! all; when the time is over, the run in progress continues as a job that
//! carries the rounds that ended, and its finisher runs the rest of the
//! repetitions and stores the result. The runs are stored as one run: its
//! results are the results of the repetitions merged by the identifier of the
//! test, with the results of the first round in which the test did not pass,
//! and a test that passed in some rounds and failed in others is `unstable`.

use std::collections::HashMap;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{FieldValue, TestResult, TestRunStatus, TestStatus, TestUnstable};
use nurt_contracts::stage::{EffectOutcome, ExecCtx, RecordStream, StageOutput};
use nurt_contracts::value::{Duration as ValueDuration, Record, Value};
use nurt_proc::ToolResult;
use serde::{Deserialize, Serialize};

use super::finish::{Analysis, Finished, analyze, store_run};
use super::launch::{Prepared, RunSpec, Started, spawn, spec_for};
use crate::iface::{EntryKind, verify_store};

/// A run of the command that ended: what the next rounds and the merge need.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Round {
    status: TestRunStatus,
    results: Vec<Record>,
    elapsed_ms: i64,
}

impl Round {
    /// The round of a run with the given analysis.
    fn of(analysis: &Analysis, result: &ToolResult) -> Self {
        Self {
            status: analysis.status,
            results: analysis.results.iter().cloned().map(Record::from).collect(),
            elapsed_ms: result.exec.elapsed.as_millis(),
        }
    }

    /// The results of the round that can be read as test results.
    fn tests(&self) -> impl Iterator<Item = TestResult> + '_ {
        self.results
            .iter()
            .filter_map(|record| TestResult::try_from(record.clone()).ok())
    }
}

/// What the repetitions found, for the header of the run.
pub(super) struct Repeated {
    count: u64,
    unstable: Vec<TestUnstable>,
}

impl Repeated {
    /// Sets `repetitions`, and `unstable` and `flaky` when a test differed.
    pub(super) fn add_to(&self, record: &mut Record) {
        record.set(
            "repetitions",
            Value::Int(i64::try_from(self.count).unwrap_or(i64::MAX)),
        );
        if self.unstable.is_empty() {
            return;
        }
        record.set(
            "flaky",
            Value::Int(i64::try_from(self.unstable.len()).unwrap_or(i64::MAX)),
        );
        let items = self
            .unstable
            .iter()
            .cloned()
            .filter_map(FieldValue::to_field)
            .collect();
        record.set("unstable", Value::List(items));
    }
}

/// Counts of the rounds in which a test passed and failed.
#[derive(Default)]
struct Tally {
    passed: u64,
    failed: u64,
    shown: Option<TestResult>,
}

/// Merges the rounds: the results by identifier, the status of the first round
/// that did not pass, and the tests that passed in some rounds and failed in
/// others.
fn merge(rounds: &[Round]) -> (Vec<TestResult>, TestRunStatus, Vec<TestUnstable>) {
    let mut order: Vec<String> = Vec::new();
    let mut tallies: HashMap<String, Tally> = HashMap::new();
    for case in rounds.iter().flat_map(Round::tests) {
        let failed = matches!(case.status, TestStatus::Failed | TestStatus::Error);
        if !tallies.contains_key(&case.id) {
            order.push(case.id.clone());
        }
        let tally = tallies.entry(case.id.clone()).or_default();
        match case.status {
            TestStatus::Passed => tally.passed += 1,
            _ if failed => tally.failed += 1,
            _ => {}
        }
        let better = tally.shown.is_none()
            || (failed
                && tally.shown.as_ref().is_some_and(|shown| {
                    !matches!(shown.status, TestStatus::Failed | TestStatus::Error)
                }));
        if better {
            tally.shown = Some(case);
        }
    }
    let mut results = Vec::new();
    let mut unstable = Vec::new();
    for id in order {
        let Some(tally) = tallies.remove(&id) else {
            continue;
        };
        if tally.passed > 0 && tally.failed > 0 {
            unstable.push(TestUnstable {
                id,
                passed: tally.passed,
                failed: tally.failed,
            });
        }
        results.extend(tally.shown);
    }
    let status = rounds
        .iter()
        .map(|round| round.status)
        .find(|status| *status != TestRunStatus::Passed)
        .unwrap_or(TestRunStatus::Passed);
    (results, status, unstable)
}

/// Stores the merged rounds as one run and returns its records.
fn finish_rounds(
    ctx: &ExecCtx,
    spec: &RunSpec,
    rounds: &[Round],
    last: &ToolResult,
) -> Result<Finished> {
    let (results, status, unstable) = merge(rounds);
    let total: i64 = rounds.iter().map(|round| round.elapsed_ms).sum();
    let mut result = last.clone();
    result.exec.elapsed = ValueDuration::from_millis(total);
    let analysis = Analysis {
        results,
        status,
        coverage: None,
        repeated: Some(Repeated {
            count: u64::try_from(rounds.len()).unwrap_or(u64::MAX),
            unstable,
        }),
    };
    store_run(ctx, spec, &result, analysis)
}

/// Runs the command `repetitions` times, one run after another.
///
/// # Errors
///
/// Fails like a single run: `E_EXTERNAL_MISSING` when the test program is not
/// installed and `E_OUTPUT_PARSE` when the output of a run cannot be read.
pub(super) fn execute<'a>(ctx: &ExecCtx, prepared: &Prepared) -> Result<EffectOutcome<'a>> {
    let run_id = verify_store().next_id(ctx, EntryKind::TestRun)?;
    let base = spec_for(ctx, prepared, run_id)?;
    let wanted = base.repetitions as usize;
    let began = ctx.clock().monotonic();
    let mut rounds: Vec<Round> = Vec::new();
    let mut last: Option<ToolResult> = None;
    while rounds.len() < wanted {
        let mut spec = base.clone();
        spec.rounds.clone_from(&rounds);
        let elapsed = ctx.clock().monotonic().saturating_sub(began);
        let left = prepared
            .request
            .wait
            .map(|wait: Duration| wait.saturating_sub(elapsed));
        match spawn(ctx, spec, left, None)? {
            Started::Finished(spec, result) => {
                rounds.push(Round::of(&analyze(ctx, &spec, &result)?, &result));
                last = Some(*result);
            }
            Started::Background(job) => {
                let output = StageOutput::records(RecordStream::once(Record::from(*job)));
                let mut outcome = EffectOutcome::new(output);
                outcome.detached = true;
                return Ok(outcome);
            }
        }
    }
    let last = last.ok_or_else(|| Error::new(ErrorCode::Internal, "no repetition ran"))?;
    let finished = finish_rounds(ctx, &base, &rounds, &last)?;
    let output = StageOutput::records(RecordStream::from_records(finished.items))
        .with_header(finished.header);
    Ok(EffectOutcome::new(output))
}

/// Finishes the repetitions of a run whose round continued as a job: the round
/// that ended, then the rounds that are left, without a limit of the waiting
/// time.
///
/// # Errors
///
/// Fails like [`execute`], and with `E_INTERNAL` when a round continues in the
/// background after an unlimited wait.
pub(super) fn finish_job(ctx: &ExecCtx, spec: RunSpec, result: &ToolResult) -> Result<Finished> {
    let wanted = spec.repetitions as usize;
    let mut rounds = spec.rounds.clone();
    rounds.push(Round::of(&analyze(ctx, &spec, result)?, result));
    let mut last = result.clone();
    while rounds.len() < wanted {
        let mut next = spec.clone();
        next.rounds.clone_from(&rounds);
        match spawn(ctx, next, None, None)? {
            Started::Finished(done, ended) => {
                rounds.push(Round::of(&analyze(ctx, &done, &ended)?, &ended));
                last = *ended;
            }
            Started::Background(_) => {
                return Err(Error::new(
                    ErrorCode::Internal,
                    "a repetition was left running after an unlimited wait",
                ));
            }
        }
    }
    finish_rounds(ctx, &spec, &rounds, &last)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Result of a test with the status.
    fn case(id: &str, status: TestStatus, message: Option<&str>) -> TestResult {
        TestResult {
            id: id.to_owned(),
            name: id.to_owned(),
            status,
            message: message.map(str::to_owned),
            ..TestResult::default()
        }
    }

    /// Round with the given results and status.
    fn round(status: TestRunStatus, results: Vec<TestResult>) -> Round {
        Round {
            status,
            results: results.into_iter().map(Record::from).collect(),
            elapsed_ms: 10,
        }
    }

    /// A test that passed in one round and failed in another is unstable, and
    /// the result shown is the failure of the first round that failed.
    #[test]
    fn a_test_with_different_results_is_unstable() {
        let rounds = [
            round(
                TestRunStatus::Passed,
                vec![
                    case("a", TestStatus::Passed, None),
                    case("b", TestStatus::Passed, None),
                ],
            ),
            round(
                TestRunStatus::Failed,
                vec![
                    case("a", TestStatus::Failed, Some("boom")),
                    case("b", TestStatus::Passed, None),
                ],
            ),
            round(
                TestRunStatus::Failed,
                vec![
                    case("a", TestStatus::Failed, Some("later")),
                    case("b", TestStatus::Passed, None),
                ],
            ),
        ];
        let (results, status, unstable) = merge(&rounds);
        assert_eq!(status, TestRunStatus::Failed);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].message.as_deref(), Some("boom"));
        assert_eq!(unstable.len(), 1);
        assert_eq!(unstable[0].id, "a");
        assert_eq!((unstable[0].passed, unstable[0].failed), (1, 2));
    }

    /// Rounds that all passed, or that all failed the same test, have no
    /// unstable test.
    #[test]
    fn equal_rounds_have_no_unstable_test() {
        let passed = round(
            TestRunStatus::Passed,
            vec![case("a", TestStatus::Passed, None)],
        );
        let (_, status, unstable) = merge(&[passed.clone(), passed]);
        assert_eq!(status, TestRunStatus::Passed);
        assert!(unstable.is_empty());
        let failed = round(
            TestRunStatus::Failed,
            vec![case("a", TestStatus::Failed, None)],
        );
        let (_, status, unstable) = merge(&[failed.clone(), failed]);
        assert_eq!(status, TestRunStatus::Failed);
        assert!(unstable.is_empty());
    }

    /// A test that ran in some rounds only is kept, and a round survives the
    /// trip through the data of a job.
    #[test]
    fn tests_of_some_rounds_are_kept_and_a_round_is_stored_as_data() {
        let first = round(
            TestRunStatus::Passed,
            vec![case("a", TestStatus::Passed, None)],
        );
        let second = round(
            TestRunStatus::Passed,
            vec![case("b", TestStatus::Passed, None)],
        );
        let stored = serde_json::to_value(vec![first, second]).unwrap();
        let rounds: Vec<Round> = serde_json::from_value(stored).unwrap();
        let (results, _, unstable) = merge(&rounds);
        let ids: Vec<&str> = results.iter().map(|case| case.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(unstable.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
