// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::page_kinds
// Responsibility:   Splits a page of records of several kinds into one page per kind.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Splits a page of records of several kinds into one page per kind.
//!
//! A table has one set of columns. A page whose rows are of several kinds,
//! such as the preview of `code.rename` (the edits and the summary of the
//! plan), would give one table with the columns of every kind and most cells
//! empty, so the text of the report writes one table for each kind.

use nurt_contracts::report::RecordsPage;
use nurt_contracts::value::RecordKind;

/// The pages of the rows of `page`, one for each kind in the order the kinds
/// first appear, with the header on the first; `None` when every row has the
/// same kind.
pub(crate) fn by_kind(page: &RecordsPage) -> Option<Vec<RecordsPage>> {
    let first = page.rows.first()?.kind;
    if page.rows.iter().all(|row| row.kind == first) {
        return None;
    }
    let mut kinds: Vec<RecordKind> = Vec::new();
    for row in &page.rows {
        if !kinds.contains(&row.kind) {
            kinds.push(row.kind);
        }
    }
    let pages = kinds
        .into_iter()
        .enumerate()
        .map(|(index, kind)| RecordsPage {
            record_type: kind,
            header: page.header.clone().filter(|_| index == 0),
            rows: page
                .rows
                .iter()
                .filter(|row| row.kind == kind)
                .cloned()
                .collect(),
            ..page.clone()
        })
        .collect();
    Some(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_contracts::value::Record;

    /// Rows of one kind are not split.
    #[test]
    fn a_page_of_one_kind_is_not_split() {
        let page = RecordsPage {
            record_type: RecordKind::Entry,
            matched: None,
            header: None,
            rows: vec![
                Record::new(RecordKind::Entry),
                Record::new(RecordKind::Entry),
            ],
        };
        assert!(by_kind(&page).is_none());
    }

    /// Rows of two kinds give two pages, in the order of first appearance.
    #[test]
    fn a_page_of_two_kinds_gives_one_page_per_kind() {
        let page = RecordsPage {
            record_type: RecordKind::Entry,
            matched: None,
            header: None,
            rows: vec![
                Record::new(RecordKind::Entry),
                Record::new(RecordKind::Map),
                Record::new(RecordKind::Entry),
            ],
        };
        let pages = by_kind(&page).unwrap();
        let sizes: Vec<(RecordKind, usize)> = pages
            .iter()
            .map(|part| (part.record_type, part.rows.len()))
            .collect();
        assert_eq!(sizes, [(RecordKind::Entry, 2), (RecordKind::Map, 1)]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
