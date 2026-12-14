// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::attachment
// Responsibility:   State of a program that is connected to the terminal of the user.
// Dependencies:     nurt_contracts, registry
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! State of a program that is connected to the terminal of the user.
//!
//! An [`Attachment`] is shared by the pump that moves bytes between the
//! terminal and the program, by the supervision of the program and by the
//! commands of the session (`fg`, `bg`, `jobs`, `kill`). It records who has the
//! terminal: the program (foreground), nobody (stopped or background) or
//! nobody again because the program ended.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use nurt_contracts::error::Result;
use nurt_contracts::record::Signal;

use super::registry::{self, ForegroundOutcome, TerminalJobState};

/// Operations on the process tree of an attached program.
pub(crate) trait TreeControl: Send + Sync {
    /// Continues the stopped tree.
    fn resume(&self) -> Result<()>;

    /// Stops every process of the tree.
    #[cfg(windows)]
    fn suspend(&self) -> Result<()>;

    /// Sends `signal` to the tree.
    fn signal(&self, signal: Signal) -> Result<()>;
}

#[derive(Debug)]
struct State {
    /// The program has the terminal.
    foreground: bool,
    /// The program is stopped.
    stopped: bool,
    /// The program ended.
    ended: bool,
}

/// What the pump does about a program that stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopAction {
    /// The program became a stopped job and the terminal is free.
    Stopped,
    /// The session has no job control: the program was continued.
    Continued,
}

/// A program connected to the terminal of the user.
pub(crate) struct Attachment {
    number: u32,
    pid: u32,
    command: String,
    job_control: bool,
    control: Arc<dyn TreeControl>,
    state: Mutex<State>,
    changed: Condvar,
}

impl Attachment {
    /// Attachment of the program `pid`; the program has the terminal.
    pub(super) fn new(
        number: u32,
        pid: u32,
        command: String,
        job_control: bool,
        control: Arc<dyn TreeControl>,
    ) -> Self {
        Self {
            number,
            pid,
            command,
            job_control,
            control,
            state: Mutex::new(State {
                foreground: true,
                stopped: false,
                ended: false,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Job number, from 1.
    pub(crate) fn number(&self) -> u32 {
        self.number
    }

    /// Process identifier of the program.
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    /// Command line for listings.
    pub(crate) fn command(&self) -> &str {
        &self.command
    }

    /// The program has the terminal.
    pub(crate) fn is_foreground(&self) -> bool {
        self.lock().foreground
    }

    /// The program is stopped.
    pub(crate) fn is_stopped(&self) -> bool {
        self.lock().stopped
    }

    /// The program ended.
    pub(crate) fn is_ended(&self) -> bool {
        self.lock().ended
    }

    /// State of the job for listings.
    pub(crate) fn job_state(&self) -> TerminalJobState {
        let state = self.lock();
        if state.ended {
            TerminalJobState::Done
        } else if state.stopped {
            TerminalJobState::Stopped
        } else {
            TerminalJobState::Running
        }
    }

    /// Records that the program stopped. With job control the terminal is
    /// released and the stop is announced; without it the program is
    /// continued at once.
    pub(crate) fn mark_stopped(&self) -> StopAction {
        if !self.job_control {
            // A failed continue leaves the program stopped, which the next
            // probe reports again.
            self.control.resume().ok();
            return StopAction::Continued;
        }
        let mut state = self.lock();
        if state.ended || state.stopped {
            return StopAction::Stopped;
        }
        state.stopped = true;
        state.foreground = false;
        drop(state);
        // The pump that calls this gives the terminal back on its next turn,
        // so it wakes itself too.
        self.announce_change();
        registry::announce(self.number, &self.command, TerminalJobState::Stopped);
        StopAction::Stopped
    }

    /// Stops the program on the order of the keyboard (`Ctrl-Z`), where the
    /// terminal does not stop it itself, and records the stop. Returns whether
    /// the program was stopped; without job control or when the tree cannot be
    /// stopped the key belongs to the program.
    #[cfg(windows)]
    pub(crate) fn stop_from_keyboard(&self) -> bool {
        if !self.job_control || self.control.suspend().is_err() {
            return false;
        }
        self.mark_stopped();
        true
    }

    /// Wakes the waiters of the attachment and the pump, which looks at the
    /// state only when something wakes it.
    fn announce_change(&self) {
        self.changed.notify_all();
        super::notify_state_change();
    }

    /// Records that the program continues without the control of the
    /// attachment (for example through the `resume` command).
    pub(crate) fn note_continued(&self) {
        let mut state = self.lock();
        state.stopped = false;
        drop(state);
        self.announce_change();
    }

    /// Records that the program ended and wakes the waiters.
    pub(crate) fn mark_ended(&self) {
        let mut state = self.lock();
        if state.ended {
            return;
        }
        let announced = !state.foreground;
        state.ended = true;
        state.foreground = false;
        state.stopped = false;
        drop(state);
        self.changed.notify_all();
        if announced {
            registry::announce(self.number, &self.command, TerminalJobState::Done);
        } else {
            registry::forget(self.number);
        }
    }

    /// Gives the terminal to the program, continuing it when it is stopped,
    /// and waits until it ends or stops again.
    ///
    /// # Errors
    ///
    /// Fails when the stopped program cannot be continued.
    pub(crate) fn bring_to_foreground(&self) -> Result<ForegroundOutcome> {
        let mut state = self.lock();
        if state.ended {
            return Ok(ForegroundOutcome::Finished);
        }
        if state.stopped {
            self.control.resume()?;
            state.stopped = false;
        }
        state.foreground = true;
        self.announce_change();
        loop {
            if state.ended {
                return Ok(ForegroundOutcome::Finished);
            }
            if state.stopped || !state.foreground {
                return Ok(ForegroundOutcome::Stopped);
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Lets the program run without the terminal, continuing it when it is
    /// stopped.
    ///
    /// # Errors
    ///
    /// Fails when the stopped program cannot be continued.
    pub(crate) fn send_to_background(&self) -> Result<()> {
        let mut state = self.lock();
        if state.ended {
            return Ok(());
        }
        if state.stopped {
            self.control.resume()?;
            state.stopped = false;
        }
        state.foreground = false;
        drop(state);
        self.announce_change();
        Ok(())
    }

    /// Sends `signal` to the program and, when it is stopped, continues it so
    /// that it receives the signal.
    ///
    /// # Errors
    ///
    /// Fails when the signal cannot be sent.
    pub(crate) fn signal(&self, signal: Signal) -> Result<()> {
        self.control.signal(signal)?;
        let stopped = self.lock().stopped;
        if stopped {
            self.control.resume()?;
            self.note_continued();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use super::*;

    #[derive(Default)]
    struct Recorder {
        resumed: AtomicU32,
        signalled: AtomicU32,
    }

    impl TreeControl for Recorder {
        fn resume(&self) -> Result<()> {
            self.resumed.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        #[cfg(windows)]
        fn suspend(&self) -> Result<()> {
            Ok(())
        }

        fn signal(&self, _signal: Signal) -> Result<()> {
            self.signalled.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    fn attachment(job_control: bool) -> (Arc<Attachment>, Arc<Recorder>) {
        let recorder = Arc::new(Recorder::default());
        let attachment = Arc::new(Attachment::new(
            900,
            1,
            "test".to_owned(),
            job_control,
            recorder.clone(),
        ));
        (attachment, recorder)
    }

    #[test]
    fn a_stop_without_job_control_continues_the_program() {
        let (attachment, recorder) = attachment(false);
        assert_eq!(attachment.mark_stopped(), StopAction::Continued);
        assert!(attachment.is_foreground());
        assert!(!attachment.is_stopped());
        assert_eq!(recorder.resumed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_stop_with_job_control_releases_the_terminal() {
        let (attachment, recorder) = attachment(true);
        assert_eq!(attachment.mark_stopped(), StopAction::Stopped);
        assert!(!attachment.is_foreground());
        assert_eq!(attachment.job_state(), TerminalJobState::Stopped);
        assert_eq!(recorder.resumed.load(Ordering::SeqCst), 0);
        registry::forget(900);
    }

    #[test]
    fn the_foreground_waits_for_the_end() {
        let (attachment, recorder) = attachment(true);
        attachment.mark_stopped();
        let waiter = Arc::clone(&attachment);
        let handle = std::thread::spawn(move || waiter.bring_to_foreground());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(recorder.resumed.load(Ordering::SeqCst), 1);
        assert!(attachment.is_foreground());
        attachment.mark_ended();
        let outcome = handle.join().expect("the waiter ends").expect("no error");
        assert_eq!(outcome, ForegroundOutcome::Finished);
        assert_eq!(attachment.job_state(), TerminalJobState::Done);
    }

    #[test]
    fn the_foreground_returns_when_the_program_stops_again() {
        let (attachment, _recorder) = attachment(true);
        attachment.mark_stopped();
        let waiter = Arc::clone(&attachment);
        let handle = std::thread::spawn(move || waiter.bring_to_foreground());
        std::thread::sleep(Duration::from_millis(100));
        attachment.mark_stopped();
        let outcome = handle.join().expect("the waiter ends").expect("no error");
        assert_eq!(outcome, ForegroundOutcome::Stopped);
        registry::forget(900);
    }

    #[test]
    fn the_background_continues_a_stopped_program_without_the_terminal() {
        let (attachment, recorder) = attachment(true);
        attachment.mark_stopped();
        attachment.send_to_background().expect("continues");
        assert!(!attachment.is_foreground());
        assert!(!attachment.is_stopped());
        assert_eq!(recorder.resumed.load(Ordering::SeqCst), 1);
        registry::forget(900);
    }

    #[test]
    fn a_signal_continues_a_stopped_program_so_that_it_receives_it() {
        let (attachment, recorder) = attachment(true);
        attachment.mark_stopped();
        attachment.signal(Signal::Terminate).expect("signals");
        assert_eq!(recorder.signalled.load(Ordering::SeqCst), 1);
        assert_eq!(recorder.resumed.load(Ordering::SeqCst), 1);
        assert!(!attachment.is_stopped());
        registry::forget(900);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
