// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::verdict
// Responsibility:   Verdict of a program run: counters, first errors and digest.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Verdict of a program run.
//!
//! The record `exec` of a run, and the record `job` of a job that finished,
//! may carry the errors that the output of a known tool held in the field
//! `diagnostics` and one line about a successful run in the field `digest`.
//! This module reads both from a record, or `diagnostics` from the JSON of an
//! error detail, and writes them as the lines that the formats show instead
//! of the raw output. A record without the fields has no verdict: every
//! reader returns `None` for it.

use nurt_contracts::value::{Fields, Record, Value};
use serde_json::Value as Json;

use crate::units::{format_count, plural};

/// Most errors that a verdict lists; the record holds no more.
pub(crate) const MAX_ENTRIES: usize = 10;

/// Lines of raw output that stay below a verdict.
pub(crate) const TAIL_LINES: usize = 5;

/// Name of the record field with the errors of a known tool.
pub(crate) const DIAGNOSTICS_FIELD: &str = "diagnostics";

/// Name of the record field with the line about a successful run.
pub(crate) const DIGEST_FIELD: &str = "digest";

/// Name of the error detail that carries the evidence of a failed run.
pub(crate) const EXEC_DETAIL: &str = "exec";

/// One error of a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// `file`, `file:line` or `file:line:col`; empty when the tool named none.
    pub(crate) place: String,
    /// Code of the error, such as `E0308`.
    pub(crate) code: Option<String>,
    /// Message of the error.
    pub(crate) message: String,
    /// Places the same error was reported at, when more than one.
    pub(crate) count: Option<u64>,
}

/// Errors and warnings that the output of a known tool held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostics {
    /// Tool whose format was recognised.
    pub(crate) tool: String,
    /// Number of errors in the output.
    pub(crate) errors: u64,
    /// Of the errors, the tests that failed; only `pytest` tells them from the
    /// errors outside a test.
    pub(crate) failed: Option<u64>,
    /// Number of warnings in the output.
    pub(crate) warnings: u64,
    /// The first distinct errors.
    pub(crate) first: Vec<Entry>,
}

impl Entry {
    /// The line of the error: `src/a.rs:12:5  E0308  mismatched types (×3)`.
    pub(crate) fn line(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if !self.place.is_empty() {
            parts.push(&self.place);
        }
        if let Some(code) = self.code.as_deref().filter(|code| !code.is_empty()) {
            parts.push(code);
        }
        parts.push(&self.message);
        let mut line = parts.join("  ");
        if let Some(count) = self.count.filter(|count| *count > 1) {
            line.push_str(&format!(" (\u{d7}{})", format_count(count)));
        }
        line
    }

    /// Number of errors that the entry stands for.
    fn weight(&self) -> u64 {
        self.count.unwrap_or(1).max(1)
    }
}

impl Diagnostics {
    /// Reads the field `diagnostics` of a record; `None` when the record has
    /// none or it names no tool.
    pub(crate) fn of(record: &Record) -> Option<Self> {
        let fields = fields_of(record.get(DIAGNOSTICS_FIELD)?)?;
        let tool = text_field(fields, "tool")?;
        let first = match fields.get("first") {
            Some(Value::List(items)) => items
                .iter()
                .filter_map(fields_of)
                .filter_map(entry_of)
                .take(MAX_ENTRIES)
                .collect(),
            _ => Vec::new(),
        };
        Some(Self {
            tool,
            errors: number_field(fields, "errors").unwrap_or(0),
            failed: number_field(fields, "failed"),
            warnings: number_field(fields, "warnings").unwrap_or(0),
            first,
        })
    }

    /// Reads the JSON of `diagnostics` as an error carries it in its detail
    /// `exec`.
    pub(crate) fn of_json(json: &Json) -> Option<Self> {
        let tool = json.get("tool")?.as_str()?.to_owned();
        let first = json
            .get("first")
            .and_then(Json::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(entry_of_json)
                    .take(MAX_ENTRIES)
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            tool,
            errors: json.get("errors").and_then(Json::as_u64).unwrap_or(0),
            failed: json.get("failed").and_then(Json::as_u64),
            warnings: json.get("warnings").and_then(Json::as_u64).unwrap_or(0),
            first,
        })
    }

    /// The counters: `cargo: 40 errors, 40 warnings`. A tool that tells the
    /// failed tests from the other errors, `pytest`, gives each its own count:
    /// `pytest: 2 failed, 1 error, 0 warnings`.
    pub(crate) fn counters(&self) -> String {
        let warnings = plural(self.warnings, "warning", "warnings");
        match self.failed.filter(|failed| *failed > 0) {
            Some(failed) => {
                let mut parts = vec![format!("{} failed", format_count(failed))];
                let others = self.errors.saturating_sub(failed);
                if others > 0 {
                    parts.push(plural(others, "error", "errors"));
                }
                parts.push(warnings);
                format!("{}: {}", self.tool, parts.join(", "))
            }
            None => format!(
                "{}: {}, {}",
                self.tool,
                plural(self.errors, "error", "errors"),
                warnings
            ),
        }
    }

    /// Number of errors that the first `listed` entries do not account for.
    pub(crate) fn remaining(&self, listed: usize) -> u64 {
        let shown: u64 = self.first.iter().take(listed).map(Entry::weight).sum();
        self.errors.saturating_sub(shown)
    }

    /// The line about the errors that the first `listed` entries do not
    /// account for, or `None` when they account for all of them.
    pub(crate) fn more_line(&self, listed: usize) -> Option<String> {
        let remaining = self.remaining(listed);
        (remaining > 0).then(|| {
            format!(
                "\u{2026} {} more {}",
                format_count(remaining),
                if self.failed == Some(self.errors) {
                    "failed"
                } else if remaining == 1 {
                    "error"
                } else {
                    "errors"
                }
            )
        })
    }
}

/// The lines of a verdict: the counters, then at most `limit` errors and the
/// line about the errors left out, both indented by `indent`.
pub(crate) fn lines(diagnostics: &Diagnostics, indent: &str, limit: usize) -> Vec<String> {
    let shown = diagnostics.first.len().min(limit);
    let mut lines = vec![diagnostics.counters()];
    lines.extend(
        diagnostics
            .first
            .iter()
            .take(shown)
            .map(|entry| format!("{indent}{}", entry.line())),
    );
    lines.extend(
        diagnostics
            .more_line(shown)
            .map(|more| format!("{indent}{more}")),
    );
    lines
}

/// The field `digest` of a record: one line about a successful run.
pub(crate) fn digest_of(record: &Record) -> Option<&str> {
    match record.get(DIGEST_FIELD)? {
        Value::Text(text) if !text.is_empty() => Some(text),
        _ => None,
    }
}

/// The part of a digest that gives the counters of a known tool, such as
/// `cargo: 0 errors, 3 warnings`.
pub(crate) fn digest_counters(digest: &str) -> Option<&str> {
    digest.split("; ").find(|part| {
        part.split_once(": ").is_some_and(|(tool, rest)| {
            !tool.is_empty()
                && !tool.contains(' ')
                && (rest.contains(" error") || rest.contains(" failed"))
                && rest.contains(" warning")
        })
    })
}

fn fields_of(value: &Value) -> Option<&Fields> {
    match value {
        Value::Map(fields) => Some(fields),
        Value::Record(record) => Some(&record.fields),
        _ => None,
    }
}

fn text_field(fields: &Fields, name: &str) -> Option<String> {
    fields
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|text| !text.is_empty())
}

fn number_field(fields: &Fields, name: &str) -> Option<u64> {
    fields
        .get(name)
        .and_then(Value::as_int)
        .and_then(|number| u64::try_from(number).ok())
}

fn place(file: Option<&str>, line: Option<u64>, col: Option<u64>) -> String {
    let Some(file) = file.filter(|file| !file.is_empty()) else {
        return String::new();
    };
    let mut place = file.to_owned();
    if let Some(line) = line {
        place.push_str(&format!(":{line}"));
        if let Some(col) = col {
            place.push_str(&format!(":{col}"));
        }
    }
    place
}

fn entry_of(fields: &Fields) -> Option<Entry> {
    Some(Entry {
        place: place(
            fields.get("file").and_then(Value::as_str),
            number_field(fields, "line"),
            number_field(fields, "col"),
        ),
        code: text_field(fields, "code"),
        message: text_field(fields, "message")?,
        count: number_field(fields, "count"),
    })
}

fn entry_of_json(json: &Json) -> Option<Entry> {
    Some(Entry {
        place: place(
            json.get("file").and_then(Json::as_str),
            json.get("line").and_then(Json::as_u64),
            json.get("col").and_then(Json::as_u64),
        ),
        code: json
            .get("code")
            .and_then(Json::as_str)
            .map(str::to_owned)
            .filter(|code| !code.is_empty()),
        message: json.get("message")?.as_str()?.to_owned(),
        count: json.get("count").and_then(Json::as_u64),
    })
}

#[cfg(test)]
mod tests {
    use nurt_contracts::value::RecordKind;

    use super::*;

    fn entry(file: &str, line: i64, message: &str) -> Value {
        let mut fields = Fields::new();
        fields.insert("file".to_owned(), Value::Text(file.to_owned()));
        fields.insert("line".to_owned(), Value::Int(line));
        fields.insert("col".to_owned(), Value::Int(5));
        fields.insert("code".to_owned(), Value::Text("E0308".to_owned()));
        fields.insert("message".to_owned(), Value::Text(message.to_owned()));
        Value::Map(fields)
    }

    fn record(errors: i64, warnings: i64, first: Vec<Value>) -> Record {
        let mut fields = Fields::new();
        fields.insert("tool".to_owned(), Value::Text("cargo".to_owned()));
        fields.insert("errors".to_owned(), Value::Int(errors));
        fields.insert("warnings".to_owned(), Value::Int(warnings));
        fields.insert("first".to_owned(), Value::List(first));
        Record::new(RecordKind::Exec).with(DIAGNOSTICS_FIELD, Value::Map(fields))
    }

    #[test]
    fn reads_the_field_of_a_record_and_writes_its_lines() {
        let record = record(3, 1, vec![entry("src/a.rs", 12, "mismatched types"); 2]);
        let found = Diagnostics::of(&record).unwrap();
        assert_eq!(found.counters(), "cargo: 3 errors, 1 warning");
        assert_eq!(
            lines(&found, "  ", MAX_ENTRIES),
            [
                "cargo: 3 errors, 1 warning",
                "  src/a.rs:12:5  E0308  mismatched types",
                "  src/a.rs:12:5  E0308  mismatched types",
                "  \u{2026} 1 more error",
            ]
        );
    }

    #[test]
    fn a_limit_counts_the_entries_left_out_among_the_remaining_errors() {
        let record = record(3, 0, vec![entry("a.rs", 1, "x"), entry("b.rs", 2, "y")]);
        let found = Diagnostics::of(&record).unwrap();
        assert_eq!(
            lines(&found, "", 1),
            [
                "cargo: 3 errors, 0 warnings",
                "a.rs:1:5  E0308  x",
                "\u{2026} 2 more errors"
            ]
        );
    }

    #[test]
    fn a_record_without_the_field_has_no_verdict() {
        assert!(Diagnostics::of(&Record::new(RecordKind::Job)).is_none());
        assert!(digest_of(&Record::new(RecordKind::Job)).is_none());
        let broken = Record::new(RecordKind::Job).with(DIAGNOSTICS_FIELD, Value::Int(1));
        assert!(Diagnostics::of(&broken).is_none());
        let empty = Record::new(RecordKind::Job).with(DIGEST_FIELD, Value::Text(String::new()));
        assert!(digest_of(&empty).is_none());
    }

    #[test]
    fn an_entry_without_a_place_or_a_code_is_its_message() {
        let found = Diagnostics {
            tool: "pytest".to_owned(),
            errors: 1,
            failed: None,
            warnings: 0,
            first: vec![Entry {
                place: String::new(),
                code: None,
                message: "test_a failed".to_owned(),
                count: Some(2),
            }],
        };
        assert_eq!(found.first[0].line(), "test_a failed (\u{d7}2)");
        assert_eq!(found.more_line(1), None);
    }

    #[test]
    fn pytest_counts_the_failed_tests_apart_from_the_errors() {
        let mut found = Diagnostics {
            tool: "pytest".to_owned(),
            errors: 3,
            failed: Some(2),
            warnings: 0,
            first: Vec::new(),
        };
        assert_eq!(found.counters(), "pytest: 2 failed, 1 error, 0 warnings");
        found.errors = 2;
        assert_eq!(found.counters(), "pytest: 2 failed, 0 warnings");
        assert_eq!(
            found.more_line(0).as_deref(),
            Some("\u{2026} 2 more failed")
        );
        found.failed = None;
        assert_eq!(found.counters(), "pytest: 2 errors, 0 warnings");
        let json = serde_json::json!({"tool": "pytest", "errors": 2, "failed": 1, "warnings": 1});
        assert_eq!(
            Diagnostics::of_json(&json).unwrap().counters(),
            "pytest: 1 failed, 1 error, 1 warning"
        );
    }

    #[test]
    fn reads_the_json_of_an_error_detail() {
        let json = serde_json::json!({
            "tool": "cargo", "errors": 2, "warnings": 0,
            "first": [{"file": "a.rs", "line": 1, "message": "boom"}],
        });
        let found = Diagnostics::of_json(&json).unwrap();
        assert_eq!(found.first[0].line(), "a.rs:1  boom");
        assert_eq!(found.more_line(1).as_deref(), Some("\u{2026} 1 more error"));
    }

    #[test]
    fn finds_the_counters_of_a_tool_in_a_digest() {
        let digest =
            "exit 0 in 3.2 s; 120 lines, 3000 bytes of output; cargo: 0 errors, 3 warnings";
        assert_eq!(digest_counters(digest), Some("cargo: 0 errors, 3 warnings"));
        assert_eq!(
            digest_counters("exit 0 in 4 ms; 1 lines, 3 bytes of output"),
            None
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
