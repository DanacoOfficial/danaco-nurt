// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::columns
// Responsibility:   Narrowing of the columns of a table of records to the budget of characters, so that rows of data are shown.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Narrowing of the columns of a table of records to the budget of
//! characters.
//!
//! A table with many columns can use the whole budget of a response with its
//! header, and the response is then a header without data. The columns are
//! narrowed from the end until the header and the first rows fit in the
//! budget; the columns that were left out are named in a note, and the call
//! option `fields` brings them back.

use nurt_contracts::value::Record;

use crate::facts::value_text;

/// Rows of data that must fit in the budget together with the header.
const ROWS_SHOWN: usize = 3;

/// Characters of the budget kept for the lines around the table: the header
/// of the report, the note of the omitted columns and the note of a cut text.
const RESERVED: usize = 200;

/// Gap between two columns.
const GAP: usize = 2;

/// Widest cell that counts when the room for the table is estimated; a longer
/// cell is shortened when the line is fitted to a terminal.
const CELL_LIMIT: usize = 80;

/// Columns of a table that fit in the budget, and the columns left out.
///
/// A `budget` of `0` is no limit, and the columns stay as they are; so does a
/// table of one column. At least the first column is kept.
pub(crate) fn fit<'a>(
    rows: &[Record],
    names: Vec<&'a str>,
    budget: usize,
) -> (Vec<&'a str>, Vec<&'a str>) {
    if budget == 0 || names.len() < 2 {
        return (names, Vec::new());
    }
    let room = budget.saturating_sub(RESERVED);
    let shown = rows.get(..ROWS_SHOWN).unwrap_or(rows);
    let mut count = names.len();
    while count > 1 && table_width(shown, names.get(..count).unwrap_or_default()) > room {
        count -= 1;
    }
    let omitted = names.get(count..).unwrap_or_default().to_vec();
    let mut kept = names;
    kept.truncate(count);
    (kept, omitted)
}

/// Characters of the header and of the first rows written with the columns.
fn table_width(rows: &[Record], names: &[&str]) -> usize {
    let widths: Vec<usize> = names
        .iter()
        .map(|name| {
            rows.iter()
                .map(|row| cell_width(row, name))
                .chain(std::iter::once(name.chars().count()))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = widths.iter().sum::<usize>() + GAP * names.len().saturating_sub(1) + 1;
    line * (rows.len() + 1)
}

/// Returns the display width of the cell, limited to the cell limit.
fn cell_width(row: &Record, name: &str) -> usize {
    row.get(name)
        .map_or(0, |value| value_text(value).chars().count().min(CELL_LIMIT))
}

#[cfg(test)]
mod tests {
    use nurt_contracts::value::{RecordKind, Value};

    use super::*;

    /// Creates a record with the columns used by the tests.
    fn row(prefix: &str) -> Record {
        let mut record = Record::new(RecordKind::Map);
        for index in 0..12 {
            record.set(
                &format!("column_{index}"),
                Value::Text(format!("{prefix}-value-of-the-column-{index}")),
            );
        }
        record
    }

    /// Returns the column names used by the tests.
    fn names() -> Vec<String> {
        (0..12).map(|index| format!("column_{index}")).collect()
    }

    /// Covers the case: a table that fits keeps every column.
    #[test]
    fn a_table_that_fits_keeps_every_column() {
        let rows = vec![row("a"), row("b")];
        let owned = names();
        let columns: Vec<&str> = owned.iter().map(String::as_str).collect();
        let (kept, omitted) = fit(&rows, columns.clone(), 100_000);
        assert_eq!(kept, columns);
        assert!(omitted.is_empty());
    }

    /// Covers the case: without a budget nothing is left out.
    #[test]
    fn without_a_budget_nothing_is_left_out() {
        let rows = vec![row("a")];
        let owned = names();
        let columns: Vec<&str> = owned.iter().map(String::as_str).collect();
        assert_eq!(fit(&rows, columns.clone(), 0).0, columns);
    }

    /// Covers the case: columns are left out from the end until the first rows fit.
    #[test]
    fn columns_are_left_out_from_the_end_until_the_first_rows_fit() {
        let rows = vec![row("a"), row("b"), row("c"), row("d")];
        let owned = names();
        let columns: Vec<&str> = owned.iter().map(String::as_str).collect();
        let (kept, omitted) = fit(&rows, columns.clone(), 700);
        assert!(!kept.is_empty() && kept.len() < columns.len());
        assert_eq!(kept, columns[..kept.len()]);
        assert_eq!(omitted, columns[kept.len()..]);
        assert!(table_width(&rows[..3], &kept) <= 500);
    }

    /// Covers the case: the first column is kept when no room is left.
    #[test]
    fn the_first_column_is_kept_when_no_room_is_left() {
        let rows = vec![row("a")];
        let owned = names();
        let columns: Vec<&str> = owned.iter().map(String::as_str).collect();
        let (kept, omitted) = fit(&rows, columns.clone(), 10);
        assert_eq!(kept, ["column_0"]);
        assert_eq!(omitted.len(), columns.len() - 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
