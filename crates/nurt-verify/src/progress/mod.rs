// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::progress
// Responsibility:   Progress and estimated time of the test and analysis commands.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Progress and estimated time of the test and analysis commands.
//!
//! A long check shows what it has done and how long it will take without
//! being asked and without reading the raw output:
//!
//! - `test.run` counts the tests that ended while the framework runs
//!   ([`test::TestReader`]);
//! - `analyze.check` and `analyze.format` report each check or formatter that
//!   ends ([`Tracker`]);
//! - `project.check` reports each step that starts and reads the program of a
//!   step that runs as a job ([`check`]).
//!
//! The estimate is the median of the durations of the last runs of the same
//! command in the same project that passed ([`history`]). The first run has no
//! estimate. Progress goes out as progress events at most once every two
//! seconds and when the share done moved by five percent or more (a test run
//! and the program of a `project.check` step), or once for each check, formatter
//! or step that ends or starts (the numbers of those are small and fixed).

use std::time::Duration;

use nurt_contracts::record::Progress;
use nurt_contracts::stage::{Event, ExecCtx, Progress as StageProgress};
use nurt_contracts::value;

pub(crate) mod check;
pub(crate) mod history;
pub(crate) mod test;
mod track;

pub(crate) use track::Tracker;

/// Emits the progress event of a command: the counts of `progress` and its
/// line with the elapsed time and the estimate.
pub(crate) fn emit(
    ctx: &ExecCtx,
    command: &str,
    phase: &str,
    progress: &Progress,
    elapsed: Duration,
) {
    let shown = value::Duration::from_std(elapsed).unwrap_or(value::Duration::ZERO);
    ctx.emit(Event::Progress(StageProgress {
        command: command.to_owned(),
        phase: phase.to_owned(),
        done: progress.done.unwrap_or(0),
        total: progress.total,
        bytes: None,
        message: Some(progress.describe(shown)),
    }));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
