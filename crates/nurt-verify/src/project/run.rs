// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::run
// Responsibility:   Running of the planned steps in order, the history of checks and the finisher of a check that continues as a job.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Running of the planned steps in order, the history of checks and the
//! finisher of a check that continues as a job.
//!
//! A check runs its steps one after another. When the waiting time of the
//! call ends while a program of a step is still running, that program goes on
//! as a background job and the job also carries the rest of the check: when
//! the program ends, the finisher of the job finishes the step, runs the
//! steps that follow, stores the check and gives its verdict as the final
//! record of the job.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{CheckStepStatus, Job};
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_proc::{JobFinisher, ToolProgress, ToolResult};

use super::diag::compare;
use super::plan::Action;
use super::result::{REASON_AFTER_FAILURE, StepResult, Verdict, conclude};
use super::spec::{CheckSpec, envelope_of, is_check};
use super::steps::{Ran, command_result, finished_test_result, run_step, time_left};
use crate::iface::{EntryKind, StoredEntry, verify_store};
use crate::progress::check as check_progress;

/// Checks of the same directory that are searched for an earlier check.
const HISTORY_DEPTH: usize = 20;

/// Field of a stored key record with the step.
const FIELD_STEP: &str = "step";

/// Field of a stored key record with the key.
const FIELD_KEY: &str = "key";

/// How far a run of the steps got.
pub(crate) enum Progress {
    /// Every step has an outcome in `done`.
    Done,
    /// A step continues as a background job.
    Pending(Box<Job>),
}

/// Runs the steps from `from` on, in order, and records each outcome in
/// `spec.done`.
///
/// `wait` is the waiting time that is left; `None` waits for every program.
/// A step that follows a failed step is skipped, unless the check does not
/// stop at the first failure.
///
/// # Errors
///
/// Fails only when the plan is unusable.
pub(crate) fn run_from(
    ctx: &ExecCtx,
    spec: &mut CheckSpec,
    from: usize,
    wait: Option<Duration>,
) -> Result<Progress> {
    let began = ctx.clock().monotonic();
    for index in from..spec.plan.steps.len() {
        let step = spec.step(index)?;
        let name = step.name.clone();
        let skip = step.skip.clone();
        let stopped = !spec.options.never_stop && spec.done.iter().any(StepResult::is_failure);
        if stopped {
            spec.done
                .push(StepResult::skipped(&name, REASON_AFTER_FAILURE));
            continue;
        }
        if let Some(reason) = skip {
            spec.done.push(StepResult::skipped(&name, &reason));
            continue;
        }
        let left = time_left(wait, ctx.clock().monotonic().saturating_sub(began));
        check_progress::announce(ctx, spec, index);
        match run_step(ctx, spec, index, left)? {
            Ran::Done(result) => spec.done.push(*result),
            Ran::Pending(job) => return Ok(Progress::Pending(job)),
        }
    }
    Ok(Progress::Done)
}

/// Id of the newest check of the directory in the history.
pub(crate) fn latest_check(ctx: &ExecCtx, dir: &str) -> Option<String> {
    let store = verify_store();
    let ids = store.ids(ctx, EntryKind::Check).ok()?;
    ids.into_iter().take(HISTORY_DEPTH).find(|id| {
        store
            .load(ctx, EntryKind::Check, id)
            .ok()
            .flatten()
            .is_some_and(|entry| entry.header.get("cwd").and_then(Value::as_str) == Some(dir))
    })
}

/// Keys of the diagnostics of each step of a stored check.
fn earlier_keys(ctx: &ExecCtx, id: &str) -> HashMap<String, Vec<String>> {
    let mut keys: HashMap<String, Vec<String>> = HashMap::new();
    let Ok(Some(entry)) = verify_store().load(ctx, EntryKind::Check, id) else {
        return keys;
    };
    for record in entry
        .items
        .iter()
        .filter(|record| record.kind == RecordKind::Map)
    {
        let step = record.get(FIELD_STEP).and_then(Value::as_str);
        let key = record.get(FIELD_KEY).and_then(Value::as_str);
        if let (Some(step), Some(key)) = (step, key) {
            keys.entry(step.to_owned())
                .or_default()
                .push(key.to_owned());
        }
    }
    for step in entry
        .items
        .iter()
        .filter(|record| record.kind == RecordKind::CheckStep)
    {
        if let Some(name) = step.get("name").and_then(Value::as_str) {
            keys.entry(name.to_owned()).or_default();
        }
    }
    keys
}

/// Sets `new` and `fixed` of the steps that report diagnostics from the
/// diagnostics of the earlier check.
fn compare_with_earlier(ctx: &ExecCtx, baseline: &str, results: &mut [StepResult]) {
    let earlier = earlier_keys(ctx, baseline);
    for result in results.iter_mut() {
        let ran = matches!(
            result.status,
            CheckStepStatus::Passed | CheckStepStatus::Failed
        );
        let known = earlier.get(&result.name);
        if !ran
            || result.new.is_some()
            || (result.keys.is_empty() && known.is_none_or(Vec::is_empty))
        {
            continue;
        }
        let difference = compare(known.map_or(&[][..], Vec::as_slice), &result.keys);
        result.new = Some(difference.new);
        result.fixed = Some(difference.fixed);
    }
}

fn key_record(step: &str, key: &str) -> Record {
    Record::new(RecordKind::Map)
        .with(FIELD_STEP, Value::Text(step.to_owned()))
        .with(FIELD_KEY, Value::Text(key.to_owned()))
}

/// Stores the check with its steps and the keys of its diagnostics.
fn save(ctx: &ExecCtx, spec: &CheckSpec, results: &[StepResult], verdict: &Verdict) -> Result<()> {
    let mut items: Vec<Record> = verdict.steps.iter().cloned().map(Record::from).collect();
    for result in results {
        items.extend(result.keys.iter().map(|key| key_record(&result.name, key)));
    }
    verify_store().save(
        ctx,
        EntryKind::Check,
        &StoredEntry {
            id: spec.id.clone(),
            header: Record::from(verdict.header.clone()),
            items,
        },
    )
}

/// Compares the finished steps with the earlier check, concludes the check
/// and stores it.
///
/// # Errors
///
/// Fails when the history cannot be written.
pub(crate) fn finalize(ctx: &ExecCtx, spec: &CheckSpec) -> Result<Verdict> {
    let mut results = spec.done.clone();
    if let Some(baseline) = &spec.baseline {
        compare_with_earlier(ctx, baseline, &mut results);
    }
    let verdict = conclude(spec, &results);
    save(ctx, spec, &results, &verdict)?;
    if verdict.header.passed {
        let took = u64::try_from(verdict.header.duration.as_millis()).unwrap_or(0);
        check_progress::record(ctx, spec, Duration::from_millis(took));
    }
    Ok(verdict)
}

/// Finishes a check whose step ran as a background job: the step that ended,
/// the steps that follow, the comparison and the history. The final record of
/// the job is the header of the check.
///
/// # Errors
///
/// Fails with `E_INTERNAL` when the data of the job are not those of a check
/// and when the history cannot be written.
pub(crate) fn finish_job(
    ctx: &ExecCtx,
    result: &ToolResult,
    data: Option<&serde_json::Value>,
) -> Result<Record> {
    let envelope = envelope_of(data).ok_or_else(|| {
        Error::new(
            ErrorCode::Internal,
            "the job has no readable data of a project check",
        )
    })?;
    let mut spec = envelope.project_check;
    let index = envelope.index;
    let ended = match spec
        .plan
        .steps
        .get(index)
        .and_then(|step| step.action.clone())
    {
        Some(Action::Test { .. }) => {
            finished_test_result(ctx, &spec, index, envelope.test.as_ref(), result)
        }
        Some(Action::Command { .. }) => command_result(ctx, &spec, index, result),
        _ => {
            return Err(Error::new(
                ErrorCode::Internal,
                "the step of the job does not run a program",
            ));
        }
    };
    spec.done.push(ended);
    if let Progress::Pending(_) = run_from(ctx, &mut spec, index + 1, None)? {
        return Err(Error::new(
            ErrorCode::Internal,
            "a step of the check was left running after an unlimited wait",
        ));
    }
    Ok(Record::from(finalize(ctx, &spec)?.header))
}

/// Finisher that finishes the jobs of project checks and leaves every other
/// job to the finisher of its tool kind.
struct CheckAware {
    other: Arc<dyn JobFinisher>,
}

impl JobFinisher for CheckAware {
    fn progress(
        &self,
        ctx: &ExecCtx,
        data: Option<&serde_json::Value>,
    ) -> Option<Box<dyn ToolProgress>> {
        let Some(envelope) = envelope_of(data) else {
            return self.other.progress(ctx, data);
        };
        let tests = envelope
            .test
            .as_ref()
            .and_then(|data| crate::stage::test::reader_of(ctx, data));
        Some(check_progress::reader(ctx, &envelope, tests))
    }

    fn finish(
        &self,
        ctx: &ExecCtx,
        result: &ToolResult,
        data: Option<&serde_json::Value>,
    ) -> Result<Record> {
        if is_check(data) {
            finish_job(ctx, result, data)
        } else {
            self.other.finish(ctx, result, data)
        }
    }
}

/// Finisher for a tool kind: project checks first, `other` for the rest.
pub(crate) fn check_aware(other: Arc<dyn JobFinisher>) -> Arc<dyn JobFinisher> {
    Arc::new(CheckAware { other })
}

#[cfg(test)]
mod tests {
    use nurt_contracts::record::Exec;

    use super::*;
    use crate::project::plan::{Plan, PlannedStep};
    use crate::project::spec::Options;
    use crate::stage::test::support::ctx;

    fn command_step(name: &str, program: &str) -> PlannedStep {
        PlannedStep {
            name: name.to_owned(),
            action: Some(Action::Command {
                argv: vec![program.to_owned()],
                parser: "rustc".to_owned(),
            }),
            skip: None,
        }
    }

    fn spec(never_stop: bool, dir: &std::path::Path) -> CheckSpec {
        CheckSpec {
            id: "ck-1".to_owned(),
            dir: dir.to_string_lossy().into_owned(),
            plan: Plan {
                project: "cargo".to_owned(),
                steps: vec![
                    command_step("build", "cargo"),
                    command_step("lint", "nurt-no-such-program-for-the-test"),
                ],
            },
            options: Options {
                never_stop,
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

    fn ended(stdout: &str, exit_code: i64) -> ToolResult {
        ToolResult {
            exec: Exec {
                stdout: stdout.to_owned(),
                exit_code,
                ..Exec::default()
            },
            stdout_file: None,
            stderr_file: None,
            op: None,
        }
    }

    fn statuses(header: &Record) -> Vec<(String, String)> {
        let Some(Value::List(steps)) = header.get("steps") else {
            return Vec::new();
        };
        steps
            .iter()
            .filter_map(|step| {
                let Value::Map(fields) = step else {
                    return None;
                };
                Some((
                    fields.get("name")?.as_str()?.to_owned(),
                    fields.get("status")?.as_str()?.to_owned(),
                ))
            })
            .collect()
    }

    #[test]
    fn a_job_that_ends_with_a_failed_step_skips_the_rest_and_stores_the_verdict() {
        let state = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path());
        let spec = spec(false, project.path());
        let data = spec.envelope(0, None);
        let result = ended("src/a.rs:12:5: error[E0308]: mismatched types\n", 101);
        let header = finish_job(&ctx, &result, Some(&data)).unwrap();
        assert_eq!(header.kind, RecordKind::CheckRun);
        assert_eq!(header.get("passed").and_then(Value::as_bool), Some(false));
        assert_eq!(
            header.get("failed_step").and_then(Value::as_str),
            Some("build")
        );
        assert_eq!(
            statuses(&header),
            [
                ("build".to_owned(), "failed".to_owned()),
                ("lint".to_owned(), "skipped".to_owned())
            ]
        );
        let stored = verify_store()
            .load(&ctx, EntryKind::Check, "ck-1")
            .unwrap()
            .unwrap();
        assert_eq!(stored.header, header);
        assert_eq!(latest_check(&ctx, &spec.dir).as_deref(), Some("ck-1"));
    }

    #[test]
    fn a_job_continues_with_the_steps_after_it_when_the_check_does_not_stop() {
        let state = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path());
        let data = spec(true, project.path()).envelope(0, None);
        let header = finish_job(&ctx, &ended("", 0), Some(&data)).unwrap();
        assert_eq!(
            header.get("passed").and_then(Value::as_bool),
            Some(false),
            "the step whose program is missing did not run"
        );
        assert_eq!(
            header.get("status").and_then(Value::as_str),
            Some("incomplete")
        );
        let statuses = statuses(&header);
        assert_eq!(statuses[0].1, "passed");
        assert_eq!(statuses[1], ("lint".to_owned(), "skipped".to_owned()));
    }

    #[test]
    fn the_finisher_of_another_command_is_left_to_its_own_finisher() {
        struct Marker;
        impl JobFinisher for Marker {
            fn finish(
                &self,
                _ctx: &ExecCtx,
                _result: &ToolResult,
                _data: Option<&serde_json::Value>,
            ) -> Result<Record> {
                Ok(Record::new(RecordKind::TestRun))
            }
        }
        let state = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path());
        let finisher = check_aware(Arc::new(Marker));
        let other = serde_json::json!({"run_id": "run-1"});
        let record = finisher.finish(&ctx, &ended("", 0), Some(&other)).unwrap();
        assert_eq!(record.kind, RecordKind::TestRun);
        let broken = serde_json::json!({ "project_check": 5 });
        assert!(finisher.finish(&ctx, &ended("", 0), Some(&broken)).is_err());
    }

    #[test]
    fn steps_before_the_resumed_one_keep_their_outcome() {
        let state = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let ctx = ctx(state.path());
        let mut spec = spec(false, project.path());
        spec.done.push(StepResult::passed("format"));
        spec.plan.steps.insert(
            0,
            command_step("format", "nurt-no-such-program-for-the-test"),
        );
        let data = spec.envelope(1, None);
        let header = finish_job(&ctx, &ended("", 0), Some(&data)).unwrap();
        let names: Vec<String> = statuses(&header)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["format", "build", "lint"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
