// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::facts
// Responsibility:   Statements about a report that the text, Markdown and compact renderers have in common.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Statements about a report that the text, Markdown and compact renderers
//! have in common.

use nurt_contracts::error::{Error, USAGE_DETAIL};
use nurt_contracts::record::{Change, ChangeAction, Hunk};
use nurt_contracts::report::{
    Bulk, Correction, Irreversible, IrreversibleEntry, Notable, NotableEntry, Report, Summary,
    Targets, Timing,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::lines::{single_line, visible_controls};
use crate::units::{format_count, format_duration, format_size, plural};
use crate::verdict::{self, Diagnostics};

/// Separator of the parts of a line.
pub(crate) const SEPARATOR: &str = " \u{b7} ";
const ARROW: &str = "\u{2192}";
const MINUS: char = '\u{2212}';
/// Side of a state change that has no value: the state did not exist before
/// or does not exist after.
const ABSENT: &str = "absent";
const ELLIPSIS: &str = "\u{2026}";
const HASH_DIGITS: usize = 8;

/// Writes a value the way it appears in a table cell or a statement.
pub(crate) fn value_text(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Int(number) => number.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Text(text)
        | Value::BigInt(text)
        | Value::Decimal(text)
        | Value::Path(text)
        | Value::Glob(text)
        | Value::Key(text)
        | Value::Enum(text) => text.clone(),
        Value::Size(size) => format_size(size.bytes()),
        Value::Duration(duration) => format_duration(duration.as_millis()),
        Value::Instant(instant) => instant.to_string(),
        Value::Date(date) => date.text.clone(),
        Value::Regex(regex) => regex.to_string(),
        Value::Range(range) => range.to_string(),
        Value::Bytes(bytes) => format!(
            "<{}>",
            plural(bytes.as_slice().len() as u64, "byte", "bytes")
        ),
        Value::List(items) => {
            let parts: Vec<String> = items.iter().map(value_text).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Map(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(name, item)| format!("{name}: {}", value_text(item)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::Record(record) => record_text(record),
        other => serde_json::to_value(other)
            .ok()
            .and_then(|json| json.get("v").map(ToString::to_string))
            .unwrap_or_default(),
    }
}

/// Writes a record as its kind followed by `name value` pairs.
pub(crate) fn record_text(record: &Record) -> String {
    let parts: Vec<String> = record
        .fields
        .iter()
        .map(|(name, value)| format!("{name} {}", value_text(value)))
        .collect();
    format!("{}({})", record.kind, parts.join(", "))
}

/// Writes a JSON value as a statement: text unquoted, other values compact.
pub(crate) fn json_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Reads an unsigned count field of a record.
pub(crate) fn field_u64(record: &Record, name: &str) -> Option<u64> {
    match record.get(name)? {
        Value::Int(number) => u64::try_from(*number).ok(),
        Value::Size(size) => Some(size.bytes()),
        _ => None,
    }
}

/// Reads a text-like field of a record.
pub(crate) fn field_str<'a>(record: &'a Record, name: &str) -> Option<&'a str> {
    match record.get(name)? {
        Value::Text(text) | Value::Path(text) | Value::Enum(text) | Value::Key(text) => Some(text),
        _ => None,
    }
}

/// Reads a duration field of a record in milliseconds.
pub(crate) fn field_millis(record: &Record, name: &str) -> Option<i64> {
    match record.get(name)? {
        Value::Duration(duration) => Some(duration.as_millis()),
        _ => None,
    }
}

/// Reads a field that holds a list of texts.
pub(crate) fn field_texts(record: &Record, name: &str) -> Vec<String> {
    match record.get(name) {
        Some(Value::List(items)) => items.iter().map(value_text).collect(),
        _ => Vec::new(),
    }
}

/// Writes a list of texts as a JSON array, for example `["go","test"]`.
pub(crate) fn json_array(items: &[String]) -> String {
    serde_json::to_string(items).unwrap_or_default()
}

/// Whether a character separates the parts of a path.
fn is_separator(character: char) -> bool {
    character == '/' || character == '\\'
}

/// Writes a path relative to the directory `base` of the call when it lies
/// under it; the directory itself is `.`. A path outside `base`, and any path
/// when the call gave no `base`, stays as it is. The records keep their
/// absolute paths.
pub(crate) fn relative_to<'a>(path: &'a str, base: Option<&str>) -> &'a str {
    let Some(base) = base.map(|base| base.trim_end_matches(is_separator)) else {
        return path;
    };
    if base.is_empty() {
        return path;
    }
    if path == base {
        return ".";
    }
    match path.strip_prefix(base) {
        Some(rest) if rest.starts_with(is_separator) => {
            let rest = rest.trim_start_matches(is_separator);
            if rest.is_empty() { "." } else { rest }
        }
        _ => path,
    }
}

/// A changed path as [`relative_to`] writes it, except that the directory
/// `base` itself keeps its full path: `delete .` would not say which
/// directory a change removed.
pub(crate) fn changed_path<'a>(path: &'a str, base: Option<&str>) -> &'a str {
    match relative_to(path, base) {
        "." => path,
        shown => shown,
    }
}

/// Whether a path lies under the directory `base`, or is that directory.
pub(crate) fn lies_under(path: &str, base: Option<&str>) -> bool {
    base.is_some() && relative_to(path, base) != path
}

/// Shortens a hash such as `sha256:1a2b3c4d5e` to its first digits.
pub(crate) fn short_hash(hash: &str) -> &str {
    let digest = hash.split_once(':').map_or(hash, |(_, rest)| rest);
    digest.get(..HASH_DIGITS).unwrap_or(digest)
}

/// Writes the parts of the `targets` line.
pub(crate) fn targets_parts(targets: &Targets, summary: Option<&Summary>) -> Vec<String> {
    let mut parts = Vec::new();
    match targets.files {
        Some(files) => parts.push(format!("targets {}", plural(files, "file", "files"))),
        None => parts.push(format!("targets {}", format_count(targets.count))),
    }
    if let Some(directories) = targets.directories {
        parts.push(plural(directories, "dir", "dirs"));
    }
    if let Some(summary) = summary {
        parts.extend(summary_parts(summary));
    }
    parts
}

/// Returns the parts that describe the summary.
fn summary_parts(summary: &Summary) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(replacements) = summary.replacements {
        parts.push(format!("replacements {}", format_count(replacements)));
    }
    if summary.lines_added.is_some() || summary.lines_removed.is_some() {
        parts.push(format!(
            "lines +{} {MINUS}{}",
            format_count(summary.lines_added.unwrap_or(0)),
            format_count(summary.lines_removed.unwrap_or(0))
        ));
    }
    if let (Some(before), Some(after)) = (summary.bytes_before, summary.bytes_after) {
        parts.push(format!(
            "{} {ARROW} {}",
            format_size(before),
            format_size(after)
        ));
    }
    if let Some(freed) = summary.bytes_freed {
        parts.push(format!("{} freed", format_size(freed)));
    }
    if parts.is_empty() {
        parts.extend(count_parts(summary));
    }
    parts
}

/// Writes the counts of files by kind of change; used when the summary has
/// no other quantity to show.
pub(crate) fn count_parts(summary: &Summary) -> Vec<String> {
    let counts = [
        ("created", summary.files_created),
        ("modified", summary.files_modified),
        ("renamed", summary.files_renamed),
        ("deleted", summary.files_deleted),
        ("dirs created", summary.directories_created),
        ("dirs deleted", summary.directories_deleted),
    ];
    counts
        .into_iter()
        .filter_map(|(label, count)| count.map(|count| format!("{label} {}", format_count(count))))
        .collect()
}

/// Cells that describe one change in a table.
pub(crate) struct ChangeCells {
    /// Short statement of what happened, such as `3 repl` or `create`.
    pub(crate) detail: String,
    /// Sizes before and after.
    pub(crate) sizes: String,
    /// Hashes before and after.
    pub(crate) hashes: String,
}

/// Describes a change in cells.
pub(crate) fn change_cells(change: &Change) -> ChangeCells {
    let mut detail: Vec<String> = Vec::new();
    match change.action {
        ChangeAction::Modify => {}
        ChangeAction::Rename => detail.push(match &change.from {
            Some(from) => format!("rename from {from}"),
            None => "rename".to_owned(),
        }),
        action => detail.push(action.as_str().to_owned()),
    }
    if let Some(to) = &change.to {
        detail.push(format!("to {to}"));
    }
    if let Some(replacements) = change.replacements {
        detail.push(format!("{} repl", format_count(replacements)));
    } else if change.added.is_some() || change.removed.is_some() {
        detail.push(format!(
            "+{} {MINUS}{}",
            change.added.unwrap_or(0),
            change.removed.unwrap_or(0)
        ));
    }
    // A state that comes into being (`accounts.create`, `route_add`, a
    // scheduled `power.restart`) or ends has one side only; the other side is
    // written as `absent`, so the line still states the change.
    match (&change.before, &change.after) {
        (Some(before), Some(after)) => detail.push(format!("{before} {ARROW} {after}")),
        (None, Some(after)) if change.action == ChangeAction::State => {
            detail.push(format!("{ABSENT} {ARROW} {after}"));
        }
        (Some(before), None) if change.action == ChangeAction::State => {
            detail.push(format!("{before} {ARROW} {ABSENT}"));
        }
        _ => {}
    }
    ChangeCells {
        detail: detail.join(" "),
        sizes: change_sizes(change),
        hashes: change_hashes(change),
    }
}

/// Returns the text of the sizes of the change before and after it.
fn change_sizes(change: &Change) -> String {
    match (change.size_before, change.size_after) {
        (Some(before), Some(after)) => {
            format!(
                "{} {ARROW} {}",
                format_size(before.bytes()),
                format_size(after.bytes())
            )
        }
        (Some(before), None) => format_size(before.bytes()),
        (None, Some(after)) => format!("0 {ARROW} {}", format_size(after.bytes())),
        (None, None) => String::new(),
    }
}

/// Returns the text of the hashes of the change before and after it.
fn change_hashes(change: &Change) -> String {
    match (&change.hash_before, &change.hash_after) {
        (Some(before), Some(after)) => {
            format!("{} {ARROW} {}", short_hash(before), short_hash(after))
        }
        (Some(hash), None) | (None, Some(hash)) => short_hash(hash).to_owned(),
        (None, None) => String::new(),
    }
}

/// Marker of a change in the list of changes made by a program.
pub(crate) fn change_marker(action: ChangeAction) -> &'static str {
    match action {
        ChangeAction::Create | ChangeAction::Link => "+",
        ChangeAction::Delete => "-",
        ChangeAction::Rename => ">",
        _ => "~",
    }
}

/// Writes the location of a hunk: `path:line`.
pub(crate) fn hunk_location(hunk: &Hunk) -> String {
    format!("{}:{}", hunk.path, hunk.new_start)
}

/// Writes the rows of a page of hunks (`git.diff`, `diff`) as a unified
/// difference that `git apply` and `patch` read: the lines `--- a/path` and
/// `+++ b/path` once for each file, then `@@ -old +new @@` and the lines of each
/// hunk. An added file has `/dev/null` before and a deleted one after; a binary
/// file has the line `Binary files a/path and b/path differ`. `None` when the
/// page is empty, a row is not a hunk or a row lacks the position of its lines.
pub(crate) fn unified_lines(rows: &[Record], base: Option<&str>) -> Option<Vec<String>> {
    if rows.is_empty() || rows.iter().any(|row| row.kind != RecordKind::Hunk) {
        return None;
    }
    let mut out = Vec::new();
    let mut file: Option<(&str, bool)> = None;
    for row in rows {
        let path = field_str(row, "path")?;
        let staged = matches!(row.get("staged"), Some(Value::Bool(true)));
        let binary = matches!(row.get("binary"), Some(Value::Bool(true)));
        if file != Some((path, staged)) {
            file = Some((path, staged));
            file_header(&mut out, row, path, binary, base);
        }
        if binary {
            continue;
        }
        let old = range(field_u64(row, "old_start")?, field_u64(row, "old_len")?);
        let new = range(field_u64(row, "new_start")?, field_u64(row, "new_len")?);
        let heading = field_str(row, "header")
            .filter(|heading| !heading.is_empty())
            .map(|heading| format!(" {}", single_line(heading)))
            .unwrap_or_default();
        out.push(format!("@@ -{old} +{new} @@{heading}"));
        if let Some(Value::List(lines)) = row.get("lines") {
            out.extend(lines.iter().map(|line| visible_controls(&value_text(line))));
        }
    }
    Some(out)
}

/// The range of a hunk header: the start, and the number of lines unless it is
/// one.
fn range(start: u64, length: u64) -> String {
    if length == 1 {
        start.to_string()
    } else {
        format!("{start},{length}")
    }
}

/// Writes the lines that open the difference of a file.
fn file_header(out: &mut Vec<String>, row: &Record, path: &str, binary: bool, base: Option<&str>) {
    let shown = |path: &str| single_line(relative_to(path, base).trim_start_matches('/'));
    let new = shown(path);
    let old = field_str(row, "old_path").map_or_else(|| new.clone(), shown);
    let (from, to) = match field_str(row, "status") {
        Some("added") => ("/dev/null".to_owned(), format!("b/{new}")),
        Some("deleted") => (format!("a/{old}"), "/dev/null".to_owned()),
        _ => (format!("a/{old}"), format!("b/{new}")),
    };
    // As in git, the mode lines appear only when the mode changed.
    if let (Some(before), Some(after)) = (field_str(row, "old_mode"), field_str(row, "new_mode"))
        && before != after
    {
        out.push(format!("old mode {before}"));
        out.push(format!("new mode {after}"));
    }
    if binary {
        out.push(format!("Binary files {from} and {to} differ"));
    } else {
        out.push(format!("--- {from}"));
        out.push(format!("+++ {to}"));
    }
}

/// Writes the parts of a line of a bulk summary and whether the list is cut.
pub(crate) fn bulk_directories(bulk: &Bulk, total: u64) -> Option<(usize, String)> {
    if bulk.by_directory.is_empty() {
        return None;
    }
    let mut counted = 0;
    let items: Vec<String> = bulk
        .by_directory
        .iter()
        .map(|entry| {
            counted += entry.count;
            let size = entry.bytes.map(|bytes| format!(" {}", format_size(bytes)));
            format!(
                "{} {}{}",
                entry.directory,
                format_count(entry.count),
                size.unwrap_or_default()
            )
        })
        .collect();
    Some((items.len(), join_cut(items, counted < total)))
}

/// Writes the line of the extensions of a bulk summary.
pub(crate) fn bulk_extensions(bulk: &Bulk, total: u64) -> Option<(usize, String)> {
    if bulk.by_extension.is_empty() {
        return None;
    }
    let mut counted = 0;
    let items: Vec<String> = bulk
        .by_extension
        .iter()
        .map(|entry| {
            counted += entry.count;
            let name = if entry.extension.is_empty() {
                "(none)"
            } else {
                entry.extension.as_str()
            };
            let size = entry.bytes.map(|bytes| format!(" {}", format_size(bytes)));
            format!(
                "{name} {}{}",
                format_count(entry.count),
                size.unwrap_or_default()
            )
        })
        .collect();
    Some((items.len(), join_cut(items, counted < total)))
}

/// Writes the sample of a bulk summary: head, a gap when targets are left
/// out, and tail.
pub(crate) fn bulk_sample(bulk: &Bulk, total: u64) -> Option<(usize, usize, String)> {
    if bulk.sample_head.is_empty() && bulk.sample_tail.is_empty() {
        return None;
    }
    let shown = (bulk.sample_head.len() + bulk.sample_tail.len()) as u64;
    let mut items = bulk.sample_head.clone();
    if shown < total {
        items.push(ELLIPSIS.to_owned());
    }
    items.extend(bulk.sample_tail.iter().cloned());
    Some((
        bulk.sample_head.len(),
        bulk.sample_tail.len(),
        items.join(SEPARATOR),
    ))
}

/// Joins the items and marks the list as cut when needed.
fn join_cut(mut items: Vec<String>, cut: bool) -> String {
    if cut {
        items.push(ELLIPSIS.to_owned());
    }
    items.join(SEPARATOR)
}

/// Standard message of a code, for entries that carry no detail of their
/// own; `None` for codes that every command explains with a detail.
pub(crate) fn notable_message(code: Notable) -> Option<&'static str> {
    Some(match code {
        Notable::OutsideProject => "the target is outside the project directories",
        Notable::SystemPath => "the target is in a system directory",
        Notable::HomeConfig => "the target is configuration in the home directory",
        Notable::MassDelete => "many files were deleted",
        Notable::DeleteTree => "a directory was deleted with all its content",
        Notable::OverwroteExisting => "existing files were replaced",
        Notable::FileEmptied => "a file with content is now empty",
        Notable::SizeShrunk => "the file became much smaller",
        Notable::ManyPerFile => "many replacements in one file",
        Notable::TargetCountHigh => "the number of targets is high",
        Notable::NothingMatched => "the program had no targets, so nothing was changed",
        Notable::Unchanged => "the written content is identical to the existing content",
        Notable::DetectionScope => {
            "changes made by the program outside the watched directories are not detected"
        }
        Notable::KeysCreated => "intermediate keys were created",
        Notable::DuplicateKey => "the document has a repeated key; the last occurrence was changed",
        Notable::AliasShared => "the change is visible through every alias of the node",
        _ => return None,
    })
}

/// Writes the parts of the line of a notable effect: the code, the target,
/// the count, and the detail of the entry or, when it has none, the standard
/// message of the code.
pub(crate) fn notable_parts(entry: &NotableEntry) -> Vec<String> {
    let mut parts = vec![entry.code.to_string()];
    parts.extend(entry.path.clone());
    if let Some(count) = entry.count {
        parts.push(format_count(count));
    }
    parts.extend(
        entry
            .detail
            .clone()
            .or_else(|| notable_message(entry.code).map(str::to_owned)),
    );
    parts
}

/// Writes the parts of the line of an irreversible effect.
pub(crate) fn irreversible_parts(entry: &IrreversibleEntry) -> Vec<String> {
    let mut parts = vec![entry.reason.to_string()];
    parts.extend(entry.path.clone());
    if let Some(count) = entry.count {
        parts.push(format_count(count));
    }
    parts.extend(entry.detail.as_ref().map(|detail| format!("({detail})")));
    parts
}

/// Longest description of an effect that names no target, in characters,
/// that the brief text and the compact format keep.
const SHORT_DETAIL_CHARS: usize = 80;

/// One line of the irreversible effects in a report that is not detailed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IrreversibleLine {
    /// All effects of one reason that name targets: their number and one
    /// sample entry, which is the first target or, when only an aggregate
    /// entry names targets, the entry with their common directory.
    Targets {
        /// Reason of the effects.
        reason: Irreversible,
        /// Number of targets.
        targets: u64,
        /// Sample entry.
        sample: IrreversibleEntry,
        /// The sample is one target; otherwise it names a common directory.
        single: bool,
    },
    /// An effect that names no target.
    Plain(IrreversibleEntry),
}

/// Reduces the irreversible effects of an operation to one line per reason,
/// with the number of targets, so that an operation that left many files
/// without kept content is one short line. The full descriptions stay in the
/// JSON report and in the detailed text, which list every entry.
pub(crate) fn irreversible_lines(entries: &[IrreversibleEntry]) -> Vec<IrreversibleLine> {
    let mut reasons: Vec<Irreversible> = Vec::new();
    for entry in entries {
        if !reasons.contains(&entry.reason) {
            reasons.push(entry.reason);
        }
    }
    let mut lines = Vec::new();
    for reason in reasons {
        let group: Vec<&IrreversibleEntry> = entries
            .iter()
            .filter(|entry| entry.reason == reason)
            .collect();
        if !group.iter().any(|entry| entry.path.is_some()) {
            lines.extend(group.into_iter().map(|entry| {
                let mut shown = entry.clone();
                shown.detail = shown
                    .detail
                    .filter(|detail| detail.chars().count() <= SHORT_DETAIL_CHARS);
                IrreversibleLine::Plain(shown)
            }));
            continue;
        }
        let mut singles: Vec<&IrreversibleEntry> = Vec::new();
        for entry in group.iter().filter(|entry| entry.count.is_none()) {
            if entry.path.is_some() && !singles.iter().any(|known| known.path == entry.path) {
                singles.push(entry);
            }
        }
        let aggregated: u64 = group
            .iter()
            .filter_map(|entry| entry.count)
            .fold(0, u64::saturating_add);
        let listed = u64::try_from(singles.len()).unwrap_or(u64::MAX);
        let (sample, single) = match singles.first() {
            Some(first) => ((*first).clone(), true),
            None => match group.iter().find(|entry| entry.path.is_some()) {
                Some(first) => ((*first).clone(), false),
                None => continue,
            },
        };
        lines.push(IrreversibleLine::Targets {
            reason,
            targets: listed.max(aggregated),
            sample: IrreversibleEntry {
                detail: None,
                count: None,
                ..sample
            },
            single,
        });
    }
    lines
}

impl IrreversibleLine {
    /// Writes the parts of the line; `show` writes a path the way the text
    /// shows it.
    pub(crate) fn parts(&self, show: impl Fn(&str) -> String) -> Vec<String> {
        match self {
            Self::Plain(entry) => irreversible_parts(entry),
            Self::Targets {
                reason,
                targets,
                sample,
                single,
            } => {
                let path = sample.path.as_deref().map(&show);
                // References are fetched into a repository, which is a
                // directory and not a file.
                let noun = if *reason == Irreversible::RemoteRefsFetched {
                    plural(*targets, "repository", "repositories")
                } else if sample.path.as_deref().is_some_and(crate::rules::is_fs_path) {
                    plural(*targets, "file", "files")
                } else {
                    plural(*targets, "target", "targets")
                };
                let mut parts = vec![reason.to_string(), noun];
                parts.extend(path.map(|path| match (*single, *targets > 1) {
                    (true, false) => path,
                    (true, true) => format!("(first: {path})"),
                    (false, _) => format!("(under: {path})"),
                }));
                parts
            }
        }
    }

    /// The line as an entry of the report, for the compact format.
    pub(crate) fn entry(&self) -> IrreversibleEntry {
        match self {
            Self::Plain(entry) => entry.clone(),
            Self::Targets {
                reason,
                targets,
                sample,
                ..
            } => IrreversibleEntry {
                count: Some(*targets),
                ..IrreversibleEntry {
                    reason: *reason,
                    ..sample.clone()
                }
            },
        }
    }
}

/// Writes a correction: `C1 L01  1:1  remvoe -> remove`.
pub(crate) fn correction_line(correction: &Correction) -> String {
    let place = correction
        .at
        .map(|at| format!("{}:{}", at.line, at.column))
        .unwrap_or_default();
    let alternatives = if correction.alternatives.is_empty() {
        String::new()
    } else {
        format!("  (or: {})", correction.alternatives.join(", "))
    };
    format!(
        "{} {}  {place}  {} {ARROW} {}{alternatives}",
        correction.id, correction.rule, correction.from, correction.to
    )
}

/// Longest written side of a correction in the brief line, in characters.
const BRIEF_SIDE_CHARS: usize = 60;

/// Text without surrounding white space and one pair of surrounding quotes.
fn bare(text: &str) -> &str {
    let text = text.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = text
            .strip_prefix(quote)
            .and_then(|inner| inner.strip_suffix(quote))
        {
            return inner.trim();
        }
    }
    text
}

/// Whether a correction changed nothing that the caller meant: the text after
/// the correction is the text as written, up to white space and quotes around
/// it. Such a correction stays in the report; the text formats do not mention
/// it unless the verbosity is `detailed`.
pub(crate) fn is_cosmetic(correction: &Correction) -> bool {
    bare(&correction.from) == bare(&correction.to)
}

/// Shortens one side of a correction to [`BRIEF_SIDE_CHARS`] characters.
fn brief_side(text: &str) -> String {
    match text.char_indices().nth(BRIEF_SIDE_CHARS) {
        Some((end, _)) => format!("{}{ELLIPSIS}", &text[..end]),
        None => text.to_owned(),
    }
}

/// Writes a correction as [`correction_line`] does, with a side that is longer
/// than [`BRIEF_SIDE_CHARS`] characters shortened, so that a corrected
/// program is not written twice: it stands in `ran`.
pub(crate) fn brief_correction_line(correction: &Correction) -> String {
    let mut brief = correction.clone();
    brief.from = brief_side(&correction.from);
    brief.to = brief_side(&correction.to);
    correction_line(&brief)
}

/// Details of an error that repeat the fields of the record of a run (the
/// first line and the output of a run say what they hold); the text leaves
/// them out unless it is detailed.
const RUN_DETAILS: [&str; 12] = [
    "reason",
    "command",
    "cwd",
    "pid",
    "exit_code",
    "elapsed",
    "timed_out",
    "stalled",
    "stdout_bytes",
    "stderr_bytes",
    "stdout_lines",
    "stderr_lines",
];

/// Detail of a translated error that holds its English message
/// (`nurt_help::translate::MESSAGE_EN_DETAIL`).
const MESSAGE_EN_DETAIL: &str = "message_en";

/// Labelled statements about an error, in the order of display.
pub(crate) fn error_facts(error: &Error) -> Vec<(String, String)> {
    error_facts_for(error, true)
}

/// The statements about an error. Unless `detailed`, the details that repeat
/// the fields of the record of a run are left out.
pub(crate) fn error_facts_for(error: &Error, detailed: bool) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    if let Some(location) = &error.location {
        let mut place = location.path.clone();
        for part in [location.line, location.column].into_iter().flatten() {
            place.push_str(&format!(":{part}"));
        }
        facts.push(("location".to_owned(), place));
    }
    // The label `help` already names the call: a topic written as a call
    // (`help directory.find`) loses its prefix, so the line does not read
    // `help help directory.find`.
    let help = error
        .help
        .as_ref()
        .map(|topic| topic.strip_prefix("help ").unwrap_or(topic).to_owned());
    let singles = [
        ("found", &error.found),
        ("problem", &error.problem),
        ("help", &help),
    ];
    for (label, value) in singles {
        // A translated message ends with the problem (see
        // `nurt_help::translate`); the fact would repeat it in the same result.
        let repeated =
            |value: &&String| label == "problem" && error.message.contains(value.as_str());
        facts.extend(
            value
                .iter()
                .filter(|value| !repeated(value))
                .map(|value| (label.to_owned(), value.clone())),
        );
    }
    if let Some(usage) = error.details.get(USAGE_DETAIL) {
        facts.push((USAGE_DETAIL.to_owned(), json_text(usage)));
    }
    for (label, value) in [("expected", &error.expected), ("actual", &error.actual)] {
        facts.extend(
            value
                .iter()
                .map(|value| (label.to_owned(), json_text(value))),
        );
    }
    facts.extend(error.fix.iter().map(|fix| ("fix".to_owned(), fix.clone())));
    facts.extend(guidance_facts(error, detailed));
    facts
}

/// Writes the facts of an error about candidates, further calls and the
/// state of the effect.
fn guidance_facts(error: &Error, detailed: bool) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    if !error.sample.is_empty() {
        facts.push((
            format!("sample ({})", error.sample.len()),
            error.sample.join(SEPARATOR),
        ));
    }
    for candidate in &error.candidates {
        let reference = candidate.reference.as_deref().unwrap_or("-");
        let why = candidate
            .why
            .as_ref()
            .map(|why| format!("  ({why})"))
            .unwrap_or_default();
        facts.push((
            "candidate".to_owned(),
            format!("{} {reference}  {}{why}", candidate.rank, candidate.program),
        ));
    }
    facts.extend(
        error
            .next_steps
            .iter()
            .map(|step| ("next".to_owned(), step.clone())),
    );
    if error.effect_applied {
        facts.push(("effect".to_owned(), "applied".to_owned()));
    }
    for (name, value) in &error.details {
        // The English message of a translated error repeats the Polish one in
        // another language; only the detailed text shows it.
        if name == USAGE_DETAIL
            || (!detailed && (RUN_DETAILS.contains(&name.as_str()) || name == MESSAGE_EN_DETAIL))
        {
            continue;
        }
        match exec_facts(name, value) {
            Some(exec) => facts.extend(exec),
            None => facts.push((format!("detail {name}"), json_text(value))),
        }
    }
    facts
}

/// Writes the detail `exec` of an error, the evidence of a failed run, as the
/// facts `exec` (the counters of the tool, or the last lines of the output
/// when no tool was recognised), `exec error` (one per listed error), and
/// `exec full` (the file with the whole output). `None` for another detail
/// or a detail that is not the evidence of a run; the caller then writes the
/// detail as JSON.
fn exec_facts(name: &str, value: &serde_json::Value) -> Option<Vec<(String, String)>> {
    if name != verdict::EXEC_DETAIL || !value.is_object() {
        return None;
    }
    let mut facts = Vec::new();
    match value.get("diagnostics").and_then(Diagnostics::of_json) {
        Some(found) => {
            facts.push(("exec".to_owned(), found.counters()));
            let shown = found.first.len().min(verdict::MAX_ENTRIES);
            facts.extend(
                found
                    .first
                    .iter()
                    .take(shown)
                    .map(|entry| ("exec error".to_owned(), entry.line())),
            );
            facts.extend(found.more_line(shown).map(|more| ("exec".to_owned(), more)));
        }
        None => {
            let tail: Vec<&str> = value
                .get("tail")
                .and_then(serde_json::Value::as_array)
                .map(|lines| lines.iter().filter_map(serde_json::Value::as_str).collect())
                .unwrap_or_default();
            let from = tail.len().saturating_sub(verdict::TAIL_LINES);
            facts.extend(
                tail.get(from..)
                    .unwrap_or_default()
                    .iter()
                    .map(|line| ("exec tail".to_owned(), (*line).to_owned())),
            );
        }
    }
    if let Some(file) = value.get("output_file").and_then(serde_json::Value::as_str) {
        facts.push(("exec full".to_owned(), file.to_owned()));
    }
    (!facts.is_empty()).then_some(facts)
}

/// Writes the durations of the processing steps, for example `parse 1ms`.
///
/// Returns no part for a timing without any step.
pub(crate) fn timing_parts(timing: Timing) -> Vec<String> {
    [
        ("parse", timing.parse_ms),
        ("read", timing.read_ms),
        ("plan", timing.plan_ms),
        ("apply", timing.apply_ms),
    ]
    .into_iter()
    .filter_map(|(label, millis)| {
        millis.map(|millis| {
            let millis = i64::try_from(millis).unwrap_or(i64::MAX);
            format!("{label} {}", format_duration(millis))
        })
    })
    .collect()
}

/// The report with the paths under `base` in the texts of its error (the
/// message, `found`, `problem`, `expected`, `actual` and the details, also of
/// its causes) written relative to `base`, as the records and the changes of
/// the text are. The programs of `fix`, `next` and the candidates stay as they
/// are, so that they can be sent again; the JSON form keeps every path.
pub(crate) fn with_relative_error(report: &Report, base: &str) -> Report {
    let mut report = report.clone();
    let prefix = format!("{}/", base.trim_end_matches(['/', '\\']));
    if prefix.len() > 1
        && let Some(error) = report.error.as_mut()
    {
        relative_error(error, &prefix);
    }
    report
}

/// Writes the paths under `prefix` in the texts of the error relative to it.
fn relative_error(error: &mut Error, prefix: &str) {
    let fix = |text: &str| strip_base(text, prefix);
    // The fields are borrowed from the data itself, not through `DerefMut`,
    // so that two of them can be changed in one loop.
    let error = &mut **error;
    error.message = fix(&error.message);
    if let Some(location) = error.location.as_mut() {
        location.path = fix(&location.path);
    }
    for sample in &mut error.sample {
        *sample = fix(sample);
    }
    for slot in [&mut error.found, &mut error.problem] {
        if let Some(text) = slot.as_mut() {
            *text = fix(text);
        }
    }
    for slot in [&mut error.expected, &mut error.actual] {
        if let Some(value) = slot.as_mut() {
            relative_json(value, prefix);
        }
    }
    for value in error.details.values_mut() {
        relative_json(value, prefix);
    }
    if let Some(cause) = error.cause.as_mut() {
        relative_error(cause, prefix);
    }
}

/// Writes the paths under `prefix` in the texts of a JSON value relative to it.
fn relative_json(value: &mut serde_json::Value, prefix: &str) {
    match value {
        serde_json::Value::String(text) => *text = strip_base(text, prefix),
        serde_json::Value::Array(items) => {
            for item in items {
                relative_json(item, prefix);
            }
        }
        serde_json::Value::Object(map) => {
            for item in map.values_mut() {
                relative_json(item, prefix);
            }
        }
        _ => {}
    }
}

/// `text` with `prefix` left out where it starts a path: at the start of the
/// text or after a character that no path holds (a space, a quote, a bracket,
/// `=`, `:`, `,`). A `prefix` inside a longer path, such as `/a/` in
/// `/data/a/b`, stays.
fn strip_base(text: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut kept = 0;
    for (at, _) in text.match_indices(prefix) {
        if at < kept {
            continue;
        }
        let starts_a_path = text[..at].chars().next_back().is_none_or(|before| {
            before.is_whitespace()
                || matches!(
                    before,
                    '"' | '\'' | '`' | '(' | '[' | '{' | '<' | '=' | ':' | ',' | ';'
                )
        });
        if starts_a_path {
            out.push_str(&text[kept..at]);
            kept = at + prefix.len();
        }
    }
    out.push_str(&text[kept..]);
    out
}

/// Writes the header of an error: `E_ASSERT  stage 3  at 1:50  message`.
pub(crate) fn error_head(error: &Error) -> Vec<String> {
    let mut parts = vec![error.code.to_string()];
    if let Some(at) = error.at {
        if let Some(stage) = at.stage {
            parts.push(format!("stage {stage}"));
        }
        if let (Some(line), Some(column)) = (at.line, at.column) {
            parts.push(format!("at {line}:{column}"));
        }
    }
    parts.push(error.message.clone());
    parts
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::{ErrorCode, Stage};
    use nurt_contracts::value::{Duration, Size};

    use super::*;

    /// Covers the case: writes typed values in notation.
    #[test]
    fn writes_typed_values_in_notation() {
        assert_eq!(value_text(&Value::Size(Size::from_bytes(1127))), "1.1kib");
        assert_eq!(
            value_text(&Value::Duration(Duration::from_millis(12_400))),
            "12.4s"
        );
        assert_eq!(value_text(&Value::Null), "null");
        let list = Value::List(vec![Value::Int(1), Value::Text("a".to_owned())]);
        assert_eq!(value_text(&list), "[1, a]");
    }

    /// Covers the case: shortens hashes to eight digits.
    #[test]
    fn shortens_hashes_to_eight_digits() {
        assert_eq!(short_hash("sha256:1a2b3c4d5e6f"), "1a2b3c4d");
        assert_eq!(short_hash("ab12"), "ab12");
    }

    /// Covers the case: describes a replacement change.
    #[test]
    fn describes_a_replacement_change() {
        let mut change = Change::new("/a.go", ChangeAction::Modify);
        change.replacements = Some(3);
        change.size_before = Some(Size::from_bytes(1127));
        change.size_after = Some(Size::from_bytes(1131));
        change.hash_before = Some("sha256:1a2b3c4d".to_owned());
        change.hash_after = Some("sha256:9f8e7d6c".to_owned());
        let cells = change_cells(&change);
        assert_eq!(cells.detail, "3 repl");
        assert_eq!(cells.sizes, "1.1kib \u{2192} 1.1kib");
        assert_eq!(cells.hashes, "1a2b3c4d \u{2192} 9f8e7d6c");
    }

    /// Covers the case: describes creation and deletion sizes.
    #[test]
    fn describes_creation_and_deletion_sizes() {
        let mut created = Change::new("/a", ChangeAction::Create);
        created.size_after = Some(Size::from_bytes(2150));
        assert_eq!(change_cells(&created).sizes, "0 \u{2192} 2.1kib");
        let mut deleted = Change::new("/b", ChangeAction::Delete);
        deleted.size_before = Some(Size::from_bytes(12));
        let cells = change_cells(&deleted);
        assert_eq!(cells.detail, "delete");
        assert_eq!(cells.sizes, "12b");
    }

    /// Covers the case: a state with one side names the other side absent.
    #[test]
    fn a_state_with_one_side_names_the_other_side_absent() {
        let mut created = Change::new("clock:time", ChangeAction::State);
        created.after = Some("2030-01-01T00:00:00Z".to_owned());
        assert_eq!(
            change_cells(&created).detail,
            "state absent \u{2192} 2030-01-01T00:00:00Z"
        );
        let mut removed = Change::new("route:default", ChangeAction::State);
        removed.before = Some("via 192.0.2.1".to_owned());
        assert_eq!(
            change_cells(&removed).detail,
            "state via 192.0.2.1 \u{2192} absent"
        );
    }

    /// Covers the case: a help topic written as a call is shown once.
    #[test]
    fn a_help_topic_written_as_a_call_is_shown_once() {
        let error = Error::new(ErrorCode::Unsupported, "no").with_help("help directory.find");
        let facts = error_facts(&error);
        assert!(
            facts
                .iter()
                .any(|(label, value)| label == "help" && value == "directory.find"),
            "{facts:?}"
        );
    }

    /// Covers the case: writes error head with stage and place.
    #[test]
    fn writes_error_head_with_stage_and_place() {
        let error = Error::new(ErrorCode::Assert, "assert failed")
            .with_at(nurt_contracts::error::At::new(1, 50, 16).with_stage(Stage::Check));
        assert_eq!(
            error_head(&error),
            ["E_ASSERT", "stage 3", "at 1:50", "assert failed"]
        );
    }

    /// Covers the case: lists error facts in display order.
    #[test]
    fn lists_error_facts_in_display_order() {
        let error = Error::new(ErrorCode::Assert, "m")
            .with_expected(serde_json::json!(12))
            .with_actual(serde_json::json!("14 files"))
            .with_sample("/a")
            .with_next_step("narrow the glob")
            .with_effect_applied(true);
        let labels: Vec<String> = error_facts(&error)
            .into_iter()
            .map(|(label, _)| label)
            .collect();
        assert_eq!(
            labels,
            ["expected", "actual", "sample (1)", "next", "effect"]
        );
    }

    /// Covers the case: the signature of a call error follows the help topic.
    #[test]
    fn the_signature_of_a_call_error_follows_the_help_topic() {
        let error = Error::new(ErrorCode::UnknownParam, "m")
            .with_found("n")
            .with_help("first")
            .with_expected(serde_json::json!(["count"]))
            .with_detail("path", serde_json::json!("/a"))
            .with_detail(USAGE_DETAIL, serde_json::json!("first COUNT"));
        assert_eq!(
            error_facts(&error),
            [
                ("found", "n"),
                ("help", "first"),
                ("usage", "first COUNT"),
                ("expected", "[\"count\"]"),
                ("detail path", "/a"),
            ]
            .map(|(label, text)| (label.to_owned(), text.to_owned()))
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
