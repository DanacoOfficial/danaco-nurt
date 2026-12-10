// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::progress::track
// Responsibility:   Progress of a command that does its work in the calling process, unit by unit.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Progress of a command that does its work in the calling process, unit by
//! unit: the checks of `analyze.check` and the formatters of `analyze.format`.
//!
//! The units of one command run are few and fixed, so an event for each unit
//! that ends does not flood the client. Units may end on several threads.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use nurt_contracts::record::Progress;
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value;

use super::history::{self, Key};

/// Counts the units of a command run and reports them.
pub(crate) struct Tracker {
    command: &'static str,
    unit: &'static str,
    key: Key,
    began: Duration,
    estimate: Option<Duration>,
    planned: AtomicU64,
    finished: AtomicU64,
}

impl Tracker {
    /// Starts counting the units (`unit` in the plural, for example `checks`)
    /// of a run of `command` with `tool` in `dir`.
    pub(crate) fn start(
        ctx: &ExecCtx,
        command: &'static str,
        unit: &'static str,
        tool: &str,
        dir: &str,
    ) -> Self {
        let key = Key::new(command, tool, dir);
        Self {
            command,
            unit,
            estimate: history::expect(ctx, &key).estimate,
            key,
            began: ctx.clock().monotonic(),
            planned: AtomicU64::new(0),
            finished: AtomicU64::new(0),
        }
    }

    /// Adds units that will run.
    pub(crate) fn plan(&self, count: usize) {
        self.planned
            .fetch_add(u64::try_from(count).unwrap_or(u64::MAX), Ordering::SeqCst);
    }

    /// Time since the start.
    pub(crate) fn elapsed(&self, ctx: &ExecCtx) -> Duration {
        ctx.clock().monotonic().saturating_sub(self.began)
    }

    /// Reports that a unit ended: `label` names it, for example `lint`.
    pub(crate) fn done(&self, ctx: &ExecCtx, label: &str) {
        let done = self.finished.fetch_add(1, Ordering::SeqCst) + 1;
        let total = self.planned.load(Ordering::SeqCst).max(done);
        let progress = Progress {
            line: format!("{label} {done}/{total} {}", self.unit),
            done: Some(done),
            total: Some(total),
            estimate: self.estimate.and_then(value::Duration::from_std),
            ..Progress::default()
        };
        super::emit(ctx, self.command, self.unit, &progress, self.elapsed(ctx));
    }

    /// Ends the run: a run that passed is added to the history of its key.
    pub(crate) fn finish(&self, ctx: &ExecCtx, passed: bool) {
        if passed {
            history::record(ctx, &self.key, self.elapsed(ctx), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::test::support::ctx_with_events;

    /// Covers the case: each unit that ends is reported with the estimate of the history.
    #[test]
    fn each_unit_that_ends_is_reported_with_the_estimate_of_the_history() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, events) = ctx_with_events(dir.path());
        let first = Tracker::start(&ctx, "analyze.check", "checks", "lint", "/home/user/app");
        first.plan(2);
        first.done(&ctx, "lint");
        first.done(&ctx, "types");
        first.finish(&ctx, true);

        let second = Tracker::start(&ctx, "analyze.check", "checks", "lint", "/home/user/app");
        second.plan(2);
        second.done(&ctx, "lint");

        assert_eq!(
            events.progress_messages(),
            [
                "lint 1/2 checks · elapsed 0s",
                "types 2/2 checks · elapsed 0s",
                "lint 1/2 checks · elapsed 0s · est. 0s",
            ]
        );
    }

    /// Covers the case: a run that did not pass is not added to the history.
    #[test]
    fn a_run_that_did_not_pass_is_not_added_to_the_history() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _events) = ctx_with_events(dir.path());
        let run = Tracker::start(
            &ctx,
            "analyze.format",
            "formatters",
            "all",
            "/home/user/app",
        );
        run.finish(&ctx, false);
        let key = Key::new("analyze.format", "all", "/home/user/app");
        assert_eq!(history::expect(&ctx, &key), history::Expectation::default());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
