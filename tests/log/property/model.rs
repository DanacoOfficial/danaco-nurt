// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           tests/log/property/model.rs
// Responsibility:   Reference model of retention by steps and age, against which the journal is compared after random sequences of operations.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reference model of retention by steps and age, against which the journal
//! is compared after random sequences of operations.
//!
//! An entry expires when at least the step limit of later steps exist, or
//! when its effective age reaches the age limit. The effective age is the
//! larger of the wall clock difference and the running and suspended time
//! since the commit, so a wall clock step back never extends it. Expiry is
//! final: raising a limit restores nothing.
//!
//! The entries of a session that has not ended are exempt from both limits. A
//! session ends when the effective age of its newest entry that has not
//! expired reaches the idle time of the model; with an idle time of zero every
//! session has ended at once and the limits apply to every entry.

#![allow(
    clippy::indexing_slicing,
    reason = "tests index data whose shape they build or check; an index out of range fails the test"
)]
use std::time::Duration;

/// Step of a random sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Overwrite of the small file with the given index.
    Write(u8),
    /// Undo of the newest available entry; itself a step.
    UndoLast,
    /// New session step limit.
    Limit(u32),
    /// Running time in minutes.
    Advance(u16),
    /// Suspension in minutes.
    Suspend(u16),
    /// Wall clock step back in minutes.
    StepBack(u16),
    /// Wall clock step forward in minutes.
    StepForward(u16),
    /// Power off for the given minutes and a new journal instance.
    Restart(u16),
}

/// State of one entry in the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Position of the entry in commit order, from zero.
    pub(crate) index: usize,
    /// Wall clock at commit, in seconds.
    pub(crate) wall_at_commit: i64,
    /// Running and suspended time since the commit, in seconds.
    pub(crate) elapsed: i64,
    /// The entry was undone by a later entry.
    pub(crate) undone: bool,
    /// The entry expired.
    pub(crate) expired: bool,
}

/// Model of the journal of one session.
#[derive(Debug, Clone)]
pub(crate) struct Model {
    steps: u32,
    age: i64,
    /// Time without an operation after which the session has ended, in
    /// seconds; zero ends every session at once.
    idle: i64,
    /// Wall clock as read.
    wall: i64,
    /// Effective wall time: never moves backwards and advances with every
    /// running or suspended minute.
    effective: i64,
    /// The journal has observed the clock at least once. Before the first
    /// observation the effective wall time is the wall clock as read, so a
    /// step back before that point is not remembered.
    observed: bool,
    /// Entries in commit order.
    pub(crate) entries: Vec<Entry>,
}

const SECONDS_PER_MINUTE: i64 = 60;

impl Model {
    /// Model with the given step limit and age limit.
    pub(crate) fn new(steps: u32, age: Duration) -> Self {
        Self {
            steps,
            age: i64::try_from(age.as_secs()).unwrap_or(i64::MAX),
            idle: 0,
            wall: 0,
            effective: 0,
            observed: false,
            entries: Vec::new(),
        }
    }

    /// Model whose session ends after `idle` without an operation.
    pub(crate) fn with_idle(mut self, idle: Duration) -> Self {
        self.idle = i64::try_from(idle.as_secs()).unwrap_or(i64::MAX);
        self
    }

    fn effective_age(&self, entry: &Entry) -> i64 {
        entry.elapsed.max(self.effective - entry.wall_at_commit)
    }

    /// The session has not ended: its newest entry that has not expired is
    /// younger than the idle time.
    fn session_is_active(&self) -> bool {
        self.entries
            .iter()
            .filter(|entry| !entry.expired)
            .map(|entry| self.effective_age(entry))
            .min()
            .is_some_and(|least| least < self.idle)
    }

    fn commit(&mut self) {
        let index = self.entries.len();
        self.entries.push(Entry {
            index,
            wall_at_commit: self.effective,
            elapsed: 0,
            undone: false,
            expired: false,
        });
    }

    fn pass(&mut self, minutes: u16) {
        let seconds = i64::from(minutes) * SECONDS_PER_MINUTE;
        self.wall += seconds;
        self.effective += seconds;
        for entry in &mut self.entries {
            entry.elapsed += seconds;
        }
    }

    fn power_off(&mut self, minutes: u16) {
        self.wall += i64::from(minutes) * SECONDS_PER_MINUTE;
        self.effective = self.effective.max(self.wall);
    }

    fn expire(&mut self) {
        if self.session_is_active() {
            return;
        }
        let total = self.entries.len();
        let steps = usize::try_from(self.steps).unwrap_or(usize::MAX);
        let (wall, age) = (self.effective, self.age);
        for entry in &mut self.entries {
            let later = total - entry.index - 1;
            let effective = entry.elapsed.max(wall - entry.wall_at_commit);
            if later >= steps || effective >= age {
                entry.expired = true;
            }
        }
    }

    /// Index of the newest entry that is neither undone nor expired, and is
    /// not itself an undo.
    pub(crate) fn newest_available(&self, undo_entries: &[usize]) -> Option<usize> {
        self.entries
            .iter()
            .rev()
            .find(|entry| !entry.undone && !entry.expired && !undo_entries.contains(&entry.index))
            .map(|entry| entry.index)
    }

    /// Applies one action; `undo_entries` lists the entries that are undo
    /// entries and is extended by [`Action::UndoLast`]. Returns the undone
    /// entry, if any.
    pub(crate) fn apply(&mut self, action: Action, undo_entries: &mut Vec<usize>) -> Option<usize> {
        let mut undone = None;
        match action {
            Action::Write(_) => self.commit(),
            Action::UndoLast => {
                if let Some(index) = self.newest_available(undo_entries) {
                    self.entries[index].undone = true;
                    undone = Some(index);
                    undo_entries.push(self.entries.len());
                    self.commit();
                }
            }
            Action::Limit(steps) => self.steps = steps,
            Action::Advance(minutes) | Action::Suspend(minutes) => self.pass(minutes),
            Action::Restart(minutes) => self.power_off(minutes),
            Action::StepBack(minutes) => self.wall -= i64::from(minutes) * SECONDS_PER_MINUTE,
            Action::StepForward(minutes) => {
                self.wall += i64::from(minutes) * SECONDS_PER_MINUTE;
                self.effective = self.effective.max(self.wall);
            }
        }
        if !self.observed {
            self.effective = self.wall;
            self.observed = true;
        }
        self.expire();
        undone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_expires_when_the_step_limit_of_later_steps_exists() {
        let mut model = Model::new(3, Duration::from_secs(1800));
        let mut undo = Vec::new();
        for index in 0..4 {
            model.apply(Action::Write(index), &mut undo);
        }
        assert!(model.entries[0].expired);
        assert!(!model.entries[1].expired);
    }

    #[test]
    fn wall_clock_step_back_does_not_extend_age() {
        let mut model = Model::new(30, Duration::from_secs(1800));
        let mut undo = Vec::new();
        model.apply(Action::Write(0), &mut undo);
        model.apply(Action::StepBack(60), &mut undo);
        model.apply(Action::Advance(31), &mut undo);
        assert!(model.entries[0].expired);
    }

    #[test]
    fn a_step_back_before_the_first_observation_is_not_remembered() {
        let mut model = Model::new(30, Duration::from_secs(1800));
        let mut undo = Vec::new();
        model.apply(Action::StepBack(5), &mut undo);
        model.apply(Action::Write(0), &mut undo);
        model.apply(Action::Restart(30), &mut undo);
        assert!(model.entries[0].expired);
    }

    #[test]
    fn a_session_that_has_not_ended_keeps_every_entry() {
        let mut model =
            Model::new(2, Duration::from_secs(1800)).with_idle(Duration::from_secs(7200));
        let mut undo = Vec::new();
        for index in 0..5 {
            model.apply(Action::Write(index), &mut undo);
        }
        model.apply(Action::Advance(90), &mut undo);
        assert!(model.entries.iter().all(|entry| !entry.expired));
    }

    #[test]
    fn the_limits_apply_when_the_session_has_ended() {
        let mut model =
            Model::new(2, Duration::from_secs(1800)).with_idle(Duration::from_secs(7200));
        let mut undo = Vec::new();
        for index in 0..5 {
            model.apply(Action::Write(index), &mut undo);
        }
        model.apply(Action::Advance(120), &mut undo);
        assert!(model.entries.iter().all(|entry| entry.expired));
    }

    #[test]
    fn raising_a_limit_restores_nothing() {
        let mut model = Model::new(30, Duration::from_secs(1800));
        let mut undo = Vec::new();
        for index in 0..5 {
            model.apply(Action::Write(index), &mut undo);
        }
        model.apply(Action::Limit(1), &mut undo);
        model.apply(Action::Limit(30), &mut undo);
        assert_eq!(
            model.entries.iter().filter(|entry| entry.expired).count(),
            4
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
