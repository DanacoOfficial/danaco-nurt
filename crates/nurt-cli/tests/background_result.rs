// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/background_result.rs
// Responsibility:   Smoke test of the results of calls that continue in the background of `nurt serve`.
// Dependencies:     serde_json, tempfile
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Smoke test of the results of calls that continue in the background of
//! `nurt serve`: a call that has not ended after the wait of the server is
//! answered with the status `running`, and its result comes once, in
//! `background`, with the next answer, whether that answer is a result or an
//! error. The programs are `sleep`, so the test needs a Unix system.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "assertions of a test file"
)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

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

/// Seconds the program of a call runs: longer than the wait of the server
/// (3.5 s), so the call continues in the background.
const PROGRAM_SECONDS: u64 = 5;

/// Time the test leaves a call in the background to end.
const SETTLE: Duration = Duration::from_secs(PROGRAM_SECONDS + 3);

/// A server `nurt serve --stdio` with its state in a temporary directory.
struct Server {
    _home: tempfile::TempDir,
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next_id: u64,
}

impl Server {
    fn start() -> Self {
        let home = tempfile::tempdir().unwrap();
        let mut child = Command::new(bin())
            .args(["serve", "--stdio"])
            // The programs run in the temporary directory, which `run` watches.
            .current_dir(home.path())
            .env_clear()
            .env("HOME", home.path())
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut server = Self {
            _home: home,
            child,
            input,
            output,
            next_id: 0,
        };
        let reply = server.call("initialize", json!({"protocol": "nurt-rpc/1"}));
        assert_eq!(reply["result"]["protocol"], "nurt-rpc/1", "{reply}");
        server
    }

    /// Sends a request and returns the reply with its identifier; the
    /// notifications before it are skipped.
    fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(self.input, "{request}").unwrap();
        self.input.flush().unwrap();
        loop {
            let mut line = String::new();
            assert!(
                self.output.read_line(&mut line).unwrap() > 0,
                "the server closed its output"
            );
            let reply: Value = serde_json::from_str(&line).unwrap();
            if reply["id"] == json!(id) {
                return reply;
            }
        }
    }

    /// The report of the program run by the server.
    fn run(&mut self, program: &str) -> Value {
        let reply = self.call("run", json!({"nurt": "1.0", "program": program}));
        reply["result"]["report"].clone()
    }

    /// Starts a program that outlives the wait of the server and returns the
    /// identifier of the job or call that continues in the background, whose
    /// result comes with the next answer.
    fn start_in_background(&mut self) -> String {
        let report = self.run(&format!("run [\"sleep\", \"{PROGRAM_SECONDS}\"]"));
        assert_eq!(report["status"], "running", "{report}");
        let fields = &report["job"]["fields"];
        assert_eq!(fields["delivery"]["v"], "next_answer", "{report}");
        fields["id"]["v"]
            .as_str()
            .unwrap_or_else(|| panic!("no identifier of the job: {report}"))
            .to_owned()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// The identifiers of the results in `background` of a report.
fn delivered(report: &Value) -> Vec<String> {
    report["background"]
        .as_array()
        .map(|results| {
            results
                .iter()
                .filter_map(|result| result["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Covers the case: the result of a call that continued in the background
/// comes once with the next answer, an error as well as a result.
#[test]
fn a_background_result_comes_once_with_the_next_error_or_result() {
    let mut server = Server::start();

    let first = server.start_in_background();
    std::thread::sleep(SETTLE);
    let error = server.run("filter (");
    assert_eq!(error["status"], "failed", "{error}");
    assert_eq!(error["error"]["code"], "E_SYNTAX", "{error}");
    // The job that the call left may end before the answer as well, so its
    // own result can come with the call; each comes once.
    let with_error = delivered(&error);
    assert!(with_error.contains(&first), "{error}");

    let second = server.start_in_background();
    assert_ne!(first, second);
    std::thread::sleep(SETTLE);
    let done = server.run("evaluate 1");
    assert_eq!(done["status"], "ok", "{done}");
    let with_result = delivered(&done);
    assert!(with_result.contains(&second), "{done}");
    assert!(
        with_result.iter().all(|id| !with_error.contains(id)),
        "a result is given once: {done}"
    );

    let again = server.run("evaluate 1");
    assert!(
        delivered(&again).is_empty(),
        "a result is given once: {again}"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
