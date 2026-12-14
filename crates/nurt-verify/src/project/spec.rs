// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::spec
// Responsibility:   Parameters of a running project check and the data a background job keeps to finish it.
// Dependencies:     serde, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parameters of a running project check and the data a background job keeps
//! to finish it.

use std::path::PathBuf;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};

use super::plan::{Plan, PlannedStep};
use super::result::StepResult;

/// Key under which the data of a project check are kept in the data of a job.
pub(crate) const ENVELOPE_KEY: &str = "project_check";

/// Parameters that every step of a check shares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Options {
    /// Run the steps after a failed step too.
    pub(crate) never_stop: bool,
    /// Only files changed in the repository.
    pub(crate) changed_only: bool,
    /// Time limit of one step, in milliseconds.
    pub(crate) timeout_ms: u64,
    /// Diagnostics of the failed step listed in the verdict.
    pub(crate) failures: usize,
    /// Message lines per failed test.
    pub(crate) message_lines: usize,
}

/// A check that is running: everything a job needs to finish it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CheckSpec {
    /// Identifier of the check, for example `ck-4`.
    pub(crate) id: String,
    /// Project directory.
    pub(crate) dir: String,
    /// Planned steps.
    pub(crate) plan: Plan,
    /// Parameters of the steps.
    pub(crate) options: Options,
    /// Earlier check whose diagnostics this one is compared with.
    pub(crate) baseline: Option<String>,
    /// Start time, in nanoseconds since the Unix epoch.
    pub(crate) started_ns: i64,
    /// Outcome of the steps that ended.
    pub(crate) done: Vec<StepResult>,
}

impl CheckSpec {
    /// Returns the planned step at `index`, or `E_INTERNAL` when the plan has no such step.
    pub(crate) fn step(&self, index: usize) -> Result<&PlannedStep> {
        self.plan.steps.get(index).ok_or_else(|| {
            Error::new(
                ErrorCode::Internal,
                format!("the plan of the check has no step {index}"),
            )
        })
    }

    /// Project directory as a path.
    pub(crate) fn dir_path(&self) -> PathBuf {
        PathBuf::from(&self.dir)
    }

    /// Time limit of one step.
    pub(crate) fn timeout(&self) -> Duration {
        Duration::from_millis(self.options.timeout_ms)
    }

    /// Data that a job keeps for its finisher: the check, the step that runs
    /// as the job and, for a test run, the data of the run.
    pub(crate) fn envelope(
        &self,
        index: usize,
        test: Option<serde_json::Value>,
    ) -> serde_json::Value {
        let envelope = Envelope {
            project_check: self.clone(),
            index,
            test,
        };
        serde_json::to_value(envelope).unwrap_or(serde_json::Value::Null)
    }
}

/// Data of a job that runs a step of a check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Envelope {
    /// The check.
    pub(crate) project_check: CheckSpec,
    /// Index of the step that runs as the job.
    pub(crate) index: usize,
    /// Data of the test run, when that step runs the tests.
    pub(crate) test: Option<serde_json::Value>,
}

/// The data of a job as the data of a project check; `None` for the data of
/// another command.
pub(crate) fn envelope_of(data: Option<&serde_json::Value>) -> Option<Envelope> {
    let data = data?;
    data.get(ENVELOPE_KEY)?;
    serde_json::from_value(data.clone()).ok()
}

/// Whether the data of a job are those of a project check.
pub(crate) fn is_check(data: Option<&serde_json::Value>) -> bool {
    data.is_some_and(|value| value.get(ENVELOPE_KEY).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the specification of the check for the tests.
    fn spec() -> CheckSpec {
        CheckSpec {
            id: "ck-2".to_owned(),
            dir: "/work/p".to_owned(),
            plan: Plan {
                project: "go".to_owned(),
                steps: Vec::new(),
            },
            options: Options {
                never_stop: true,
                changed_only: false,
                timeout_ms: 60_000,
                failures: 10,
                message_lines: 5,
            },
            baseline: Some("ck-1".to_owned()),
            started_ns: 42,
            done: vec![StepResult::passed("format")],
        }
    }

    /// Covers the case: the data of a job round trip.
    #[test]
    fn the_data_of_a_job_round_trip() {
        let value = spec().envelope(1, Some(serde_json::json!({"run_id": "run-3"})));
        assert!(is_check(Some(&value)));
        let envelope = envelope_of(Some(&value)).unwrap();
        assert_eq!(envelope.project_check, spec());
        assert_eq!(envelope.index, 1);
        assert_eq!(envelope.test.unwrap()["run_id"], "run-3");
        assert_eq!(spec().timeout(), Duration::from_secs(60));
    }

    /// Covers the case: the data of another command are not a check.
    #[test]
    fn the_data_of_another_command_are_not_a_check() {
        let other = serde_json::json!({"run_id": "run-3"});
        assert!(!is_check(Some(&other)));
        assert!(envelope_of(Some(&other)).is_none());
        assert!(envelope_of(None).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
