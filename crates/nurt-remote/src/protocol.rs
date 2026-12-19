// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::protocol
// Responsibility:   The conversation with `nurt serve` on a remote host: the messages that are sent and the reading of the answer.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The conversation with `nurt serve` on a remote host: the messages that are
//! sent and the reading of the answer.
//!
//! The remote side runs `nurt serve`, the JSON-RPC server `nurt-rpc/1` with
//! one JSON document per line. The three messages (`initialize`, `run` and
//! `shutdown`) are written to its standard input in one piece, and the answer
//! to the `run` is read from its standard output after it ends. Because the
//! program travels as a JSON string, no quoting of the remote shell reaches
//! it.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::value::Record;
use serde_json::{Value, json};

/// Identifier of the `initialize` request.
const INITIALIZE_ID: u64 = 1;
/// Identifier of the `run` request.
const RUN_ID: u64 = 2;
/// Identifier of the `shutdown` request.
const SHUTDOWN_ID: u64 = 3;

/// Most records that a call takes from the remote host.
pub const MAX_LIMIT: u64 = 5_000;

/// The answer of the remote host to a program.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The records of the program.
    pub records: Vec<Record>,
    /// Status of the report: `ok`, `planned`, `partial`, `running`.
    pub status: String,
    /// Kind of the operation of the remote report.
    pub kind: String,
    /// Number of the log entry on the remote host.
    pub op: Option<u64>,
    /// Number of changes that the remote report lists.
    pub changes: u64,
    /// More records exist than the call asked for.
    pub more: bool,
}

/// The three messages of a conversation, one per line, ending in a line feed.
///
/// `dry` runs the program as a preview on the remote host. `limit` bounds the
/// records of the answer.
///
/// ```
/// let text = nurt_remote::protocol::session("list \"/tmp\"", false, Some(10));
/// assert_eq!(text.lines().count(), 3);
/// assert!(text.contains("\"method\":\"run\""));
/// ```
///
/// The three lines are the messages of one session.
#[must_use]
pub fn session(program: &str, dry: bool, limit: Option<u64>) -> String {
    session_with(program, dry, limit, false)
}

/// The three messages of a conversation, as [`session`] writes them, with
/// the option `approve` of the remote run when `approve` is true, so that a
/// critical command of the program does not stop at `E_APPROVAL_REQUIRED`.
#[must_use]
pub fn session_with(program: &str, dry: bool, limit: Option<u64>, approve: bool) -> String {
    let mut options = json!({ "format": "json", "verbosity": "quiet" });
    if let Some(members) = options.as_object_mut() {
        if dry {
            members.insert("preview".to_owned(), Value::Bool(true));
        }
        if approve {
            members.insert("approve".to_owned(), Value::Bool(true));
        }
        if let Some(limit) = limit {
            members.insert("limit".to_owned(), Value::from(limit.clamp(1, MAX_LIMIT)));
        }
    }
    let messages = [
        json!({
            "jsonrpc": "2.0",
            "id": INITIALIZE_ID,
            "method": "initialize",
            "params": {
                "protocol": "nurt-rpc/1",
                "client": { "name": "nurt-remote", "version": env!("CARGO_PKG_VERSION") },
            },
        }),
        json!({
            "jsonrpc": "2.0",
            "id": RUN_ID,
            "method": "run",
            "params": { "nurt": "1.0", "program": program, "options": options },
        }),
        json!({ "jsonrpc": "2.0", "id": SHUTDOWN_ID, "method": "shutdown" }),
    ];
    let mut text = String::new();
    for message in messages {
        text.push_str(&message.to_string());
        text.push('\n');
    }
    text
}

/// The version that the remote engine reported in its answer to
/// `initialize`, or `None` when the output has no such answer.
#[must_use]
pub fn engine_version(output: &str) -> Option<String> {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .find(|message| message.get("id").and_then(Value::as_u64) == Some(INITIALIZE_ID))
        .and_then(|message| {
            message
                .get("result")
                .and_then(|result| text_of(result, "version"))
                .map(str::to_owned)
        })
}

/// Builds the error for a failure reported by the remote side.
fn remote_failure(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::ExternalFailed, message)
}

/// Returns the text member of the value.
fn text_of<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name).and_then(Value::as_str)
}

/// The answer to the `run` request, read from the standard output of
/// `nurt serve`.
///
/// # Errors
///
/// `E_EXTERNAL_FAILED` when the output holds no answer to the `run`, when the
/// server refuses the conversation, or when the report of the remote program
/// has the status `failed`; the message carries the code and the text of the
/// remote error, and `remote_code` in the details.
pub fn answer(output: &str) -> Result<Answer> {
    let mut run: Option<Value> = None;
    let mut initialize: Option<Value> = None;
    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match message.get("id").and_then(Value::as_u64) {
            Some(RUN_ID) => run = Some(message),
            Some(INITIALIZE_ID) => initialize = Some(message),
            _ => {}
        }
    }
    let Some(message) = run else {
        let refused = initialize
            .as_ref()
            .and_then(|message| message.get("error"))
            .and_then(|error| text_of(error, "message"))
            .map(str::to_owned);
        return Err(remote_failure(match refused {
            Some(reason) => format!("the remote engine refused the conversation: {reason}"),
            None => "the remote host gave no answer to the program; is `nurt` installed there?"
                .to_owned(),
        }));
    };
    if let Some(error) = message.get("error") {
        let text = text_of(error, "message").unwrap_or("the remote engine failed");
        let response = error.get("data").and_then(|data| data.get("response"));
        if let Some(report) = response.and_then(|response| response.get("report")) {
            return failed_report(report);
        }
        return Err(remote_failure(format!(
            "the remote engine answered: {text}"
        )));
    }
    let report = message
        .get("result")
        .and_then(|result| result.get("report"))
        .ok_or_else(|| remote_failure("the answer of the remote engine has no report"))?;
    let status = text_of(report, "status").unwrap_or("ok");
    if status == "failed" {
        return failed_report(report);
    }
    let rows = report
        .get("records")
        .and_then(|records| records.get("rows"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut records = Vec::with_capacity(rows.len());
    for row in rows {
        records.push(serde_json::from_value::<Record>(row).map_err(|error| {
            remote_failure(format!(
                "a record of the remote engine is not valid: {error}"
            ))
        })?);
    }
    Ok(Answer {
        records,
        status: status.to_owned(),
        kind: text_of(report, "kind").unwrap_or_default().to_owned(),
        op: report.get("op").and_then(Value::as_u64),
        changes: report
            .get("changes")
            .and_then(Value::as_array)
            .map_or(0, |changes| changes.len() as u64),
        more: report.get("next_cursor").is_some(),
    })
}

/// Builds the answer for a report that describes a failure.
fn failed_report(report: &Value) -> Result<Answer> {
    let error = report.get("error");
    let code = error
        .and_then(|error| text_of(error, "code"))
        .unwrap_or("E_STAGE_FAILED");
    let message = error
        .and_then(|error| text_of(error, "message"))
        .unwrap_or("the remote program failed");
    Err(
        remote_failure(format!("the remote program failed with {code}: {message}"))
            .with_detail("remote_code", Value::from(code)),
    )
}

#[cfg(test)]
#[allow(clippy::panic, reason = "a test fails by panicking")]
mod tests {
    use super::*;

    /// Builds the JSON-RPC line that carries the report.
    fn run_line(report: &Value) -> String {
        json!({ "jsonrpc": "2.0", "id": 2, "result": { "nurt": "1.0", "report": report } })
            .to_string()
    }

    /// Covers the case: the session has three messages with the program as a string.
    #[test]
    fn the_session_has_three_messages_with_the_program_as_a_string() {
        let text = session("find \"/a\" glob: \"*.rs\"", true, Some(20));
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0]["method"], "initialize");
        assert_eq!(lines[1]["params"]["program"], "find \"/a\" glob: \"*.rs\"");
        assert_eq!(lines[1]["params"]["options"]["preview"], true);
        assert_eq!(lines[1]["params"]["options"]["limit"], 20);
        assert_eq!(lines[2]["method"], "shutdown");
        let plain = session("info \"/a\"", false, None);
        assert!(!plain.contains("preview"));
        assert!(!plain.contains("\"limit\""));
    }

    /// Covers the case: reads the records of an answer.
    #[test]
    fn reads_the_records_of_an_answer() {
        let row = json!({ "kind": "map", "fields": { "name": { "t": "text", "v": "a" } } });
        let report = json!({
            "nurt": "1.0", "status": "ok", "kind": "list", "op": 7,
            "changes": [{ "path": "/a", "action": "create" }],
            "records": { "type": "entry", "rows": [row] },
            "next_cursor": "c1"
        });
        let output = format!(
            "{}\n{}\n",
            json!({ "jsonrpc": "2.0", "id": 1, "result": {} }),
            run_line(&report)
        );
        let answer = answer(&output).unwrap();
        assert_eq!(answer.records.len(), 1);
        assert_eq!(answer.kind, "list");
        assert_eq!(answer.op, Some(7));
        assert_eq!(answer.changes, 1);
        assert!(answer.more);
    }

    /// Covers the case: a failed report carries the remote code.
    #[test]
    fn a_failed_report_carries_the_remote_code() {
        let report = json!({
            "nurt": "1.0", "status": "failed", "kind": "remove",
            "error": { "code": "E_NOT_FOUND", "message": "no such file" }
        });
        let error = answer(&run_line(&report)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::ExternalFailed);
        assert!(error.to_string().contains("E_NOT_FOUND"));
    }

    /// Covers the case: an output without an answer says that nurt may be missing.
    #[test]
    fn an_output_without_an_answer_says_that_nurt_may_be_missing() {
        let error = answer("bash: nurt: command not found\n").unwrap_err();
        assert!(error.to_string().contains("installed"));
        let refused = json!({
            "jsonrpc": "2.0", "id": 1, "error": { "code": -32004, "message": "another version" }
        })
        .to_string();
        assert!(
            answer(&refused)
                .unwrap_err()
                .to_string()
                .contains("another version")
        );
    }

    /// Covers the case: a record that is not valid is an error.
    #[test]
    fn a_record_that_is_not_valid_is_an_error() {
        let report = json!({
            "nurt": "1.0", "status": "ok", "kind": "list",
            "records": { "type": "entry", "rows": [{ "bogus": 1 }] }
        });
        assert!(answer(&run_line(&report)).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
