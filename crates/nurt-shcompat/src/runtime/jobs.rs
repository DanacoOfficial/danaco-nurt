// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::jobs
// Responsibility:   The table of jobs and the statuses of reaped processes.
// Dependencies:     sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The table of jobs and the statuses of reaped processes.

use std::collections::HashMap;

use super::sys::{self, ChildState, Pid};

/// Largest number of statuses of finished processes that the table keeps.
const MAX_KEPT_STATUSES: usize = 4096;

/// The state of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobState {
    /// At least one process of the job runs.
    Running,
    /// The job is stopped by this signal.
    Stopped(i32),
    /// Every process ended; the status is that of the last process.
    Done(i32),
}

/// A job: a pipeline or a command that runs in the background.
#[derive(Debug, Clone)]
pub(crate) struct Job {
    /// The number after which the user names the job, as in `%1`.
    pub(crate) id: usize,
    /// The process group of the job; the first process when the shell does
    /// not use job control.
    pub(crate) group: Pid,
    /// The processes of the job in pipeline order.
    pub(crate) pids: Vec<Pid>,
    /// The text of the command.
    pub(crate) command: String,
    /// The state.
    pub(crate) state: JobState,
    /// Whether the user was told about the last change of state.
    pub(crate) notified: bool,
    statuses: HashMap<Pid, i32>,
}

impl Job {
    /// Returns whether all processes of the job have finished.
    fn is_finished(&self) -> bool {
        self.pids.iter().all(|pid| self.statuses.contains_key(pid))
    }
}

/// The jobs of a shell.
#[derive(Debug, Default)]
pub(crate) struct Jobs {
    list: Vec<Job>,
    next_id: usize,
    current: Option<usize>,
    previous: Option<usize>,
    finished: HashMap<Pid, i32>,
}

impl Jobs {
    /// Creates an empty table.
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            ..Self::default()
        }
    }

    /// Adds a job and returns its number.
    pub(crate) fn add(&mut self, group: Pid, pids: Vec<Pid>, command: String) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.list.push(Job {
            id,
            group,
            pids,
            command,
            state: JobState::Running,
            notified: false,
            statuses: HashMap::new(),
        });
        self.previous = self.current;
        self.current = Some(id);
        id
    }

    /// Returns the jobs in order of number.
    pub(crate) fn all(&self) -> &[Job] {
        &self.list
    }

    /// Returns the number of jobs that are not finished.
    pub(crate) fn live_count(&self) -> usize {
        self.list
            .iter()
            .filter(|job| !matches!(job.state, JobState::Done(_)))
            .count()
    }

    /// Returns the job with the number `id`.
    pub(crate) fn get(&self, id: usize) -> Option<&Job> {
        self.list.iter().find(|job| job.id == id)
    }

    /// Returns the job with the number `id` for change.
    pub(crate) fn get_mut(&mut self, id: usize) -> Option<&mut Job> {
        self.list.iter_mut().find(|job| job.id == id)
    }

    /// Returns the number of the current job (`%%`, `%+`).
    pub(crate) fn current_id(&self) -> Option<usize> {
        self.current.filter(|id| self.get(*id).is_some())
    }

    /// Returns the number of the previous job (`%-`).
    pub(crate) fn previous_id(&self) -> Option<usize> {
        self.previous.filter(|id| self.get(*id).is_some())
    }

    /// Finds a job by its job specification: `%n`, `%%`, `%+`, `%-`, `%text`,
    /// `%?text`, a bare number is a job number only with the `%`.
    pub(crate) fn find(&self, spec: &str) -> Option<usize> {
        let body = spec.strip_prefix('%').unwrap_or(spec);
        match body {
            "" | "%" | "+" => self
                .current_id()
                .or_else(|| self.list.last().map(|job| job.id)),
            "-" => self.previous_id(),
            _ => {
                if let Ok(number) = body.parse::<usize>() {
                    return self.get(number).map(|job| job.id);
                }
                if let Some(text) = body.strip_prefix('?') {
                    return self
                        .list
                        .iter()
                        .rev()
                        .find(|job| job.command.contains(text))
                        .map(|job| job.id);
                }
                self.list
                    .iter()
                    .rev()
                    .find(|job| job.command.starts_with(body))
                    .map(|job| job.id)
            }
        }
    }

    /// Returns the job that has the process `pid`.
    pub(crate) fn find_by_pid(&self, pid: Pid) -> Option<usize> {
        self.list
            .iter()
            .find(|job| job.pids.contains(&pid))
            .map(|job| job.id)
    }

    /// Records the end or the stop of a process.
    pub(crate) fn record(&mut self, pid: Pid, state: ChildState) {
        match state {
            ChildState::Exited(_) | ChildState::Signaled(_) => {
                let status = sys::status_of(state);
                if self.finished.len() >= MAX_KEPT_STATUSES {
                    self.finished.clear();
                }
                self.finished.insert(pid, status);
                if let Some(job) = self.list.iter_mut().find(|job| job.pids.contains(&pid)) {
                    job.statuses.insert(pid, status);
                    if job.is_finished() {
                        let last = job
                            .pids
                            .last()
                            .and_then(|last| job.statuses.get(last))
                            .copied()
                            .unwrap_or(status);
                        job.state = JobState::Done(last);
                        job.notified = false;
                    }
                }
            }
            ChildState::Stopped(signal) => {
                if let Some(job) = self.list.iter_mut().find(|job| job.pids.contains(&pid)) {
                    job.state = JobState::Stopped(signal);
                    job.notified = false;
                }
            }
            ChildState::Continued => {
                if let Some(job) = self.list.iter_mut().find(|job| job.pids.contains(&pid)) {
                    job.state = JobState::Running;
                }
            }
        }
    }

    /// Returns the status of a finished process that was reaped earlier.
    pub(crate) fn finished_status(&self, pid: Pid) -> Option<i32> {
        self.finished.get(&pid).copied()
    }

    /// Forgets the status of a process after `wait` returned it.
    pub(crate) fn forget_status(&mut self, pid: Pid) {
        self.finished.remove(&pid);
    }

    /// Marks every finished job as reported: `wait` returns their status, which
    /// is all the notice that bash gives.
    pub(crate) fn mark_finished_notified(&mut self) {
        for job in &mut self.list {
            if matches!(job.state, JobState::Done(_)) {
                job.notified = true;
            }
        }
    }

    /// Removes the finished jobs that the user was told about.
    pub(crate) fn remove_notified(&mut self) {
        self.list
            .retain(|job| !(matches!(job.state, JobState::Done(_)) && job.notified));
        if self.list.is_empty() {
            self.next_id = 1;
            self.current = None;
            self.previous = None;
        }
    }

    /// Removes the job with the number `id`.
    pub(crate) fn remove(&mut self, id: usize) {
        self.list.retain(|job| job.id != id);
        if self.current == Some(id) {
            self.current = self.previous.take();
        }
        if self.list.is_empty() {
            self.next_id = 1;
            self.current = None;
            self.previous = None;
        }
    }

    /// Makes the job the current one.
    pub(crate) fn make_current(&mut self, id: usize) {
        if self.current != Some(id) {
            self.previous = self.current;
            self.current = Some(id);
        }
    }

    /// Forgets every job, as a subshell does.
    pub(crate) fn clear(&mut self) {
        self.list.clear();
        self.finished.clear();
        self.next_id = 1;
        self.current = None;
        self.previous = None;
    }

    /// Collects the children that have ended without waiting.
    pub(crate) fn reap(&mut self) {
        while let Ok(Some((pid, state))) = sys::wait_pid(-1, true, true) {
            self.record(pid, state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{JobState, Jobs};
    use crate::runtime::sys::ChildState;

    /// Covers the case: numbers jobs and finds them by specification.
    #[test]
    fn numbers_jobs_and_finds_them_by_specification() {
        let mut jobs = Jobs::new();
        let first = jobs.add(100, vec![100], "sleep 1".to_owned());
        let second = jobs.add(200, vec![200, 201], "cat file | wc".to_owned());
        assert_eq!((first, second), (1, 2));
        assert_eq!(jobs.find("%1"), Some(1));
        assert_eq!(jobs.find("%%"), Some(2));
        assert_eq!(jobs.find("%-"), Some(1));
        assert_eq!(jobs.find("%sleep"), Some(1));
        assert_eq!(jobs.find("%?wc"), Some(2));
        assert_eq!(jobs.find("%9"), None);
        assert_eq!(jobs.find_by_pid(201), Some(2));
    }

    /// Covers the case: a job is done when every process ended.
    #[test]
    fn a_job_is_done_when_every_process_ended() {
        let mut jobs = Jobs::new();
        jobs.add(200, vec![200, 201], "a | b".to_owned());
        jobs.record(200, ChildState::Exited(1));
        assert_eq!(jobs.get(1).map(|job| job.state), Some(JobState::Running));
        jobs.record(201, ChildState::Exited(3));
        assert_eq!(jobs.get(1).map(|job| job.state), Some(JobState::Done(3)));
        assert_eq!(jobs.finished_status(200), Some(1));
        assert_eq!(jobs.live_count(), 0);
    }

    /// Covers the case: stopped jobs resume and finished jobs are removed.
    #[test]
    fn stopped_jobs_resume_and_finished_jobs_are_removed() {
        let mut jobs = Jobs::new();
        jobs.add(300, vec![300], "vi".to_owned());
        jobs.record(300, ChildState::Stopped(20));
        assert_eq!(
            jobs.get(1).map(|job| job.state),
            Some(JobState::Stopped(20))
        );
        jobs.record(300, ChildState::Continued);
        assert_eq!(jobs.get(1).map(|job| job.state), Some(JobState::Running));
        jobs.record(300, ChildState::Signaled(9));
        if let Some(job) = jobs.get_mut(1) {
            job.notified = true;
        }
        jobs.remove_notified();
        assert!(jobs.all().is_empty());
        assert_eq!(jobs.add(1, vec![1], "x".to_owned()), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
