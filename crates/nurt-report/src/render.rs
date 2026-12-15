// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::render
// Responsibility:   Rendering of a report in the requested format and the response envelope.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rendering of a report in the requested format and the response envelope.

use nurt_contracts::continuation::Continuation;
use nurt_contracts::envelope::{OutputFormat, Rendered, Response};
use nurt_contracts::report::Report;
use nurt_contracts::value::{Record, Value};

use crate::options::RenderOptions;
use crate::shape::{Shaped, shape};
use crate::{compact, markdown, text};

/// Renders a report in the format of the options.
///
/// The report is first reduced by [`shape`]. The format `text` follows the
/// layouts of the report specification, `markdown` writes headings, tables
/// and fenced blocks, `compact` writes one record per line as `key=value`
/// pairs without headings, and `json` writes the reduced report as one line of
/// JSON with a fixed order of fields. The terminal width and the colors of the
/// options apply to the format `text` only. A text longer than the option
/// `budget_chars` is cut to whole lines and ends with a note that names the
/// full result; the format `json` is never cut.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::{Report, ReportStatus};
/// use nurt_report::{RenderOptions, render};
///
/// let mut report = Report::new(ReportStatus::Ok, "remove");
/// report.op = Some(21);
/// assert_eq!(render(&report, &RenderOptions::default()), "OK remove · undo 21");
/// ```
/// The example shows the use of `render`.
#[must_use]
pub fn render(report: &Report, options: &RenderOptions) -> String {
    render_shaped(&shape(report, options), options)
}

/// Renders the shaped report in the selected format.
fn render_shaped(shaped: &Shaped, options: &RenderOptions) -> String {
    let text = match options.format {
        OutputFormat::Json => {
            return serde_json::to_string(&shaped.report).unwrap_or_default();
        }
        OutputFormat::Markdown => markdown::render(shaped, options),
        OutputFormat::Compact => compact::render(shaped, options),
        _ => text::render(shaped, options),
    };
    let text = fit_budget(text, &shaped.report, options.budget_chars);
    match background_block(&shaped.report) {
        Some(block) => format!("{block}\n{text}"),
        None => text,
    }
}

/// Longest program named in the line of a result that ended in the
/// background, in characters.
const BACKGROUND_PROGRAM_CHARS: usize = 120;

/// The results of earlier calls of the session that ended in the background,
/// written before the result of this call, each as a line
/// `finished in the background: c1 · 41.2s · <program>` followed by its text
/// indented. They are not counted in `budget_chars`: they are what an earlier
/// call would have answered.
fn background_block(report: &Report) -> Option<String> {
    if report.background.is_empty() {
        return None;
    }
    let mut block = String::new();
    for result in &report.background {
        let mut program: String = crate::lines::single_line(&result.program)
            .chars()
            .take(BACKGROUND_PROGRAM_CHARS)
            .collect();
        if result.program.chars().count() > BACKGROUND_PROGRAM_CHARS {
            program.push('\u{2026}');
        }
        let elapsed =
            crate::units::format_duration(i64::try_from(result.elapsed_ms).unwrap_or(i64::MAX));
        block.push_str(&format!(
            "finished in the background: {} \u{b7} {elapsed} \u{b7} {program}\n",
            result.id
        ));
        for line in result.text.lines() {
            block.push_str("  ");
            block.push_str(line);
            block.push('\n');
        }
    }
    Some(block)
}

/// Where the full result of a report is: the file `save_to` gave, else the
/// file with the whole output of the run or of the job.
fn full_result(report: &Report) -> Option<String> {
    let output = |record: &Record| {
        ["output_file", "stdout_file", "stderr_file"]
            .iter()
            .find_map(|name| match record.get(name) {
                Some(Value::Path(path) | Value::Text(path)) => Some(path.clone()),
                _ => None,
            })
    };
    report
        .result_file
        .clone()
        .or_else(|| report.exec.as_ref().and_then(output))
        .or_else(|| report.job.as_ref().and_then(output))
}

/// Cuts a text longer than `budget` characters to whole lines and ends it
/// with a note that gives the budget, the length of the whole text, the file
/// with the full result, or else the advice to raise the budget, and the hint
/// to continue when the report has one. A text of up to `budget` characters,
/// and any text when `budget` is `0`, stays as it is. The note is always
/// written, so a budget shorter than the note gives the note alone; the first
/// line, when it alone is longer than the room, is cut inside.
fn fit_budget(text: String, report: &Report, budget: usize) -> String {
    let total = text.chars().count();
    if budget == 0 || total <= budget {
        return text;
    }
    let mut parts = vec![format!("cut to {budget} of {total} chars")];
    match full_result(report) {
        Some(path) => parts.push(format!("full: {path}")),
        None => parts.push("raise budget_chars for the rest".to_owned()),
    }
    parts.extend(
        report
            .continuation
            .as_ref()
            .filter(|continuation| continuation.has_more())
            .map(Continuation::more_text),
    );
    let note = format!("[{}]", parts.join("; ").replace('\n', " "));
    let room = budget.saturating_sub(note.chars().count() + 1);
    let mut kept = String::new();
    let mut used = 0;
    for line in text.lines() {
        let need = line.chars().count() + 1;
        if used + need > room {
            if used == 0 && room > 1 {
                kept.extend(line.chars().take(room - 2));
                kept.push('\u{2026}');
                kept.push('\n');
            }
            break;
        }
        kept.push_str(line);
        kept.push('\n');
        used += need;
    }
    kept.push_str(&note);
    kept
}

/// Builds the response to a request from a report.
///
/// The response carries the report reduced by [`shape`], so that the report
/// and the rendered text describe the same result. The rendered text is
/// present for every format except `json`, for which the report itself is
/// the result. The text of a response never contains terminal colors and is
/// not shortened to a terminal width, whatever the options say. The cursor of
/// the next page stays in [`Report::next_cursor`].
///
/// # Examples
///
/// ```
/// use nurt_contracts::envelope::OutputFormat;
/// use nurt_contracts::report::{Report, ReportStatus};
/// use nurt_report::{RenderOptions, respond};
///
/// let mut report = Report::new(ReportStatus::Ok, "remove");
/// report.op = Some(21);
///
/// let response = respond(&report, &RenderOptions::default());
/// let rendered = response.rendered.as_ref().unwrap();
/// assert_eq!(rendered.format, OutputFormat::Text);
/// assert_eq!(rendered.text, "OK remove · undo 21");
/// assert!(response.validate().is_ok());
///
/// let options = RenderOptions {
///     format: OutputFormat::Json,
///     ..RenderOptions::default()
/// };
/// assert!(respond(&report, &options).rendered.is_none());
/// ```
/// The example shows the use of `respond`.
#[must_use]
pub fn respond(report: &Report, options: &RenderOptions) -> Response {
    let shaped = shape(report, options);
    let plain = RenderOptions {
        color: false,
        width: None,
        ..options.clone()
    };
    let rendered = match options.format {
        OutputFormat::Json => None,
        format => Some(Rendered {
            format,
            text: render_shaped(&shaped, &plain),
        }),
    };
    let mut response = Response::new(shaped.report);
    response.rendered = rendered;
    response
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
