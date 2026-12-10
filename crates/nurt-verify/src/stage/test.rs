// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test
// Responsibility:   The `test.run`, `test.failed`, `test.show` and `test.list` commands.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `test.run`, `test.failed`, `test.show` and `test.list` commands.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::Job;
use nurt_contracts::stage::{ExecCtx, StageImpl};
use nurt_contracts::value::Record;
use nurt_proc::{JobFinisher, ToolResult};

mod args;
mod causes;
mod details;
mod failed;
mod finish;
mod launch;
mod list;
mod output;
mod run;
mod repeat;
mod request;
mod reuse;
mod run_spec;
mod selection;
mod show;
#[cfg(test)]
pub(crate) mod support;
#[cfg(test)]
mod tests;

/// Returns the stages of the test commands.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![
        Arc::new(run::TestRun),
        Arc::new(failed::TestFailed),
        Arc::new(show::TestShow),
        Arc::new(list::TestList),
    ]
}

/// Finisher of test runs that continue in the background.
pub(crate) fn job_finisher() -> Arc<dyn JobFinisher> {
    Arc::new(finish::TestFinisher)
}

/// Reader of the progress of the test run whose data a job kept; `None` when
/// the data are not those of a test run.
pub(crate) fn reader_of(
    ctx: &ExecCtx,
    data: &serde_json::Value,
) -> Option<crate::progress::test::TestReader> {
    let spec: launch::RunSpec = serde_json::from_value(data.clone()).ok()?;
    let framework = crate::test::Framework::from_name(&spec.framework)
        .unwrap_or(crate::test::Framework::Custom);
    let expected = crate::progress::history::expect(ctx, &spec.history_key());
    Some(crate::progress::test::TestReader::new(
        "test.run", framework, expected,
    ))
}

/// What a project check asks of a test run.
pub(crate) struct CheckTestRequest {
    /// Project directory.
    pub(crate) dir: PathBuf,
    /// Command that replaces the command of the detected framework.
    pub(crate) command: Option<Vec<String>>,
    /// Time limit of the run.
    pub(crate) timeout: Duration,
    /// Time to wait for the framework; `None` waits until it ends.
    pub(crate) wait: Option<Duration>,
    /// Failed tests reported in detail.
    pub(crate) failures: usize,
    /// Message lines per failed test.
    pub(crate) message_lines: usize,
}

/// Records of a finished test run.
pub(crate) struct CheckTest {
    /// Header record (`test_run`).
    pub(crate) header: Record,
    /// Records of the failed tests that the shape of the run keeps.
    pub(crate) items: Vec<Record>,
}

/// A test run started for a project check.
pub(crate) enum CheckLaunch {
    /// The framework ended and the run is finished and stored.
    Finished(CheckTest),
    /// The framework continues in the background.
    Background(Box<Job>),
}

/// Starts a test run for a project check and, when the framework ends within
/// the waiting time, finishes and stores the run.
///
/// `wrap` changes the data that the job of a background run keeps for its
/// finisher.
///
/// # Errors
///
/// Fails with `E_TEST_NO_FRAMEWORK` when the project has no recognised
/// framework and no command was given, and with `E_EXTERNAL_MISSING` when
/// the test program is not installed.
pub(crate) fn run_for_check(
    ctx: &ExecCtx,
    request: CheckTestRequest,
    wrap: &dyn Fn(serde_json::Value) -> serde_json::Value,
) -> Result<CheckLaunch> {
    let shape = launch::Shape {
        failures: request.failures,
        message_lines: request.message_lines,
        slowest: 0,
    };
    let prepared = launch::prepare(launch::Request {
        dir: request.dir,
        framework: None,
        targets: Vec::new(),
        filter: None,
        bail: false,
        only: Vec::new(),
        command: request.command,
        coverage: false,
        coverage_file: None,
        timeout: request.timeout,
        wait: request.wait,
        shape,
        retry_of: None,
        modes: launch::Modes::default(),
    })?;
    Ok(
        match launch::start(ctx, &prepared, request.wait, Some(wrap))? {
            launch::Started::Finished(spec, result) => {
                let finished = finish::finish(ctx, &spec, &result)?;
                CheckLaunch::Finished(CheckTest {
                    header: finished.header,
                    items: finished.items,
                })
            }
            launch::Started::Background(job) => CheckLaunch::Background(job),
        },
    )
}

/// Finishes the test run of a background job from the data the job kept.
///
/// # Errors
///
/// Fails with `E_INTERNAL` when the data are not those of a test run and
/// with `E_OUTPUT_PARSE` when the output of the framework cannot be read.
pub(crate) fn finish_for_check(
    ctx: &ExecCtx,
    data: &serde_json::Value,
    result: &ToolResult,
) -> Result<CheckTest> {
    let spec: launch::RunSpec = serde_json::from_value(data.clone()).map_err(|failure| {
        Error::new(
            ErrorCode::Internal,
            format!("the test run data are not readable: {failure}"),
        )
    })?;
    let finished = finish::finish(ctx, &spec, result)?;
    Ok(CheckTest {
        header: finished.header,
        items: finished.items,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
