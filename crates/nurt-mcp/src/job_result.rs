// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-mcp::job_result
// Responsibility:   Data of the notification about a finished job: state, exit code, end of the output, changes and operation.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Data of the notifications about jobs.
//!
//! The `data` of the notification `notifications/message` of the logger
//! `nurt.job` is an object of the same shape for the start and for the end of
//! a job. The common fields are `text` (one line), `job`, `state`, `program`
//! (the name of the program, without its arguments), `label` and `started`.
//! The end adds `elapsed_ms`, `exit_code`, `signal`, `stdout_tail`,
//! `stderr_tail`, `changes`, `op` and `output_file`, so that an agent learns
//! the result of a background job without reading the job. The end of the
//! output is bounded: at most [`TAIL_LINES`] lines of each stream and
//! [`LINE_CHARS`] characters of a line.

use nurt_contracts::stage::{JobFinished, JobStarted};
use serde_json::{Value, json};

use crate::events::end_name;

/// Largest number of lines of one stream in the notification; the last
/// lines are kept.
const TAIL_LINES: usize = 20;

/// Largest number of characters of one line of the output in the
/// notification; a longer line is cut and ends with `…`.
const LINE_CHARS: usize = 300;

/// The last lines of a stream, each cut to [`LINE_CHARS`] characters.
fn bounded_tail(lines: &[String]) -> Vec<String> {
    let skipped = lines.len().saturating_sub(TAIL_LINES);
    lines
        .iter()
        .skip(skipped)
        .map(|line| {
            if line.chars().count() > LINE_CHARS {
                let cut: String = line.chars().take(LINE_CHARS).collect();
                format!("{cut}…")
            } else {
                line.clone()
            }
        })
        .collect()
}

/// Name of the program of a command line, without its directory and its
/// arguments.
fn program_of(command: &[String]) -> Option<String> {
    command
        .first()
        .map(|word| word.rsplit(['/', '\\']).next().unwrap_or(word).to_owned())
}

/// Data of the notification about the started job: `text` is the one line of
/// the start, the other fields are the common fields of the notifications.
pub(crate) fn started_data(started: &JobStarted, text: String) -> Value {
    json!({
        "text": text,
        "job": started.id,
        "state": "running",
        "program": program_of(&started.command),
        "label": started.label,
        "started": started.started.to_string(),
    })
}

/// Data of the notification about the finished job: `text` is the one line
/// of the verdict, `started` the data of the start of the same job, from which
/// the program, the label and the time of the start come, and the other
/// fields carry the result of the job.
pub(crate) fn finished_data(finished: &JobFinished, text: String, started: &Value) -> Value {
    json!({
        "text": text,
        "job": finished.id,
        "state": end_name(finished.state),
        "program": started["program"],
        "label": started["label"],
        "started": started["started"],
        "elapsed_ms": finished.elapsed.as_millis(),
        "exit_code": finished.exit_code,
        "signal": finished.signal,
        "stdout_tail": bounded_tail(&finished.stdout_tail),
        "stderr_tail": bounded_tail(&finished.stderr_tail),
        "changes": finished.changes,
        "op": finished.op,
        "output_file": finished.output_file,
    })
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::{JobEnd, JobFinished, JobStarted};
    use nurt_contracts::value::{Duration, Instant};
    use serde_json::{Value, json};

    use super::{LINE_CHARS, TAIL_LINES, finished_data, started_data};

    /// The data of the start of the job `j3`, a `cargo build` with no label.
    fn started() -> Value {
        started_data(
            &JobStarted {
                id: "j3".to_owned(),
                label: None,
                command: vec!["/usr/bin/cargo".to_owned(), "build".to_owned()],
                cwd: "/srv/app".to_owned(),
                pid: 7,
                started: Instant::from_unix_nanos(0),
            },
            "j3 started".to_owned(),
        )
    }

    /// A failed job whose streams hold `stdout` and `stderr`.
    fn finished(stdout: Vec<String>, stderr: Vec<String>) -> JobFinished {
        JobFinished {
            id: "j3".to_owned(),
            state: JobEnd::Failed,
            exit_code: Some(101),
            signal: None,
            elapsed: Duration::from_millis(1500),
            output_file: None,
            changes: 2,
            summary: None,
            stdout_tail: stdout,
            stderr_tail: stderr,
            op: Some(7),
        }
    }

    /// The data of a finished job holds every field of its result.
    #[test]
    fn the_data_carries_the_result_of_the_job() {
        let data = finished_data(
            &finished(vec!["built".to_owned()], vec!["error".to_owned()]),
            "j3 failed · exit 101".to_owned(),
            &started(),
        );
        assert_eq!(
            data,
            json!({
                "text": "j3 failed · exit 101",
                "job": "j3",
                "state": "failed",
                "program": "cargo",
                "label": null,
                "started": "1970-01-01T00:00:00Z",
                "elapsed_ms": 1500,
                "exit_code": 101,
                "signal": null,
                "stdout_tail": ["built"],
                "stderr_tail": ["error"],
                "changes": 2,
                "op": 7,
                "output_file": null,
            })
        );
    }

    /// The start and the end of a job have the common fields of one shape.
    #[test]
    fn the_start_and_the_end_share_their_common_fields() {
        let start = started();
        assert_eq!(start["state"], "running");
        assert_eq!(start["program"], "cargo");
        let end = finished_data(&finished(Vec::new(), Vec::new()), String::new(), &start);
        for field in ["job", "program", "label", "started"] {
            assert_eq!(start[field], end[field], "{field}");
        }
    }

    /// The end of the output keeps the last lines and cuts a long line.
    #[test]
    fn the_end_of_the_output_is_bounded() {
        let lines = (0..TAIL_LINES + 5)
            .map(|number| format!("line {number}"))
            .collect();
        let long = "x".repeat(LINE_CHARS + 10);
        let data = finished_data(&finished(lines, vec![long]), String::new(), &started());
        assert_eq!(
            data["stdout_tail"].as_array().map(Vec::len),
            Some(TAIL_LINES)
        );
        assert_eq!(data["stdout_tail"][0], "line 5");
        let cut = data["stderr_tail"][0].as_str().unwrap_or_default();
        assert_eq!(cut.chars().count(), LINE_CHARS + 1);
        assert!(cut.ends_with('…'));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
