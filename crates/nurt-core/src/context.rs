// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::context
// Responsibility:   Facts of a session: the last result, the files changed and the calls that failed.
// Dependencies:     nurt_contracts, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Facts of a session.
//!
//! The engine keeps, for every session that has a state directory, what the
//! calls of the session have produced: the records of the last reading call
//! (`@last`), the files the session changed (`@changed`) and the calls that
//! ended with an error (`@failed`). The facts are one file
//! `<state>/context/<hash>.json` named by the SHA-256 of the session
//! identifier, so that they survive between calls and between processes.
//! The sizes are bounded: the file never holds more than [`MAX_ROWS`] records
//! of the last result, [`MAX_CHANGED`] files and [`MAX_FAILED`] failed calls.

use std::path::{Path, PathBuf};

use nurt_contracts::bound::{BoundExpr, BoundMapEntry};
use nurt_contracts::report::Report;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::state::{StateArea, StateDir, read_optional, sha256_hex, write_atomic};

/// Name of the reference to the records of the last result of the session.
pub const LAST: &str = "last";

/// Name of the reference to the files changed in the session.
pub const CHANGED: &str = "changed";

/// Name of the reference to the calls of the session that failed.
pub const FAILED: &str = "failed";

/// Names of the references to the facts of a session.
pub const REFERENCES: [&str; 3] = [LAST, CHANGED, FAILED];

/// Largest number of records kept as the last result.
pub const MAX_ROWS: usize = 200;

/// Largest number of changed files kept.
pub const MAX_CHANGED: usize = 500;

/// Largest number of failed calls kept.
pub const MAX_FAILED: usize = 20;

/// Largest number of characters kept of a program or of a message.
const MAX_TEXT: usize = 400;

/// The records of the last call of the session that returned records.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastResult {
    /// Number of the call in the session, from 1.
    pub call: u64,
    /// Program of the call.
    pub program: String,
    /// Kind of operation of the call, for example `find`.
    pub kind: String,
    /// Status of the call.
    pub status: String,
    /// Number of records the call produced, also when fewer are kept.
    pub matched: u64,
    /// The first records of the call, as JSON objects.
    pub rows: Vec<Json>,
}

/// A file changed by a call of the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    /// Path of the file.
    pub path: String,
    /// Latest action on the file, for example `modify`.
    pub action: String,
    /// Number of the call that changed the file last.
    pub call: u64,
}

/// A call of the session that ended with an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedCall {
    /// Number of the call in the session, from 1.
    pub call: u64,
    /// Program of the call; empty when the program is not known.
    pub program: String,
    /// Code of the error, for example `E_NOT_FOUND`.
    pub code: String,
    /// Message of the error.
    pub message: String,
}

/// What the calls of one session have produced.
///
/// # Examples
///
/// ```
/// use nurt_core::context::SessionFacts;
///
/// let facts = SessionFacts::default();
/// assert_eq!(facts.calls, 0);
/// assert!(facts.last.is_none());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionFacts {
    /// Number of calls recorded.
    #[serde(default)]
    pub calls: u64,
    /// The last call that returned records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<LastResult>,
    /// Files changed, the file changed latest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<ChangedFile>,
    /// Calls that failed, the latest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<FailedCall>,
}

impl SessionFacts {
    /// Adds the facts of one finished call: its error, the files it changed
    /// and, when it returned records, the records.
    pub fn record(&mut self, program: Option<&str>, report: &Report) {
        self.calls += 1;
        let call = self.calls;
        let program = shorten(program.unwrap_or_default());
        if let Some(error) = &report.error {
            self.failed.push(FailedCall {
                call,
                program: program.clone(),
                code: error.code().as_str().to_owned(),
                message: shorten(&error.message),
            });
            keep_latest(&mut self.failed, MAX_FAILED);
        }
        for change in &report.changes {
            if let Ok(Json::Object(fields)) = serde_json::to_value(change) {
                self.note_change(call, &fields);
            }
        }
        if let Some(page) = &report.records {
            let rows: Vec<Json> = page
                .rows
                .iter()
                .take(MAX_ROWS)
                .filter_map(|row| serde_json::to_value(row).ok())
                .collect();
            self.last = Some(LastResult {
                call,
                program,
                kind: report.kind.clone(),
                status: report.status.as_str().to_owned(),
                matched: page
                    .matched
                    .unwrap_or_else(|| u64::try_from(page.rows.len()).unwrap_or(u64::MAX)),
                rows,
            });
        }
    }

    /// Notes a change of one file; a file changed again moves to the end.
    fn note_change(&mut self, call: u64, fields: &serde_json::Map<String, Json>) {
        let text = |name: &str| fields.get(name).and_then(Json::as_str).map(str::to_owned);
        let Some(path) = text("path") else {
            return;
        };
        self.changed.retain(|known| known.path != path);
        self.changed.push(ChangedFile {
            path,
            action: text("action").unwrap_or_default(),
            call,
        });
        keep_latest(&mut self.changed, MAX_CHANGED);
    }

    /// The facts as the values of the references `@last`, `@changed` and
    /// `@failed`: lists of records, empty when the session has no such fact.
    #[must_use]
    pub fn references(&self) -> Vec<(String, BoundExpr)> {
        let last = self.last.iter().flat_map(|last| last.rows.iter());
        let changed = self.changed.iter().filter_map(as_json);
        let failed = self.failed.iter().rev().filter_map(as_json);
        vec![
            (LAST.to_owned(), list(last.map(bound_of))),
            (
                CHANGED.to_owned(),
                list(changed.map(|json| bound_of(&json))),
            ),
            (FAILED.to_owned(), list(failed.map(|json| bound_of(&json)))),
        ]
    }
}

/// Keeps the last `limit` items of a list.
fn keep_latest<T>(items: &mut Vec<T>, limit: usize) {
    if items.len() > limit {
        items.drain(..items.len() - limit);
    }
}

/// The text cut to [`MAX_TEXT`] characters.
fn shorten(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

/// A serializable item as JSON; `None` when it has no JSON form.
fn as_json<T: Serialize>(item: &T) -> Option<Json> {
    serde_json::to_value(item).ok()
}

/// A list expression of the items.
fn list(items: impl Iterator<Item = BoundExpr>) -> BoundExpr {
    BoundExpr::List {
        items: items.collect(),
    }
}

/// The literal expression with the value of a JSON document.
fn bound_of(json: &Json) -> BoundExpr {
    match json {
        Json::Null => BoundExpr::Null,
        Json::Bool(v) => BoundExpr::Bool { v: *v },
        Json::Number(number) => match number.as_i64() {
            Some(v) => BoundExpr::Int { v },
            None => BoundExpr::Num {
                v: number.as_f64().unwrap_or_default(),
            },
        },
        Json::String(v) => BoundExpr::Text { v: v.clone() },
        Json::Array(items) => list(items.iter().map(bound_of)),
        Json::Object(fields) => BoundExpr::Map {
            entries: fields
                .iter()
                .map(|(k, v)| BoundMapEntry {
                    k: k.clone(),
                    v: bound_of(v),
                })
                .collect(),
        },
    }
}

/// File of the facts of `session` in the directory of the area.
fn file_of(dir: &Path, session: &str) -> PathBuf {
    dir.join(format!("{}.json", sha256_hex(session.as_bytes())))
}

/// The facts kept for `session`; empty when none are kept or the file cannot
/// be read, because a lost fact is never an error of a call.
#[must_use]
pub fn load(state: &StateDir, session: &str) -> SessionFacts {
    let path = file_of(&state.area(StateArea::Context), session);
    read_optional(&path)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Records one finished call of `session` in the facts kept for it. A failure
/// to write is ignored, because a lost fact is never an error of a call.
pub fn keep(state: &StateDir, session: &str, program: Option<&str>, report: &Report) {
    let mut facts = load(state, session);
    facts.record(program, report);
    let path = file_of(&state.area(StateArea::Context), session);
    if let Ok(bytes) = serde_json::to_vec(&facts) {
        write_atomic(&path, &bytes).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_contracts::error::{Error, ErrorCode};
    use nurt_contracts::report::{Report, ReportStatus};

    /// A report of a call that failed with `message`.
    fn failed(message: &str) -> Report {
        let mut report = Report::new(ReportStatus::Failed, "find");
        report.error = Some(Error::new(ErrorCode::Arg, message));
        report
    }

    #[test]
    fn a_failed_call_is_kept_with_its_program_and_code() {
        let mut facts = SessionFacts::default();
        facts.record(Some("find \"/x\""), &failed("no such directory"));
        assert_eq!(facts.calls, 1);
        assert_eq!(facts.failed.len(), 1);
        assert_eq!(facts.failed[0].program, "find \"/x\"");
        assert_eq!(facts.failed[0].code, "E_ARG");
        assert!(facts.last.is_none());
    }

    #[test]
    fn only_the_latest_failed_calls_are_kept() {
        let mut facts = SessionFacts::default();
        for _ in 0..MAX_FAILED + 5 {
            facts.record(None, &failed("again"));
        }
        assert_eq!(facts.failed.len(), MAX_FAILED);
        assert_eq!(facts.failed[MAX_FAILED - 1].call, (MAX_FAILED + 5) as u64);
    }

    #[test]
    fn a_file_changed_again_moves_to_the_end() {
        let mut facts = SessionFacts::default();
        let mut one = serde_json::Map::new();
        one.insert("path".to_owned(), Json::from("/a"));
        one.insert("action".to_owned(), Json::from("create"));
        let mut two = serde_json::Map::new();
        two.insert("path".to_owned(), Json::from("/b"));
        facts.note_change(1, &one);
        facts.note_change(2, &two);
        facts.note_change(3, &one);
        let paths: Vec<&str> = facts
            .changed
            .iter()
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(paths, ["/b", "/a"]);
        assert_eq!(facts.changed[1].call, 3);
    }

    #[test]
    fn the_references_are_lists_and_the_latest_failure_comes_first() {
        let mut facts = SessionFacts::default();
        facts.record(Some("one"), &failed("first"));
        facts.record(Some("two"), &failed("second"));
        let references = facts.references();
        let names: Vec<&str> = references.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, REFERENCES);
        let Some((_, BoundExpr::List { items })) = references.last() else {
            panic!("`@failed` is a list");
        };
        assert_eq!(items.len(), 2);
        let BoundExpr::Map { entries } = &items[0] else {
            panic!("a failed call is a map");
        };
        assert!(entries
            .iter()
            .any(|entry| entry.k == "program" && entry.v == BoundExpr::Text { v: "two".into() }));
    }

    #[test]
    fn facts_survive_between_calls_and_are_per_session() {
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::open(temp.path().join("state")).unwrap();
        keep(&state, "s-1", Some("one"), &failed("first"));
        keep(&state, "s-1", Some("two"), &failed("second"));
        keep(&state, "s-2", Some("other"), &failed("third"));
        assert_eq!(load(&state, "s-1").failed.len(), 2);
        assert_eq!(load(&state, "s-2").failed.len(), 1);
        assert_eq!(load(&state, "s-3"), SessionFacts::default());
    }

    #[test]
    fn a_damaged_file_gives_empty_facts() {
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::open(temp.path().join("state")).unwrap();
        let path = file_of(&state.area(StateArea::Context), "s-1");
        std::fs::write(path, b"{not json").unwrap();
        assert_eq!(load(&state, "s-1"), SessionFacts::default());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
