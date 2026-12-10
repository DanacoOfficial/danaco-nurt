// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::windows::tests
// Responsibility:   Tests of ConPTY pseudoconsoles and of programs on a captured console.
// Dependencies:     nurt_contracts, windows_sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of ConPTY pseudoconsoles and of programs on a captured console.
//!
//! The programs are started through `cmd.exe`, which every Windows system
//! has. The captured console has the fixed size of the module `terminal`.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nurt_contracts::error::Result;
use nurt_contracts::record::Launcher;
use nurt_contracts::stage::{CancelToken, OutputStream};

use crate::control::system;
use crate::iface::{
    OutputSink, Priority, ProcessEnd, ProcessLimits, SpawnRequest, StdinSource, TerminalUse,
};

/// Bound on any single wait in these tests.
const BOUND: Duration = Duration::from_secs(20);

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

fn command_interpreter() -> PathBuf {
    std::env::var_os("ComSpec")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
}

fn request(script: &str) -> SpawnRequest {
    SpawnRequest {
        program: command_interpreter(),
        args: vec![OsString::from("/c"), OsString::from(script)],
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
        terminal: TerminalUse::Capture,
        answers: Vec::new(),
        descriptors: Vec::new(),
    }
}

fn run(script: &str) -> (ProcessEnd, Arc<Memory>) {
    let sink = Arc::new(Memory::default());
    let mut process = system()
        .spawn(request(script), sink.clone(), CancelToken::new())
        .unwrap_or_else(|error| panic!("the program did not start: {error:?}"));
    let end = process
        .wait(Some(BOUND))
        .unwrap_or_else(|error| panic!("waiting failed: {error:?}"))
        .unwrap_or_else(|| panic!("the program still runs after {BOUND:?}"));
    (end, sink)
}

#[test]
fn a_captured_program_writes_to_its_console() {
    let (end, sink) = run("echo console-ok");
    assert_eq!(end.exit_code, Some(0));
    assert!(sink.text().contains("console-ok"), "{:?}", sink.text());
}

#[test]
fn a_captured_program_reports_its_exit_code() {
    let (end, _sink) = run("exit 3");
    assert_eq!(end.exit_code, Some(3));
}

#[test]
fn a_captured_console_has_a_fixed_size() {
    let (_end, sink) = run("mode con");
    let text = sink.text();
    assert!(text.contains("200"), "{text:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
