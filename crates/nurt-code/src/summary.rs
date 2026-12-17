// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::summary
// Responsibility:   Deterministic summary of the changes of a session: files grouped by directory, line counts, changed symbols and the stated reasons.
// Dependencies:     nurt_contracts, similar
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Deterministic summary of the changes of a session: files grouped by
//! directory, line counts, changed symbols and the stated reasons.
//!
//! The summary is composed from data only; nothing in it is inferred. The data
//! are the net changes of the files that the log reports, the symbols of
//! the files in the languages that have a built-in grammar (compared before the
//! first operation and now), the marks of the session that name tasks, and the
//! reasons that the recorded programs state: the `label` and `description` of
//! `run` and the message of `git.commit`. A part for which there is no data is
//! left out of the text.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use nurt_contracts::log::{
    OpId, SessionChange, SessionChangeKind, SessionMark, SessionReason, SessionReasonKind,
};
use nurt_contracts::services::{LanguageId, SymbolInfo};
use nurt_contracts::value::{Fields, Value};
use similar::{ChangeTag, TextDiff};

use crate::registry::Registry;
use crate::symbols::{kind_name, symbols_of};

/// Symbol of a file as the summary names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SymbolRef {
    /// Name, qualified with its container (`Stack.push`).
    pub name: String,
    /// Kind, as named by `code.symbols` (`function`, `method`, `class`).
    pub kind: &'static str,
}

/// Symbols of a file by the way they changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SymbolDelta {
    /// Symbols that exist now and did not exist before.
    pub added: Vec<SymbolRef>,
    /// Symbols that existed before and do not exist now.
    pub removed: Vec<SymbolRef>,
    /// Symbols that exist in both states with a different definition.
    pub changed: Vec<SymbolRef>,
}

impl SymbolDelta {
    /// Whether no symbol was added, removed or changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// One file of the summary.
#[derive(Debug, Clone, PartialEq)]
pub struct FileSummary {
    /// File as it is now.
    pub path: String,
    /// Source of a moved file.
    pub from: Option<String>,
    /// Net change.
    pub kind: SessionChangeKind,
    /// Operations of the session that touched the file.
    pub operations: u64,
    /// Lines added and removed; `None` for content that is not text, is too
    /// large or was not kept.
    pub counts: Option<(u64, u64)>,
    /// The content is not text.
    pub binary: bool,
    /// The file is a directory.
    pub directory: bool,
    /// The file was changed outside the log after the session.
    pub external: bool,
    /// Symbols of the file; `None` for a language without a built-in grammar
    /// and for content that is not available.
    pub symbols: Option<SymbolDelta>,
    /// Name of the newest mark set before the first operation that touched the
    /// file: the task the change belongs to.
    pub task: Option<String>,
    /// Labels and descriptions of the operations that touched the file.
    pub reasons: Vec<SessionReason>,
}

/// Everything the summary of a session says.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSummary {
    /// Session.
    pub session: String,
    /// Operation after which operations were taken into account.
    pub since: Option<u64>,
    /// Number of operations of the session in the range.
    pub operations: usize,
    /// Operations of the range that expired, so that their changes are
    /// missing.
    pub expired: Vec<u64>,
    /// Files, ordered by path.
    pub files: Vec<FileSummary>,
    /// Operations that recorded a commit, with the message.
    pub commits: Vec<(u64, String)>,
}

/// Content of an absent side of a comparison.
const EMPTY: &[u8] = &[];

/// Qualified name of a symbol.
fn qualified(symbol: &SymbolInfo) -> String {
    match symbol.container.as_deref() {
        Some(container) if !container.is_empty() => format!("{container}.{}", symbol.name),
        _ => symbol.name.clone(),
    }
}

/// Definition of a symbol as text, without the white space around it.
fn definition(source: &[u8], symbol: &SymbolInfo) -> String {
    let start = usize::try_from(symbol.span.bytes.start).unwrap_or(usize::MAX);
    let end = usize::try_from(symbol.span.bytes.end).unwrap_or(usize::MAX);
    source
        .get(start..end)
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .unwrap_or_default()
}

/// Definitions of the symbols of a source by symbol; `None` when the source
/// cannot be analysed.
fn symbol_table(
    registry: &Registry,
    language: &LanguageId,
    source: &[u8],
) -> Option<BTreeMap<SymbolRef, String>> {
    let symbols = symbols_of(registry, source, language).ok()?;
    let mut table = BTreeMap::new();
    for symbol in &symbols {
        table.insert(
            SymbolRef {
                name: qualified(symbol),
                kind: kind_name(symbol.kind),
            },
            definition(source, symbol),
        );
    }
    Some(table)
}

/// Symbols added, removed and changed between two contents of a file.
///
/// The language comes from the path and the content. `None` when the language
/// has no built-in grammar or a side cannot be analysed.
#[must_use]
pub fn symbol_delta(
    registry: &Registry,
    path: &Path,
    before: &[u8],
    after: &[u8],
) -> Option<SymbolDelta> {
    let sample = if after.is_empty() { before } else { after };
    let language = registry.detect(Some(path), sample)?;
    let old = symbol_table(registry, &language, before)?;
    let new = symbol_table(registry, &language, after)?;
    let mut delta = SymbolDelta::default();
    for (symbol, text) in &new {
        match old.get(symbol) {
            None => delta.added.push(symbol.clone()),
            Some(previous) if previous != text => delta.changed.push(symbol.clone()),
            Some(_) => {}
        }
    }
    delta.removed = old
        .keys()
        .filter(|symbol| !new.contains_key(*symbol))
        .cloned()
        .collect();
    Some(delta)
}

/// Lines added and removed from `before` to `after`.
#[must_use]
pub fn line_counts(before: &str, after: &str) -> (u64, u64) {
    let diff = TextDiff::from_lines(before, after);
    let mut added = 0_u64;
    let mut removed = 0_u64;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    (added, removed)
}

/// Text of a content: `None` for content with a zero byte or bytes that are
/// not UTF-8.
fn as_text(bytes: &[u8]) -> Option<&str> {
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// Newest mark set before the operation `first`.
fn task_of(marks: &[SessionMark], first: OpId) -> Option<String> {
    marks
        .iter()
        .filter(|mark| mark.op < first)
        .max_by_key(|mark| (mark.op, mark.time))
        .map(|mark| mark.name.clone())
}

/// Summary of one file of the net changes of a session.
#[must_use]
pub fn file_summary(
    registry: &Registry,
    change: &SessionChange,
    marks: &[SessionMark],
    reasons: &[SessionReason],
) -> FileSummary {
    let (before, after) = match change.kind {
        SessionChangeKind::Create => (Some(EMPTY), change.content_after.as_deref()),
        SessionChangeKind::Delete => (change.content_before.as_deref(), Some(EMPTY)),
        SessionChangeKind::Modify | SessionChangeKind::Rename => (
            change.content_before.as_deref(),
            change.content_after.as_deref(),
        ),
    };
    let mut counts = None;
    let mut binary = false;
    let mut symbols = None;
    if !change.directory
        && let (Some(before), Some(after)) = (before, after)
    {
        match (as_text(before), as_text(after)) {
            (Some(old), Some(new)) => {
                counts = Some(line_counts(old, new));
                symbols = symbol_delta(registry, change.path.as_path(), before, after);
            }
            _ => binary = true,
        }
    }
    let first = change.ops.first().copied();
    FileSummary {
        path: change.path.to_language_string(),
        from: change.from.as_ref().map(|from| from.to_language_string()),
        kind: change.kind,
        operations: u64::try_from(change.ops.len()).unwrap_or(u64::MAX),
        counts,
        binary,
        directory: change.directory,
        external: change.external,
        symbols,
        task: first.and_then(|first| task_of(marks, first)),
        reasons: reasons
            .iter()
            .filter(|reason| {
                reason.kind != SessionReasonKind::CommitMessage && change.ops.contains(&reason.op)
            })
            .cloned()
            .collect(),
    }
}

/// What the log tells about a session, as given to [`summarize`].
#[derive(Debug, Clone, Copy)]
pub struct SessionFacts<'a> {
    /// Session.
    pub session: &'a str,
    /// Operation after which operations were taken into account.
    pub since: Option<OpId>,
    /// Operations of the session in the range, oldest first.
    pub operations: &'a [OpId],
    /// Operations of the range that expired.
    pub expired: &'a [OpId],
    /// Net changes of the files, in path order.
    pub files: &'a [SessionChange],
    /// Reasons that the programs of the operations state.
    pub reasons: &'a [SessionReason],
    /// Marks of the session.
    pub marks: &'a [SessionMark],
}

/// Summary of a session from the data of the log.
#[must_use]
pub fn summarize(registry: &Registry, facts: &SessionFacts<'_>) -> SessionSummary {
    let unchecked: Result<SessionSummary, std::convert::Infallible> =
        summarize_checked(registry, facts, &mut || Ok(()));
    match unchecked {
        Ok(summary) => summary,
        Err(never) => match never {},
    }
}

/// Summary of a session from the data of the log, calling `check` before
/// each file, so that a time limit or a cancellation of the call ends a
/// summary of many files.
///
/// # Errors
///
/// Returns the first error of `check`.
pub fn summarize_checked<E>(
    registry: &Registry,
    facts: &SessionFacts<'_>,
    check: &mut dyn FnMut() -> Result<(), E>,
) -> Result<SessionSummary, E> {
    let mut files = Vec::with_capacity(facts.files.len());
    for change in facts.files {
        check()?;
        files.push(file_summary(registry, change, facts.marks, facts.reasons));
    }
    Ok(SessionSummary {
        session: facts.session.to_owned(),
        since: facts.since.map(|op| op.0),
        operations: facts.operations.len(),
        expired: facts.expired.iter().map(|op| op.0).collect(),
        files,
        commits: facts
            .reasons
            .iter()
            .filter(|reason| reason.kind == SessionReasonKind::CommitMessage)
            .map(|reason| (reason.op.0, reason.text.clone()))
            .collect(),
    })
}

/// Directory of a path and its name, as text.
fn split_path(path: &str) -> (String, String) {
    let path = Path::new(path);
    let directory = path
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .filter(|parent| !parent.is_empty())
        .unwrap_or_else(|| ".".to_owned());
    let name = path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    (directory, name)
}

/// Directory written relative to `base` when it lies under it (`.` for the
/// base itself); any other directory, and every directory when `base` is not
/// known, stays as it is.
fn relative_directory(directory: &str, base: Option<&str>) -> String {
    let Some(base) = base
        .map(|base| base.trim_end_matches('/'))
        .filter(|base| !base.is_empty())
    else {
        return directory.to_owned();
    };
    if directory == base {
        return ".".to_owned();
    }
    match directory
        .strip_prefix(base)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        Some(rest) if !rest.is_empty() => rest.to_owned(),
        _ => directory.to_owned(),
    }
}

/// Files by directory, directories and files in path order; the directories
/// are written relative to `base` when it is known.
fn by_directory<'a>(
    files: &'a [FileSummary],
    base: Option<&str>,
) -> BTreeMap<String, Vec<&'a FileSummary>> {
    let mut groups: BTreeMap<String, Vec<&FileSummary>> = BTreeMap::new();
    for file in files {
        groups
            .entry(relative_directory(&split_path(&file.path).0, base))
            .or_default()
            .push(file);
    }
    groups
}

/// Returns the count with the singular or the plural form.
fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Names of symbols in the text form of a list: `` `a`, `b` ``.
fn names(symbols: &[SymbolRef]) -> String {
    symbols
        .iter()
        .map(|symbol| format!("`{}`", symbol.name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One sentence about the whole summary.
fn overview(summary: &SessionSummary) -> String {
    if summary.files.is_empty() {
        return "No file was changed in the session.".to_owned();
    }
    let count = |kind: SessionChangeKind| {
        u64::try_from(
            summary
                .files
                .iter()
                .filter(|file| file.kind == kind)
                .count(),
        )
        .unwrap_or(u64::MAX)
    };
    let kinds: Vec<String> = [
        (SessionChangeKind::Create, "created"),
        (SessionChangeKind::Modify, "modified"),
        (SessionChangeKind::Delete, "deleted"),
        (SessionChangeKind::Rename, "moved"),
    ]
    .into_iter()
    .filter_map(|(kind, word)| {
        let found = count(kind);
        (found > 0).then(|| format!("{found} {word}"))
    })
    .collect();
    let files = u64::try_from(summary.files.len()).unwrap_or(u64::MAX);
    let (added, removed) = summary
        .files
        .iter()
        .filter_map(|file| file.counts)
        .fold((0_u64, 0_u64), |(added, removed), (more, less)| {
            (added.saturating_add(more), removed.saturating_add(less))
        });
    let operations = u64::try_from(summary.operations).unwrap_or(u64::MAX);
    format!(
        "{} changed ({}); {added} lines added and {removed} lines removed; {}.",
        plural(files, "file", "files"),
        kinds.join(", "),
        plural(operations, "operation", "operations"),
    )
}

/// Line of the list for one file.
fn file_line(file: &FileSummary) -> String {
    let (_, name) = split_path(&file.path);
    let mut parts: Vec<String> = Vec::new();
    parts.push(match (&file.kind, &file.from) {
        (SessionChangeKind::Create, _) => "created".to_owned(),
        (SessionChangeKind::Modify, _) => "modified".to_owned(),
        (SessionChangeKind::Delete, _) => "deleted".to_owned(),
        (SessionChangeKind::Rename, Some(from)) => format!("moved from `{from}`"),
        (SessionChangeKind::Rename, None) => "moved".to_owned(),
    });
    if let Some((added, removed)) = file.counts {
        parts.push(format!("+{added} -{removed}"));
    }
    if file.binary {
        parts.push("binary content".to_owned());
    }
    if file.directory {
        parts.push("directory".to_owned());
    }
    parts.push(plural(file.operations, "operation", "operations"));
    if file.external {
        parts.push("changed outside the trash after the session".to_owned());
    }
    format!("- `{name}`: {}.", parts.join(", "))
}

/// Lines of the symbols of a file; empty without data.
fn symbol_line(delta: &SymbolDelta) -> Option<String> {
    let mut parts = Vec::new();
    for (word, symbols) in [
        ("added", &delta.added),
        ("removed", &delta.removed),
        ("changed", &delta.changed),
    ] {
        if !symbols.is_empty() {
            parts.push(format!("{word} {}", names(symbols)));
        }
    }
    (!parts.is_empty()).then(|| format!("  - Symbols: {}.", parts.join("; ")))
}

/// Line of the reasons of one kind of a file; empty without data.
fn reason_line(reasons: &[SessionReason], kind: SessionReasonKind, word: &str) -> Option<String> {
    let mut texts: Vec<&str> = Vec::new();
    for reason in reasons.iter().filter(|reason| reason.kind == kind) {
        if !texts.contains(&reason.text.as_str()) {
            texts.push(reason.text.as_str());
        }
    }
    (!texts.is_empty()).then(|| format!("  - {word}: {}.", texts.join("; ")))
}

/// First line of a commit message.
fn first_line(message: &str) -> &str {
    message.lines().next().unwrap_or("").trim()
}

/// Markdown of the summary, ready to be pasted into a report.
///
/// The files are grouped by directory; for each file the line gives the
/// change, the lines added and removed and the number of operations, and the
/// sub-items give the symbols that changed, the task and the labels and
/// descriptions of the operations. Items without data are left out.
#[must_use]
pub fn render_markdown(summary: &SessionSummary) -> String {
    render_markdown_in(summary, None)
}

/// Markdown of the summary with the directories written relative to `base`
/// when it is known, as the paths of a result are.
#[must_use]
pub fn render_markdown_in(summary: &SessionSummary, base: Option<&str>) -> String {
    let mut out = String::from("# Session changes\n\n");
    out.push_str(&overview(summary));
    out.push('\n');
    if !summary.expired.is_empty() {
        let expired = u64::try_from(summary.expired.len()).unwrap_or(u64::MAX);
        writeln!(
            out,
            "\n{} of the range expired, so their changes are not listed.",
            plural(expired, "operation", "operations")
        )
        .ok();
    }
    for (directory, files) in by_directory(&summary.files, base) {
        write!(out, "\n## {directory}\n\n").ok();
        for file in files {
            out.push_str(&file_line(file));
            out.push('\n');
            let lines = [
                file.symbols.as_ref().and_then(symbol_line),
                file.task
                    .as_ref()
                    .map(|task| format!("  - Task: `{task}`.")),
                reason_line(&file.reasons, SessionReasonKind::Label, "Label"),
                reason_line(&file.reasons, SessionReasonKind::Description, "Description"),
            ];
            for line in lines.into_iter().flatten() {
                out.push_str(&line);
                out.push('\n');
            }
        }
    }
    if !summary.commits.is_empty() {
        out.push_str("\n## Commits\n\n");
        for (op, message) in &summary.commits {
            writeln!(out, "- {} (operation {op})", first_line(message)).ok();
        }
    }
    out
}

/// Builds the numeric value.
fn number(value: u64) -> Value {
    Value::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

/// Builds the list value of the symbols.
fn symbol_values(symbols: &[SymbolRef]) -> Value {
    Value::List(
        symbols
            .iter()
            .map(|symbol| {
                let mut fields = Fields::new();
                fields.insert("name".to_owned(), Value::Text(symbol.name.clone()));
                fields.insert("kind".to_owned(), Value::Text(symbol.kind.to_owned()));
                Value::Map(fields)
            })
            .collect(),
    )
}

/// Builds the value of the reason.
fn reason_value(reason: &SessionReason) -> Value {
    let kind = match reason.kind {
        SessionReasonKind::Label => "label",
        SessionReasonKind::Description => "description",
        SessionReasonKind::CommitMessage => "commit_message",
    };
    let mut fields = Fields::new();
    fields.insert("op".to_owned(), number(reason.op.0));
    fields.insert("kind".to_owned(), Value::Text(kind.to_owned()));
    fields.insert("text".to_owned(), Value::Text(reason.text.clone()));
    Value::Map(fields)
}

/// Structured form of one file: the same data as the text.
fn file_value(file: &FileSummary) -> Value {
    let action = match file.kind {
        SessionChangeKind::Create => "create",
        SessionChangeKind::Modify => "modify",
        SessionChangeKind::Delete => "delete",
        SessionChangeKind::Rename => "rename",
    };
    let mut fields = Fields::new();
    fields.insert("path".to_owned(), Value::Path(file.path.clone()));
    fields.insert("action".to_owned(), Value::Enum(action.to_owned()));
    if let Some(from) = &file.from {
        fields.insert("from".to_owned(), Value::Path(from.clone()));
    }
    fields.insert("operations".to_owned(), number(file.operations));
    if let Some((added, removed)) = file.counts {
        fields.insert("added".to_owned(), number(added));
        fields.insert("removed".to_owned(), number(removed));
    }
    if file.binary {
        fields.insert("binary".to_owned(), Value::Bool(true));
    }
    if file.external {
        fields.insert("changed_outside_nurt".to_owned(), Value::Bool(true));
    }
    if let Some(delta) = &file.symbols {
        let mut symbols = Fields::new();
        symbols.insert("added".to_owned(), symbol_values(&delta.added));
        symbols.insert("removed".to_owned(), symbol_values(&delta.removed));
        symbols.insert("changed".to_owned(), symbol_values(&delta.changed));
        fields.insert("symbols".to_owned(), Value::Map(symbols));
    }
    if let Some(task) = &file.task {
        fields.insert("task".to_owned(), Value::Text(task.clone()));
    }
    if !file.reasons.is_empty() {
        fields.insert(
            "reasons".to_owned(),
            Value::List(file.reasons.iter().map(reason_value).collect()),
        );
    }
    Value::Map(fields)
}

/// Structured form of the summary: the files of each directory, in the order
/// of the text.
#[must_use]
pub fn directory_values(summary: &SessionSummary) -> Vec<(String, Vec<Value>)> {
    by_directory(&summary.files, None)
        .into_iter()
        .map(|(directory, files)| (directory, files.into_iter().map(file_value).collect()))
        .collect()
}

/// Commits of the session as structured values.
#[must_use]
pub fn commit_values(summary: &SessionSummary) -> Vec<Value> {
    summary
        .commits
        .iter()
        .map(|(op, message)| {
            let mut fields = Fields::new();
            fields.insert("op".to_owned(), number(*op));
            fields.insert("message".to_owned(), Value::Text(message.clone()));
            Value::Map(fields)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use nurt_contracts::fs::AbsPath;
    use nurt_contracts::log::SessionChange;

    use super::*;

    /// Prefix of an absolute path of the tests: the drive `C:` on Windows.
    const ROOT: &str = if cfg!(windows) { "C:" } else { "" };

    /// Builds the absolute path for the tests.
    fn abs(text: &str) -> AbsPath {
        AbsPath::for_test(text)
    }

    /// Builds the change of the path for the tests.
    fn change(
        path: &str,
        kind: SessionChangeKind,
        before: Option<&str>,
        after: Option<&str>,
        ops: &[u64],
    ) -> SessionChange {
        SessionChange {
            path: abs(path),
            kind,
            from: None,
            ops: ops.iter().map(|op| OpId(*op)).collect(),
            directory: false,
            size_before: None,
            size_after: None,
            hash_before: None,
            hash_after: None,
            kept: true,
            external: false,
            content_before: before.map(|text| text.as_bytes().to_vec()),
            content_after: after.map(|text| text.as_bytes().to_vec()),
        }
    }

    /// Builds the mark of the operation for the tests.
    fn mark(name: &str, op: u64) -> SessionMark {
        SessionMark {
            name: name.to_owned(),
            op: OpId(op),
            time: nurt_contracts::env::WallTime::from_unix_nanos(0),
        }
    }

    /// Builds the reason of the operation for the tests.
    fn reason(op: u64, kind: SessionReasonKind, text: &str) -> SessionReason {
        SessionReason {
            op: OpId(op),
            kind,
            text: text.to_owned(),
        }
    }

    /// Covers the case: counts the lines added and removed.
    #[test]
    fn counts_the_lines_added_and_removed() {
        assert_eq!(line_counts("a\nb\nc\n", "a\nB\nc\nd\n"), (2, 1));
        assert_eq!(line_counts("", "x\ny\n"), (2, 0));
        assert_eq!(line_counts("x\n", ""), (0, 1));
        assert_eq!(line_counts("same\n", "same\n"), (0, 0));
    }

    /// Covers the case: symbols added removed and changed between two contents.
    #[test]
    fn symbols_added_removed_and_changed_between_two_contents() {
        let before = b"fn keep() {}\nfn change() { 1 }\nfn gone() {}\n";
        let after = b"fn keep() {}\nfn change() { 2 }\nfn fresh() {}\n";
        let delta = symbol_delta(
            Registry::builtin(),
            Path::new("/home/user/app/src/lib.rs"),
            before,
            after,
        )
        .unwrap();
        let name = |symbols: &[SymbolRef]| -> Vec<String> {
            symbols.iter().map(|symbol| symbol.name.clone()).collect()
        };
        assert_eq!(name(&delta.added), ["fresh"]);
        assert_eq!(name(&delta.removed), ["gone"]);
        assert_eq!(name(&delta.changed), ["change"]);
        assert!(!delta.is_empty());
    }

    /// Covers the case: a language without a grammar has no symbols.
    #[test]
    fn a_language_without_a_grammar_has_no_symbols() {
        let delta = symbol_delta(
            Registry::builtin(),
            Path::new("/home/user/app/notes.unknownext"),
            b"a",
            b"b",
        );
        assert!(delta.is_none());
    }

    /// Covers the case: a created file has its symbols added and a deleted one removed.
    #[test]
    fn a_created_file_has_its_symbols_added_and_a_deleted_one_removed() {
        let registry = Registry::builtin();
        let created = change(
            "/home/user/app/src/new.rs",
            SessionChangeKind::Create,
            None,
            Some("fn fresh() {}\n"),
            &[2],
        );
        let summary = file_summary(registry, &created, &[], &[]);
        assert_eq!(summary.counts, Some((1, 0)));
        let delta = summary.symbols.unwrap();
        assert_eq!(delta.added.len(), 1);
        assert!(delta.removed.is_empty());
        let deleted = change(
            "/home/user/app/src/old.rs",
            SessionChangeKind::Delete,
            Some("fn gone() {}\n"),
            None,
            &[3],
        );
        let summary = file_summary(registry, &deleted, &[], &[]);
        assert_eq!(summary.counts, Some((0, 1)));
        assert_eq!(summary.symbols.unwrap().removed.len(), 1);
    }

    /// Covers the case: binary or unavailable content has neither counts nor symbols.
    #[test]
    fn binary_or_unavailable_content_has_neither_counts_nor_symbols() {
        let registry = Registry::builtin();
        let mut binary = change(
            "/home/user/app/a.bin",
            SessionChangeKind::Modify,
            None,
            None,
            &[1],
        );
        binary.content_before = Some(vec![0, 1]);
        binary.content_after = Some(vec![0, 2]);
        let summary = file_summary(registry, &binary, &[], &[]);
        assert!(summary.binary);
        assert_eq!(summary.counts, None);
        let not_kept = change(
            "/home/user/app/b.txt",
            SessionChangeKind::Modify,
            None,
            Some("x\n"),
            &[1],
        );
        let summary = file_summary(registry, &not_kept, &[], &[]);
        assert!(!summary.binary);
        assert_eq!((summary.counts, summary.symbols), (None, None));
    }

    /// Covers the case: the task is the newest mark before the first operation of the file.
    #[test]
    fn the_task_is_the_newest_mark_before_the_first_operation_of_the_file() {
        let registry = Registry::builtin();
        let marks = [mark("first", 2), mark("second", 5), mark("third", 9)];
        let file = change(
            "/home/user/app/a.txt",
            SessionChangeKind::Modify,
            Some("a\n"),
            Some("b\n"),
            &[6, 10],
        );
        let summary = file_summary(registry, &file, &marks, &[]);
        assert_eq!(summary.task.as_deref(), Some("second"));
        let early = change(
            "/home/user/app/b.txt",
            SessionChangeKind::Modify,
            Some("a\n"),
            Some("b\n"),
            &[1],
        );
        assert_eq!(file_summary(registry, &early, &marks, &[]).task, None);
    }

    /// Covers the case: reasons come from the operations of the file and commits stay apart.
    #[test]
    fn reasons_come_from_the_operations_of_the_file_and_commits_stay_apart() {
        let registry = Registry::builtin();
        let reasons = [
            reason(4, SessionReasonKind::Label, "build step"),
            reason(5, SessionReasonKind::Label, "other file"),
            reason(4, SessionReasonKind::Description, "compile"),
            reason(
                4,
                SessionReasonKind::CommitMessage,
                "feat(core): add a\n\nbody",
            ),
        ];
        let file = change(
            "/home/user/app/a.txt",
            SessionChangeKind::Modify,
            Some("a\n"),
            Some("b\n"),
            &[4],
        );
        let summary = file_summary(registry, &file, &[], &reasons);
        assert_eq!(summary.reasons.len(), 2);
        let all = summarize(
            registry,
            &SessionFacts {
                session: "s1",
                since: None,
                operations: &[OpId(4)],
                expired: &[],
                files: &[file],
                reasons: &reasons,
                marks: &[],
            },
        );
        assert_eq!(all.commits, [(4, "feat(core): add a\n\nbody".to_owned())]);
    }

    /// Covers the case: the text groups files by directory and leaves out what has no data.
    #[test]
    fn the_text_groups_files_by_directory_and_leaves_out_what_has_no_data() {
        let registry = Registry::builtin();
        let marks = [mark("task-1", 0)];
        let reasons = [
            reason(1, SessionReasonKind::Label, "build step"),
            reason(
                2,
                SessionReasonKind::CommitMessage,
                "fix(core): repair\n\nbody",
            ),
        ];
        let files = [
            change(
                "/home/user/app/src/lib.rs",
                SessionChangeKind::Modify,
                Some("fn a() {}\n"),
                Some("fn a() {}\nfn b() {}\n"),
                &[1, 2],
            ),
            change(
                "/home/user/app/NOTES.txt",
                SessionChangeKind::Create,
                None,
                Some("notes\n"),
                &[3],
            ),
        ];
        let mut files = files.to_vec();
        files.sort_by(|a, b| {
            a.path
                .to_language_string()
                .cmp(&b.path.to_language_string())
        });
        let summary = summarize(
            registry,
            &SessionFacts {
                session: "s1",
                since: None,
                operations: &[OpId(1), OpId(2), OpId(3)],
                expired: &[],
                files: &files,
                reasons: &reasons,
                marks: &marks,
            },
        );
        let text = render_markdown(&summary);
        assert!(text.starts_with("# Session changes\n\n2 files changed (1 created, 1 modified);"));
        assert!(text.contains("3 operations."));
        assert!(text.contains(&format!(
            "\n## {ROOT}/home/user/app\n\n- `NOTES.txt`: created, +1 -0, 1 operation.\n  - Task: `task-1`.\n"
        )));
        assert!(text.contains(&format!(
            "\n## {ROOT}/home/user/app/src\n\n- `lib.rs`: modified, +1 -0, 2 operations.\n  - Symbols: added `b`.\n"
        )));
        assert!(text.contains("  - Label: build step."));
        assert!(!text.contains("Description:"), "{text}");
        assert!(text.ends_with("\n## Commits\n\n- fix(core): repair (operation 2)\n"));
        let source = format!("## {ROOT}/home/user/app/src");
        let notes = text.split(source.as_str()).next().unwrap();
        assert!(!notes.contains("Symbols"), "{text}");
    }

    /// Covers the case: the directories are relative to the base when it is known.
    #[test]
    fn the_directories_are_relative_to_the_base_when_it_is_known() {
        assert_eq!(
            relative_directory("/home/user/app", Some("/home/user/app")),
            "."
        );
        assert_eq!(
            relative_directory("/home/user/app/src", Some("/home/user/app/")),
            "src"
        );
        assert_eq!(
            relative_directory("/home/user/app2/src", Some("/home/user/app")),
            "/home/user/app2/src",
            "a sibling that shares the prefix is not under the base"
        );
        assert_eq!(
            relative_directory("/srv/data", Some("/home/user/app")),
            "/srv/data"
        );
        assert_eq!(
            relative_directory("/home/user/app/src", None),
            "/home/user/app/src"
        );

        let registry = Registry::builtin();
        let files = [
            change(
                "/home/user/app/NOTES.txt",
                SessionChangeKind::Create,
                None,
                Some("notes\n"),
                &[1],
            ),
            change(
                "/home/user/app/src/lib.rs",
                SessionChangeKind::Create,
                None,
                Some("fn a() {}\n"),
                &[2],
            ),
        ];
        let summary = summarize(
            registry,
            &SessionFacts {
                session: "s1",
                since: None,
                operations: &[OpId(1), OpId(2)],
                expired: &[],
                files: &files,
                reasons: &[],
                marks: &[],
            },
        );
        let base = format!("{ROOT}/home/user/app");
        let text = render_markdown_in(&summary, Some(base.as_str()));
        assert!(text.contains("\n## .\n\n- `NOTES.txt`"), "{text}");
        assert!(text.contains("\n## src\n\n- `lib.rs`"), "{text}");
        assert!(!text.contains("/home/user/app"), "{text}");
        let structured = directory_values(&summary);
        assert_eq!(structured[0].0, base, "the records keep absolute paths");
    }

    /// Covers the case: an empty session and expired operations are stated.
    #[test]
    fn an_empty_session_and_expired_operations_are_stated() {
        let registry = Registry::builtin();
        let summary = summarize(
            registry,
            &SessionFacts {
                session: "s1",
                since: None,
                operations: &[],
                expired: &[OpId(3)],
                files: &[],
                reasons: &[],
                marks: &[],
            },
        );
        let text = render_markdown(&summary);
        assert!(text.contains("No file was changed in the session."));
        assert!(text.contains("1 operation of the range expired"));
    }

    /// Covers the case: the structured form carries the same data.
    #[test]
    fn the_structured_form_carries_the_same_data() {
        let registry = Registry::builtin();
        let file = change(
            "/home/user/app/src/lib.rs",
            SessionChangeKind::Modify,
            Some("fn a() {}\n"),
            Some("fn a() {}\nfn b() {}\n"),
            &[1],
        );
        let reasons = [reason(1, SessionReasonKind::Label, "build step")];
        let summary = summarize(
            registry,
            &SessionFacts {
                session: "s1",
                since: Some(OpId(0)),
                operations: &[OpId(1)],
                expired: &[],
                files: &[file],
                reasons: &reasons,
                marks: &[],
            },
        );
        let groups = directory_values(&summary);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, format!("{ROOT}/home/user/app/src"));
        let Value::Map(fields) = &groups[0].1[0] else {
            panic!("a file is a map");
        };
        assert_eq!(fields.get("added"), Some(&Value::Int(1)));
        assert_eq!(fields.get("operations"), Some(&Value::Int(1)));
        assert!(fields.get("symbols").is_some());
        assert!(fields.get("reasons").is_some());
        assert!(fields.get("task").is_none());
        assert!(commit_values(&summary).is_empty());
        assert_eq!(summary.since, Some(0));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
