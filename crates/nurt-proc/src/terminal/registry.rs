// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::registry
// Responsibility:   Table of the jobs of the session that run on a terminal.
// Dependencies:     attachment, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Table of the jobs of the session that run on a terminal.
//!
//! The table belongs to the process. It numbers the jobs from 1 with the
//! lowest free number, as a shell does. The session tells it the numbers of
//! its own background jobs ([`set_foreign_job_numbers`]) and takes care to
//! avoid the numbers of the table, so `%1` names one job only.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::Signal;

use super::attachment::{Attachment, TreeControl};

/// State of a job that runs on a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalJobState {
    /// The program runs.
    Running,
    /// The program is stopped.
    Stopped,
    /// The program ended.
    Done,
}

impl TerminalJobState {
    /// Word of the state as the session shows it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Stopped => "Stopped",
            Self::Done => "Done",
        }
    }
}

/// A job that runs on a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalJob {
    /// Job number, from 1.
    pub number: u32,
    /// Process identifier of the program.
    pub pid: u32,
    /// Command line.
    pub command: String,
    /// State of the job.
    pub state: TerminalJobState,
}

/// A change of state that the session reports at its next prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobNotice {
    /// Job number.
    pub number: u32,
    /// Command line.
    pub command: String,
    /// New state: stopped or done.
    pub state: TerminalJobState,
}

/// How a job left the foreground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForegroundOutcome {
    /// The program ended.
    Finished,
    /// The program stopped and returned the terminal.
    Stopped,
}

#[derive(Default)]
struct Registry {
    used: BTreeSet<u32>,
    foreign: Vec<u32>,
    attachments: Vec<Arc<Attachment>>,
    notices: Vec<JobNotice>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    used: BTreeSet::new(),
    foreign: Vec::new(),
    attachments: Vec::new(),
    notices: Vec::new(),
});

/// Locks the registry.
fn lock() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns the lowest number that is not used.
fn lowest_free(registry: &Registry) -> u32 {
    (1..)
        .find(|number| !registry.used.contains(number) && !registry.foreign.contains(number))
        .unwrap_or(u32::MAX)
}

/// Tells the table the numbers of the jobs the session keeps itself, so that
/// a terminal job does not take one of them. Replaces the earlier list.
pub fn set_foreign_job_numbers(numbers: Vec<u32>) {
    lock().foreign = numbers;
}

/// Adds the attached program `pid` to the table and returns its attachment.
pub(crate) fn register(
    pid: u32,
    command: String,
    job_control: bool,
    control: Arc<dyn TreeControl>,
) -> Arc<Attachment> {
    let mut registry = lock();
    let number = lowest_free(&registry);
    registry.used.insert(number);
    let attachment = Arc::new(Attachment::new(number, pid, command, job_control, control));
    registry.attachments.push(Arc::clone(&attachment));
    attachment
}

/// Removes a job that ended in the foreground.
pub(super) fn forget(number: u32) {
    let mut registry = lock();
    registry.attachments.retain(|item| item.number() != number);
    registry.used.remove(&number);
}

/// Queues the report of a change of state.
pub(super) fn announce(number: u32, command: &str, state: TerminalJobState) {
    lock().notices.push(JobNotice {
        number,
        command: command.to_owned(),
        state,
    });
}

/// The jobs of the table, by number. A job that ended is listed once more
/// and then removed.
#[must_use]
pub fn jobs() -> Vec<TerminalJob> {
    let mut registry = lock();
    let mut listed: Vec<TerminalJob> = registry
        .attachments
        .iter()
        .map(|item| TerminalJob {
            number: item.number(),
            pid: item.pid(),
            command: item.command().to_owned(),
            state: item.job_state(),
        })
        .collect();
    listed.sort_by_key(|job| job.number);
    let done: Vec<u32> = listed
        .iter()
        .filter(|job| job.state == TerminalJobState::Done)
        .map(|job| job.number)
        .collect();
    registry
        .attachments
        .retain(|item| !done.contains(&item.number()));
    for number in done {
        registry.used.remove(&number);
    }
    listed
}

/// Changes of state since the last call: jobs that stopped and jobs that
/// ended without the terminal. Ended jobs leave the table.
#[must_use]
pub fn take_notices() -> Vec<JobNotice> {
    let mut registry = lock();
    let notices = std::mem::take(&mut registry.notices);
    for notice in &notices {
        if notice.state == TerminalJobState::Done {
            registry
                .attachments
                .retain(|item| item.number() != notice.number);
            registry.used.remove(&notice.number);
        }
    }
    notices
}

/// Returns the attachment with the number or the only attachment.
fn find(number: Option<u32>) -> Result<Arc<Attachment>> {
    let registry = lock();
    let found = match number {
        Some(number) => registry
            .attachments
            .iter()
            .find(|item| item.number() == number),
        None => registry
            .attachments
            .iter()
            .filter(|item| !item.is_ended())
            .max_by_key(|item| (item.is_stopped(), item.number())),
    };
    found.cloned().ok_or_else(|| {
        let message = match number {
            Some(number) => format!("no terminal job {number}"),
            None => "no terminal job".to_owned(),
        };
        Error::new(ErrorCode::NotFound, message)
    })
}

/// Gives the terminal to the job `number` (the current job without a number),
/// continues it when it is stopped and waits until it ends or stops again.
///
/// The current job is the newest stopped job, else the newest running one.
///
/// # Errors
///
/// Fails with `E_NOT_FOUND` when no such job exists and with the error of the
/// operating system when a stopped job cannot be continued.
pub fn foreground(number: Option<u32>) -> Result<ForegroundOutcome> {
    let attachment = find(number)?;
    let outcome = attachment.bring_to_foreground()?;
    if outcome == ForegroundOutcome::Finished {
        forget(attachment.number());
    }
    Ok(outcome)
}

/// Continues the job `number` (the current job without a number) without the
/// terminal.
///
/// # Errors
///
/// Fails with `E_NOT_FOUND` when no such job exists and with the error of the
/// operating system when the job cannot be continued.
pub fn background(number: Option<u32>) -> Result<()> {
    find(number)?.send_to_background()
}

/// Asks the job `number` (the current job without a number) to end.
///
/// # Errors
///
/// Fails with `E_NOT_FOUND` when no such job exists and with the error of the
/// operating system when the signal cannot be sent.
pub fn kill(number: Option<u32>) -> Result<()> {
    find(number)?.signal(Signal::Terminate)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Idle;

    impl TreeControl for Idle {
        /// Resumes the process, which has no effect.
        fn resume(&self) -> Result<()> {
            Ok(())
        }

        /// Suspends the process, which has no effect.
        #[cfg(windows)]
        fn suspend(&self) -> Result<()> {
            Ok(())
        }

        /// Sends the signal, which has no effect.
        fn signal(&self, _signal: Signal) -> Result<()> {
            Ok(())
        }
    }

    /// Covers the case: numbers avoid the jobs of the session.
    #[test]
    fn numbers_avoid_the_jobs_of_the_session() {
        let _lock = crate::terminal::TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let before = register(4300, "a".to_owned(), true, Arc::new(Idle));
        set_foreign_job_numbers(vec![before.number() + 1]);
        let after = register(4301, "b".to_owned(), true, Arc::new(Idle));
        assert_ne!(after.number(), before.number() + 1);
        set_foreign_job_numbers(Vec::new());
        before.mark_ended();
        after.mark_ended();
    }

    /// Covers the case: a registered job is listed and removed when it ends in the foreground.
    #[test]
    fn a_registered_job_is_listed_and_removed_when_it_ends_in_the_foreground() {
        let _lock = crate::terminal::TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let attachment = register(4242, "vim notes".to_owned(), true, Arc::new(Idle));
        let number = attachment.number();
        let listed = jobs();
        let job = listed
            .iter()
            .find(|job| job.number == number)
            .expect("the job is listed");
        assert_eq!(job.pid, 4242);
        assert_eq!(job.command, "vim notes");
        assert_eq!(job.state, TerminalJobState::Running);
        attachment.mark_ended();
        // Tests run in parallel and may reuse the freed number at once, so
        // the job is looked for by its process.
        assert!(jobs().iter().all(|job| job.pid != 4242));
    }

    /// Covers the case: a job that ends in the background is announced.
    #[test]
    fn a_job_that_ends_in_the_background_is_announced() {
        let _lock = crate::terminal::TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let attachment = register(4243, "top".to_owned(), true, Arc::new(Idle));
        let number = attachment.number();
        attachment.mark_stopped();
        attachment.send_to_background().expect("continues");
        attachment.mark_ended();
        let notices: Vec<JobNotice> = take_notices()
            .into_iter()
            .filter(|notice| notice.number == number)
            .collect();
        assert_eq!(notices.len(), 2);
        assert_eq!(notices[0].state, TerminalJobState::Stopped);
        assert_eq!(notices[1].state, TerminalJobState::Done);
        assert!(jobs().iter().all(|job| job.pid != 4243));
    }

    /// Covers the case: unknown jobs are reported.
    #[test]
    fn unknown_jobs_are_reported() {
        let error = foreground(Some(u32::MAX - 1)).expect_err("no such job");
        assert_eq!(error.code, ErrorCode::NotFound);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
