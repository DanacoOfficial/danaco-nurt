// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::text
// Responsibility:   Renderer of the text format.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.3, 2026-11-29
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Renderer of the text format.

use nurt_contracts::envelope::Verbosity;
use nurt_contracts::error::Error;
use nurt_contracts::record::Change;
use nurt_contracts::report::{Correction, RecordsPage, Report, ReportStatus, Severity};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::facts::{
    SEPARATOR, brief_correction_line, bulk_directories, bulk_extensions, bulk_sample, change_cells,
    change_marker, correction_line, error_facts, error_head, field_millis, field_str, field_texts,
    field_u64, header_parts, hunk_location, irreversible_parts, is_cosmetic, json_array,
    notable_parts, record_text, targets_parts, timing_parts, value_text,
};
use crate::fold::{FoldedDirectory, marker_totals};
use crate::lines::{Lines, Style, single_line, visible_controls};
use crate::options::RenderOptions;
use crate::shape::Shaped;
use crate::tree;
use crate::units::{format_count, format_duration, format_size, plural};
use crate::verdict::{self, DIAGNOSTICS_FIELD, DIGEST_FIELD, Diagnostics, MAX_ENTRIES, TAIL_LINES};

const ELLIPSIS: &str = "\u{2026}";
const INDENT: &str = "  ";
const OUTPUT_HEAD_LINES: usize = 10;
const OUTPUT_TAIL_LINES: usize = 10;

/// Errors that the one-line text of a failed run at verbosity `quiet` lists.
const QUIET_ENTRIES: usize = 3;

/// Rule of the correction that resolves a relative path against the call
/// parameter `base`.
const BASE_RESOLUTION_RULE: &str = "L23";

/// Corrections that the text shows. The resolution of a relative path
/// against `base` is what the caller asked for, and the records name
/// absolute paths, so its corrections are shown in the detailed text only. A
/// cosmetic correction (see [`is_cosmetic`]) changed nothing that the caller
/// meant and is shown in the detailed text only as well.
fn shown_corrections(report: &Report, verbosity: Verbosity) -> Vec<&Correction> {
    report
        .corrections
        .iter()
        .filter(|correction| {
            verbosity == Verbosity::Detailed
                || (correction.rule != BASE_RESOLUTION_RULE && !is_cosmetic(correction))
        })
        .collect()
}

/// Writes the corrections and the program that ran. The program is left out
/// when the report has corrections and the text shows none of them.
fn corrections(out: &mut Lines, report: &Report, verbosity: Verbosity) {
    let shown = shown_corrections(report, verbosity);
    if !shown.is_empty() {
        out.plain(format!("corrected: {}", shown.len()));
    }
    for correction in &shown {
        let line = if verbosity == Verbosity::Detailed {
            correction_line(correction)
        } else {
            brief_correction_line(correction)
        };
        out.plain(format!("{INDENT}{}", single_line(&line)));
    }
    let all_left_out = shown.is_empty() && !report.corrections.is_empty();
    if let Some(ran) = report.ran.as_ref().filter(|_| !all_left_out) {
        out.plain(format!("ran: {ran}"));
    }
}

/// Writes the parameters of changing commands that took their default, as
/// `defaulted mode=create`. Verbosity `quiet` leaves the line out.
fn defaults(out: &mut Lines, report: &Report, verbosity: Verbosity) {
    if verbosity == Verbosity::Quiet || report.defaulted.is_empty() {
        return;
    }
    let parts: Vec<String> = report
        .defaulted
        .iter()
        .map(|given| format!("{}={}", given.param, given.value))
        .collect();
    out.plain(single_line(&format!("defaulted {}", parts.join(", "))));
}

/// Renders a shaped report as text.
pub(crate) fn render(shaped: &Shaped, options: &RenderOptions) -> String {
    let report = &shaped.report;
    let mut out = Lines::new();
    if crate::check::render(&mut out, report) {
        return out.finish(options.width, options.color);
    }
    corrections(&mut out, report, options.verbosity);
    defaults(&mut out, report, options.verbosity);
    let quiet = options.verbosity == Verbosity::Quiet;
    let one_line = quiet && (quiet_exec(&mut out, report) || quiet_summary(&mut out, report));
    if !one_line {
        header(&mut out, report);
        targets(&mut out, report, options.verbosity);
        exec_block(&mut out, report, &shaped.folded, options);
    }
    job_block(&mut out, report, options);
    records(&mut out, report, options);
    changes(&mut out, shaped, options.verbosity);
    diff(&mut out, shaped);
    bulk(&mut out, report);
    for (label, record) in [
        ("test", &report.test),
        ("analysis", &report.analysis),
        ("git", &report.git),
    ] {
        if let Some(record) = record {
            out.plain(format!("{label}  {}", single_line(&record_text(record))));
        }
    }
    notable(&mut out, report);
    irreversible(&mut out, report);
    if let Some(error) = &report.error {
        error_lines(&mut out, error, "", "error");
    }
    if report.records.is_none()
        && let Some(cursor) = &report.next_cursor
    {
        out.plain(single_line(&format!("next cursor {cursor}")));
    }
    if report.records.is_none()
        && let Some(continuation) = report.continuation.as_ref().filter(|c| c.has_more())
    {
        out.plain(continuation.more_text());
    }
    if let Some(path) = &report.result_file {
        out.plain(single_line(&format!("result file {path}")));
    }
    let timing = report.timing.map(timing_parts).unwrap_or_default();
    if !timing.is_empty() {
        out.plain(format!("timing {}", timing.join(SEPARATOR)));
    }
    out.finish(options.width, options.color)
}

fn status_style(status: ReportStatus) -> Option<Style> {
    match status {
        ReportStatus::Ok => Some(Style::Green),
        ReportStatus::Failed | ReportStatus::RolledBack => Some(Style::Red),
        ReportStatus::Planned | ReportStatus::Running | ReportStatus::Partial => {
            Some(Style::Yellow)
        }
        _ => None,
    }
}

fn header(out: &mut Lines, report: &Report) {
    let style = status_style(report.status);
    if let Some(page) = report
        .records
        .as_ref()
        .filter(|_| report.status == ReportStatus::Ok)
    {
        let line = format!("{}  {}", report.kind, read_summary(page, report));
        out.plain(line);
        return;
    }
    if report.status == ReportStatus::Failed && report.op.is_none() && report.error.is_some() {
        return;
    }
    let mut parts = header_parts(report);
    if let Some(exec) = &report.exec {
        parts.extend(exec_outcome(exec, true));
    }
    if report.status == ReportStatus::Running
        && let Some(elapsed) = report
            .job
            .as_ref()
            .and_then(|job| field_millis(job, "elapsed"))
    {
        parts.push(format!("(wait {} elapsed)", format_duration(elapsed)));
    }
    let text = parts.join("  ");
    match style {
        Some(style) => out.styled(text, style),
        None => out.plain(text),
    }
}

fn read_summary(page: &RecordsPage, report: &Report) -> String {
    let mut parts = Vec::new();
    if let Some(matched) = page.matched {
        parts.push(format!("matched {}", format_count(matched)));
    }
    parts.push(format!("shown {}", format_count(page.rows.len() as u64)));
    if report.continuation.is_none()
        && let Some(cursor) = &report.next_cursor
    {
        parts.push(format!("next cursor {cursor}"));
    }
    if let Some(continuation) = report.continuation.as_ref().filter(|c| c.has_more()) {
        parts.push(continuation.more_text());
    }
    parts.join(SEPARATOR)
}

fn exec_outcome(exec: &Record, with_pid: bool) -> Vec<String> {
    let mut parts = Vec::new();
    match (field_str(exec, "signal"), exec.get("exit_code")) {
        (Some(signal), _) => parts.push(format!("signal {signal}")),
        (None, Some(code)) => parts.push(format!("exit_code {}", value_text(code))),
        (None, None) => {}
    }
    for flag in ["timed_out", "stalled"] {
        if exec
            .get(flag)
            .is_some_and(|value| value_text(value) == "true")
        {
            parts.push(flag.to_owned());
        }
    }
    if let Some(elapsed) = field_millis(exec, "elapsed") {
        parts.push(format_duration(elapsed));
    }
    if with_pid && let Some(pid) = field_u64(exec, "pid") {
        parts.push(format!("pid {pid}"));
    }
    parts
}

/// Whether a run ended with the exit code 0, by no signal and by no limit.
fn succeeded(exec: &Record) -> bool {
    exec.get("exit_code").and_then(Value::as_int) == Some(0)
        && field_str(exec, "signal").is_none()
        && ["timed_out", "stalled"].iter().all(|flag| {
            exec.get(flag)
                .is_none_or(|value| value_text(value) != "true")
        })
}

/// Writes a run at verbosity `quiet` as one line: the header, the exit
/// outcome and the time, the counters of a known tool and where the full
/// output is. A failed run adds its cause below: the first errors of a known
/// tool, or else the last lines of the output. Returns whether the report
/// has a run.
fn quiet_exec(out: &mut Lines, report: &Report) -> bool {
    let Some(exec) = &report.exec else {
        return false;
    };
    let mut head = header_parts(report);
    head.extend(exec_outcome(exec, false));
    let mut parts = vec![head.join("  ")];
    let diagnostics = Diagnostics::of(exec);
    let counters = match &diagnostics {
        Some(found) => Some(found.counters()),
        None => verdict::digest_of(exec)
            .and_then(verdict::digest_counters)
            .map(str::to_owned),
    };
    parts.extend(counters);
    let full = ["output_file", "stdout_file", "stderr_file"]
        .iter()
        .find_map(|name| field_str(exec, name));
    parts.extend(full.map(|file| format!("full: {file}")));
    let line = single_line(&parts.join(SEPARATOR));
    match status_style(report.status) {
        Some(style) => out.styled(line, style),
        None => out.plain(line),
    }
    if succeeded(exec) {
        return true;
    }
    match &diagnostics {
        Some(found) => {
            for line in verdict::lines(found, INDENT, QUIET_ENTRIES)
                .into_iter()
                .skip(1)
            {
                out.plain(line);
            }
        }
        None => {
            for line in output_tail(exec, TAIL_LINES) {
                out.plain(format!("{INDENT}{line}"));
            }
        }
    }
    true
}

/// The last `count` lines of the standard output followed by the standard
/// error of a run.
fn output_tail(exec: &Record, count: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for stream in ["stdout", "stderr"] {
        if let Some(text) = field_str(exec, stream) {
            lines.extend(text.lines().map(str::to_owned));
        }
    }
    let from = lines.len().saturating_sub(count);
    lines.split_off(from)
}

/// Writes the report of a change that succeeded at verbosity `quiet` as one
/// line: the kind and the status, the counts and the operation to undo it
/// with, for example `replace ok \u{b7} 2 repl \u{b7} 1 file \u{b7} undo id: 19775`.
/// Returns whether the report is such a change.
fn quiet_summary(out: &mut Lines, report: &Report) -> bool {
    let (Some(op), ReportStatus::Ok) = (report.op, report.status) else {
        return false;
    };
    if report.records.is_some()
        || report.exec.is_some()
        || report.job.is_some()
        || report.test.is_some()
        || report.analysis.is_some()
        || report.git.is_some()
        || report.error.is_some()
    {
        return false;
    }
    let mut parts = vec![format!("{} {}", report.kind, report.status)];
    if let Some(summary) = &report.summary
        && let Some(replacements) = summary.replacements
    {
        parts.push(format!("{} repl", format_count(replacements)));
    }
    if let Some(targets) = &report.targets {
        match (targets.files, targets.directories) {
            (None, None) => parts.push(plural(targets.count, "target", "targets")),
            (files, directories) => {
                parts.extend(files.map(|files| plural(files, "file", "files")));
                parts.extend(directories.map(|dirs| plural(dirs, "dir", "dirs")));
            }
        }
    }
    if let Some(summary) = &report.summary {
        if summary.lines_added.is_some() || summary.lines_removed.is_some() {
            parts.push(format!(
                "lines +{} \u{2212}{}",
                format_count(summary.lines_added.unwrap_or(0)),
                format_count(summary.lines_removed.unwrap_or(0))
            ));
        }
        parts.extend(
            summary
                .bytes_freed
                .map(|freed| format!("{} freed", format_size(freed))),
        );
    }
    parts.push(format!("undo id: {op}"));
    let line = single_line(&parts.join(SEPARATOR));
    match status_style(report.status) {
        Some(style) => out.styled(line, style),
        None => out.plain(line),
    }
    true
}

fn targets(out: &mut Lines, report: &Report, verbosity: Verbosity) {
    if let Some(targets) = &report.targets
        && !(report.status == ReportStatus::Failed && report.op.is_none())
        && !(verbosity == Verbosity::Quiet && targets.count == 0 && report.job.is_some())
    {
        out.plain(targets_parts(targets, report.summary.as_ref()).join(SEPARATOR));
    }
}

fn exec_block(
    out: &mut Lines,
    report: &Report,
    folded: &[FoldedDirectory],
    options: &RenderOptions,
) {
    let Some(exec) = &report.exec else {
        return;
    };
    let mut place = Vec::new();
    if let Some(cwd) = field_str(exec, "cwd") {
        place.push(format!("cwd {}", single_line(cwd)));
    }
    place.push(format!(
        "command {}",
        json_array(&field_texts(exec, "command"))
    ));
    if let Some(encoding) = field_str(exec, "decoded_as") {
        place.push(format!("decoded {encoding}"));
    }
    out.plain(place.join("   "));
    out.plain(
        [
            stream_summary(exec, "stdout", true),
            stream_summary(exec, "stderr", false),
        ]
        .join(SEPARATOR),
    );
    run_result(out, exec, options.verbosity != Verbosity::Detailed);
    run_changes(out, report, folded, exec);
}

/// How much of a stream of output the text shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// The whole stream.
    Whole,
    /// The first and the last 10 lines of a stream longer than 20 lines.
    HeadTail,
    /// The last 5 lines of a longer stream; the verdict has the errors.
    Tail,
}

/// Writes what a run (a record `exec`, or a record `job` of a finished job)
/// has to tell below its first lines: the verdict of a known tool, that is
/// the counters and the first errors, and the output. The output is cut to
/// its last 5 lines when the record has a verdict, and with a run that
/// succeeded and has a `digest` it is the digest and the file with the full
/// output instead. A record without `diagnostics` and `digest` is written
/// as it was before they existed. `trim` is false at the verbosity
/// `detailed`, which cuts nothing.
fn run_result(out: &mut Lines, record: &Record, trim: bool) {
    let diagnostics = Diagnostics::of(record);
    if let Some(found) = &diagnostics {
        for line in verdict::lines(found, INDENT, MAX_ENTRIES) {
            out.plain(single_line(&line));
        }
    }
    let digest = verdict::digest_of(record).filter(|_| trim && succeeded(record));
    if let Some(digest) = digest {
        out.plain(single_line(&format!("digest {digest}")));
        if let Some(file) = field_str(record, "output_file") {
            out.plain(single_line(&format!("full: {file}")));
        }
        return;
    }
    let cut = match (trim, diagnostics.is_some()) {
        (false, _) => Cut::Whole,
        (true, true) => Cut::Tail,
        (true, false) => Cut::HeadTail,
    };
    for stream in ["stdout", "stderr"] {
        output_block(out, record, stream, cut);
    }
}

fn stream_summary(exec: &Record, stream: &str, with_size: bool) -> String {
    let lines = field_u64(exec, &format!("{stream}_lines")).unwrap_or(0);
    let mut text = format!("{stream} {}", plural(lines, "line", "lines"));
    if with_size && let Some(bytes) = field_u64(exec, &format!("{stream}_bytes")) {
        text.push(' ');
        text.push_str(&format_size(bytes));
    }
    text
}

fn output_block(out: &mut Lines, exec: &Record, stream: &str, how: Cut) {
    let Some(text) = field_str(exec, stream).filter(|text| !text.is_empty()) else {
        return;
    };
    let lines: Vec<&str> = text.lines().collect();
    let cut = match how {
        Cut::Whole => false,
        Cut::HeadTail => lines.len() > OUTPUT_HEAD_LINES + OUTPUT_TAIL_LINES,
        Cut::Tail => lines.len() > TAIL_LINES,
    };
    let mut caption = match (cut, how) {
        (true, Cut::Tail) => format!("{stream} tail {TAIL_LINES}"),
        (true, _) => format!("{stream} head {OUTPUT_HEAD_LINES} / tail {OUTPUT_TAIL_LINES}"),
        (false, _) => stream.to_owned(),
    };
    let stdout_empty = field_str(exec, "stdout").is_none_or(str::is_empty);
    if stream == "stdout" || stdout_empty {
        let mut sources = Vec::new();
        if let Some(file) = field_str(exec, "output_file") {
            sources.push(format!("full: {file}"));
        }
        if let Some(cursor) = field_str(exec, "output_cursor") {
            sources.push(format!("next page: cursor {cursor}"));
        }
        if !sources.is_empty() {
            caption.push_str(&format!(" ({})", sources.join("; ")));
        }
    }
    out.plain(format!("{INDENT}{caption}"));
    let shown: Vec<&str> = match (cut, how) {
        (true, Cut::Tail) => lines[lines.len() - TAIL_LINES..].to_vec(),
        (true, _) => {
            let mut kept = lines[..OUTPUT_HEAD_LINES].to_vec();
            kept.push(ELLIPSIS);
            kept.extend_from_slice(&lines[lines.len() - OUTPUT_TAIL_LINES..]);
            kept
        }
        (false, _) => lines,
    };
    for line in shown {
        out.plain(format!("{INDENT}{INDENT}{line}"));
    }
}

fn run_changes(out: &mut Lines, report: &Report, folded: &[FoldedDirectory], exec: &Record) {
    let others = field_u64(exec, "other_sessions").filter(|others| *others > 0);
    if report.changes.is_empty() && folded.is_empty() && others.is_none() {
        return;
    }
    let watch = field_texts(exec, "watch");
    let mut head = if watch.is_empty() {
        String::from("changes observed while the program ran")
    } else {
        format!(
            "changes observed in {} while the program ran",
            watch.join(", ")
        )
    };
    if let Some(tracking) = field_str(exec, "tracking") {
        head.push_str(&format!(" ({tracking})"));
    }
    let count =
        (report.changes.len() + folded.iter().map(FoldedDirectory::files).sum::<usize>()) as u64;
    out.plain(
        [
            head,
            plural(count, "file", "files"),
            marker_totals(&report.changes, folded),
        ]
        .join(SEPARATOR),
    );
    let mut rows: Vec<Vec<String>> = report.changes.iter().map(marker_row).collect();
    rows.extend(folded.iter().map(|line| {
        vec![
            format!("{} {}", line.marker(), line.line()),
            line.size(),
            String::new(),
        ]
    }));
    out.table(INDENT, &rows);
    if let Some(others) = others {
        out.plain(format!(
            "{INDENT}{} by other sessions not shown",
            plural(others, "change", "changes")
        ));
    }
}

fn marker_row(change: &Change) -> Vec<String> {
    let cells = change_cells(change);
    vec![
        format!("{} {}", change_marker(change.action), change.path),
        cells.sizes,
        cells.hashes,
    ]
}

/// Whether a record carries a verdict: `diagnostics` or `digest`.
fn has_verdict(record: &Record) -> bool {
    Diagnostics::of(record).is_some() || verdict::digest_of(record).is_some()
}

fn job_block(out: &mut Lines, report: &Report, options: &RenderOptions) {
    let Some(job) = &report.job else {
        return;
    };
    let mut parts = Vec::new();
    if let Some(id) = field_str(job, "id") {
        parts.push(format!("job {id}"));
    }
    if let Some(pid) = field_u64(job, "pid") {
        parts.push(format!("pid {pid}"));
    }
    parts.push(format!(
        "command {}",
        json_array(&field_texts(job, "command"))
    ));
    for (label, name) in [("cwd", "cwd"), ("started", "started")] {
        if let Some(value) = job.get(name) {
            parts.push(format!("{label} {}", value_text(value)));
        }
    }
    out.plain(single_line(&parts.join("  ")));
    if let Some(line) = field_str(job, "progress_line") {
        out.plain(single_line(line));
    }
    if report.status == ReportStatus::Running
        && let Some(id) = field_str(job, "id")
    {
        out.plain(format!("read the output once with: jobs \"{id}\""));
    }
    if has_verdict(job) {
        run_result(out, job, options.verbosity != Verbosity::Detailed);
    }
}

/// Columns of the table of a record type in the text view, in order. The
/// other fields of the records stay in the JSON form and appear in the text
/// with verbosity `detailed` or when the request names the `fields`.
///
/// The content of a file, its lines and the items of a document show what
/// was read: the fields that describe the file (`etag`, `encoding`, `bom`,
/// `line_ending`, byte ranges) are left to those two requests, because they
/// are several times longer than a short content.
fn default_columns(kind: RecordKind) -> Option<&'static [&'static str]> {
    match kind {
        RecordKind::Operation => Some(&[
            "id", "time", "kind", "state", "files", "bytes", "summary", "items",
        ]),
        RecordKind::Match => Some(&["path", "no", "column", "line", "count"]),
        RecordKind::Response => {
            Some(&["url", "status", "bytes", "content_type", "elapsed", "body"])
        }
        RecordKind::Content => Some(&["path", "text", "lines", "size"]),
        RecordKind::Line => Some(&["path", "no", "text"]),
        RecordKind::Item => Some(&["path", "key", "value", "value_type", "line"]),
        RecordKind::TestRun => Some(&[
            "id",
            "framework",
            "status",
            "passed",
            "failed",
            "skipped",
            "errors",
            "duration",
            "started",
        ]),
        _ => None,
    }
}

/// Field that every row must have for the default columns of its record type
/// to apply. A record of the type without it (the content of an image or of
/// a binary file has no `text`) keeps all its fields.
fn required_column(kind: RecordKind) -> Option<&'static str> {
    match kind {
        RecordKind::Content | RecordKind::Line => Some("text"),
        RecordKind::Item => Some("value"),
        _ => None,
    }
}

/// Name of the column that is written once above a table when all its rows
/// have the same value in it.
const SHARED_COLUMN: &str = "path";

/// Label of the line that names the directory the paths of a table lie under.
const UNDER_LABEL: &str = "under";

/// What a table with the column [`SHARED_COLUMN`] has in common in it.
enum SharedPath {
    /// Every row holds this path.
    Same(String),
    /// Every path lies under this directory; `rest` holds the path of each
    /// row relative to it, in the order of the rows.
    Under {
        directory: String,
        rest: Vec<String>,
    },
}

/// Whether a character separates the parts of a path.
fn is_path_separator(character: char) -> bool {
    character == '/' || character == '\\'
}

/// What the rows of a table that has the column [`SHARED_COLUMN`], other
/// columns and at least two rows share in it: the one path of every row, or
/// else the longest directory every path lies under. The display only is
/// shortened; the records keep their paths.
fn shared_path(rows: &[Record], names: &[&str]) -> Option<SharedPath> {
    if rows.len() < 2 || names.len() < 2 || !names.contains(&SHARED_COLUMN) {
        return None;
    }
    let first = rows.first()?.get(SHARED_COLUMN).map(value_text)?;
    let same = !first.is_empty()
        && rows
            .iter()
            .all(|row| row.get(SHARED_COLUMN).map(value_text).as_deref() == Some(first.as_str()));
    if same {
        return Some(SharedPath::Same(first));
    }
    let mut paths = Vec::with_capacity(rows.len());
    for row in rows {
        match row.get(SHARED_COLUMN)? {
            Value::Path(text) | Value::Text(text) if !text.is_empty() => paths.push(text.as_str()),
            _ => return None,
        }
    }
    let (directory, rest) = common_directory(&paths)?;
    Some(SharedPath::Under { directory, rest })
}

/// The longest directory that every path lies under, cut at a separator and
/// never inside a name, with the path of each row relative to it. The
/// directory is not the root alone, and no relative path is empty.
fn common_directory(paths: &[&str]) -> Option<(String, Vec<String>)> {
    let first = *paths.first()?;
    let mut common = first.len();
    for path in &paths[1..] {
        let length = first
            .char_indices()
            .zip(path.chars())
            .take_while(|((_, left), right)| left == right)
            .last()
            .map_or(0, |((index, character), _)| index + character.len_utf8());
        common = common.min(length);
    }
    let mut end = common;
    while let Some(position) = first[..end].rfind(is_path_separator) {
        if position == 0 {
            return None;
        }
        let rest: Vec<String> = paths
            .iter()
            .map(|path| path[position + 1..].to_owned())
            .collect();
        if rest.iter().all(|path| !path.is_empty()) {
            return Some((first[..position].to_owned(), rest));
        }
        end = position;
    }
    None
}

/// Name of the only field of a record that holds one value, such as the
/// answer of `help`.
const VALUE_COLUMN: &str = "value";

/// The text of a table that is one row with the one column
/// [`VALUE_COLUMN`] holding a text. Such a text is written as its own lines,
/// without the column name: a text of several lines in one table cell would
/// be one long line with escape sequences in place of the line breaks.
fn single_text<'a>(rows: &'a [Record], names: &[&str]) -> Option<&'a str> {
    let [row] = rows else {
        return None;
    };
    if names != [VALUE_COLUMN] {
        return None;
    }
    match row.get(VALUE_COLUMN) {
        Some(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// Kind of the report of a program whose source is `read`. The caller of such
/// a program named the file, so the text does not repeat its path.
const READ_KIND: &str = "read";

/// Name of the field of a content that holds what was read.
const TEXT_COLUMN: &str = "text";

/// Line written after a content that does not end with a line ending.
const NO_LINE_ENDING: &str = "[no line ending at the end]";

/// Line written in place of a content of no characters.
const EMPTY_CONTENT: &str = "[empty]";

/// The only row of a table of the record type `content` and its text. The
/// content of one file is written as its own lines, without a table: the
/// table would hold the whole content in one cell, with escape sequences in
/// place of the line breaks, next to the path that the caller gave.
fn single_content(page: &RecordsPage) -> Option<(&Record, &str)> {
    let [row] = page.rows.as_slice() else {
        return None;
    };
    if page.record_type != RecordKind::Content {
        return None;
    }
    match row.get(TEXT_COLUMN) {
        Some(Value::Text(text)) => Some((row, text.as_str())),
        _ => None,
    }
}

/// Name of the field of a content with the number of the file line its text
/// starts at, when the record has it.
const FIRST_LINE_COLUMN: &str = "first_line";

/// Names of the fields of a content with the range of lines of its text: one
/// range, or the ranges of a request of several.
const RANGE_COLUMN: &str = "range";
const RANGES_COLUMN: &str = "ranges";

/// Name of the field of a content with the view that produced its text.
const VIEW_COLUMN: &str = "view";

/// Name of the field of a content with the cells of a notebook.
const CELLS_COLUMN: &str = "cells";

/// Views whose text is not a run of lines of the file, so that the numbers
/// of the gutter would not be the numbers of the file lines.
const NON_LINE_VIEWS: [&str; 3] = ["outline", "symbols", "header"];

/// Separator between the number of a line and the line.
const GUTTER_SEPARATOR: &str = "  ";

/// First line of the range value of a field: the start of a range, or of the
/// first range of a list of them.
fn range_start(value: &Value) -> Option<i64> {
    match value {
        Value::Range(range) => range.start(),
        Value::List(ranges) => ranges.first().and_then(range_start),
        _ => None,
    }
}

/// The number the text of a content starts at: its field `first_line`, else
/// the start of its `range` or of the first of its `ranges`, else 1 for the
/// whole file. A value that is not a positive integer gives 1.
fn first_line_number(row: &Record) -> u64 {
    let first = match row.get(FIRST_LINE_COLUMN) {
        Some(Value::Int(first)) => Some(*first),
        _ => [RANGE_COLUMN, RANGES_COLUMN]
            .iter()
            .find_map(|name| row.get(name).and_then(range_start)),
    };
    first
        .filter(|first| *first >= 1)
        .map_or(1, i64::unsigned_abs)
}

/// The numbers of the `count` lines of the text of a content. The lines of
/// the field `ranges` of several ranges keep the numbers of their ranges, in
/// the order of the ranges; when the ranges do not hold `count` lines, and for
/// every other content, the numbers run on from [`first_line_number`].
fn line_numbers(row: &Record, count: usize) -> Vec<u64> {
    if !matches!(row.get(FIRST_LINE_COLUMN), Some(Value::Int(_)))
        && let Some(Value::List(ranges)) = row.get(RANGES_COLUMN)
    {
        let numbers: Vec<u64> = ranges
            .iter()
            .filter_map(|value| match value {
                Value::Range(range) => Some((range.start()?, range.end()?)),
                _ => None,
            })
            .filter(|(start, end)| *start >= 1 && start <= end)
            .flat_map(|(start, end)| start.unsigned_abs()..=end.unsigned_abs())
            .take(count + 1)
            .collect();
        if numbers.len() == count {
            return numbers;
        }
    }
    let first = first_line_number(row);
    (first..).take(count).collect()
}

/// Whether every line of the text starts with its number and the separator
/// of the gutter, as with `line_numbers: true`, the first line having the
/// number `first`. Such a text gets no second gutter.
fn carries_numbers(text: &str, first: u64) -> bool {
    let mut lines = text.lines().peekable();
    let Some(head) = lines.peek() else {
        return false;
    };
    let number = |line: &str| {
        let (digits, _) = line.trim_start().split_once(GUTTER_SEPARATOR)?;
        digits.parse::<u64>().ok()
    };
    number(head) == Some(first) && lines.all(|line| number(line).is_some())
}

/// Whether the text of a content is shown with a gutter of line numbers: not
/// for the outline, the symbols or the header of a file, nor for the cells of
/// a notebook, whose text is not a run of the lines of the file.
fn has_gutter(row: &Record) -> bool {
    if row.get(CELLS_COLUMN).is_some() {
        return false;
    }
    match row.get(VIEW_COLUMN) {
        Some(Value::Text(view) | Value::Enum(view)) => !NON_LINE_VIEWS.contains(&view.as_str()),
        _ => true,
    }
}

/// Writes a content as its lines. With `numbers` the lines are written with
/// a gutter of their numbers, right-aligned to the widest; the text of the
/// record is not changed. A content of no characters and a content without a
/// line ending at its end are marked, because the lines alone show neither.
fn content_lines(out: &mut Lines, text: &str, numbers: Option<&[u64]>) {
    if text.is_empty() {
        out.plain(EMPTY_CONTENT);
        return;
    }
    let width = numbers
        .and_then(|numbers| numbers.iter().max())
        .map_or(0, |last| last.to_string().len());
    for (index, line) in text.lines().enumerate() {
        let line = visible_controls(line);
        match numbers.and_then(|numbers| numbers.get(index)) {
            Some(number) if line.is_empty() => out.plain(format!("{number:>width$}")),
            Some(number) => out.plain(format!("{number:>width$}{GUTTER_SEPARATOR}{line}")),
            None => out.plain(line),
        }
    }
    if !text.ends_with(['\n', '\r']) {
        out.plain(NO_LINE_ENDING);
    }
}

/// Name of the field of a response that holds the body.
const BODY_COLUMN: &str = "body";

/// Writes the body of a response as a block of its lines, below the table of
/// the other fields: a body of several lines in one table cell would be one
/// long line with escape sequences in place of the line breaks.
fn body_lines(out: &mut Lines, body: Option<&str>) {
    for line in body.unwrap_or_default().lines() {
        out.plain(visible_controls(line));
    }
}

/// The body of the only row of a table of the record type `response`, when
/// the table has the column [`BODY_COLUMN`] and the body is a text.
fn single_body<'a>(page: &'a RecordsPage, names: &[&str]) -> Option<&'a str> {
    let [row] = page.rows.as_slice() else {
        return None;
    };
    if page.record_type != RecordKind::Response || !names.contains(&BODY_COLUMN) {
        return None;
    }
    match row.get(BODY_COLUMN) {
        Some(Value::Text(body)) => Some(body.as_str()),
        _ => None,
    }
}

/// Most columns of a table of one row. One record with more fields is
/// written as one line per field: its table would be two long lines, the
/// names and the values, and the first part of a shortened response would
/// hold the names alone.
const RECORD_TABLE_COLUMNS: usize = 8;

/// The fields of the only row as pairs of name and value, when the row has
/// more than [`RECORD_TABLE_COLUMNS`] fields to show.
fn single_record(rows: &[Record], names: &[&str]) -> Option<Vec<Vec<String>>> {
    let [row] = rows else {
        return None;
    };
    if names.len() <= RECORD_TABLE_COLUMNS {
        return None;
    }
    Some(
        names
            .iter()
            .map(|name| {
                vec![
                    (*name).to_owned(),
                    row.get(name).map(value_text).unwrap_or_default(),
                ]
            })
            .collect(),
    )
}

/// Fields of a record `job` that the verdict writes below the table of the
/// other fields.
const JOB_RESULT_FIELDS: [&str; 4] = [DIAGNOSTICS_FIELD, DIGEST_FIELD, "stdout", "stderr"];

/// The only row of a page of records `job` when it carries a verdict, as
/// `jobs "j1" view: result` returns a finished job.
fn job_with_verdict(page: &RecordsPage) -> Option<&Record> {
    let [row] = page.rows.as_slice() else {
        return None;
    };
    (page.record_type == RecordKind::Job && has_verdict(row)).then_some(row)
}

fn records(out: &mut Lines, report: &Report, options: &RenderOptions) {
    let Some(page) = &report.records else {
        return;
    };
    let Some(job) = job_with_verdict(page) else {
        records_page(out, report, page, options);
        return;
    };
    let mut row = job.clone();
    for name in JOB_RESULT_FIELDS {
        row.remove(name);
    }
    let table = RecordsPage {
        rows: vec![row],
        ..page.clone()
    };
    records_page(out, report, &table, options);
    run_result(out, job, options.verbosity != Verbosity::Detailed);
}

fn records_page(out: &mut Lines, report: &Report, page: &RecordsPage, options: &RenderOptions) {
    if let Some(header) = &page.header {
        out.plain(single_line(&record_text(header)));
    }
    if page.rows.is_empty() {
        return;
    }
    if page.record_type == nurt_contracts::value::RecordKind::Entry && tree::is_tree(&page.rows) {
        for line in tree::draw(&page.rows) {
            out.plain(line);
        }
        return;
    }
    let mut names: Vec<&str> = Vec::new();
    for row in &page.rows {
        for name in row.field_names() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let narrowed = options.fields.is_none()
        && options.verbosity != Verbosity::Detailed
        && required_column(page.record_type)
            .is_none_or(|column| page.rows.iter().all(|row| row.get(column).is_some()));
    if narrowed && let Some(columns) = default_columns(page.record_type) {
        let kept: Vec<&str> = columns
            .iter()
            .copied()
            .filter(|column| names.contains(column))
            .collect();
        if !kept.is_empty() {
            names = kept;
        }
    }
    if narrowed && let Some((row, text)) = single_content(page) {
        content_block(out, report, row, text);
        return;
    }
    let body = single_body(page, &names);
    if body.is_some() {
        names.retain(|name| *name != BODY_COLUMN);
    }
    if let Some(text) = single_text(&page.rows, &names) {
        for line in text.lines() {
            out.plain(visible_controls(line));
        }
        return;
    }
    if let Some(fields) = single_record(&page.rows, &names) {
        out.table("", &fields);
        body_lines(out, body);
        return;
    }
    let (names, omitted) = if options.fields.is_none() {
        crate::columns::fit(&page.rows, names, options.budget_chars)
    } else {
        (names, Vec::new())
    };
    if !omitted.is_empty() {
        out.plain(format!(
            "columns left out for the budget: {}; name them with select or fields",
            omitted.join(", ")
        ));
    }
    rows_table(out, page, names);
    body_lines(out, body);
}

/// Writes the rows of a page as a table of the columns `names`, with the path
/// that the rows share written once above it.
fn rows_table(out: &mut Lines, page: &RecordsPage, mut names: Vec<&str>) {
    let mut relative: Vec<String> = Vec::new();
    match shared_path(&page.rows, &names) {
        Some(SharedPath::Same(path)) => {
            out.plain(single_line(&format!("{SHARED_COLUMN}  {path}")));
            names.retain(|name| *name != SHARED_COLUMN);
        }
        Some(SharedPath::Under { directory, rest }) => {
            out.plain(single_line(&format!("{UNDER_LABEL}  {directory}")));
            relative = rest;
        }
        None => {}
    }
    if !names.is_empty() {
        let mut table = vec![
            names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>(),
        ];
        for (index, row) in page.rows.iter().enumerate() {
            table.push(
                names
                    .iter()
                    .map(|name| match relative.get(index) {
                        Some(path) if *name == SHARED_COLUMN => path.clone(),
                        _ => row.get(name).map(value_text).unwrap_or_default(),
                    })
                    .collect(),
            );
        }
        out.table("", &table);
    }
}

/// Writes the only content of a report: its path above the lines when the
/// report is not that of `read`, then its lines, with a gutter of their
/// numbers unless the text is not a run of the lines of the file.
fn content_block(out: &mut Lines, report: &Report, row: &Record, text: &str) {
    if report.kind != READ_KIND
        && let Some(path) = row.get(SHARED_COLUMN)
    {
        out.plain(single_line(&format!(
            "{SHARED_COLUMN}  {}",
            value_text(path)
        )));
    }
    let numbers = line_numbers(row, text.lines().count());
    let gutter = has_gutter(row) && !carries_numbers(text, numbers.first().copied().unwrap_or(1));
    content_lines(out, text, gutter.then_some(numbers.as_slice()));
}

fn changes(out: &mut Lines, shaped: &Shaped, verbosity: Verbosity) {
    let report = &shaped.report;
    if report.exec.is_some() {
        return;
    }
    if !report.changes.is_empty() {
        let rows: Vec<Vec<String>> = report
            .changes
            .iter()
            .map(|change| {
                let cells = change_cells(change);
                vec![
                    change.path.to_string(),
                    cells.detail,
                    cells.sizes,
                    cells.hashes,
                ]
            })
            .collect();
        out.table(INDENT, &rows);
    }
    if shaped.omitted.changes > 0 && verbosity != Verbosity::Quiet {
        let omitted = shaped.omitted.changes as u64;
        let noun = if omitted == 1 { "change" } else { "changes" };
        out.plain(format!(
            "{INDENT}{ELLIPSIS} {} more {noun}",
            format_count(omitted)
        ));
    }
}

fn diff(out: &mut Lines, shaped: &Shaped) {
    let report = &shaped.report;
    if report.diff.is_empty() {
        return;
    }
    let shown = report.diff.len() as u64;
    let total = shown + shaped.omitted.hunks as u64;
    if total > shown {
        out.plain(format!(
            "diff ({shown} of {})",
            plural(total, "hunk", "hunks")
        ));
    } else {
        out.plain(format!("diff ({})", plural(shown, "hunk", "hunks")));
    }
    for hunk in &report.diff {
        out.plain(format!("{INDENT}{}", single_line(&hunk_location(hunk))));
        for line in &hunk.lines {
            let mut characters = line.chars();
            let marker = characters.next().unwrap_or(' ');
            out.plain(format!(
                "{INDENT}{INDENT}{marker} {}",
                visible_controls(characters.as_str())
            ));
        }
    }
}

fn bulk(out: &mut Lines, report: &Report) {
    let (Some(bulk), Some(targets)) = (&report.bulk, &report.targets) else {
        return;
    };
    if let Some((count, text)) = bulk_directories(bulk, targets.files.unwrap_or(targets.count)) {
        out.plain(format!(
            "by directory (top {count}):  {}",
            single_line(&text)
        ));
    }
    if let Some((count, text)) = bulk_extensions(bulk, targets.files.unwrap_or(targets.count)) {
        out.plain(format!("by extension (top {count}):  {text}"));
    }
    if let Some((head, tail, text)) = bulk_sample(bulk, targets.files.unwrap_or(targets.count)) {
        out.plain(format!(
            "sample (first {head} / last {tail}): {}",
            single_line(&text)
        ));
    }
}

fn notable(out: &mut Lines, report: &Report) {
    if report.notable.is_empty() {
        return;
    }
    out.plain("notable");
    for entry in &report.notable {
        let (mark, style) = match entry.severity {
            Severity::Alert => ("!!", Some(Style::Red)),
            Severity::Warning => ("!", Some(Style::Yellow)),
            Severity::Notice => ("!", None),
            Severity::Info => ("-", Some(Style::Dim)),
        };
        let text = format!(
            "{INDENT}{mark} {}",
            single_line(&notable_parts(entry).join("  "))
        );
        match style {
            Some(style) => out.styled(text, style),
            None => out.plain(text),
        }
    }
}

fn irreversible(out: &mut Lines, report: &Report) {
    if report.irreversible.is_empty() {
        return;
    }
    out.plain("irreversible");
    for entry in &report.irreversible {
        out.plain(format!(
            "{INDENT}{}",
            single_line(&irreversible_parts(entry).join("  "))
        ));
    }
}

fn error_lines(out: &mut Lines, error: &Error, indent: &str, label: &str) {
    out.styled(
        single_line(&format!("{indent}{label} {}", error_head(error).join("  "))),
        Style::Red,
    );
    for (name, text) in error_facts(error) {
        out.plain(single_line(&format!("{indent}{INDENT}{name} {text}")));
    }
    if let Some(cause) = &error.cause {
        error_lines(out, cause, &format!("{indent}{INDENT}"), "cause");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
