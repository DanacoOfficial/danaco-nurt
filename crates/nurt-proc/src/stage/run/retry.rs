// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::retry
// Responsibility:   Repeated attempts of `run` after a transient failure.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Repeated attempts of `run` after a transient failure.
//!
//! The parameters `retry`, `retry_on`, `retry_codes` and `retry_delay` give a
//! [`Policy`]; without `retry` a run is never repeated. After an attempt that
//! failed, [`cause`] decides from the exit code, the last lines of the output
//! and the changes of the attempt whether it is repeated, and names the cause.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use nurt_contracts::record::Tracking;

use crate::classify::{Judgement, TransientRules};
use crate::iface::{RenderedOutput, RunResult};

/// Largest value of `retry`.
pub(super) const MAX_RETRIES: u32 = 3;

/// Longest pause between two attempts.
pub(super) const DELAY_LIMIT: Duration = Duration::from_secs(30);

/// Pause before the first repetition when `retry_delay` is not given.
pub(super) const DEFAULT_DELAY: Duration = Duration::from_secs(2);

/// Bytes read from the end of an output file to find the last lines.
const TAIL_BYTES: u64 = 64 * 1024;

/// What causes a repetition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum On {
    /// Output that matches a rule of `nurt-transient-rules/1`.
    Transient,
    /// An exit code listed in `retry_codes`.
    Codes,
}

/// Policy of repeating a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Policy {
    /// Repetitions allowed after the first attempt.
    pub(super) retries: u32,
    /// Cause of a repetition.
    pub(super) on: On,
    /// Exit codes of `retry_on: codes`.
    pub(super) codes: Vec<i64>,
    /// Pause before the first repetition; doubled for each further one.
    pub(super) delay: Duration,
}

impl Policy {
    /// Pause before the repetition that follows `done` repetitions: the
    /// delay doubled `done` times, at most [`DELAY_LIMIT`].
    pub(super) fn pause(&self, done: usize) -> Duration {
        let factor = 1_u32.checked_shl(u32::try_from(done).unwrap_or(u32::MAX));
        factor
            .and_then(|factor| self.delay.checked_mul(factor))
            .map_or(DELAY_LIMIT, |pause| pause.min(DELAY_LIMIT))
    }
}

/// Cause of repeating the run that produced `result`, or `None` when it is
/// not repeated.
///
/// A run is repeated only when it exited with a code other than 0 without
/// being ended by the console, its output holds no compiler error or failed
/// test, the cause matches the policy and the attempt changed no files; an
/// attempt that did or whose changes are not detected is repeated only when
/// `command` is idempotent.
pub(super) fn cause(policy: &Policy, command: &[String], result: &RunResult) -> Option<String> {
    let end = &result.end;
    if end.killed_by.is_some() {
        return None;
    }
    let code = i64::from(end.exit_code?);
    if code == 0 {
        return None;
    }
    if result
        .output
        .diagnostics
        .as_ref()
        .is_some_and(|found| found.errors > 0)
    {
        return None;
    }
    let rules = TransientRules::builtin()?;
    let judgement = rules.judge(&output_tail(&result.output));
    if matches!(judgement, Judgement::Never(_)) {
        return None;
    }
    let cause = match (policy.on, judgement) {
        (On::Transient, Judgement::Transient(name)) => name,
        (On::Codes, _) if policy.codes.contains(&code) => format!("exit {code}"),
        _ => return None,
    };
    let unchanged = result.track.tracking != Tracking::None && result.track.changes.is_empty();
    (unchanged || rules.is_idempotent(command)).then_some(cause)
}

/// The end of the output of a run: the last bytes of its spool files, or the
/// shown output when the run has none.
fn output_tail(output: &RenderedOutput) -> String {
    let files: Vec<&Path> = match &output.output_file {
        Some(merged) => vec![merged.as_path()],
        None => [&output.stdout_file, &output.stderr_file]
            .into_iter()
            .flatten()
            .map(|path| path.as_path())
            .collect(),
    };
    let mut text = String::new();
    for path in files {
        if let Some(part) = read_tail(path) {
            text.push_str(&part);
            text.push('\n');
        }
    }
    if text.is_empty() {
        text = format!("{}\n{}", output.stdout, output.stderr);
    }
    text
}

/// Reads the end of the file as text.
fn read_tail(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES)))
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use nurt_contracts::env::WallTime;
    use nurt_contracts::record::{Change, ChangeAction, ExecDiagnostics, KilledBy};

    use super::*;
    use crate::iface::ProcessEnd;

    /// Builds the retry policy with two retries for the tests.
    fn policy(on: On, codes: &[i64]) -> Policy {
        Policy {
            retries: 2,
            on,
            codes: codes.to_vec(),
            delay: Duration::from_secs(2),
        }
    }

    /// Builds the end of the process from the exit code and the kill source.
    fn end(exit_code: Option<i32>, killed_by: Option<KilledBy>) -> ProcessEnd {
        ProcessEnd {
            exit_code,
            signal: None,
            signal_number: None,
            killed_by,
            limit_hit: None,
            finished: WallTime::from_unix_nanos(0),
            usage: crate::iface::ResourceUsage::default(),
            suspended_total: Duration::ZERO,
            stdin_closed_early: false,
            prompt: None,
        }
    }

    /// Builds the result of the run with the exit code and the standard error.
    fn result(exit_code: i32, stderr: &str) -> RunResult {
        RunResult {
            pid: 1,
            started: WallTime::from_unix_nanos(0),
            end: end(Some(exit_code), None),
            output: RenderedOutput {
                stderr: stderr.to_owned(),
                ..RenderedOutput::default()
            },
            track: crate::iface::TrackOutcome {
                tracking: Tracking::Scan,
                ..crate::iface::TrackOutcome::default()
            },
            op: None,
            job: None,
        }
    }

    /// Converts the words to the command.
    fn command(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    /// Covers the case: the pause doubles up to the limit.
    #[test]
    fn the_pause_doubles_up_to_the_limit() {
        let policy = Policy {
            delay: Duration::from_secs(4),
            ..policy(On::Transient, &[])
        };
        assert_eq!(policy.pause(0), Duration::from_secs(4));
        assert_eq!(policy.pause(1), Duration::from_secs(8));
        assert_eq!(policy.pause(2), Duration::from_secs(16));
        assert_eq!(policy.pause(3), DELAY_LIMIT);
        assert_eq!(policy.pause(200), DELAY_LIMIT);
    }

    /// Covers the case: a transient cause in the output is repeated and named.
    #[test]
    fn a_transient_cause_in_the_output_is_repeated_and_named() {
        let failed = result(1, "npm ERR! code ETIMEDOUT\n");
        assert_eq!(
            cause(
                &policy(On::Transient, &[]),
                &command(&["npm", "view", "x"]),
                &failed
            ),
            Some("ETIMEDOUT".to_owned())
        );
    }

    /// Covers the case: output without a transient cause is not repeated.
    #[test]
    fn output_without_a_transient_cause_is_not_repeated() {
        let failed = result(1, "error: no such file\n");
        assert_eq!(
            cause(&policy(On::Transient, &[]), &command(&["make"]), &failed),
            None
        );
    }

    /// Covers the case: a success a signal and a console kill are never repeated.
    #[test]
    fn a_success_a_signal_and_a_console_kill_are_never_repeated() {
        let command = command(&["make"]);
        let policy = policy(On::Codes, &[0, 1]);
        assert_eq!(cause(&policy, &command, &result(0, "ETIMEDOUT")), None);
        let mut signalled = result(1, "ETIMEDOUT");
        signalled.end = end(None, None);
        assert_eq!(cause(&policy, &command, &signalled), None);
        let mut killed = result(1, "ETIMEDOUT");
        killed.end = end(Some(1), Some(KilledBy::Timeout));
        assert_eq!(cause(&policy, &command, &killed), None);
    }

    /// Covers the case: compiler errors and failed tests are never repeated.
    #[test]
    fn compiler_errors_and_failed_tests_are_never_repeated() {
        let transient = "Connection reset by peer\n";
        let compile = format!("{transient}error[E0432]: unresolved import `x`\n");
        let tests = format!("{transient}test result: FAILED. 1 passed; 1 failed\n");
        for text in [compile, tests] {
            let failed = result(101, &text);
            assert_eq!(
                cause(
                    &policy(On::Transient, &[]),
                    &command(&["cargo", "fetch"]),
                    &failed
                ),
                None
            );
            assert_eq!(
                cause(
                    &policy(On::Codes, &[101]),
                    &command(&["cargo", "fetch"]),
                    &failed
                ),
                None
            );
        }
    }

    /// The errors of a recognised tool are never a reason to run again.
    #[test]
    fn recognised_errors_of_a_tool_are_never_repeated() {
        let mut failed = result(1, "ETIMEDOUT\n");
        failed.output.diagnostics = Some(ExecDiagnostics {
            tool: "cargo".to_owned(),
            errors: 2,
            failed: None,
            passed: None,
            skipped: None,
            warnings: 0,
            distinct_errors: None,
            first: Vec::new(),
        });
        assert_eq!(
            cause(
                &policy(On::Transient, &[]),
                &command(&["cargo", "fetch"]),
                &failed
            ),
            None
        );
    }

    /// Covers the case: exit codes are repeated only with retry on codes.
    #[test]
    fn exit_codes_are_repeated_only_with_retry_on_codes() {
        let failed = result(75, "temporary failure\n");
        assert_eq!(
            cause(&policy(On::Codes, &[75, 76]), &command(&["job"]), &failed),
            Some("exit 75".to_owned())
        );
        assert_eq!(
            cause(&policy(On::Codes, &[76]), &command(&["job"]), &failed),
            None
        );
        assert_eq!(
            cause(&policy(On::Transient, &[75]), &command(&["job"]), &failed),
            None
        );
        let transient = result(75, "ETIMEDOUT\n");
        assert_eq!(
            cause(&policy(On::Codes, &[76]), &command(&["job"]), &transient),
            None
        );
    }

    /// Covers the case: an attempt that changed files is repeated only when idempotent.
    #[test]
    fn an_attempt_that_changed_files_is_repeated_only_when_idempotent() {
        let mut failed = result(1, "Connection reset by peer\n");
        failed.track.changes = vec![Change::new("/w/a", ChangeAction::Create)];
        let policy = policy(On::Transient, &[]);
        assert_eq!(cause(&policy, &command(&["deploy-tool"]), &failed), None);
        assert_eq!(
            cause(&policy, &command(&["cargo", "fetch"]), &failed),
            Some("ECONNRESET".to_owned())
        );
    }

    /// Covers the case: undetected changes count as changes.
    #[test]
    fn undetected_changes_count_as_changes() {
        let mut failed = result(1, "Connection reset by peer\n");
        failed.track.tracking = Tracking::None;
        let policy = policy(On::Transient, &[]);
        assert_eq!(cause(&policy, &command(&["deploy-tool"]), &failed), None);
        assert_eq!(
            cause(&policy, &command(&["git", "fetch"]), &failed),
            Some("ECONNRESET".to_owned())
        );
    }

    /// Covers the case: the cause is read from the end of the output files.
    #[test]
    fn the_cause_is_read_from_the_end_of_the_output_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("out.txt");
        let mut text = String::from("EAI_AGAIN early\n");
        text.push_str(&"filler line\n".repeat(20_000));
        text.push_str("npm ERR! 503 Service Unavailable\n");
        std::fs::write(&file, text).unwrap();
        let mut failed = result(1, "");
        failed.output.output_file = Some(file);
        assert_eq!(
            cause(
                &policy(On::Transient, &[]),
                &command(&["npm", "view"]),
                &failed
            ),
            Some("registry_5xx".to_owned())
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
