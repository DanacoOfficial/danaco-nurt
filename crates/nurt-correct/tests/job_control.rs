// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/job_control.rs
// Responsibility:   Translation of job control and of interactive programs of bash and PowerShell.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of job control and of interactive programs of bash and
//! PowerShell: `fg`, `bg`, `kill` and `wait` on jobs of the shell, the cmdlets
//! of jobs, and the programs that need a terminal, which become `run` and get
//! the terminal when the session is interactive.

#![allow(
    clippy::panic,
    reason = "a helper of the test fails the test with the input that broke it"
)]

use nurt_contracts::error::ErrorCode;
use nurt_correct::bash::{Mode, TranslateContext, translate_with};
use nurt_correct::powershell::translate as translate_powershell;

/// Script mode with a working directory for programs given by name.
const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

/// Translation of a line of bash in a script that starts in `/srv/app`.
fn bash(line: &str) -> String {
    let text = format!("cd /srv/app && {line}");
    translate_with(&text, &SCRIPT)
        .unwrap_or_else(|| panic!("{line:?} is not a bash habit"))
        .unwrap_or_else(|error| panic!("{line:?}: {}", error.message))
        .text()
}

fn powershell(line: &str) -> String {
    translate_powershell(line)
        .unwrap_or_else(|| panic!("{line:?} is not a PowerShell habit"))
        .text()
}

#[test]
fn fg_waits_for_the_job() {
    let text = bash("fg %1");
    assert!(text.starts_with("jobs \"j1\" wait:"), "{text}");
    let text = bash("fg 2");
    assert!(text.starts_with("jobs \"j2\" wait:"), "{text}");
}

#[test]
fn wait_waits_for_one_job_or_for_all() {
    let one = bash("wait %3");
    assert!(one.starts_with("jobs \"j3\" wait:"), "{one}");
    let all = bash("wait");
    assert!(all.starts_with("jobs wait:"), "{all}");
    assert!(all.contains("until: all_finished"), "{all}");
}

#[test]
fn bg_continues_a_job() {
    assert_eq!(bash("bg %1"), "jobs \"j1\"\n|> resume");
    assert_eq!(bash("bg"), "jobs state: suspended\n|> resume");
}

#[test]
fn kill_with_a_job_specification_stops_the_job() {
    assert_eq!(bash("kill %1"), "jobs \"j1\"\n|> stop");
    assert_eq!(bash("kill -9 %2"), "jobs \"j2\"\n|> stop signal: kill");
}

#[test]
fn kill_with_a_process_identifier_still_stops_a_process() {
    let text = bash("kill 4242");
    assert!(text.contains("processes"), "{text}");
    assert!(text.contains("4242"), "{text}");
}

#[test]
fn a_number_without_a_percent_sign_is_a_process_for_wait() {
    let error = translate_with("wait 4242", &SCRIPT)
        .expect("a bash habit")
        .expect_err("a process identifier is not a job");
    assert_eq!(error.code, ErrorCode::Uncorrectable);
}

#[test]
fn programs_that_need_a_terminal_become_run() {
    for (line, expected) in [
        ("vim notes.txt", "run [\"vim\", \"notes.txt\"]"),
        ("less app.log", "run [\"less\", \"app.log\"]"),
        ("top", "run [\"top\"]"),
        ("ssh build-host", "run [\"ssh\", \"build-host\"]"),
        ("python3", "run [\"python3\"]"),
        ("mysql", "run [\"mysql\"]"),
    ] {
        let text = bash(line);
        assert!(text.contains(expected), "{line}: {text}");
    }
}

#[test]
fn the_cmdlets_of_jobs_translate() {
    assert_eq!(powershell("Get-Job"), "jobs");
    assert!(powershell("Get-Job -Id 3").contains("\"j3\""));
    let wait = powershell("Wait-Job -Id 2");
    assert!(
        wait.starts_with("jobs ") && wait.contains("\"j2\""),
        "{wait}"
    );
    assert!(wait.contains("wait: 1h"), "{wait}");
    let limited = powershell("Wait-Job -Id 2 -Timeout 30");
    assert!(limited.contains("wait: 30s"), "{limited}");
    let output = powershell("Receive-Job -Id 2");
    assert!(output.contains("view: output"), "{output}");
    let stop = powershell("Stop-Job -Id 4");
    assert!(
        stop.contains("\"j4\"") && stop.ends_with("|> stop"),
        "{stop}"
    );
    let remove = powershell("Remove-Job -Id 4");
    assert!(
        remove.contains("\"j4\"") && remove.ends_with("|> remove"),
        "{remove}"
    );
}

#[test]
fn start_job_runs_the_program_in_the_background() {
    let text = powershell("Start-Job -FilePath C:\\tools\\build.exe -ArgumentList all");
    assert!(text.starts_with("run ["), "{text}");
    assert!(text.contains("background: true"), "{text}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
