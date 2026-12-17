// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::text
// Responsibility:   Renderer of the text format.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Renderer of the text format.

use nurt_contracts::envelope::Verbosity;
use nurt_contracts::error::Error;
use nurt_contracts::record::Change;
use nurt_contracts::report::{
    Correction, Notable, NotableEntry, RecordsPage, Report, ReportStatus, Severity, Verdict,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::facts::{
    SEPARATOR, brief_correction_line, bulk_directories, bulk_extensions, bulk_sample, change_cells,
    change_marker, correction_line, error_facts_for, error_head, field_str, field_texts, field_u64,
    hunk_location, irreversible_lines, irreversible_parts, is_cosmetic, json_array, lies_under,
    notable_parts, record_text, relative_to, targets_parts, timing_parts, unified_lines,
    value_text,
};
use crate::fold::{FoldedDirectory, marker_totals};
use crate::headline;
use crate::lines::{Lines, Style, single_line, visible_controls};
use crate::options::RenderOptions;
use crate::shape::Shaped;
use crate::tree;
use crate::units::{format_count, format_size, plural};
use crate::verdict::{self, DIAGNOSTICS_FIELD, DIGEST_FIELD, Diagnostics, MAX_ENTRIES, TAIL_LINES};

const ELLIPSIS: &str = "\u{2026}";
const INDENT: &str = "  ";

/// Kind of the report of `recipe`, whose files are named by absolute paths.
const RECIPE_KIND: &str = "recipe";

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
/// `defaulted mode=create`. Only the detailed text writes the line: the
/// defaults are the documented values of the parameters, and the report keeps
/// them in `defaulted` for every format.
fn defaults(out: &mut Lines, report: &Report, verbosity: Verbosity) {
    if verbosity != Verbosity::Detailed || report.defaulted.is_empty() {
        return;
    }
    let parts: Vec<String> = report
        .defaulted
        .iter()
        .map(|given| format!("{}={}", given.param, given.value))
        .collect();
    if parts.is_empty() {
        return;
    }
    out.plain(single_line(&format!("defaulted {}", parts.join(", "))));
}

/// Writes the lines of the trace of the execution, one per line, as the
/// executor wrote them.
fn trace(out: &mut Lines, report: &Report) {
    for line in &report.trace {
        out.plain(line.clone());
    }
}

/// Renders a shaped report as text.
///
/// The first line is the verdict (see [`headline`]); what decides the next
/// step follows it (the cause of a failure, the records, the changes), and the
/// counters and the other facts about the call come last.
pub(crate) fn render(shaped: &Shaped, options: &RenderOptions) -> String {
    let base = options.base.as_deref();
    let detailed = options.verbosity == Verbosity::Detailed;
    // The paths of an error are written relative to `base` as the records and
    // changes are; the detailed text keeps them whole.
    let relative = match base {
        Some(base) if !detailed && shaped.report.error.is_some() => {
            Some(crate::facts::with_relative_error(&shaped.report, base))
        }
        _ => None,
    };
    let report = relative.as_ref().unwrap_or(&shaped.report);
    let mut out = Lines::new();
    if crate::check::render(&mut out, report) {
        return out.finish(options.width, options.color);
    }
    let verdict = headline::verdict_of(report);
    let first = headline::line(report, options.verbosity == Verbosity::Quiet);
    out.styled(first.clone(), verdict_style(verdict));
    cause(&mut out, report, verdict, options);
    job_block(&mut out, report);
    records(&mut out, report, options);
    changes(&mut out, shaped, options.verbosity, base);
    diff(&mut out, shaped, base);
    bulk(&mut out, report);
    if options.verbosity != Verbosity::Quiet {
        exec_output(&mut out, report, &shaped.folded, base);
        exec_place(&mut out, report, options.verbosity);
    }
    corrections(&mut out, report, options.verbosity);
    defaults(&mut out, report, options.verbosity);
    trace(&mut out, report);
    targets(&mut out, report, options.verbosity);
    for (label, record, detailed_only) in [
        ("test", &report.test, true),
        ("analysis", &report.analysis, true),
        ("git", &report.git, true),
    ] {
        if let Some(record) = record.as_ref().filter(|_| detailed || !detailed_only) {
            out.plain(format!("{label}  {}", single_line(&record_text(record))));
        }
    }
    let changed = !report.changes.is_empty() || !shaped.folded.is_empty();
    notable(&mut out, report, base, options.verbosity, &first, changed);
    loop_notes(&mut out, report);
    irreversible(&mut out, report, base, detailed);
    if let Some(path) = &report.result_file {
        out.plain(single_line(&format!("result file {path}")));
    }
    let timing = report.timing.map(timing_parts).unwrap_or_default();
    if !timing.is_empty() {
        out.plain(format!("timing {}", timing.join(SEPARATOR)));
    }
    out.finish(options.width, options.color)
}

/// Color of the first line.
fn verdict_style(verdict: Verdict) -> Style {
    match verdict {
        Verdict::Ok => Style::Green,
        Verdict::Error => Style::Red,
        Verdict::Decision => Style::Yellow,
    }
}

/// Writes the cause of a failure right below the first line: the error, or at
/// the verbosity `quiet` the first errors or the last lines of a run that did
/// not succeed. The first line of an `ERROR` states the code, the place, the
/// message and the way out of the error, so the lines below it are the other
/// facts of the error and its causes; the error of a `DECISION` keeps its own
/// line, because the first line of a decision does not carry the message.
fn cause(out: &mut Lines, report: &Report, verdict: Verdict, options: &RenderOptions) {
    if let Some(error) = &report.error {
        let detailed = options.verbosity == Verbosity::Detailed;
        if verdict == Verdict::Error {
            let (_, used) = headline::error_summary(error);
            error_lines(out, error, "", false, &used, detailed);
        } else if detailed || !headline::decision_is_complete(error) {
            error_lines(out, error, "", true, &[], detailed);
        } else if !error.sample.is_empty() {
            let base = options.base.as_deref();
            let shown: Vec<String> = error
                .sample
                .iter()
                .map(|path| relative_to(path, base).to_owned())
                .collect();
            out.plain(single_line(&format!(
                "{INDENT}sample ({}) {}",
                shown.len(),
                shown.join(SEPARATOR)
            )));
        }
        return;
    }
    if options.verbosity != Verbosity::Quiet {
        return;
    }
    let Some(run) = headline::run_record(report).filter(|run| !headline::succeeded(run)) else {
        return;
    };
    match Diagnostics::of(run) {
        Some(found) => {
            for line in verdict::lines(&found, INDENT, QUIET_ENTRIES)
                .into_iter()
                .skip(1)
            {
                out.plain(line);
            }
        }
        None => {
            for line in output_tail(run, TAIL_LINES) {
                out.plain(format!("{INDENT}{line}"));
            }
        }
    }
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

/// Writes the targets line, which the first line carries in short, at the
/// verbosity `detailed`.
fn targets(out: &mut Lines, report: &Report, verbosity: Verbosity) {
    if let Some(targets) = &report.targets
        && verbosity == Verbosity::Detailed
        && !(report.status == ReportStatus::Failed && report.op.is_none())
    {
        out.plain(targets_parts(targets, report.summary.as_ref()).join(SEPARATOR));
    }
}

/// Writes what a run produced: the verdict of a known tool and the output,
/// then the files that it changed.
fn exec_output(out: &mut Lines, report: &Report, folded: &[FoldedDirectory], base: Option<&str>) {
    let Some(exec) = &report.exec else {
        return;
    };
    if report.projected {
        projected_run(out, exec);
    }
    run_result(out, exec);
    run_changes(out, report, folded, exec, base);
}

/// Writes the fields of a run that a `select` kept, other than its output,
/// as name and value pairs: the blocks of the output show none of them.
fn projected_run(out: &mut Lines, exec: &Record) {
    let parts: Vec<String> = exec
        .field_names()
        .filter(|name| !matches!(*name, "stdout" | "stderr"))
        .filter_map(|name| {
            exec.get(name)
                .map(|value| format!("{name} {}", value_text(value)))
        })
        .collect();
    if !parts.is_empty() {
        out.plain(single_line(&parts.join("  ")));
    }
}

/// Writes where a run happened and how much it wrote. The place (`cwd`,
/// `command`, `decoded`, `pid`) and the sizes of the streams are facts of the
/// verbosity `detailed`; at `normal` the sizes are written only when the text
/// leaves lines of the output out and no digest says how many there are.
fn exec_place(out: &mut Lines, report: &Report, verbosity: Verbosity) {
    let Some(exec) = &report.exec else {
        return;
    };
    if verbosity != Verbosity::Detailed {
        if output_cut(exec) && digest_shown(exec).is_none() {
            out.plain(sizes_line(exec));
        }
        return;
    }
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
    if let Some(pid) = field_u64(exec, "pid") {
        place.push(format!("pid {pid}"));
    }
    out.plain(place.join("   "));
    out.plain(sizes_line(exec));
}

/// The line with the lines and the bytes of the two streams of a run.
fn sizes_line(exec: &Record) -> String {
    [
        stream_summary(exec, "stdout", true),
        stream_summary(exec, "stderr", false),
    ]
    .join(SEPARATOR)
}

/// Writes what a run (a record `exec`, or a record `job` of a finished job)
/// has to tell below its first lines: the verdict of a known tool, that is
/// the counters and the first errors, and the output of each stream. The
/// output is written whole whenever the record holds it: the text is cut only
/// by the budget of the response (`output.budget_chars`), which `next`
/// continues. The line `digest` follows the output only when the run left
/// lines of it out of the record.
fn run_result(out: &mut Lines, record: &Record) {
    if let Some(found) = Diagnostics::of(record) {
        for line in verdict::lines(&found, INDENT, MAX_ENTRIES) {
            out.plain(single_line(&line));
        }
    }
    let both = ["stdout", "stderr"]
        .iter()
        .all(|stream| field_str(record, stream).is_some_and(|text| !text.is_empty()));
    for stream in ["stdout", "stderr"] {
        output_block(out, record, stream, both);
    }
    if let Some(digest) = digest_shown(record) {
        out.plain(single_line(&format!("digest {digest}")));
    }
}

/// The digest of a run that succeeded, when the text leaves lines of its
/// output out: it then says how much the run wrote. When the text shows all
/// the output the digest says nothing that the first line and the output do
/// not say.
fn digest_shown(record: &Record) -> Option<&str> {
    verdict::digest_of(record).filter(|_| headline::succeeded(record) && output_cut(record))
}

/// A count that the field `shown` of a run gives for a stream: `head`, `tail`
/// or `omitted_lines`.
fn shown_count(record: &Record, stream: &str, name: &str) -> Option<u64> {
    /// Returns the member of the map or record value by name.
    fn member<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
        match value {
            Value::Map(fields) => fields.get(name),
            Value::Record(record) => record.get(name),
            _ => None,
        }
    }
    record
        .get("shown")
        .and_then(|shown| member(shown, stream))
        .and_then(|shown| member(shown, name))
        .and_then(Value::as_int)
        .map(|count| u64::try_from(count).unwrap_or(0))
}

/// Which lines of a stream the text holds, for the caption of a shortened
/// output: the first ones (`head:`), the last ones, or both ends.
fn shown_lines(record: &Record, stream: &str, held: u64) -> String {
    let head = shown_count(record, stream, "head").unwrap_or(0);
    let tail = shown_count(record, stream, "tail").unwrap_or(0);
    match (head, tail) {
        (0, _) => format!("last {}", format_count(held)),
        (_, 0) => format!("first {}", format_count(held)),
        _ => format!(
            "first {} and last {}",
            format_count(head),
            format_count(tail)
        ),
    }
}

/// Lines of a stream that the run left out of its record: what `shown` says
/// about the stream, else the lines that the stream counts and the record does
/// not hold.
fn left_out(record: &Record, stream: &str) -> u64 {
    if let Some(omitted) = shown_count(record, stream, "omitted_lines") {
        return omitted;
    }
    let held = field_str(record, stream).map_or(0, |text| text.lines().count() as u64);
    field_u64(record, &format!("{stream}_lines"))
        .unwrap_or(0)
        .saturating_sub(held)
}

/// Whether the text leaves lines of a stream out: the run left some out of its
/// record.
fn stream_cut(record: &Record, stream: &str) -> bool {
    field_str(record, stream).is_some_and(|text| !text.is_empty()) && left_out(record, stream) > 0
}

/// Whether the text leaves lines of the output of a run out.
fn output_cut(record: &Record) -> bool {
    ["stdout", "stderr"]
        .iter()
        .any(|stream| stream_cut(record, stream))
}

/// The file that holds the whole output of a stream of a run: the file of the
/// stream, else the file of the output of the run.
fn full_file<'a>(exec: &'a Record, stream: &str) -> Option<&'a str> {
    field_str(exec, &format!("{stream}_file")).or_else(|| field_str(exec, "output_file"))
}

/// Returns the summary of the output stream of the command.
fn stream_summary(exec: &Record, stream: &str, with_size: bool) -> String {
    let lines = field_u64(exec, &format!("{stream}_lines")).unwrap_or(0);
    let mut text = format!("{stream} {}", plural(lines, "line", "lines"));
    if with_size && let Some(bytes) = field_u64(exec, &format!("{stream}_bytes")) {
        text.push(' ');
        text.push_str(&format_size(bytes));
    }
    text
}

/// Writes the output of one stream: its lines, below a caption when the text
/// leaves lines out (the caption then says how many are shown and where the
/// rest is) or when the other stream has output too.
fn output_block(out: &mut Lines, exec: &Record, stream: &str, both: bool) {
    let Some(text) = field_str(exec, stream).filter(|text| !text.is_empty()) else {
        return;
    };
    let shown: Vec<&str> = text.lines().collect();
    let cut = stream_cut(exec, stream);
    if cut || both {
        let mut caption = if cut {
            let total = field_u64(exec, &format!("{stream}_lines")).unwrap_or(0);
            format!(
                "{stream} {} of {total} lines",
                shown_lines(exec, stream, shown.len() as u64)
            )
        } else {
            stream.to_owned()
        };
        let stdout_empty = field_str(exec, "stdout").is_none_or(str::is_empty);
        if cut && (stream == "stdout" || stdout_empty) {
            let mut sources = Vec::new();
            if let Some(file) = full_file(exec, stream) {
                sources.push(format!("full: {file}"));
            }
            let finished = exec.get("exit_code").is_some() || exec.get("signal").is_some();
            if let Some(cursor) = field_str(exec, "output_cursor").filter(|_| !finished) {
                sources.push(format!("next page: cursor {cursor}"));
            }
            if !sources.is_empty() {
                caption.push_str(&format!(" ({})", sources.join("; ")));
            }
        }
        out.plain(format!("{INDENT}{caption}"));
        for line in shown {
            out.plain(format!("{INDENT}{INDENT}{line}"));
        }
    } else {
        for line in shown {
            out.plain(format!("{INDENT}{line}"));
        }
    }
}

/// Appends the rows of the changes of a run to the lines.
fn run_changes(
    out: &mut Lines,
    report: &Report,
    folded: &[FoldedDirectory],
    exec: &Record,
    base: Option<&str>,
) {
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
    let mut rows: Vec<Vec<String>> = report
        .changes
        .iter()
        .map(|change| marker_row(change, base))
        .collect();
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

/// Returns the cells of the row of the change marker.
fn marker_row(change: &Change, base: Option<&str>) -> Vec<String> {
    let cells = change_cells(change);
    vec![
        format!(
            "{} {}",
            change_marker(change.action),
            crate::facts::changed_path(change.path.as_str(), base)
        ),
        cells.sizes,
        cells.hashes,
    ]
}

/// Whether a record carries a verdict (`diagnostics` or `digest`) or the
/// output of the program: what the text writes with [`run_result`].
fn has_verdict(record: &Record) -> bool {
    let output = ["stdout", "stderr"]
        .iter()
        .any(|stream| field_str(record, stream).is_some_and(|text| !text.is_empty()));
    output || Diagnostics::of(record).is_some() || verdict::digest_of(record).is_some()
}

/// Appends the block of the job to the lines.
fn job_block(out: &mut Lines, report: &Report) {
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
    // A call that continues in the background runs a program of the
    // language, kept in `label`, and has no command line of a process.
    let command = field_texts(job, "command");
    match field_str(job, "label").filter(|_| command.is_empty()) {
        Some(program) => parts.push(format!("program {program}")),
        None => parts.push(format!("command {}", json_array(&command))),
    }
    for (label, name) in [("cwd", "cwd"), ("started", "started")] {
        if let Some(value) = job.get(name) {
            parts.push(format!("{label} {}", value_text(value)));
        }
    }
    out.plain(single_line(&parts.join("  ")));
    if let Some(line) = field_str(job, "progress_line") {
        out.plain(single_line(line));
    }
    if has_verdict(job) {
        run_result(out, job);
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
            "id",
            "time",
            "kind",
            "state",
            "expires",
            "expired_by",
            "files",
            "bytes",
            "summary",
            "items",
        ]),
        RecordKind::Match => Some(&["path", "no", "column", "line", "count"]),
        RecordKind::Response => {
            Some(&["url", "status", "bytes", "content_type", "elapsed", "body"])
        }
        RecordKind::Content => Some(&["path", "text", "lines", "size"]),
        RecordKind::Line => Some(&["path", "no", "text"]),
        RecordKind::Item => Some(&["path", "key", "value", "value_type", "line"]),
        RecordKind::GitConflict => Some(&["path", "kind", "markers", "hunks"]),
        // The records of `code.*` name the entity tag of the file in every
        // row, a long text that says nothing of the symbol; it stays in the
        // JSON form, with `fields` and with the verbosity `detailed`.
        RecordKind::Symbol => Some(&[
            "name",
            "kind",
            "path",
            "line",
            "end_line",
            "container",
            "signature",
            "text",
        ]),
        RecordKind::Reference => Some(&[
            "name",
            "path",
            "line",
            "column",
            "role",
            "container",
            "text",
        ]),
        RecordKind::Cell => Some(&["path", "index", "cell_type", "source", "outputs_summary"]),
        RecordKind::Finding => Some(&["path", "line", "severity", "rule", "message"]),
        RecordKind::Job => Some(&["id", "state", "exit_code", "elapsed", "label"]),
        RecordKind::Exec => Some(&["command", "exit_code", "elapsed", "stdout"]),
        RecordKind::Process => Some(&["pid", "name", "user", "cpu", "memory"]),
        RecordKind::Disk => Some(&["mount", "total", "free", "type"]),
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
        RecordKind::Match => Some("line"),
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
///
/// The path of an archive entry is the name stored in the archive, not a path
/// of the file system: it is always shown in full, as the archive stores it.
fn shared_path(rows: &[Record], names: &[&str]) -> Option<SharedPath> {
    if rows.len() < 2 || names.len() < 2 || !names.contains(&SHARED_COLUMN) {
        return None;
    }
    if rows.iter().any(|row| row.kind == RecordKind::ArchiveEntry) {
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
    for path in paths.iter().skip(1) {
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

/// The page of rows whose field `cells` is a map in each row (the answer of
/// `parse` and `split`) with the cells as fields of the row, so that the table
/// has a column for each cell and not one column of maps. `None` for a page
/// that is not of such rows.
fn expand_cells(page: &RecordsPage) -> Option<RecordsPage> {
    if page.record_type == RecordKind::Content
        || page.rows.is_empty()
        || !page
            .rows
            .iter()
            .all(|row| matches!(row.get(CELLS_COLUMN), Some(Value::Map(_))))
    {
        return None;
    }
    let mut rows = Vec::with_capacity(page.rows.len());
    for row in &page.rows {
        let mut expanded = row.clone();
        expanded.remove(CELLS_COLUMN);
        if let Some(Value::Map(cells)) = row.get(CELLS_COLUMN) {
            for (name, value) in cells.iter() {
                expanded = expanded.with(name.as_str(), value.clone());
            }
        }
        rows.push(expanded);
    }
    Some(RecordsPage {
        rows,
        ..page.clone()
    })
}

/// Fields of the answer of `info` that follow from its `path` or that describe
/// the file beyond its type, size and time of change; the verbosity
/// `detailed` and `fields` give them. A field that the call asked for (`hash`,
/// `details`) is not in the list and stays.
const INFO_DERIVED: [&str; 24] = [
    "name",
    "stem",
    "extension",
    "parent",
    "created",
    "accessed",
    "mode",
    "owner",
    "group",
    "readonly",
    "hidden",
    "links",
    "volume",
    "file_id",
    "language",
    "mime",
    "binary",
    "encoding",
    "line_ending",
    "bom",
    "etag",
    "acl",
    "xattrs",
    "streams",
];

/// Field of the answer of `info` that is shown only when some path does not
/// exist.
const INFO_EXISTS: &str = "exists";

/// The hunks of a conflict of a file as `1: 2-6 ours "a" theirs "b"` (the
/// number of the hunk, the lines of the file it spans and the start of each
/// side), for a list of maps that has the fields `number`, `start` and `end`.
fn conflict_hunks(value: &Value) -> Option<String> {
    let Value::List(items) = value else {
        return None;
    };
    let mut parts = Vec::with_capacity(items.len());
    for item in items {
        let Value::Map(fields) = item else {
            return None;
        };
        let number = fields.get("number")?;
        let (start, end) = (fields.get("start")?, fields.get("end")?);
        let mut part = format!(
            "{}: {}-{}",
            value_text(number),
            value_text(start),
            value_text(end)
        );
        for side in ["ours", "theirs"] {
            if let Some(Value::Text(text)) = fields.get(side) {
                part.push_str(&format!(" {side} {}", side_preview(text)));
            }
        }
        parts.push(part);
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Longest number of characters of one side of a conflict in a table cell.
const SIDE_PREVIEW_CHARS: usize = 40;

/// One side of a conflict in quotes on one line: the line breaks as `\n`,
/// a longer text cut with `…`; the whole side stays in the JSON form.
fn side_preview(text: &str) -> String {
    let flat = text.trim_end_matches('\n');
    let mut shown: String = flat.chars().take(SIDE_PREVIEW_CHARS).collect();
    if flat.chars().count() > SIDE_PREVIEW_CHARS {
        shown.push('…');
    }
    format!("{shown:?}")
}

/// The text without the base directory in front of the paths that lie under
/// it, as the text of a rename names the old and the new path.
fn strip_base(text: &str, base: Option<&str>) -> String {
    match base {
        Some(base) if !base.is_empty() => {
            text.replace(&format!("{}/", base.trim_end_matches('/')), "")
        }
        _ => text.to_owned(),
    }
}

/// Columns whose value is a directory kept as a setting, such as the `base`
/// of a session: they are written in full, because `.` for the directory that
/// is the base of the call would not say which directory the setting holds.
const SETTING_COLUMNS: [&str; 2] = ["base", "venv"];

/// The text of the cell `column` of a table: a path under the base directory of
/// the call is written relative to it, as the paths of the changes are, except
/// in the columns of [`SETTING_COLUMNS`].
fn cell_text(column: &str, value: &Value, base: Option<&str>) -> String {
    if let Some(hunks) = conflict_hunks(value) {
        return hunks;
    }
    if SETTING_COLUMNS.contains(&column) {
        return value_text(value);
    }
    match value {
        Value::Path(path) | Value::Text(path) if lies_under(path, base) => {
            relative_to(path, base).to_owned()
        }
        Value::List(_) | Value::Map(_) => strip_base(&value_text(value), base),
        _ => value_text(value),
    }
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

/// Field that marks a record whose texts `max_chars` shortened.
const TRUNCATED_COLUMN: &str = "truncated";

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
/// line ending at its end are marked, because the lines alone show neither;
/// a text cut by `max_chars` (`cut`) ends where it was cut, which says nothing
/// about the end of the file, so it gets no such mark.
fn content_lines(out: &mut Lines, text: &str, numbers: Option<&[u64]>, cut: bool) {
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
    if !cut && !text.ends_with(['\n', '\r']) {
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
fn single_record(rows: &[Record], names: &[&str], base: Option<&str>) -> Option<Vec<Vec<String>>> {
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
                    row.get(name)
                        .map(|value| cell_text(name, value, base))
                        .unwrap_or_default(),
                ]
            })
            .collect(),
    )
}

/// Fields of a record `job` that the verdict writes below the table of the
/// other fields.
const JOB_RESULT_FIELDS: [&str; 4] = [DIAGNOSTICS_FIELD, DIGEST_FIELD, "stdout", "stderr"];

/// The only row of a page of records `job` when it carries a verdict or the
/// output of the program, as `jobs "j1" view: result` returns a finished job.
/// The text writes the output below the first line instead of in a cell of
/// the table.
fn job_with_verdict(page: &RecordsPage) -> Option<&Record> {
    let [row] = page.rows.as_slice() else {
        return None;
    };
    (page.record_type == RecordKind::Job && has_verdict(row)).then_some(row)
}

/// Appends the block of records to the lines.
fn records(out: &mut Lines, report: &Report, options: &RenderOptions) {
    let Some(page) = &report.records else {
        return;
    };
    if crate::session::told_by_the_line(report) || session_changes(out, page, options) {
        return;
    }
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
    let finished = headline::run_record(report).is_some();
    if options.verbosity == Verbosity::Detailed || options.fields.is_some() || !finished {
        records_page(out, report, &table, options);
    }
    run_result(out, job);
}

/// Writes the tests of a run that did not pass, each with its place and its
/// message. The tests that passed or were skipped are in the counters of the
/// first line; `verbosity: detailed` lists every test.
fn failed_tests(out: &mut Lines, failed: &[&Record], base: Option<&str>) {
    for row in failed {
        let name = field_str(row, "id")
            .or_else(|| field_str(row, "name"))
            .unwrap_or_default();
        let message = field_str(row, "message").unwrap_or_default();
        let mut place = field_str(row, "path").map(|path| {
            let mut place = relative_to(path, base).to_owned();
            for part in [field_u64(row, "line"), field_u64(row, "column")]
                .into_iter()
                .map_while(|part| part)
            {
                place.push_str(&format!(":{part}"));
            }
            place
        });
        let name = if name == RUN_TEST { "" } else { name };
        let (head, rest) = match failure_cause(message) {
            Some(Cause::Compiler {
                place: at,
                code,
                text,
            }) => {
                place = place.or(at);
                (format!("{code} {text}"), Vec::new())
            }
            Some(Cause::Panic {
                place: at,
                text,
                rest,
            }) => {
                place = place.or(Some(at));
                (format!("{name}: {text}"), rest)
            }
            None => {
                let mut lines = message.lines();
                let first = lines.next().unwrap_or_default();
                (
                    format!("{name}: {first}"),
                    lines.map(str::to_owned).collect(),
                )
            }
        };
        let head = match place {
            Some(place) => format!("{place} {}", head.trim_start_matches(": ")),
            None => head.trim_start_matches(": ").to_owned(),
        };
        out.styled(single_line(head.trim_end_matches(": ")), Style::Red);
        for line in rest {
            out.plain(format!("{INDENT}{}", visible_controls(&line)));
        }
    }
}

/// Name of the result that stands for a run that produced no test results, as
/// a build that failed.
const RUN_TEST: &str = "(run)";

/// Why a test did not pass, read from the message of its result.
enum Cause {
    /// A compiler error: where, its code and its text.
    Compiler {
        place: Option<String>,
        code: String,
        text: String,
    },
    /// A panic: where, the first line of its message and the other lines.
    Panic {
        place: String,
        text: String,
        rest: Vec<String>,
    },
}

/// Reads the cause of a failure from the message of a test result: the
/// location and the message of a Rust panic, or the code, the text and the
/// location of the first compiler error. `None` for a message of another
/// shape.
fn failure_cause(message: &str) -> Option<Cause> {
    let lines: Vec<&str> = message.lines().collect();
    if let Some(at) = lines.iter().position(|line| line.starts_with("error[")) {
        let (code, text) = lines
            .get(at)?
            .strip_prefix("error[")?
            .split_once("]: ")
            .map(|(code, text)| (code.to_owned(), text.to_owned()))?;
        let place = lines
            .get(at + 1)
            .and_then(|line| line.trim_start().strip_prefix("--> "))
            .map(str::to_owned);
        return Some(Cause::Compiler { place, code, text });
    }
    let at = lines
        .iter()
        .position(|line| line.contains(" panicked at "))?;
    let place = lines
        .get(at)?
        .split_once(" panicked at ")?
        .1
        .trim_end_matches(':')
        .to_owned();
    let mut body = lines
        .get(at + 1..)
        .unwrap_or_default()
        .iter()
        .take_while(|line| !line.starts_with("note:") && !line.starts_with("stack backtrace"))
        .map(|line| (*line).to_owned());
    let text = body.next()?;
    Some(Cause::Panic {
        place,
        text,
        rest: body.collect(),
    })
}

/// The text of the header of a page. The header of a wait (`map(until output,
/// waited 3s, ...)`) is written as its facts joined by ` ·`.
fn header_text(header: &Record) -> String {
    let text = record_text(header);
    match text
        .strip_prefix("map(")
        .and_then(|inner| inner.strip_suffix(')'))
        .filter(|_| header.kind == RecordKind::Map)
    {
        Some(inner) => inner.replace(", ", SEPARATOR),
        None => text,
    }
}

/// The record type of the rows of a page: the type of the rows when they all
/// have the same one (a page can be headed by a record of another type), else
/// the type of the page.
fn row_kind(page: &RecordsPage) -> RecordKind {
    match page.rows.first() {
        Some(first) if page.rows.iter().all(|row| row.kind == first.kind) => first.kind,
        _ => page.record_type,
    }
}

/// The columns of a table of the page and whether they are the short list of
/// its record type: the fields of the rows in the order they appear, narrowed
/// to the default columns of the record type (and, for `info`, without the
/// fields that follow from the path) unless the call names `fields` or the
/// verbosity is `detailed`.
pub(crate) fn shown_columns<'a>(
    report: &Report,
    page: &'a RecordsPage,
    options: &RenderOptions,
) -> (Vec<&'a str>, bool) {
    let mut names: Vec<&str> = Vec::new();
    for row in &page.rows {
        for name in row.field_names() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let kind = row_kind(page);
    let narrowed = options.fields.is_none()
        && !report.projected
        && options.verbosity != Verbosity::Detailed
        && required_column(kind)
            .is_none_or(|column| page.rows.iter().all(|row| row.get(column).is_some()));
    if narrowed && let Some(columns) = default_columns(kind) {
        let kept: Vec<&str> = columns
            .iter()
            .copied()
            .filter(|column| names.contains(column))
            .collect();
        if !kept.is_empty() {
            names = kept;
        }
    }
    if narrowed && report.kind == "info" {
        let all_exist = page
            .rows
            .iter()
            .all(|row| matches!(row.get(INFO_EXISTS), Some(Value::Bool(true))));
        names.retain(|name| !INFO_DERIVED.contains(name) && !(all_exist && *name == INFO_EXISTS));
    }
    (names, narrowed)
}

/// Writes a page of records: the failed rows of a test run, a part for each kind of record, the header of the page and then the rows in the form that fits them.
fn records_page(out: &mut Lines, report: &Report, page: &RecordsPage, options: &RenderOptions) {
    if options.verbosity != Verbosity::Detailed
        && let Some(failed) = headline::failed_rows(page)
    {
        failed_tests(out, &failed, options.base.as_deref());
        return;
    }
    if let Some(parts) = crate::page_kinds::by_kind(page) {
        for part in &parts {
            records_page(out, report, part, options);
        }
        return;
    }
    let expanded = expand_cells(page).filter(|_| options.verbosity != Verbosity::Detailed);
    let page = expanded.as_ref().unwrap_or(page);
    if let Some(header) = page.header.as_ref().filter(|header| {
        options.verbosity == Verbosity::Detailed || !headline::stated_by_first_line(header)
    }) {
        out.plain(single_line(&header_text(header)));
    }
    if page.rows.is_empty() || records_whole_form(out, report, page, options) {
        return;
    }
    records_columns(out, report, page, options);
}

/// Writes the rows of a page in a form that replaces the table: nothing for a single commit that the first line states, the tree of the entries, or the unified diff of the rows. Returns whether the rows were written or left out in this way.
fn records_whole_form(
    out: &mut Lines,
    report: &Report,
    page: &RecordsPage,
    options: &RenderOptions,
) -> bool {
    if options.verbosity != Verbosity::Detailed && headline::single_commit(report).is_some() {
        return true;
    }
    if page.record_type == nurt_contracts::value::RecordKind::Entry && tree::is_tree(&page.rows) {
        for line in tree::draw(&page.rows) {
            out.plain(line);
        }
        return true;
    }
    if options.fields.is_none()
        && !report.projected
        && options.verbosity != Verbosity::Detailed
        && let Some(lines) = unified_lines(&page.rows, options.base.as_deref())
    {
        for line in lines {
            out.plain(line);
        }
        return true;
    }
    false
}

/// Writes the rows of a page as the columns that fit: a single content, a single text, a single record as a table of its fields, or a table of the columns that the budget keeps.
fn records_columns(out: &mut Lines, report: &Report, page: &RecordsPage, options: &RenderOptions) {
    let (mut names, narrowed) = shown_columns(report, page, options);
    if narrowed && let Some((row, text)) = single_content(page) {
        content_block(out, report, row, text, options.base.as_deref());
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
    if let Some(fields) = single_record(&page.rows, &names, options.base.as_deref()) {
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
    rows_table(out, page, names, options.base.as_deref());
    body_lines(out, body);
}

/// Writes the rows of a page as a table of the columns `names`, with the path
/// that the rows share written once above it.
fn rows_table(out: &mut Lines, page: &RecordsPage, mut names: Vec<&str>, base: Option<&str>) {
    let mut relative: Vec<String> = Vec::new();
    match shared_path(&page.rows, &names) {
        Some(SharedPath::Same(path)) => {
            let shown = relative_to(&path, base);
            out.plain(single_line(&format!("{SHARED_COLUMN}  {shown}")));
            names.retain(|name| *name != SHARED_COLUMN);
        }
        Some(SharedPath::Under { directory, rest }) if lies_under(&directory, base) => {
            let shown = relative_to(&directory, base);
            relative = rest
                .iter()
                .map(|path| match shown {
                    "." => path.clone(),
                    _ => format!("{shown}/{path}"),
                })
                .collect();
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
                        _ if *name == SHARED_COLUMN => row
                            .get(name)
                            .map(value_text)
                            .map(|path| relative_to(&path, base).to_owned())
                            .unwrap_or_default(),
                        _ => row
                            .get(name)
                            .map(|value| cell_text(name, value, base))
                            .unwrap_or_default(),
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
fn content_block(out: &mut Lines, report: &Report, row: &Record, text: &str, base: Option<&str>) {
    if report.kind != READ_KIND
        && let Some(path) = row.get(SHARED_COLUMN)
    {
        out.plain(single_line(&format!(
            "{SHARED_COLUMN}  {}",
            relative_to(&value_text(path), base)
        )));
    }
    let numbers = line_numbers(row, text.lines().count());
    let gutter = has_gutter(row) && !carries_numbers(text, numbers.first().copied().unwrap_or(1));
    let cut = matches!(row.get(TRUNCATED_COLUMN), Some(Value::Bool(true)));
    content_lines(out, text, gutter.then_some(numbers.as_slice()), cut);
}

/// Appends the block of changes to the lines.
fn changes(out: &mut Lines, shaped: &Shaped, verbosity: Verbosity, base: Option<&str>) {
    let report = &shaped.report;
    if report.exec.is_some() {
        return;
    }
    // The file of the recipes is named by its absolute path also when it lies
    // in `base`: the caller needs the place of the file, not a name that
    // depends on the base of the call.
    let base = base.filter(|_| report.kind != RECIPE_KIND);
    if !report.changes.is_empty() {
        let rows: Vec<Vec<String>> = report
            .changes
            .iter()
            .map(|change| {
                let cells = change_cells(change);
                vec![
                    crate::facts::changed_path(change.path.as_str(), base).to_owned(),
                    strip_base(&cells.detail, base),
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

/// Appends the block of the diff to the lines.
fn diff(out: &mut Lines, shaped: &Shaped, base: Option<&str>) {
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
        let location = hunk_location(hunk);
        let location = match hunk.path.as_str() {
            path if lies_under(path, base) => location.replacen(path, relative_to(path, base), 1),
            _ => location,
        };
        out.plain(format!("{INDENT}{}", single_line(&location)));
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

/// Writes the compact table of `session.changes` and the differences below
/// it; `false` when the page is another one or the call selected fields.
fn session_changes(out: &mut Lines, page: &RecordsPage, options: &RenderOptions) -> bool {
    if options.fields.is_some() {
        return false;
    }
    let Some(table) = crate::session::changes_table(page, options.verbosity == Verbosity::Detailed)
    else {
        return false;
    };
    if !table.page.rows.is_empty() {
        rows_table(out, &table.page, table.names, options.base.as_deref());
        write_diffs(out, &table.diffs, options.base.as_deref());
    }
    true
}

/// Writes the difference of every file that has one, below the table of a
/// result that lists files.
fn write_diffs(out: &mut Lines, changes: &[Change], base: Option<&str>) {
    let hunks: Vec<_> = changes
        .iter()
        .filter_map(|change| change.diff.as_ref())
        .flatten()
        .collect();
    if hunks.is_empty() {
        return;
    }
    out.plain(format!(
        "diff ({})",
        plural(hunks.len() as u64, "hunk", "hunks")
    ));
    for hunk in hunks {
        let location = hunk_location(hunk);
        let location = match hunk.path.as_str() {
            path if lies_under(path, base) => location.replacen(path, relative_to(path, base), 1),
            _ => location,
        };
        out.plain(format!("{INDENT}{}", single_line(&location)));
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

/// Appends the block of the bulk summary to the lines.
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

/// Writes the block `notable`. At the verbosities `quiet` and `normal` an
/// entry that the first line `first` says completely is left out (see
/// [`headline::says_entry`]), and so is the note `detection_scope` of a run
/// that changed nothing it could observe, unless the note has a higher
/// severity, as the note that detection was skipped has. The notes of the severity `info` that
/// tell where the run was observed and not what to do next (`detection_scope`,
/// `post_stages_deferred`) are written only at the verbosity `detailed`; a
/// `detection_scope` note that needs action has a higher severity.
fn notable(
    out: &mut Lines,
    report: &Report,
    base: Option<&str>,
    verbosity: Verbosity,
    first: &str,
    changed: bool,
) {
    let terse = verbosity != Verbosity::Detailed;
    let entries: Vec<&NotableEntry> = report
        .notable
        .iter()
        .filter(|entry| {
            !((terse
                && (headline::says_entry(first, entry)
                    || (entry.code == Notable::DetectionScope
                        && entry.severity == Severity::Info
                        && !changed)
                    || is_context_note(entry)))
                || (verbosity == Verbosity::Quiet && entry.severity == Severity::Info))
        })
        .collect();
    if entries.is_empty() {
        return;
    }
    out.plain("notable");
    for entry in entries {
        let (mark, style) = match entry.severity {
            Severity::Alert => ("!!", Some(Style::Red)),
            Severity::Warning => ("!", Some(Style::Yellow)),
            Severity::Notice => ("!", None),
            Severity::Info => ("-", Some(Style::Dim)),
        };
        let mut shown = entry.clone();
        shown.path = entry
            .path
            .as_deref()
            .map(|path| crate::facts::changed_path(path, base).to_owned());
        let text = format!(
            "{INDENT}{mark} {}",
            single_line(&notable_parts(&shown).join("  "))
        );
        match style {
            Some(style) => out.styled(text, style),
            None => out.plain(text),
        }
    }
}

/// Writes the remark of every loop part that has one, such as the
/// `parallel: N` of an `each` that ran in order: `each · 3 iterations ·
/// parallel: …`.
fn loop_notes(out: &mut Lines, report: &Report) {
    for part in report.parts.iter().filter(|part| part.kind == "loop") {
        let Some(note) = &part.note else {
            continue;
        };
        let iterations = part
            .iterations
            .map(|count| format!(" · {}", plural(count, "iteration", "iterations")))
            .unwrap_or_default();
        out.plain(single_line(&format!("{}{iterations} · {note}", part.at)));
    }
}

/// Whether a note only tells where the run was observed: the note
/// `detection_scope` or `post_stages_deferred` of the severity `info`.
fn is_context_note(entry: &NotableEntry) -> bool {
    entry.severity == Severity::Info
        && matches!(
            entry.code,
            Notable::DetectionScope | Notable::PostStagesDeferred
        )
}

/// Writes the irreversible effects. The text that is not detailed has one
/// line per reason with the number of targets; the detailed text lists every
/// entry with its description.
fn irreversible(out: &mut Lines, report: &Report, base: Option<&str>, detailed: bool) {
    if report.irreversible.is_empty() {
        return;
    }
    let show = |path: &str| crate::facts::changed_path(path, base).to_owned();
    if detailed {
        out.plain("irreversible");
        for entry in &report.irreversible {
            let mut shown = entry.clone();
            shown.path = entry.path.as_deref().map(show);
            out.plain(format!(
                "{INDENT}{}",
                single_line(&irreversible_parts(&shown).join("  "))
            ));
        }
        return;
    }
    for line in irreversible_lines(&report.irreversible) {
        out.plain(single_line(&format!(
            "irreversible  {}",
            line.parts(show).join("  ")
        )));
    }
}

/// Writes an error and its causes. `head` writes the line `error <code> ...`
/// of the error; without it the facts follow the first line of the result,
/// which says the code and the message. The first fact of each name in `used`
/// is left out: the first line carries it already. A cause has its own line.
fn error_lines(
    out: &mut Lines,
    error: &Error,
    indent: &str,
    head: bool,
    used: &[&str],
    detailed: bool,
) {
    if head {
        let label = if indent.is_empty() { "error" } else { "cause" };
        out.styled(
            single_line(&format!("{indent}{label} {}", error_head(error).join("  "))),
            Style::Red,
        );
    }
    let mut left: Vec<&str> = used.to_vec();
    for (name, text) in error_facts_for(error, detailed) {
        if let Some(at) = left.iter().position(|used| *used == name) {
            left.remove(at);
            continue;
        }
        out.plain(single_line(&format!("{indent}{INDENT}{name} {text}")));
    }
    if let Some(cause) = &error.cause {
        error_lines(
            out,
            cause,
            &format!("{indent}{INDENT}"),
            true,
            &[],
            detailed,
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
