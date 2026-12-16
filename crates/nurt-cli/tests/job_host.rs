// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/job_host.rs
// Responsibility:   Tests of the detached supervisor that the `nurt` executable starts for the runs that outlive their wait.
// Dependencies:     tempfile
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the detached supervisor that the `nurt` executable starts for the
//! runs that outlive their wait. Every call is a process of its own, as a
//! caller of the command line makes it; the programs of the runs are shell
//! scripts, so the tests need a Unix system.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Path of the binary under test. A nextest archive runs outside the build
/// directory, so the path nextest sets at run time takes precedence over the
/// compile-time path, which exists only in the build directory.
fn bin() -> &'static str {
    static PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        std::env::var("NEXTEST_BIN_EXE_nurt")
            .unwrap_or_else(|_| env!("CARGO_BIN_EXE_nurt").to_owned())
    })
}

/// Time a test waits for a job to end.
const PATIENCE: Duration = Duration::from_secs(60);

/// State and configuration of one account in a temporary directory. Dropping
/// it stops the supervisors the calls started, each by the process identifier
/// in its job files.
struct Account {
    home: tempfile::TempDir,
    work: tempfile::TempDir,
}

impl Account {
    fn new() -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
            work: tempfile::tempdir().unwrap(),
        }
    }

    /// One call of the executable, which returns when the process and every
    /// holder of its output pipes have ended.
    fn call(&self, program: &str) -> Output {
        let mut command = Command::new(bin());
        command
            .arg(program)
            .env_clear()
            // The programs of these tests start `sh`, which `run.denied_shells`
            // denies by default.
            .env("NURT_RUN_DENIED_SHELLS", "")
            .env("HOME", self.home.path())
            .env("XDG_STATE_HOME", self.home.path().join("state"))
            .env("XDG_CONFIG_HOME", self.home.path().join("config"))
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command.spawn().unwrap().wait_with_output().unwrap()
    }

    fn text(&self, program: &str) -> String {
        let output = self.call(program);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn work(&self) -> String {
        self.work.path().display().to_string()
    }

    /// State of job `id` as the status shows it: a running or lost job is a
    /// row of the table with its state; a job that ended with exit code 0 is
    /// the one-line result `OK jobs \u{b7} job <id> \u{b7} exit_code 0`.
    fn state(&self, id: &str) -> String {
        let text = self.text(&format!("jobs \"{id}\""));
        let row = text
            .lines()
            .find(|line| line.starts_with(&format!("{id} ")));
        match row {
            Some(row) => row.split_whitespace().nth(1).unwrap_or_default().to_owned(),
            None if text.starts_with(&format!("OK jobs \u{b7} job {id} \u{b7} exit_code 0")) => {
                "exited".to_owned()
            }
            None => format!("unexpected: {text}"),
        }
    }

    /// Waits until job `id` has ended and returns its state; a job that is
    /// `lost` is returned at once.
    fn finished(&self, id: &str) -> String {
        let begun = Instant::now();
        loop {
            let state = self.state(id);
            if state != "running" {
                return state;
            }
            assert!(begun.elapsed() < PATIENCE, "job {id} did not end");
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn files(&self, directory: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                self.files(&path, found);
            } else {
                found.push(path);
            }
        }
    }

    fn state_files(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        self.files(self.home.path(), &mut found);
        found
    }

    /// Processes that supervise the jobs of the account.
    fn supervisors(&self) -> Vec<String> {
        let mut pids = Vec::new();
        for path in self.state_files() {
            let in_jobs = path.parent().and_then(Path::file_name) == Some("jobs".as_ref());
            let is_job = path
                .extension()
                .is_some_and(|extension| extension == "json")
                && path
                    .file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().starts_with('j'));
            if !(in_jobs && is_job) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(file) = serde_json::from_str::<serde_json::Value>(&text) else {
                continue;
            };
            if let Some(pid) = file
                .get("supervisor_pid")
                .and_then(serde_json::Value::as_u64)
            {
                let pid = pid.to_string();
                if !pids.contains(&pid) {
                    pids.push(pid);
                }
            }
        }
        pids
    }
}

impl Drop for Account {
    fn drop(&mut self) {
        for pid in self.supervisors() {
            Command::new("kill").arg(&pid).status().ok();
        }
    }
}

/// Identifier of the job that a result names: `job j3`.
fn job_id(text: &str) -> String {
    let at = text.find("job j").expect(text) + "job ".len();
    text[at..]
        .chars()
        .take_while(|character| !character.is_whitespace())
        .collect()
}

#[test]
fn a_run_that_outlives_its_wait_ends_as_a_job_and_is_not_lost() {
    let account = Account::new();
    let begun = Instant::now();
    let started = account.text(&format!(
        "run [\"sh\", \"-c\", \"sleep 2; echo done\"] cwd: \"{}\" wait: 500ms",
        account.work()
    ));
    assert!(started.starts_with("OK run \u{b7} running"), "{started}");
    assert!(
        begun.elapsed() < Duration::from_secs(20),
        "the call waited for the supervisor"
    );
    let id = job_id(&started);

    assert_eq!(account.finished(&id), "exited");
    let output = account.text(&format!("jobs \"{id}\" view: output"));
    assert!(output.contains("done"), "{output}");
}

#[test]
fn the_second_test_run_of_a_project_shows_the_estimate_of_the_first() {
    let account = Account::new();
    let run = |account: &Account| {
        account.text(&format!(
            "test.run \"{}\" command: [\"sh\", \"-c\", \"sleep 2; printf 'ok 1 - a\\\\nok 2 - b\\\\n'\"] wait: 500ms",
            account.work()
        ))
    };
    let first = run(&account);
    assert!(first.contains("running"), "{first}");
    assert!(!first.contains("\u{b7} est. "), "{first}");
    let id = job_id(&first);
    assert_eq!(account.finished(&id), "exited");

    let history = account
        .state_files()
        .into_iter()
        .find(|path| path.file_name() == Some("progress.json".as_ref()));
    assert!(history.is_some(), "the finished run left no history");

    let second = run(&account);
    assert!(second.contains("\u{b7} est. "), "{second}");
    assert_eq!(account.finished(&job_id(&second)), "exited");
}
