// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::conclusion
// Responsibility:   The one-sentence conclusion of a result that lists changes or groups.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The one-sentence conclusion of a result that lists changes or groups.
//!
//! The first line of a result that holds the changes of a comparison
//! (`git.diff`, a comparison of directories) or the groups of `group` and
//! `summarize` ends with a sentence that answers the question before the
//! records do: how many files changed and how, or how many groups there are
//! and which is the largest. The sentence is a function of the rows alone and
//! is written only when the page holds the whole result, because the sum of a
//! page that was cut says nothing true about the result.

use nurt_contracts::report::RecordsPage;
use nurt_contracts::value::{Record, RecordKind};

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
        RecordKind::Group | RecordKind::Summary => groups(&page.rows),
        _ => None,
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
            .find(|(name, _)| name.to_string() != COUNT)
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

    fn change(path: &str, action: &str, added: i64, removed: i64) -> Record {
        Record::new(RecordKind::Change)
            .with("path", Value::Path(path.to_owned()))
            .with("action", Value::Enum(action.to_owned()))
            .with("added", Value::Int(added))
            .with("removed", Value::Int(removed))
    }

    fn group(key: &str, count: i64) -> Record {
        Record::new(RecordKind::Group)
            .with("key", Value::from(key))
            .with(COUNT, Value::Int(count))
    }

    fn page(kind: RecordKind, matched: Option<u64>, rows: Vec<Record>) -> RecordsPage {
        RecordsPage {
            record_type: kind,
            matched,
            header: None,
            rows,
        }
    }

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

    #[test]
    fn a_page_that_was_cut_has_no_conclusion() {
        let rows = vec![group("src", 7), group("docs", 2)];
        assert_eq!(of(&page(RecordKind::Group, Some(40), rows)), None);
    }

    #[test]
    fn statistics_of_a_field_have_no_conclusion() {
        let row = group("src", 7).with("field", Value::from("size"));
        assert_eq!(of(&page(RecordKind::Summary, None, vec![row])), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
