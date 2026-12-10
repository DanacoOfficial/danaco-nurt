// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::compact
// Responsibility:   Renderer of the compact format: one record per line, no headings.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Renderer of the compact format: one record per line, no headings.

use nurt_contracts::envelope::Verbosity;
use nurt_contracts::error::Error;
use nurt_contracts::value::{Record, RecordKind, Value};
use serde::Serialize;

use crate::facts::{error_facts, json_text, short_hash, value_text};
use crate::lines::{single_line, visible_controls};
use crate::options::RenderOptions;
use crate::shape::Shaped;
use crate::verdict::{self, DIAGNOSTICS_FIELD, Diagnostics, MAX_ENTRIES};

/// Renders a shaped report as one line per record.
pub(crate) fn render(shaped: &Shaped, options: &RenderOptions) -> String {
    let report = &shaped.report;
    let mut lines: Vec<String> = vec![crate::headline::line(
        report,
        options.verbosity == Verbosity::Quiet,
    )];
    let mut head = vec![
        "report".to_owned(),
        pair("kind", &report.kind),
        pair("status", report.status.as_str()),
    ];
    head.extend(report.op.map(|op| pair("op", &op.to_string())));
    head.extend(report.ran.as_ref().map(|ran| pair("ran", ran)));
    lines.push(head.join(" "));
    for correction in &report.corrections {
        lines.push(object_line("correction", correction));
    }
    lines.extend(
        report
            .targets
            .map(|targets| object_line("targets", &targets)),
    );
    lines.extend(
        report
            .summary
            .map(|summary| object_line("summary", &summary)),
    );
    body(&mut lines, shaped, options);
    lines.extend(closing_lines(report, options));
    lines.join("\n")
}

/// The lines that follow the records of a report: the notable and the irreversible notes, the error, the cursor or the continuation, the file of the result and the timing.
fn closing_lines(report: &nurt_contracts::report::Report, options: &RenderOptions) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for entry in &report.notable {
        lines.push(object_line("notable", entry));
    }
    if options.verbosity == Verbosity::Detailed {
        for entry in &report.irreversible {
            lines.push(object_line("irreversible", entry));
        }
    } else {
        for line in crate::facts::irreversible_lines(&report.irreversible) {
            lines.push(object_line("irreversible", &line.entry()));
        }
    }
    if let Some(error) = &report.error {
        error_block(&mut lines, error, "error");
    }
    lines.extend(
        report
            .next_cursor
            .as_ref()
            .filter(|_| report.continuation.is_none())
            .map(|cursor| format!("next {}", pair("cursor", cursor))),
    );
    lines.extend(
        report
            .continuation
            .as_ref()
            .map(|continuation| object_line("continuation", continuation)),
    );
    lines.extend(
        report
            .continuation
            .as_ref()
            .filter(|continuation| continuation.has_more())
            .map(nurt_contracts::continuation::Continuation::more_text),
    );
    lines.extend(
        report
            .result_file
            .as_ref()
            .map(|path| format!("result {}", pair("file", path))),
    );
    lines.extend(report.timing.map(|timing| object_line("timing", &timing)));
    lines
}

/// Appends the body lines of the compact report.
fn body(lines: &mut Vec<String>, shaped: &Shaped, options: &RenderOptions) {
    let report = &shaped.report;
    let trim = options.verbosity != Verbosity::Detailed;
    for change in &report.changes {
        lines.push(change_line(change));
    }
    if options.verbosity != Verbosity::Quiet && shaped.omitted != crate::shape::Omitted::default() {
        lines.push(format!(
            "omitted changes={} hunks={} rows={}",
            shaped.omitted.changes, shaped.omitted.hunks, shaped.omitted.rows
        ));
    }
    for hunk in &report.diff {
        for line in &hunk.lines {
            lines.push(format!(
                "diff {}:{} {}",
                single_line(hunk.path.as_str()),
                hunk.new_start,
                visible_controls(line)
            ));
        }
    }
    lines.extend(report.bulk.as_ref().map(|bulk| object_line("bulk", bulk)));
    // The record of a repository states what the first line says; the raw
    // record is for the verbosity `detailed`.
    let git = report.git.as_ref().filter(|_| !trim);
    for record in [&report.exec, &report.job, &report.test, &report.analysis]
        .into_iter()
        .flatten()
        .chain(git)
    {
        lines.extend(result_lines(record, trim));
    }
    if let Some(page) = &report.records {
        lines.extend(page.header.iter().map(record_line));
        let failed = crate::headline::failed_rows(page).filter(|_| trim);
        for row in failed.unwrap_or_else(|| page.rows.iter().collect()) {
            lines.extend(result_lines(row, trim));
        }
    }
}

/// Whether a run ended with the exit code 0.
fn succeeded(record: &Record) -> bool {
    record.get("exit_code").and_then(Value::as_int) == Some(0)
}

/// The lines of a record. A record `exec` or `job` that carries
/// `diagnostics` or a `digest` is the line of the record without
/// `diagnostics`, then the line `diagnostics` with the counters of the tool
/// and one line `diagnostic` for each of the first errors. The output of the
/// record stays whole (the budget of the response cuts the text), and is left
/// out when a run that succeeded has a `digest`; `trim` is false at the verbosity
/// `detailed`, which cuts nothing. Every other record is one line.
fn result_lines(record: &Record, trim: bool) -> Vec<String> {
    let diagnostics = Diagnostics::of(record);
    let digest = verdict::digest_of(record);
    if !matches!(record.kind, RecordKind::Exec | RecordKind::Job)
        || (diagnostics.is_none() && digest.is_none())
    {
        return vec![record_line(record)];
    }
    let mut shown = record.clone();
    shown.remove(DIAGNOSTICS_FIELD);
    if trim && digest.is_some() && succeeded(record) {
        shown.remove("stdout");
        shown.remove("stderr");
    }
    let mut lines = vec![record_line(&shown)];
    if let Some(found) = diagnostics {
        let listed = found.first.len().min(MAX_ENTRIES);
        let mut head = format!(
            "diagnostics {} {} {}",
            pair("tool", &found.tool),
            pair("errors", &found.errors.to_string()),
            pair("warnings", &found.warnings.to_string()),
        );
        let more = found.remaining(listed);
        if more > 0 {
            head.push_str(&format!(" more={more}"));
        }
        if let Some(distinct) = found.distinct {
            head.push_str(&format!(" distinct={distinct}"));
        }
        lines.push(head);
        for entry in found.first.iter().take(listed) {
            let mut parts = vec!["diagnostic".to_owned()];
            if !entry.place.is_empty() {
                parts.push(pair("at", &entry.place));
            }
            if let Some(code) = &entry.code {
                parts.push(pair("code", code));
            }
            parts.push(pair("message", &entry.message));
            if let Some(count) = entry.count {
                parts.push(format!("count={count}"));
            }
            lines.push(parts.join(" "));
        }
    }
    lines
}

/// Returns the compact line of the change.
fn change_line(change: &nurt_contracts::record::Change) -> String {
    let mut parts = vec![
        "change".to_owned(),
        change.action.as_str().to_owned(),
        token(change.path.as_str()),
    ];
    if let Some(from) = &change.from {
        parts.push(pair("from", from.as_str()));
    }
    if let Some(to) = &change.to {
        parts.push(pair("to", to.as_str()));
    }
    let size = |value: Option<nurt_contracts::value::Size>| {
        value.map_or_else(|| "-".to_owned(), |size| size.bytes().to_string())
    };
    if change.size_before.is_some() || change.size_after.is_some() {
        parts.push(format!(
            "size={}>{}",
            size(change.size_before),
            size(change.size_after)
        ));
    }
    let hash = |value: &Option<String>| value.as_deref().map_or("-", short_hash).to_owned();
    if change.hash_before.is_some() || change.hash_after.is_some() {
        parts.push(format!(
            "hash={}>{}",
            hash(&change.hash_before),
            hash(&change.hash_after)
        ));
    }
    for (label, count) in [
        ("repl", change.replacements),
        ("added", change.added),
        ("removed", change.removed),
    ] {
        parts.extend(count.map(|count| format!("{label}={count}")));
    }
    parts.join(" ")
}

/// Returns the compact line of the record.
fn record_line(record: &Record) -> String {
    let mut parts = vec![record.kind.to_string()];
    parts.extend(
        record
            .fields
            .iter()
            .map(|(name, value)| pair(name, &value_text(value))),
    );
    parts.join(" ")
}

/// Appends the compact block of the error with the label.
fn error_block(lines: &mut Vec<String>, error: &Error, label: &str) {
    let mut parts = vec![label.to_owned(), pair("code", error.code.as_str())];
    if let Some(stage) = error.stage() {
        parts.push(pair("stage", stage.as_str()));
    }
    parts.push(pair("message", &error.message));
    lines.push(parts.join(" "));
    for (name, text) in error_facts(error) {
        lines.push(format!(
            "{label}.{} {}",
            name.replace(' ', "_"),
            token(&text)
        ));
    }
    if let Some(cause) = &error.cause {
        error_block(lines, cause, "cause");
    }
}

/// Writes a serializable object as a tag followed by `key=value` pairs.
fn object_line<T: Serialize>(tag: &str, value: &T) -> String {
    let mut parts = vec![tag.to_owned()];
    if let Ok(serde_json::Value::Object(map)) = serde_json::to_value(value) {
        for (key, item) in &map {
            parts.push(pair(key, &flatten(item)));
        }
    }
    parts.join(" ")
}

/// Flattens the JSON value into a single text.
fn flatten(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Array(items) => items.iter().map(flatten).collect::<Vec<_>>().join(","),
        serde_json::Value::Object(map) => map
            .iter()
            .map(|(key, item)| format!("{key}:{}", flatten(item)))
            .collect::<Vec<_>>()
            .join(","),
        other => json_text(other),
    }
}

/// Returns the key and the quoted value as a pair.
fn pair(key: &str, value: &str) -> String {
    format!("{key}={}", token(value))
}

/// Quotes a value that is empty or contains a space, a control character, a
/// quote or an equals sign.
fn token(value: &str) -> String {
    let plain = !value.is_empty()
        && !value.chars().any(|character| {
            character.is_whitespace()
                || character.is_control()
                || character == '"'
                || character == '='
        });
    if plain {
        value.to_owned()
    } else {
        serde_json::to_string(value).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: quotes values with spaces quotes or equals signs.
    #[test]
    fn quotes_values_with_spaces_quotes_or_equals_signs() {
        assert_eq!(token("plain"), "plain");
        assert_eq!(token("two words"), "\"two words\"");
        assert_eq!(token("a=b"), "\"a=b\"");
        assert_eq!(token(""), "\"\"");
        assert_eq!(token("a\u{1}b"), "\"a\\u0001b\"");
    }

    /// Covers the case: flattens nested values.
    #[test]
    fn flattens_nested_values() {
        let value = serde_json::json!({"a": [1, 2], "b": "x"});
        assert_eq!(flatten(&value), "a:1,2,b:x");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
