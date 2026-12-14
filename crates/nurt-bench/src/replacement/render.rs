// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::replacement::render
// Responsibility:   Text and JSON forms of the report of the shell replacement measures.
// Dependencies:     classify, measure
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text and JSON forms of the report of the shell replacement measures.
//!
//! The JSON form is the document of the format [`FORMAT`](super::measure::FORMAT)
//! with two-space indentation and a final line break. The text form lists
//! every measure with its target; both forms contain no time, path or host
//! name, so the same corpus and the same `nurt` give the same bytes.

use crate::error::{BenchError, Result};
use crate::replacement::classify::Class;
use crate::replacement::measure::{ClassCounts, GapRow, Report, TaskTotals};

/// Number of gaps listed in the text form.
const TEXT_GAP_ROWS: usize = 50;

/// Target of M1 in the text form.
const M1_TARGET: &str = "100.00";

/// Renders the report as a JSON document.
///
/// # Errors
///
/// Returns [`BenchError::Argument`] when the report cannot be serialized.
pub fn render_json(report: &Report) -> Result<String> {
    let mut document = serde_json::to_string_pretty(report)
        .map_err(|error| BenchError::Argument(format!("cannot serialize the report: {error}")))?;
    document.push('\n');
    Ok(document)
}

/// Renders the report as text.
#[must_use]
pub fn render_text(report: &Report) -> String {
    let mut lines: Vec<String> = vec![
        report.format.clone(),
        format!("nurt: {}", report.nurt_version),
        format!(
            "corpus: commands={} occurrences={} scripts={} tasks={}",
            report.corpus.records,
            report.corpus.occurrences,
            report.corpus.scripts,
            report.corpus.tasks
        ),
        String::new(),
    ];
    render_m1(report, &mut lines);
    lines.push(String::new());
    render_m2(report, &mut lines);
    lines.push(String::new());
    render_m3(report, &mut lines);
    lines.push(String::new());
    lines.join("\n")
}

/// Formats `part` per `whole` as a percentage with two decimals, rounded
/// down, or `n/a` for an empty whole.
#[must_use]
pub fn percent(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "n/a".to_owned();
    }
    let scaled = part * 10_000 / whole;
    format!("{}.{:02}", scaled / 100, scaled % 100)
}

/// Formats the counts of the classes as a line.
fn class_line(counts: &ClassCounts) -> String {
    let mut parts: Vec<String> = Class::ALL
        .iter()
        .map(|class| {
            let value = match class {
                Class::Native => counts.native,
                Class::Run => counts.run,
                Class::NeedsBase => counts.needs_base,
                Class::RequiresShell => counts.requires_shell,
                Class::Rejected => counts.rejected,
            };
            format!("{}={value}", class.name())
        })
        .collect();
    parts.push(format!(
        "passing={} %",
        percent(counts.passing(), counts.total())
    ));
    parts.join(" ")
}

/// Renders the first measure of the report.
fn render_m1(report: &Report, lines: &mut Vec<String>) {
    let total = &report.m1.total;
    lines.push(format!(
        "M1 passing {} % of occurrences, {} % of records (target {M1_TARGET} %)",
        percent(total.weighted.passing(), total.weighted.total()),
        percent(total.unique.passing(), total.unique.total())
    ));
    lines.push(format!("  all records {}", class_line(&total.unique)));
    lines.push(format!("  all occurrences {}", class_line(&total.weighted)));
    for (name, counts) in &report.m1.by_source {
        lines.push(format!(
            "  source {name} records {}",
            class_line(&counts.unique)
        ));
        lines.push(format!(
            "  source {name} occurrences {}",
            class_line(&counts.weighted)
        ));
    }
    lines.push("M1 gaps (occurrences, commands, key, shortest example)".to_owned());
    for row in report.m1.gaps.iter().take(TEXT_GAP_ROWS) {
        lines.push(format!(
            "  {} {} {} | {}",
            row.occurrences, row.commands, row.key, row.example
        ));
    }
}

/// Formats the totals of the tasks as a line with the prefix.
fn task_line(prefix: &str, sums: &TaskTotals) -> String {
    format!(
        "{prefix} tasks={} bash_calls={} nurt_calls={} bash_chars={} nurt_chars={}",
        sums.tasks, sums.bash_calls, sums.nurt_calls, sums.bash_chars, sums.nurt_chars
    )
}

/// Renders the second measure of the report.
fn render_m2(report: &Report, lines: &mut Vec<String>) {
    let m2 = &report.m2;
    let total = &m2.total;
    lines.push(format!(
        "M2 tasks={} bash_calls={} nurt_calls={} calls_not_more_than_bash={} tasks_with_more_calls={} \
         bash_chars={} nurt_chars={} chars_permille={} (targets: calls not more than bash, chars at most 700)",
        total.tasks,
        total.bash_calls,
        total.nurt_calls,
        if m2.calls_not_more_than_bash { "yes" } else { "no" },
        m2.tasks_with_more_calls,
        total.bash_chars,
        total.nurt_chars,
        m2.chars_permille
    ));
    for (name, sums) in &m2.categories {
        lines.push(task_line(&format!("  category {name}"), sums));
    }
    if let Some(validation) = &m2.validation {
        lines.push(format!(
            "  validation checked={} failed={}",
            validation.checked,
            validation.failed.len()
        ));
        for failure in &validation.failed {
            lines.push(format!("    {failure}"));
        }
    }
}

/// Formats a row of the gaps as a line.
fn gap_line(row: &GapRow) -> String {
    format!("  {} {} | {}", row.occurrences, row.key, row.example)
}

/// Renders the third measure of the report.
fn render_m3(report: &Report, lines: &mut Vec<String>) {
    let m3 = &report.m3;
    for (name, counts) in &m3.groups {
        lines.push(format!(
            "M3 group {name} scripts={} whole={} whole_percent={} %",
            counts.scripts,
            counts.whole,
            percent(counts.whole, counts.scripts)
        ));
    }
    for (name, counts) in &m3.by_set {
        lines.push(format!(
            "  set {name} scripts={} whole={}",
            counts.scripts, counts.whole
        ));
    }
    lines.push("M3 gaps (scripts, key, example)".to_owned());
    for row in m3.gaps.iter().take(TEXT_GAP_ROWS) {
        lines.push(gap_line(row));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: percent rounds down to two decimals.
    #[test]
    fn percent_rounds_down_to_two_decimals() {
        assert_eq!(percent(1, 3), "33.33");
        assert_eq!(percent(2, 3), "66.66");
        assert_eq!(percent(5, 5), "100.00");
        assert_eq!(percent(0, 7), "0.00");
        assert_eq!(percent(0, 0), "n/a");
    }

    /// Covers the case: class line lists every class and the passing share.
    #[test]
    fn class_line_lists_every_class_and_the_passing_share() {
        let counts = ClassCounts {
            native: 1,
            run: 2,
            needs_base: 1,
            requires_shell: 0,
            rejected: 0,
        };
        assert_eq!(
            class_line(&counts),
            "native=1 run=2 needs_base=1 requires_shell=0 rejected=0 passing=100.00 %"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
