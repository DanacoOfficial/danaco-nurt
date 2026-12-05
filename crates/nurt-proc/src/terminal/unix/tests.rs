// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::unix::tests
// Responsibility:   Tests of pseudoterminals, answers, resizing and job control on Unix systems.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of pseudoterminals, answers, resizing and job control on Unix
//! systems.
//!
//! Programs run under `/bin/sh` on a real pseudoterminal. The terminal of the
//! user is replaced by a second pseudoterminal that the test drives: what the
//! test writes to its master side is what the user types, and what it reads
//! is what the user sees. Tests that attach a program share that terminal and
//! therefore run one at a time.
//!
//! No test waits for a fixed time. Each wait ends on an event: a marker on the
//! screen, a state of the job, a state of the terminal. [`BOUND`] only limits
//! how long a failing test waits for it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::error::Result;
use nurt_contracts::record::{KilledBy, Launcher};
use nurt_contracts::stage::{CancelToken, OutputStream};

use super::{Pty, TEST_TERMINAL, UserTerminal, get_attributes, window_size};
use crate::control::system;
use crate::iface::{
    Answer, OutputSink, Priority, ProcessEnd, ProcessLimits, RunningProcess, SpawnRequest,
    StdinSource, TerminalUse,
};
use crate::terminal::{
    self, ForegroundOutcome, TerminalJobState, TerminalSize, enter_interactive_session,
};

/// Bound on any single wait in these tests. A test that passes never waits
/// for it; it is how long a failing test waits for its event.
const BOUND: Duration = Duration::from_secs(8);
/// Time between two looks at a state that has no event to wait for. The look
/// is cheap, and the wait ends at the first look that finds the state.
const LOOK: Duration = Duration::from_millis(1);

/// Sink that keeps the output in memory.
#[derive(Default)]
struct Memory {
    bytes: Mutex<Vec<u8>>,
}

impl Memory {
    fn text(&self) -> String {
        let bytes = self.bytes.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl OutputSink for Memory {
    fn write(&self, _stream: OutputStream, bytes: &[u8]) -> Result<()> {
        self.bytes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(())
    }

    fn finish(&self, _stream: OutputStream) -> Result<()> {
        Ok(())
    }

    fn last_activity(&self) -> Option<Duration> {
        None
    }
}

fn request(script: &str, terminal: TerminalUse) -> SpawnRequest {
    SpawnRequest {
        program: PathBuf::from("/bin/sh"),
        args: vec!["-c".into(), script.into()],
        launcher: Launcher::Direct,
        raw_command_line: None,
        cwd: std::env::temp_dir(),
        env: std::env::vars_os().collect::<Vec<_>>().into(),
        stdin: StdinSource::Null,
        merge_stderr: true,
        limits: ProcessLimits {
            timeout: None,
            idle_timeout: None,
            kill_grace: Duration::from_secs(1),
            max_cpu: None,
            max_memory: None,
            priority: Priority::Normal,
            rlimits: Default::default(),
        },
        terminal,
        answers: Vec::new(),
        descriptors: Vec::new(),
    }
}

fn start(request: SpawnRequest) -> (Box<dyn RunningProcess>, Arc<Memory>) {
    let sink = Arc::new(Memory::default());
    let process = system()
        .spawn(request, sink.clone(), CancelToken::new())
        .unwrap_or_else(|error| panic!("the program did not start: {error:?}"));
    (process, sink)
}

fn finish(process: &mut dyn RunningProcess) -> ProcessEnd {
    process
        .wait(Some(BOUND))
        .unwrap_or_else(|error| panic!("waiting failed: {error:?}"))
        .unwrap_or_else(|| panic!("the program still runs after {BOUND:?}"))
}

/// The terminal of the user, played by a pseudoterminal of the test.
struct FakeUser {
    pty: Pty,
}

impl FakeUser {
    fn new() -> Self {
        let pty = Pty::open(TerminalSize {
            rows: 24,
            columns: 80,
        })
        .expect("a pseudoterminal");
        let slave = pty.slave_fd().expect("the slave side");
        *TEST_TERMINAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(UserTerminal {
            input: slave,
            output: slave,
        });
        Self { pty }
    }

    /// Types `keys`.
    fn type_keys(&self, keys: &[u8]) {
        // SAFETY: `keys` is valid for reading `keys.len()` bytes.
        let written =
            unsafe { libc::write(self.pty.master_fd(), keys.as_ptr().cast(), keys.len()) };
        assert_eq!(written, isize::try_from(keys.len()).unwrap());
    }

    /// Reads the screen until it shows `marker`; fails after [`BOUND`].
    fn screen_until(&self, marker: &str) -> String {
        self.try_screen_until(marker).unwrap_or_else(|text| {
            panic!("no {marker:?} on the screen: {text:?}");
        })
    }

    /// Reads the screen until it shows `marker`; returns what was shown when
    /// [`BOUND`] passes without it.
    fn try_screen_until(&self, marker: &str) -> Result<String, String> {
        self.read_screen(Some(marker), BOUND)
    }

    /// What the screen shows within `wait`, without waiting for a marker.
    fn screen_now(&self, wait: Duration) -> String {
        self.read_screen(None, wait).unwrap_or_else(|text| text)
    }

    /// Reads the screen for `wait` or until it shows `marker`; `Ok` when the
    /// marker was shown, `Err` with what was shown otherwise.
    fn read_screen(&self, marker: Option<&str>, wait: Duration) -> Result<String, String> {
        let deadline = Instant::now() + wait;
        let mut seen: Vec<u8> = Vec::new();
        let mut buffer = [0u8; 4096];
        while Instant::now() < deadline {
            let mut entry = libc::pollfd {
                fd: self.pty.master_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: `entry` is a valid `pollfd` and the count is 1.
            let ready = unsafe { libc::poll(&raw mut entry, 1, 100) };
            if ready > 0 {
                // SAFETY: `buffer` is writable for `buffer.len()` bytes.
                let count = unsafe {
                    libc::read(
                        self.pty.master_fd(),
                        buffer.as_mut_ptr().cast(),
                        buffer.len(),
                    )
                };
                if count > 0 {
                    seen.extend_from_slice(&buffer[..count.cast_unsigned()]);
                }
            }
            if marker.is_some_and(|marker| String::from_utf8_lossy(&seen).contains(marker)) {
                break;
            }
        }
        let text = String::from_utf8_lossy(&seen).into_owned();
        if marker.is_some_and(|marker| text.contains(marker)) {
            Ok(text)
        } else {
            Err(text)
        }
    }

    /// Changes the size of the window of the user.
    fn resize(&self, rows: u16, columns: u16) {
        self.pty
            .set_size(TerminalSize { rows, columns })
            .expect("the size is set");
    }

    /// Whether the console has put the terminal of the user in raw mode,
    /// which it does while a program is shown on it.
    fn is_raw(&self) -> bool {
        get_attributes(self.pty.master_fd())
            .is_ok_and(|attributes| attributes.c_lflag & libc::ICANON == 0)
    }
}

impl Drop for FakeUser {
    fn drop(&mut self) {
        *TEST_TERMINAL.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Waits until `condition` holds; fails with `what` when [`BOUND`] passes
/// first.
fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + BOUND;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "{what} did not happen within {BOUND:?}"
        );
        std::thread::sleep(LOOK);
    }
}

fn serial() -> std::sync::MutexGuard<'static, ()> {
    terminal::TEST_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[test]
fn a_pseudoterminal_has_the_requested_size() {
    let pty = Pty::open(TerminalSize {
        rows: 31,
        columns: 97,
    })
    .expect("a pseudoterminal");
    assert_eq!(
        window_size(pty.master_fd()),
        Some(TerminalSize {
            rows: 31,
            columns: 97
        })
    );
    pty.set_size(TerminalSize {
        rows: 10,
        columns: 20,
    })
    .expect("the size is set");
    assert_eq!(
        window_size(pty.master_fd()),
        Some(TerminalSize {
            rows: 10,
            columns: 20
        })
    );
}

#[test]
fn a_captured_program_runs_on_a_terminal() {
    let script = "test -t 0 && test -t 1 && test -t 2 && echo terminal-ok";
    let (mut process, sink) = start(request(script, TerminalUse::Capture));
    let end = finish(process.as_mut());
    assert_eq!(end.exit_code, Some(0));
    assert!(sink.text().contains("terminal-ok"), "{:?}", sink.text());
}

#[test]
fn a_captured_terminal_has_a_fixed_size() {
    let (mut process, sink) = start(request("stty size", TerminalUse::Capture));
    finish(process.as_mut());
    assert!(sink.text().contains("50 200"), "{:?}", sink.text());
}

#[test]
fn a_captured_program_reads_from_the_terminal_device() {
    let script = "printf 'Name: ' > /dev/tty; read name < /dev/tty; echo \"got $name\"";
    let mut spawn = request(script, TerminalUse::Capture);
    spawn.stdin = StdinSource::Bytes(b"ada\n".to_vec());
    let (mut process, sink) = start(spawn);
    let end = finish(process.as_mut());
    assert_eq!(end.exit_code, Some(0));
    let text = sink.text();
    assert!(text.contains("Name: "), "{text:?}");
    assert!(text.contains("got ada"), "{text:?}");
    assert!(
        !text.contains("ada\r\nada"),
        "the input is not echoed: {text:?}"
    );
}

#[test]
fn an_answer_replies_to_a_matching_prompt() {
    let script = "printf 'Password: '; read -r secret; echo \"length ${#secret}\"";
    let mut spawn = request(script, TerminalUse::Capture);
    spawn.answers = vec![Answer {
        prompt: "Password: ?$".to_owned(),
        text: "hunter2".to_owned(),
    }];
    let (mut process, sink) = start(spawn);
    let end = finish(process.as_mut());
    assert_eq!(end.exit_code, Some(0));
    assert!(sink.text().contains("length 7"), "{:?}", sink.text());
    assert_eq!(end.prompt, None);
}

#[test]
fn a_question_without_an_answer_ends_the_run_with_the_question() {
    let script = "printf 'Continue? [y/N] '; sleep 30";
    let (mut process, _sink) = start(request(script, TerminalUse::Capture));
    let end = finish(process.as_mut());
    assert_eq!(end.prompt.as_deref(), Some("Continue? [y/N]"));
    assert_eq!(end.killed_by, Some(KilledBy::Idle));
}

#[test]
fn a_terminal_program_reports_its_exit_code() {
    let (mut process, _sink) = start(request("exit 3", TerminalUse::Capture));
    assert_eq!(finish(process.as_mut()).exit_code, Some(3));
}

#[test]
fn an_attached_program_gets_the_keys_and_shows_its_output() {
    let _serial = serial();
    let user = FakeUser::new();
    let script = "echo ready; read line; echo \"got $line\"";
    let (mut process, _sink) = start(request(script, TerminalUse::Attach));
    user.screen_until("ready");
    user.type_keys(b"ping\n");
    user.screen_until("got ping");
    assert_eq!(finish(process.as_mut()).exit_code, Some(0));
}

#[test]
fn an_attached_program_follows_the_size_of_the_window() {
    let _serial = serial();
    let user = FakeUser::new();
    // The program reports its size at the start and whenever the terminal
    // raises `SIGWINCH`, and ends when the size is the new one.
    let script = r#"trap 's=$(stty size); echo "size $s"; case $s in "30 100") kill $!; exit 0;; esac' WINCH; echo "size $(stty size)"; sleep 30 & while :; do wait $!; done"#;
    let (mut process, _sink) = start(request(script, TerminalUse::Attach));
    user.screen_until("size 24 80");
    user.resize(30, 100);
    // The console reads the size of the window of the user on a timer. A real
    // terminal also makes the host raise `SIGWINCH`; the terminal of this test
    // raises none, so the wake-up that the host would give is given here.
    terminal::notify_state_change();
    user.screen_until("size 30 100");
    assert_eq!(finish(process.as_mut()).exit_code, Some(0));
}

#[test]
fn ctrl_z_stops_a_program_and_fg_continues_it() {
    let _serial = serial();
    let _session = enter_interactive_session(true);
    let user = FakeUser::new();
    let script = "echo started; read line; echo resumed";
    let (mut process, sink) = start(request(script, TerminalUse::Attach));
    let pid = process.pid();
    user.screen_until("started");
    user.type_keys(&[0x1a]);
    let number = wait_for_stop(process.as_mut(), &user, &sink);
    let waiting = std::thread::spawn(move || terminal::foreground(Some(number)));
    // `fg` continues the job, which is then running, and the console takes the
    // terminal of the user back; the key is typed when both have happened.
    wait_for_state(pid, TerminalJobState::Running);
    wait_until("the terminal of the user in raw mode", || user.is_raw());
    user.type_keys(b"\n");
    if let Err(text) = user.try_screen_until("resumed") {
        // Says where the continue stopped, so that a failure on a runner can
        // be told from a lost key.
        panic!(
            "no \"resumed\" on the screen: {text:?}; the call of fg {}; the terminal jobs are {:?}; the process is {}",
            if waiting.is_finished() {
                "has returned"
            } else {
                "is still waiting"
            },
            terminal::jobs(),
            process_state(pid),
        );
    }
    let outcome = waiting
        .join()
        .expect("fg returns")
        .expect("the job continues");
    assert_eq!(outcome, ForegroundOutcome::Finished);
    assert_eq!(finish(process.as_mut()).exit_code, Some(0));
}

#[test]
fn bg_continues_a_stopped_program_without_the_terminal() {
    let _serial = serial();
    let _session = enter_interactive_session(true);
    let user = FakeUser::new();
    // A helper in the group prints a line every few milliseconds, so the test
    // can see the program run again, and see where the output goes, without
    // waiting for a time to pass.
    let script =
        "(while :; do echo alive; sleep 0.02; done) & echo started; read line; echo finished";
    let (mut process, sink) = start(request(script, TerminalUse::Attach));
    let pid = process.pid();
    user.screen_until("started");
    user.type_keys(&[0x1a]);
    let number = wait_for_stop(process.as_mut(), &user, &sink);
    // Lines that the helper printed just before the stop may still reach the
    // store; the lines after them prove that the group runs again.
    let before = sink.text().matches("alive").count();
    terminal::background(Some(number)).expect("the job continues");
    wait_for_state(pid, TerminalJobState::Running);
    // The program runs again and its output goes to the store, not to the
    // screen. It reads from the terminal it no longer owns and keeps waiting
    // there, which is what the check after the end of the run asserts: the
    // line that follows the read was never printed.
    wait_until("output in the store of the program", || {
        sink.text().matches("alive").count() >= before + 3
    });
    terminal::kill(Some(number)).expect("the job ends");
    let end = finish(process.as_mut());
    assert!(end.signal.is_some() || end.exit_code != Some(0), "{end:?}");
    assert!(!sink.text().contains("finished"), "{:?}", sink.text());
}

#[test]
fn without_job_control_a_stop_is_continued_at_once() {
    let _serial = serial();
    let _session = enter_interactive_session(false);
    let user = FakeUser::new();
    let script = "echo started; read line; echo resumed";
    let (mut process, _sink) = start(request(script, TerminalUse::Attach));
    user.screen_until("started");
    user.type_keys(&[0x1a]);
    // The program is stopped, and nothing in the console but its own look at
    // the program continues it. The line that follows is typed at once: the
    // terminal keeps it until the program reads, so "resumed" is printed only
    // when the stop was undone.
    user.type_keys(b"\n");
    user.screen_until("resumed");
    assert_eq!(finish(process.as_mut()).exit_code, Some(0));
}

/// State of the process `pid` in the process table, as `ps` prints it.
fn process_state(pid: u32) -> String {
    std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .map_or_else(
            |error| format!("unknown ({error})"),
            |output| String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        )
}

/// Waits until the terminal job of process `pid` has `state`; returns its
/// number.
fn wait_for_state(pid: u32, state: TerminalJobState) -> u32 {
    try_wait_for_state(pid, state).unwrap_or_else(|text| panic!("{text}"))
}

/// Waits until the terminal job of process `pid` has `state`; returns its
/// number, or the jobs and the state of the process when [`BOUND`] passes.
fn try_wait_for_state(pid: u32, state: TerminalJobState) -> Result<u32, String> {
    let deadline = Instant::now() + BOUND;
    loop {
        if let Some(job) = terminal::jobs()
            .into_iter()
            .find(|job| job.pid == pid && job.state == state)
        {
            return Ok(job.number);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "the job of process {pid} did not become {state:?}; the terminal jobs are {:?}; the process is {}",
                terminal::jobs(),
                process_state(pid),
            ));
        }
        std::thread::sleep(LOOK);
    }
}

/// Waits until the job of the attached `process` stops and returns its
/// number. When it does not, the test fails with what the user saw, what the
/// output store holds and how the program ended, so that a failure on a
/// runner tells a lost key from a program that ended.
fn wait_for_stop(process: &mut dyn RunningProcess, user: &FakeUser, sink: &Memory) -> u32 {
    let pid = process.pid();
    try_wait_for_state(pid, TerminalJobState::Stopped).unwrap_or_else(|text| {
        let screen = user.screen_now(Duration::from_millis(300));
        let end = process.wait(Some(Duration::from_secs(2)));
        panic!(
            "{text}; the screen then showed {screen:?}; the output store holds {:?}; the program ended with {end:?}",
            sink.text(),
        )
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
