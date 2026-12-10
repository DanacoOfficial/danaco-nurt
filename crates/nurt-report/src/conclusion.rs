// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::conclusion
// Responsibility:   The one-sentence conclusion of a result that lists changes or groups.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The one-sentence conclusion of a result that lists changes or groups.
//!
//! The first line of a result that holds the changes of a comparison
//! (`git.diff`, a comparison of directories), the hunks of `diff`, the groups
//! of `group` and `summarize` or the statistics of a field ends with a
//! sentence that answers the question before the records do: how many files
//! changed and how, how many lines were added and removed, how many groups
//! there are and which is the largest, or the total, the range and the average
//! of a field. The sentence is a function of the rows alone and
//! is written only when the page holds the whole result, because the sum of a
//! page that was cut says nothing true about the result.

use nurt_contracts::report::RecordsPage;
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::facts::{field_str, field_u64, value_text};
use crate::units::{format_count, plural};

/// Sign of the lines that a change removed.
const MINUS: char = '\u{2212}';

/// Field of a group record that holds the number of its records.
const COUNT: &str = "count";

/// The conclusion of a page that holds the whole result, or `None` when the
/// rows are not changes or groups, or the page was cut.
pub(crate) fn of(page: &RecordsPage) -> Option<String> {
    let whole = page
        .matched
        .is_none_or(|matched| matched == page.rows.len() as u64);
    if page.rows.is_empty() || !whole {
        return None;
    }
    match page.record_type {
        RecordKind::Change => changes(&page.rows),
        RecordKind::Group | RecordKind::Summary => {
            groups(&page.rows).or_else(|| statistics(&page.rows))
        }
        RecordKind::Hunk => hunks(&page.rows),
        _ => None,
    }
}

/// `3 hunks in 2 files: +12 −3 lines`: the hunks of a text comparison, the
/// files they belong to and the lines they add and remove.
fn hunks(rows: &[Record]) -> Option<String> {
    let mut files: Vec<&str> = Vec::new();
    let (mut added, mut removed) = (0_u64, 0_u64);
    for row in rows {
        let path = field_str(row, "path")?;
        if !files.contains(&path) {
            files.push(path);
        }
        if let Some(Value::List(lines)) = row.get("lines") {
            for line in lines {
                match line {
                    Value::Text(text) if text.starts_with('+') => added += 1,
                    Value::Text(text) if text.starts_with('-') => removed += 1,
                    _ => {}
                }
            }
        }
    }
    Some(format!(
        "{} in {}: +{} {MINUS}{} lines",
        plural(rows.len() as u64, "hunk", "hunks"),
        plural(files.len() as u64, "file", "files"),
        format_count(added),
        format_count(removed)
    ))
}

/// `size: 12 values, 3.2mib in total, 10b to 1.1mib, 270.5kib on average`: the
/// statistics of the fields that `summarize` gave without groups, one clause
/// for each field. A row that starts with the value of a group has none.
fn statistics(rows: &[Record]) -> Option<String> {
    let mut clauses = Vec::with_capacity(rows.len());
    for row in rows {
        if row.fields.keys().next().map(String::as_str) != Some("field") {
            return None;
        }
        clauses.push(statistic(row)?);
    }
    Some(clauses.join("; "))
}

/// The clause of one field: its number of values and, when the values have
/// them, the total, the range and the average.
fn statistic(row: &Record) -> Option<String> {
    let known = |name: &str| {
        row.get(name)
            .filter(|value| !matches!(value, Value::Null))
            .map(shown)
    };
    let mut text = format!(
        "{}: {}",
        field_str(row, "field")?,
        plural(field_u64(row, COUNT)?, "value", "values")
    );
    if let Some(sum) = known("sum") {
        text.push_str(&format!(", {sum} in total"));
    }
    if let (Some(min), Some(max)) = (known("min"), known("max")) {
        text.push_str(&format!(", {min} to {max}"));
    }
    if let Some(average) = known("average") {
        text.push_str(&format!(", {average} on average"));
    }
    Some(text)
}

/// A value as a statistic shows it: a number with at most two decimals.
fn shown(value: &Value) -> String {
    match value {
        Value::Number(number) => {
            let text = format!("{number:.2}");
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
        other => value_text(other),
    }
}

/// `3 files changed: 1 new, 2 modified, +35 −3 lines`.
fn changes(rows: &[Record]) -> Option<String> {
    let (mut created, mut deleted, mut modified, mut other) = (0_u64, 0_u64, 0_u64, 0_u64);
    let (mut added, mut removed, mut counted) = (0_u64, 0_u64, false);
    for row in rows {
        match field_str(row, "action")? {
            "create" => created += 1,
            "delete" => deleted += 1,
            "modify" => modified += 1,
            _ => other += 1,
        }
        for (name, sum) in [("added", &mut added), ("removed", &mut removed)] {
            if let Some(lines) = field_u64(row, name) {
                *sum += lines;
                counted = true;
            }
        }
    }
    let kinds: Vec<String> = [
        (created, "new"),
        (deleted, "deleted"),
        (modified, "modified"),
        (other, "otherwise changed"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, word)| format!("{} {word}", format_count(count)))
    .collect();
    let mut text = format!(
        "{} changed: {}",
        plural(rows.len() as u64, "file", "files"),
        kinds.join(", ")
    );
    if counted {
        text.push_str(&format!(
            ", +{} {MINUS}{} lines",
            format_count(added),
            format_count(removed)
        ));
    }
    Some(text)
}

/// `3 groups hold 12 records; the largest is src (7)`. Rows that carry the
/// statistics of a field (`summarize` with `fields`) have no count of records
/// to total and give no conclusion.
fn groups(rows: &[Record]) -> Option<String> {
    let mut total = 0_u64;
    let mut largest: Option<(u64, String)> = None;
    for row in rows {
        if row.get("field").is_some() {
            return None;
        }
        let count = field_u64(row, COUNT)?;
        let key = row
            .fields
            .iter()
            .find(|(name, _)| *name != COUNT)
            .map(|(_, value)| value_text(value))?;
        total += count;
        if largest.as_ref().is_none_or(|(best, _)| count > *best) {
            largest = Some((count, key));
        }
    }
    let (count, key) = largest?;
    Some(format!(
        "{} {} {}; the largest is {key} ({})",
        plural(rows.len() as u64, "group", "groups"),
        if rows.len() == 1 { "holds" } else { "hold" },
        plural(total, "record", "records"),
        format_count(count)
    ))
}

#[cfg(test)]
mod tests {
    use nurt_contracts::value::Value;

    use super::*;

    /// Creates a change record for the tests.
    fn change(path: &str, action: &str, added: i64, removed: i64) -> Record {
        Record::new(RecordKind::Change)
            .with("path", Value::Path(path.to_owned()))
            .with("action", Value::Enum(action.to_owned()))
            .with("added", Value::Int(added))
            .with("removed", Value::Int(removed))
    }

    /// Creates a group record for the tests.
    fn group(key: &str, count: i64) -> Record {
        Record::new(RecordKind::Group)
            .with("key", Value::from(key))
            .with(COUNT, Value::Int(count))
    }

    /// Creates a page of records for the tests.
    fn page(kind: RecordKind, matched: Option<u64>, rows: Vec<Record>) -> RecordsPage {
        RecordsPage {
            record_type: kind,
            matched,
            header: None,
            rows,
        }
    }

    /// Covers the case: changes are counted by action with the lines.
    #[test]
    fn changes_are_counted_by_action_with_the_lines() {
        let rows = vec![
            change("a", "create", 10, 0),
            change("b", "modify", 20, 2),
            change("c", "modify", 5, 1),
        ];
        assert_eq!(
            of(&page(RecordKind::Change, Some(3), rows)).as_deref(),
            Some("3 files changed: 1 new, 2 modified, +35 \u{2212}3 lines")
        );
    }

    /// Covers the case: groups name the largest.
    #[test]
    fn groups_name_the_largest() {
        let rows = vec![group("src", 7), group("docs", 2), group("tests", 3)];
        assert_eq!(
            of(&page(RecordKind::Group, None, rows)).as_deref(),
            Some("3 groups hold 12 records; the largest is src (7)")
        );
    }

    /// One group is named in the singular: `1 group holds 3 records`.
    #[test]
    fn one_group_holds_in_the_singular() {
        let rows = vec![group("src", 3)];
        assert_eq!(
            of(&page(RecordKind::Group, None, rows)).as_deref(),
            Some("1 group holds 3 records; the largest is src (3)")
        );
    }

    /// Covers the case: a page that was cut has no conclusion.
    #[test]
    fn a_page_that_was_cut_has_no_conclusion() {
        let rows = vec![group("src", 7), group("docs", 2)];
        assert_eq!(of(&page(RecordKind::Group, Some(40), rows)), None);
    }

    /// A hunk of a text comparison with the lines it holds.
    fn hunk(path: &str, lines: &[&str]) -> Record {
        let lines = lines.iter().map(|line| Value::from(*line)).collect();
        Record::new(RecordKind::Hunk)
            .with("path", Value::Path(path.to_owned()))
            .with("lines", Value::List(lines))
    }

    /// The statistics of one field as `summarize` gives them without groups.
    fn statistic_row(field: &str, count: i64, sum: Value) -> Record {
        Record::new(RecordKind::Summary)
            .with("field", Value::from(field))
            .with(COUNT, Value::Int(count))
            .with("sum", sum)
            .with("min", Value::Int(5))
            .with("max", Value::Int(15))
            .with("average", Value::Number(10.0))
    }

    /// The hunks of a comparison are counted with their files and lines.
    #[test]
    fn hunks_are_counted_with_the_files_and_the_lines() {
        let rows = vec![
            hunk("a.rs", &[" same", "+one", "+two", "-old"]),
            hunk("a.rs", &["+three", "\\ No newline at end of file"]),
            hunk("b.rs", &["-gone"]),
        ];
        assert_eq!(
            of(&page(RecordKind::Hunk, None, rows)).as_deref(),
            Some("3 hunks in 2 files: +3 \u{2212}2 lines")
        );
    }

    /// The statistics of a field give the total, the range and the average.
    #[test]
    fn statistics_of_fields_give_the_total_the_range_and_the_average() {
        let rows = vec![
            statistic_row("size", 3, Value::Int(30)),
            statistic_row("lines", 1, Value::Null),
        ];
        assert_eq!(
            of(&page(RecordKind::Summary, None, rows)).as_deref(),
            Some(
                "size: 3 values, 30 in total, 5 to 15, 10 on average; lines: 1 value, 5 to 15, 10 on average"
            )
        );
    }

    /// The statistics of groups, which start with the value of the group, have
    /// no sentence of their own.
    #[test]
    fn statistics_of_groups_have_no_statistics_sentence() {
        let row = Record::new(RecordKind::Summary)
            .with("extension", Value::from("rs"))
            .with("field", Value::from("size"))
            .with(COUNT, Value::Int(2));
        assert_eq!(of(&page(RecordKind::Summary, None, vec![row])), None);
    }

    /// Covers the case: statistics of a field have no conclusion.
    #[test]
    fn statistics_of_a_field_have_no_conclusion() {
        let row = group("src", 7).with("field", Value::from("size"));
        assert_eq!(of(&page(RecordKind::Summary, None, vec![row])), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
