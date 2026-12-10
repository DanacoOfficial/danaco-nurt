// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::verdict
// Responsibility:   Verdict of a program run: counters, first errors and digest.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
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

/// Name of the field of `diagnostics` with the number of distinct causes.
pub(crate) const DISTINCT_FIELD: &str = "distinct_errors";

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
    /// Number of tests that passed, when the output reports tests.
    pub(crate) passed: Option<u64>,
    /// Number of tests that were skipped, when the output reports tests.
    pub(crate) skipped: Option<u64>,
    /// Number of warnings in the output.
    pub(crate) warnings: u64,
    /// Number of distinct causes of the errors, when more than the entries
    /// of `first`.
    pub(crate) distinct: Option<u64>,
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
            passed: number_field(fields, "passed"),
            skipped: number_field(fields, "skipped"),
            warnings: number_field(fields, "warnings").unwrap_or(0),
            distinct: number_field(fields, DISTINCT_FIELD),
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
            passed: json.get("passed").and_then(Json::as_u64),
            skipped: json.get("skipped").and_then(Json::as_u64),
            warnings: json.get("warnings").and_then(Json::as_u64).unwrap_or(0),
            distinct: json.get(DISTINCT_FIELD).and_then(Json::as_u64),
            first,
        })
    }

    /// The counters: `cargo: 40 errors, 40 warnings`, or
    /// `cargo: 40 errors (12 distinct), 40 warnings` when the errors have
    /// more distinct causes than the entries list. A tool that tells the
    /// failed tests from the other errors, `pytest`, gives each its own count:
    /// `pytest: 2 failed, 1 error, 0 warnings`. The tests that passed and
    /// were skipped, when the output reports them, come before the warnings:
    /// `cargo: 2 failed, 116 passed, 3 skipped, 0 warnings`.
    pub(crate) fn counters(&self) -> String {
        let warnings = plural(self.warnings, "warning", "warnings");
        let tests = self.test_counters();
        match self.failed.filter(|failed| *failed > 0) {
            Some(failed) => {
                let mut parts = vec![format!("{} failed", format_count(failed))];
                let others = self.errors.saturating_sub(failed);
                if others > 0 {
                    parts.push(plural(others, "error", "errors"));
                }
                parts.extend(tests);
                parts.push(warnings);
                format!("{}: {}", self.tool, parts.join(", "))
            }
            None => {
                let mut parts = vec![format!(
                    "{}{}",
                    plural(self.errors, "error", "errors"),
                    self.distinct.map_or_else(String::new, |count| format!(
                        " ({} distinct)",
                        format_count(count)
                    ))
                )];
                parts.extend(tests);
                parts.push(warnings);
                format!("{}: {}", self.tool, parts.join(", "))
            }
        }
    }

    /// The counters of the tests that passed and were skipped, when known.
    fn test_counters(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if let Some(passed) = self.passed {
            parts.push(format!("{} passed", format_count(passed)));
        }
        if let Some(skipped) = self.skipped.filter(|skipped| *skipped > 0) {
            parts.push(format!("{} skipped", format_count(skipped)));
        }
        parts
    }

    /// Number of errors that the first `listed` entries do not account for.
    pub(crate) fn remaining(&self, listed: usize) -> u64 {
        let shown: u64 = self.first.iter().take(listed).map(Entry::weight).sum();
        self.errors.saturating_sub(shown)
    }

    /// The line about the errors that the first `listed` entries do not
    /// account for, or `None` when they account for all of them. It names
    /// the distinct causes among them when the number of causes is known:
    /// `... 30 more errors (2 more distinct)`.
    pub(crate) fn more_line(&self, listed: usize) -> Option<String> {
        let remaining = self.remaining(listed);
        (remaining > 0).then(|| {
            format!(
                "\u{2026} {} more {}{}",
                format_count(remaining),
                if self.failed == Some(self.errors) {
                    "failed"
                } else if remaining == 1 {
                    "error"
                } else {
                    "errors"
                },
                self.more_distinct(listed)
                    .map_or_else(String::new, |count| format!(
                        " ({} more distinct)",
                        format_count(count)
                    ))
            )
        })
    }

    /// Number of distinct causes that the first `listed` entries do not
    /// show, when the number of causes is known and larger than that.
    fn more_distinct(&self, listed: usize) -> Option<u64> {
        let shown = u64::try_from(self.first.len().min(listed)).unwrap_or(u64::MAX);
        self.distinct
            .map(|distinct| distinct.saturating_sub(shown))
            .filter(|more| *more > 0)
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

/// Returns the fields of the map or record value.
fn fields_of(value: &Value) -> Option<&Fields> {
    match value {
        Value::Map(fields) => Some(fields),
        Value::Record(record) => Some(&record.fields),
        _ => None,
    }
}

/// Returns the text of the field by name.
fn text_field(fields: &Fields, name: &str) -> Option<String> {
    fields
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|text| !text.is_empty())
}

/// Returns the integer of the field by name.
fn number_field(fields: &Fields, name: &str) -> Option<u64> {
    fields
        .get(name)
        .and_then(Value::as_int)
        .and_then(|number| u64::try_from(number).ok())
}

/// Returns the location text made of the file, line and column.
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

/// Builds the entry from the fields.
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

/// Builds the entry from the JSON value.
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
#[path = "tests/verdict.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
