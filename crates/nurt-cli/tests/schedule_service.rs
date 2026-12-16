// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/schedule_service.rs
// Responsibility:   The schedule commands of a console program reach the running background service of the account.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The schedule commands of a console program reach the running background
//! service of the account: `schedule.run` hands the run to the service and
//! does not run the action in the console.

#![cfg(all(unix, feature = "service"))]
// Test code asserts with unwrap, expect and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Path of the binary under test; the path that nextest sets at run time
/// takes precedence over the compile-time path.
fn bin() -> String {
    std::env::var("NEXTEST_BIN_EXE_nurt").unwrap_or_else(|_| env!("CARGO_BIN_EXE_nurt").to_owned())
}

/// The command of the executable with the state and configuration
/// directories under `home` and without the variables of the configuration.
fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(bin());
    command
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("XDG_STATE_HOME", home.join("state"))
        // The state directory is set explicitly: macOS takes it from the home
        // directory (`Library/Application Support/Nurt`), and under the long
        // temporary directory of macOS the control socket would exceed the
        // limit of a socket path.
        .env("NURT_STATE_DIR", home.join("state"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_RUNTIME_DIR", home.join("runtime"))
        .stdin(Stdio::null());
    command
}

/// Runs a program of the console and returns its output.
fn nurt(home: &Path, program: &str) -> Output {
    command(home, &[program])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

/// The service, stopped when the test ends, also after a failed assertion.
struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// Starts `nurt service run` and returns once `service status` reports it
/// running.
fn start_service(home: &Path) -> Service {
    let errors = home.join("service.err");
    let child = command(home, &["service", "run"])
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&errors).unwrap())
        .spawn()
        .unwrap();
    let service = Service(child);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let status = command(home, &["service", "status"]).output().unwrap();
        if String::from_utf8_lossy(&status.stdout).contains("running: true") {
            return service;
        }
        assert!(
            Instant::now() < deadline,
            "the service did not start: {} {}",
            String::from_utf8_lossy(&status.stdout),
            std::fs::read_to_string(&errors).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn schedule_run_of_a_console_program_hands_the_run_to_the_running_service() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("runtime")).unwrap();
    let _service = start_service(home.path());
    let written = home.path().join("written.txt");
    let target = written.to_string_lossy().replace('\\', "/");
    let created = nurt(
        home.path(),
        &format!(
            "schedule.create label: \"probe\" every: 1h action: (write path: \"{target}\" text: \"a\")"
        ),
    );
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let run = nurt(home.path(), "schedule.run \"probe\"");
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{out}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let history = nurt(home.path(), "schedule.history \"probe\"");
    let runs = String::from_utf8_lossy(&history.stdout);
    assert!(
        runs.contains("manual"),
        "no run in the history: {runs}{out}"
    );
    assert!(
        !runs.contains("without the service") && !out.contains("without the service"),
        "the console ran the action itself: {runs}{out}"
    );
    assert!(
        written.exists(),
        "the service did not run the action: {runs}"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
