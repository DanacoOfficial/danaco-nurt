// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::markdown
// Responsibility:   Renderer of the Markdown format.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Renderer of the Markdown format.

use nurt_contracts::envelope::Verbosity;
use nurt_contracts::error::Error;
use nurt_contracts::report::{RecordsPage, Report, Verdict};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::facts::lies_under;
use crate::facts::{
    SEPARATOR, bulk_directories, bulk_extensions, bulk_sample, change_cells, correction_line,
    error_facts, error_head, field_str, field_texts, hunk_location, irreversible_lines,
    irreversible_parts, json_array, notable_parts, record_text, relative_to, targets_parts,
    timing_parts, unified_lines, value_text,
};
use crate::headline;
use crate::lines::single_line;
use crate::options::RenderOptions;
use crate::shape::Shaped;
use crate::tree;
use crate::units::plural;
use crate::verdict::{self, DIAGNOSTICS_FIELD, DIGEST_FIELD, Diagnostics, MAX_ENTRIES};

const FENCE: &str = "```";

/// Renders a shaped report as Markdown.
pub(crate) fn render(shaped: &Shaped, options: &RenderOptions) -> String {
    let report = &shaped.report;
    let mut blocks: Vec<String> = Vec::new();
    blocks.push(headline::line(
        report,
        options.verbosity == Verbosity::Quiet,
    ));
    if let Some(error) = &report.error {
        // The first line of an `ERROR` says the code, the place, the message
        // and the way out, so the block holds the other facts only.
        let block = if headline::verdict_of(report) == Verdict::Error {
            let (_, used) = headline::error_summary(error);
            error_block(error, "error", false, &used)
        } else {
            error_block(error, "error", true, &[])
        };
        blocks.extend(block);
    }
    if !report.corrections.is_empty() {
        blocks.push(list(report.corrections.iter().map(correction_line)));
    }
    if let Some(ran) = &report.ran {
        blocks.push(format!("ran: {}", code(ran)));
    }
    if let Some(targets) = report
        .targets
        .as_ref()
        .filter(|_| options.verbosity == Verbosity::Detailed)
    {
        blocks.push(targets_parts(targets, report.summary.as_ref()).join(SEPARATOR));
    }
    changes_block(&mut blocks, shaped, options.base.as_deref());
    diff_block(&mut blocks, shaped, options.base.as_deref());
    bulk_block(&mut blocks, report);
    let trim = options.verbosity != Verbosity::Detailed;
    exec_block(&mut blocks, report, trim);
    records_block(&mut blocks, report, options);
    if let Some(job) = &report.job {
        job_block(&mut blocks, job, trim);
    }
    record_blocks(&mut blocks, report, trim);
    note_blocks(&mut blocks, report, options);
    if let Some(path) = &report.result_file {
        blocks.push(format!("result file {}", code(path)));
    }
    let timing = report.timing.map(timing_parts).unwrap_or_default();
    if !timing.is_empty() {
        blocks.push(format!("timing {}", timing.join(SEPARATOR)));
    }
    blocks.join("\n\n")
}

/// The blocks of the records of a test, an analysis and a repository; the record of a repository is left out unless `trim` is off, because the first line states it.
fn record_blocks(blocks: &mut Vec<String>, report: &nurt_contracts::report::Report, trim: bool) {
    for (label, record) in [
        ("test", &report.test),
        ("analysis", &report.analysis),
        ("git", &report.git),
    ] {
        // The record of a repository states what the first line says; the
        // raw record is for the verbosity `detailed`.
        if let Some(record) = record.as_ref().filter(|_| label != "git" || !trim) {
            blocks.push(format!("**{label}** {}", code(&record_text(record))));
        }
    }
}

/// The blocks of the notable and of the irreversible notes of a report.
fn note_blocks(
    blocks: &mut Vec<String>,
    report: &nurt_contracts::report::Report,
    options: &RenderOptions,
) {
    if !report.notable.is_empty() {
        blocks.push(format!(
            "**notable**\n{}",
            list(
                report.notable.iter().map(|entry| {
                    format!("{} {}", entry.severity, notable_parts(entry).join(" "))
                })
            )
        ));
    }
    if !report.irreversible.is_empty() {
        let items: Vec<String> = if options.verbosity == Verbosity::Detailed {
            report
                .irreversible
                .iter()
                .map(|entry| irreversible_parts(entry).join(" "))
                .collect()
        } else {
            irreversible_lines(&report.irreversible)
                .iter()
                .map(|line| line.parts(str::to_owned).join(" "))
                .collect()
        };
        blocks.push(format!("**irreversible**\n{}", list(items.into_iter())));
    }
}

/// Bulleted list; an item is written on one line, so that a line break in a
/// value cannot end the item.
fn list(items: impl Iterator<Item = String>) -> String {
    items
        .map(|item| format!("- {}", single_line(&item)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Table cell: the text on one line, line breaks and control characters as
/// escape sequences, and the pipes escaped.
fn cell(text: &str) -> String {
    single_line(text).replace('|', "\\|")
}

/// Inline code span of a text written on one line, delimited by more
/// backticks than the longest run in the text.
fn code(text: &str) -> String {
    let text = single_line(text);
    let fence = "`".repeat(longest_backtick_run(&text) + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{text}{pad}{fence}")
}

/// Renders a table with the header and the rows.
fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut lines = vec![
        format!("| {} |", header.join(" | ")),
        format!("|{}", "---|".repeat(header.len())),
    ];
    for row in rows {
        let cells: Vec<String> = row.iter().map(|text| cell(text)).collect();
        lines.push(format!("| {} |", cells.join(" | ")));
    }
    lines.join("\n")
}

/// Appends the block of changes to the blocks.
fn changes_block(blocks: &mut Vec<String>, shaped: &Shaped, base: Option<&str>) {
    let report = &shaped.report;
    if report.changes.is_empty() {
        return;
    }
    let rows: Vec<Vec<String>> = report
        .changes
        .iter()
        .map(|change| {
            let cells = change_cells(change);
            vec![
                code(crate::facts::changed_path(change.path.as_str(), base)),
                cells.detail,
                cells.sizes,
                cells.hashes,
            ]
        })
        .collect();
    blocks.push(table(&["path", "change", "size", "hash"], &rows));
    if shaped.omitted.changes > 0 {
        blocks.push(format!(
            "{} not shown",
            plural(shaped.omitted.changes as u64, "change", "changes")
        ));
    }
}

/// Appends the block of the diff to the blocks.
fn diff_block(blocks: &mut Vec<String>, shaped: &Shaped, base: Option<&str>) {
    let report = &shaped.report;
    if report.diff.is_empty() {
        return;
    }
    let shown = report.diff.len() as u64;
    let total = shown + shaped.omitted.hunks as u64;
    blocks.push(format!(
        "**diff** ({shown} of {})",
        plural(total, "hunk", "hunks")
    ));
    for hunk in &report.diff {
        let body = hunk.lines.join("\n");
        let fence = fence_for(&body);
        blocks.push(format!(
            "{}\n{fence}diff\n{body}\n{fence}",
            code(&match hunk.path.as_str() {
                path if lies_under(path, base) => {
                    hunk_location(hunk).replacen(path, relative_to(path, base), 1)
                }
                _ => hunk_location(hunk),
            })
        ));
    }
}

/// Fence of a fenced block that holds `text`: at least three backticks and
/// longer than every run of backticks in the text, so the text cannot close
/// the block.
fn fence_for(text: &str) -> String {
    "`".repeat((longest_backtick_run(text) + 1).max(FENCE.len()))
}

/// The text in a fenced block.
fn fenced(text: &str) -> String {
    let fence = fence_for(text);
    format!("{fence}\n{text}\n{fence}")
}

/// Length of the longest run of backticks in `text`.
fn longest_backtick_run(text: &str) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for character in text.chars() {
        if character == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    longest
}

/// Appends the block of the bulk summary to the blocks.
fn bulk_block(blocks: &mut Vec<String>, report: &Report) {
    let (Some(bulk), Some(targets)) = (&report.bulk, &report.targets) else {
        return;
    };
    let total = targets.files.unwrap_or(targets.count);
    let mut items = Vec::new();
    if let Some((_, text)) = bulk_directories(bulk, total) {
        items.push(format!("by directory: {text}"));
    }
    if let Some((_, text)) = bulk_extensions(bulk, total) {
        items.push(format!("by extension: {text}"));
    }
    if let Some((_, _, text)) = bulk_sample(bulk, total) {
        items.push(format!("sample: {text}"));
    }
    if !items.is_empty() {
        blocks.push(list(items.into_iter()));
    }
}

/// Whether a run ended with the exit code 0.
fn succeeded(record: &Record) -> bool {
    record.get("exit_code").and_then(Value::as_int) == Some(0)
}

/// Writes the verdict of a run record: the counters and the first errors of
/// a known tool as a list, then the output of each stream, whole: the budget
/// of the response is the only cut of the text. With a `digest` of a run that
/// succeeded the output is the digest and the file with the full output. A
/// record without `diagnostics` and `digest` is written whole.
fn run_result(blocks: &mut Vec<String>, record: &Record, trim: bool) {
    let diagnostics = Diagnostics::of(record);
    if let Some(found) = &diagnostics {
        let mut lines = verdict::lines(found, "", MAX_ENTRIES).into_iter();
        let counters = lines.next().unwrap_or_default();
        let rest: Vec<String> = lines.collect();
        let mut block = format!("**diagnostics** {}", single_line(&counters));
        if !rest.is_empty() {
            block.push('\n');
            block.push_str(&list(rest.into_iter()));
        }
        blocks.push(block);
    }
    if trim
        && succeeded(record)
        && let Some(digest) = verdict::digest_of(record)
    {
        let mut items = vec![format!("digest {}", code(digest))];
        items.extend(field_str(record, "output_file").map(|file| format!("full {}", code(file))));
        blocks.push(list(items.into_iter()));
        return;
    }
    for stream in ["stdout", "stderr"] {
        let Some(text) = field_str(record, stream).filter(|text| !text.is_empty()) else {
            continue;
        };
        let body = text.trim_end_matches('\n');
        let fence = fence_for(body);
        blocks.push(format!("**{stream}**\n{fence}\n{body}\n{fence}"));
    }
}

/// Writes the record `job` as its fields; a job with a verdict has the fields
/// that the verdict covers written as the verdict.
fn job_block(blocks: &mut Vec<String>, job: &Record, trim: bool) {
    if Diagnostics::of(job).is_none() && verdict::digest_of(job).is_none() {
        blocks.push(format!("**job** {}", code(&record_text(job))));
        return;
    }
    let mut fields = job.clone();
    for name in [DIAGNOSTICS_FIELD, DIGEST_FIELD, "stdout", "stderr"] {
        fields.remove(name);
    }
    blocks.push(format!("**job** {}", code(&record_text(&fields))));
    run_result(blocks, job, trim);
}

/// Appends the block of the executed command to the blocks.
fn exec_block(blocks: &mut Vec<String>, report: &Report, trim: bool) {
    let Some(exec) = &report.exec else {
        return;
    };
    let mut items = Vec::new();
    if let Some(cwd) = field_str(exec, "cwd") {
        items.push(format!("cwd {}", code(cwd)));
    }
    items.push(format!(
        "command {}",
        code(&json_array(&field_texts(exec, "command")))
    ));
    for name in ["exit_code", "elapsed", "pid"] {
        if let Some(value) = exec.get(name) {
            items.push(format!("{name} {}", value_text(value)));
        }
    }
    blocks.push(list(items.into_iter()));
    run_result(blocks, exec, trim);
    if !report.changes.is_empty() {
        let tracking = field_str(exec, "tracking").unwrap_or("none");
        blocks.push(format!(
            "changes detected by {tracking}: {}",
            plural(report.changes.len() as u64, "file", "files")
        ));
    }
}

/// Appends the block of records to the blocks.
fn records_block(blocks: &mut Vec<String>, report: &Report, options: &RenderOptions) {
    let Some(page) = &report.records else {
        return;
    };
    if options.verbosity != Verbosity::Detailed
        && let Some(failed) = headline::failed_rows(page)
    {
        for row in failed {
            let name = field_str(row, "id").or_else(|| field_str(row, "name"));
            let mut head = format!(
                "**{}** {}",
                field_str(row, "status").unwrap_or_default(),
                code(name.unwrap_or_default())
            );
            if let Some(path) = field_str(row, "path") {
                head.push_str(&format!(
                    " {}",
                    code(relative_to(path, options.base.as_deref()))
                ));
            }
            if let Some(message) = field_str(row, "message") {
                head.push_str(&format!("\n{}", fenced(message)));
            }
            blocks.push(head);
        }
        return;
    }
    if let Some(header) = &page.header {
        blocks.push(code(&record_text(header)));
    }
    if page.rows.is_empty() {
        return;
    }
    if page.record_type == RecordKind::Entry && tree::is_tree(&page.rows) {
        let body = tree::draw(&page.rows).join("\n");
        let fence = fence_for(&body);
        blocks.push(format!("{fence}\n{body}\n{fence}"));
        return;
    }
    if options.fields.is_none()
        && !report.projected
        && options.verbosity != Verbosity::Detailed
        && let Some(lines) = unified_lines(&page.rows, options.base.as_deref())
    {
        let body = lines.join("\n");
        let fence = fence_for(&body);
        blocks.push(format!("{fence}diff\n{body}\n{fence}"));
        return;
    }
    blocks.push(rows_table(report, page, options));
}

/// Renders the rows of the page as a table with the columns of the text
/// form: the default columns of the record type unless the call names
/// `fields` or the verbosity is `detailed`.
fn rows_table(report: &Report, page: &RecordsPage, options: &RenderOptions) -> String {
    let (names, _) = crate::text::shown_columns(report, page, options);
    let rows: Vec<Vec<String>> = page.rows.iter().map(|row| row_cells(row, &names)).collect();
    table(&names, &rows)
}

/// Returns the cells of the row for the columns.
fn row_cells(row: &Record, names: &[&str]) -> Vec<String> {
    names
        .iter()
        .map(|name| row.get(name).map(value_text).unwrap_or_default())
        .collect()
}

/// Writes an error and its causes. Without `head` the block has no line
/// `error <code> ...`, because the first line of the result says the code and
/// the message; the first fact of each name in `used` is left out for the same
/// reason. Returns `None` when nothing is left to write.
fn error_block(error: &Error, label: &str, head: bool, used: &[&str]) -> Option<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut left: Vec<&str> = used.to_vec();
    let mut facts = String::new();
    for (name, value) in error_facts(error) {
        if let Some(at) = left.iter().position(|used| *used == name) {
            left.remove(at);
            continue;
        }
        if !facts.is_empty() {
            facts.push('\n');
        }
        facts.push_str(&format!("- {name}: {value}"));
    }
    if head {
        let line = format!("**{label} {}**", error_head(error).join(" "));
        blocks.push(if facts.is_empty() {
            line
        } else {
            format!("{line}\n{facts}")
        });
    } else if !facts.is_empty() {
        blocks.push(facts);
    }
    if let Some(cause) = &error.cause {
        blocks.extend(error_block(cause, "cause", true, &[]));
    }
    (!blocks.is_empty()).then(|| blocks.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: fence has three backticks for text without backticks.
    #[test]
    fn fence_has_three_backticks_for_text_without_backticks() {
        assert_eq!(fence_for(""), "```");
        assert_eq!(fence_for("a\nb"), "```");
        assert_eq!(fence_for("`code` and ``more``"), "```");
    }

    /// Covers the case: fence is longer than every run of backticks in the text.
    #[test]
    fn fence_is_longer_than_every_run_of_backticks_in_the_text() {
        assert_eq!(fence_for("before ``` after"), "````");
        assert_eq!(fence_for("`` a ````` b"), "``````");
    }

    /// Covers the case: pipes and line breaks of a cell stay in the cell.
    #[test]
    fn pipes_and_line_breaks_of_a_cell_stay_in_the_cell() {
        assert_eq!(cell("a|b\nc\r\nd"), "a\\|b\\nc\\r\\nd");
    }

    /// Covers the case: a code span is one line and outlasts the backticks inside.
    #[test]
    fn a_code_span_is_one_line_and_outlasts_the_backticks_inside() {
        assert_eq!(code("a\nb"), "`a\\nb`");
        assert_eq!(code("a`b"), "``a`b``");
        assert_eq!(code("`a"), "`` `a ``");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
