// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::progress::check
// Responsibility:   Progress of a project check: the step that runs and the program of a step that runs as a job.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Progress of a project check: the step that runs and the program of a step
//! that runs as a job.
//!
//! The line of a check names the step and its place among the steps of the
//! plan, for example `project.check step 2/4 build`. A step that runs a test
//! framework adds the counts of the tests. The time shown with the line is the
//! time since the start of the check, and the estimate is the median of the
//! last checks of the same project that passed.

use std::time::Duration;

use nurt_contracts::record::Progress;
use nurt_contracts::stage::{ExecCtx, OutputStream};
use nurt_contracts::value::{self, Instant};
use nurt_proc::{ToolProgress, ToolProgressReport};

use super::history::{self, Key};
use super::test::TestReader;
use crate::project::spec::{CheckSpec, Envelope};

/// Command of the events of a check.
const COMMAND: &str = "project.check";

/// Phase of the events of a check.
const PHASE: &str = "step";

/// Key of the history of a check: the kind of project and its directory.
pub(crate) fn key(spec: &CheckSpec) -> Key {
    Key::new(COMMAND, &spec.plan.project, &spec.dir)
}

/// Adds the duration of a check that passed to the history.
pub(crate) fn record(ctx: &ExecCtx, spec: &CheckSpec, took: Duration) {
    history::record(ctx, &key(spec), took, None);
}

/// Estimated time of a check from the history.
fn estimate_of(ctx: &ExecCtx, spec: &CheckSpec) -> Option<value::Duration> {
    history::expect(ctx, &key(spec))
        .estimate
        .and_then(value::Duration::from_std)
}

/// Progress of the step `index`, with the line of the test run when the step
/// runs one.
fn progress_of(
    spec: &CheckSpec,
    index: usize,
    estimate: Option<value::Duration>,
    tests: Option<&Progress>,
) -> Progress {
    let steps = spec.plan.steps.len();
    let name = spec
        .plan
        .steps
        .get(index)
        .map_or("", |step| step.name.as_str());
    let label = format!("{COMMAND} step {}/{steps} {name}", index + 1);
    let line = match tests {
        Some(tests) if !tests.line.is_empty() => format!("{label} · {}", tests.line),
        _ => label,
    };
    Progress {
        line,
        done: Some(u64::try_from(index).unwrap_or(u64::MAX)),
        total: Some(u64::try_from(steps).unwrap_or(u64::MAX)),
        passed: tests.and_then(|tests| tests.passed),
        failed: tests.and_then(|tests| tests.failed),
        estimate,
        begun: Some(Instant::from_unix_nanos(spec.started_ns)),
        ..Progress::default()
    }
}

/// Time since the start of the check.
fn elapsed(ctx: &ExecCtx, spec: &CheckSpec) -> Duration {
    let now = i64::try_from(ctx.clock().now().0).unwrap_or(0);
    Duration::from_nanos(u64::try_from(now.saturating_sub(spec.started_ns)).unwrap_or(0))
}

/// Emits the progress event of a step that starts.
pub(crate) fn announce(ctx: &ExecCtx, spec: &CheckSpec, index: usize) {
    let progress = progress_of(spec, index, estimate_of(ctx, spec), None);
    super::emit(ctx, COMMAND, PHASE, &progress, elapsed(ctx, spec));
}

/// Reader of the program of a step that runs as a job.
struct CheckReader {
    spec: CheckSpec,
    index: usize,
    estimate: Option<value::Duration>,
    tests: Option<TestReader>,
}

impl ToolProgress for CheckReader {
    /// Observes the lines of the output of the check.
    fn observe(&mut self, stream: OutputStream, lines: &[String]) {
        if let Some(tests) = self.tests.as_mut() {
            tests.observe(stream, lines);
        }
    }

    /// Returns the progress report of the check.
    fn report(&self, _elapsed: Duration) -> Option<ToolProgressReport> {
        let tests = self.tests.as_ref().map(TestReader::progress);
        Some(ToolProgressReport {
            command: COMMAND.to_owned(),
            phase: PHASE.to_owned(),
            progress: progress_of(&self.spec, self.index, self.estimate, tests.as_ref()),
        })
    }
}

/// Reader of the progress of the step that the data of a job name.
pub(crate) fn reader(
    ctx: &ExecCtx,
    envelope: &Envelope,
    tests: Option<TestReader>,
) -> Box<dyn ToolProgress> {
    let spec = envelope.project_check.clone();
    let estimate = estimate_of(ctx, &spec);
    Box::new(CheckReader {
        spec,
        index: envelope.index,
        estimate,
        tests,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::plan::{Action, Plan, PlannedStep};
    use crate::project::spec::Options;
    use crate::stage::test::support::ctx_with_events;
    use crate::test::Framework;

    /// Creates the specification of the check for the tests.
    fn spec() -> CheckSpec {
        let step = |name: &str| PlannedStep {
            name: name.to_owned(),
            action: Some(Action::Format),
            skip: None,
        };
        CheckSpec {
            id: "ck-1".to_owned(),
            dir: "/home/user/app".to_owned(),
            plan: Plan {
                project: "cargo".to_owned(),
                steps: vec![step("format"), step("build"), step("lint"), step("test")],
            },
            options: Options {
                never_stop: false,
                changed_only: false,
                timeout_ms: 60_000,
                failures: 10,
                message_lines: 5,
            },
            baseline: None,
            started_ns: 0,
            done: Vec::new(),
        }
    }

    /// Covers the case: a step that starts is announced with its place in the plan.
    #[test]
    fn a_step_that_starts_is_announced_with_its_place_in_the_plan() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, events) = ctx_with_events(dir.path());
        announce(&ctx, &spec(), 1);
        assert_eq!(
            events.progress_messages(),
            ["project.check step 2/4 build · elapsed 0s"]
        );
    }

    /// Covers the case: the estimate of a check comes from the checks that passed.
    #[test]
    fn the_estimate_of_a_check_comes_from_the_checks_that_passed() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, events) = ctx_with_events(dir.path());
        record(&ctx, &spec(), Duration::from_secs(40));
        record(&ctx, &spec(), Duration::from_secs(20));
        announce(&ctx, &spec(), 0);
        assert_eq!(
            events.progress_messages(),
            ["project.check step 1/4 format · elapsed 0s · est. 30s"]
        );
    }

    /// Covers the case: a test step adds the counts of the tests.
    #[test]
    fn a_test_step_adds_the_counts_of_the_tests() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _events) = ctx_with_events(dir.path());
        let envelope = Envelope {
            project_check: spec(),
            index: 3,
            test: None,
        };
        let mut tests = TestReader::new(
            "test.run",
            Framework::Cargo,
            history::Expectation::default(),
        );
        tests.observe(
            OutputStream::Stdout,
            &["test a ... ok".to_owned(), "test b ... FAILED".to_owned()],
        );
        let mut reader = reader(&ctx, &envelope, Some(tests));
        reader.observe(OutputStream::Stdout, &["test c ... ok".to_owned()]);
        let report = reader.report(Duration::from_secs(1)).unwrap();
        assert_eq!(report.command, "project.check");
        assert_eq!(
            report.progress.line,
            "project.check step 4/4 test · 3 tests · 1 failed"
        );
        assert_eq!(report.progress.done, Some(3));
        assert_eq!(report.progress.total, Some(4));
        assert_eq!(report.progress.failed, Some(1));
        assert!(report.progress.begun.is_some());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
