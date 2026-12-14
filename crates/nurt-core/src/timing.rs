// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::timing
// Responsibility:   Durations of the runs of a session and the growth of a run over the one before it.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Durations of the runs of a session.
//!
//! The facts of a session keep the duration of the last [`MAX_TIMINGS`] calls
//! that ran a program or a check ([`TIMED_KINDS`]), read from the field
//! `elapsed` of the record of the run. A run that takes at least
//! [`GROWTH_PERCENT`] percent longer than the earlier run of the same kind,
//! and at least [`MIN_MILLIS`] milliseconds, is a growth worth a conclusion.

use nurt_contracts::report::Report;
use nurt_contracts::value::Value;
use serde::{Deserialize, Serialize};

/// Largest number of durations kept.
pub const MAX_TIMINGS: usize = 20;

/// Kinds of call whose duration is kept.
pub const TIMED_KINDS: [&str; 5] = [
    "run",
    "test.run",
    "project.check",
    "analyze.check",
    "verify",
];

/// Growth, in percent over the earlier run of the same kind, from which a run
/// gets a conclusion.
pub const GROWTH_PERCENT: u64 = 50;

/// Shortest duration, in milliseconds, of a run that gets a conclusion.
pub const MIN_MILLIS: u64 = 2_000;

/// The duration of one call of the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timing {
    /// Number of the call in the session, from 1.
    pub call: u64,
    /// Kind of the call, as in the report.
    pub kind: String,
    /// Duration in milliseconds.
    pub elapsed_ms: u64,
}

/// The duration of the run that `report` describes, from the field `elapsed`
/// of its record `exec`, `test` or `analysis`.
fn elapsed_ms(report: &Report) -> Option<u64> {
    [&report.exec, &report.test, &report.analysis]
        .into_iter()
        .flatten()
        .find_map(|record| match record.get("elapsed") {
            Some(Value::Duration(duration)) => duration.to_std(),
            _ => None,
        })
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
}

/// The timing of the call number `call`, or `None` when its kind is not timed
/// or its report has no duration.
#[must_use]
pub fn of_report(call: u64, report: &Report) -> Option<Timing> {
    if !TIMED_KINDS.contains(&report.kind.as_str()) {
        return None;
    }
    Some(Timing {
        call,
        kind: report.kind.clone(),
        elapsed_ms: elapsed_ms(report)?,
    })
}

/// Adds the timing of the call number `call` to `timings` when its report has
/// one, and keeps the last [`MAX_TIMINGS`].
pub fn note(timings: &mut Vec<Timing>, call: u64, report: &Report) {
    if let Some(timing) = of_report(call, report) {
        timings.push(timing);
        if timings.len() > MAX_TIMINGS {
            timings.drain(..timings.len() - MAX_TIMINGS);
        }
    }
}

/// How much longer a run took than the earlier run of the same kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Growth {
    /// The earlier run.
    pub earlier: Timing,
    /// Growth in percent, rounded down.
    pub percent: u64,
}

/// The growth of `now` over the latest earlier run of its kind in `before`,
/// when it reaches [`GROWTH_PERCENT`] and the run lasts [`MIN_MILLIS`].
#[must_use]
pub fn growth(before: &[Timing], now: &Timing) -> Option<Growth> {
    let earlier = before.iter().rev().find(|timing| timing.kind == now.kind)?;
    if earlier.elapsed_ms == 0
        || now.elapsed_ms < MIN_MILLIS
        || now.elapsed_ms <= earlier.elapsed_ms
    {
        return None;
    }
    let percent = (now.elapsed_ms - earlier.elapsed_ms).saturating_mul(100) / earlier.elapsed_ms;
    (percent >= GROWTH_PERCENT).then(|| Growth {
        earlier: earlier.clone(),
        percent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A timing of `kind` in the call `call`.
    fn timing(call: u64, kind: &str, elapsed_ms: u64) -> Timing {
        Timing {
            call,
            kind: kind.to_owned(),
            elapsed_ms,
        }
    }

    /// A run that takes at least half as long again as the earlier run of its kind is a growth; a short run, a smaller change and another kind are not.
    #[test]
    fn a_run_that_grew_is_found() {
        let before = [timing(1, "run", 4_000), timing(2, "test.run", 9_000)];
        let found = growth(&before, &timing(3, "run", 6_800)).expect("growth");
        assert_eq!((found.earlier.call, found.percent), (1, 70));
        assert!(growth(&before, &timing(3, "run", 5_900)).is_none());
        assert!(growth(&[timing(1, "run", 400)], &timing(2, "run", 1_500)).is_none());
        assert!(growth(&before, &timing(3, "project.check", 9_000)).is_none());
        assert!(growth(&before, &timing(3, "run", 3_000)).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
