// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::lookup
// Responsibility:   Name lookup helpers shared by the help and the description layers.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Name lookup helpers shared by the help and the description layers.

use nurt_contracts::error::{Error, ErrorCode};

/// Largest number of names listed in `expected`.
pub(crate) const MAX_EXPECTED: usize = 8;

/// Distance that is always tolerated: a name this far from the unknown one is
/// offered however short the unknown name is.
const MIN_OFFERED_DISTANCE: usize = 2;

/// Optimal string alignment distance: insertions, deletions, substitutions
/// and transpositions of adjacent characters.
pub(crate) fn distance(left: &str, right: &str) -> usize {
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    let mut rows = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    let cell = |rows: &[Vec<usize>], row: usize, column: usize| {
        rows.get(row)
            .and_then(|cells| cells.get(column))
            .copied()
            .unwrap_or(0)
    };
    for (i, row) in rows.iter_mut().enumerate() {
        if let Some(first) = row.first_mut() {
            *first = i;
        }
    }
    if let Some(first_row) = rows.first_mut() {
        for (j, cell) in first_row.iter_mut().enumerate() {
            *cell = j;
        }
    }
    for (i, left_char) in a.iter().enumerate() {
        for (j, right_char) in b.iter().enumerate() {
            let (row, column) = (i + 1, j + 1);
            let cost = usize::from(left_char != right_char);
            let mut best = (cell(&rows, i, column) + 1)
                .min(cell(&rows, row, j) + 1)
                .min(cell(&rows, i, j) + cost);
            if i > 0 && j > 0 && b.get(j - 1) == Some(left_char) && a.get(i - 1) == Some(right_char)
            {
                best = best.min(cell(&rows, i - 1, j - 1) + 1);
            }
            if let Some(slot) = rows.get_mut(row).and_then(|cells| cells.get_mut(column)) {
                *slot = best;
            }
        }
    }
    cell(&rows, a.len(), b.len())
}

/// Up to `limit` candidates nearest to `name`, nearest first, ties in
/// alphabetical order. Candidates that start with `name` are always near.
pub(crate) fn nearest(name: &str, candidates: &[String], limit: usize) -> Vec<String> {
    let lower = name.to_lowercase();
    let reach = (lower.chars().count() / 2).max(MIN_OFFERED_DISTANCE);
    let mut scored: Vec<(usize, &String)> = candidates
        .iter()
        .filter_map(|candidate| {
            let folded = candidate.to_lowercase();
            let near = distance(&lower, &folded);
            (near <= reach || folded.starts_with(&lower)).then_some((near, candidate))
        })
        .collect();
    scored.sort();
    scored.dedup();
    scored
        .into_iter()
        .take(limit)
        .map(|(_, candidate)| candidate.clone())
        .collect()
}

/// Detail of an unknown-name error that names the kind of the thing looked
/// up (`command`, `group`, `guide`, `help topic`, ...), so that a translation
/// can say what is unknown instead of repeating the generic meaning of the
/// code.
pub(crate) const SUBJECT_DETAIL: &str = "subject";

/// Error for a name that is not known: `E_UNKNOWN_NAME` with the nearest
/// names in `expected` and the kind of the name in the detail
/// [`SUBJECT_DETAIL`].
pub(crate) fn unknown(what: &str, name: &str, candidates: &[String]) -> Error {
    let expected = nearest(name, candidates, MAX_EXPECTED);
    Error::new(
        ErrorCode::UnknownName,
        format!("no {what} named {name}; choose a name from expected or run help for the list"),
    )
    .with_found(name)
    .with_expected(serde_json::json!(expected))
    .with_detail(SUBJECT_DETAIL, serde_json::json!(what))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Converts the list of names into owned texts.
    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// Covers the case: transposition costs one edit.
    #[test]
    fn transposition_costs_one_edit() {
        assert_eq!(distance("remvoe", "remove"), 1);
        assert_eq!(distance("find", "fnid"), 1);
    }

    /// Covers the case: distance of equal names is zero.
    #[test]
    fn distance_of_equal_names_is_zero() {
        assert_eq!(distance("list", "list"), 0);
        assert_eq!(distance("", "abc"), 3);
    }

    /// Covers the case: nearest orders by distance then name.
    #[test]
    fn nearest_orders_by_distance_then_name() {
        let found = nearest("serach", &names(&["search", "sort", "info"]), 8);
        assert_eq!(found, ["search"]);
    }

    /// Covers the case: nearest is limited.
    #[test]
    fn nearest_is_limited() {
        let candidates = names(&["aa1", "aa2", "aa3", "aa4"]);
        assert_eq!(nearest("aa", &candidates, 2).len(), 2);
    }

    /// Covers the case: prefix of a name is near.
    #[test]
    fn prefix_of_a_name_is_near() {
        let found = nearest("git.s", &names(&["git.status", "git.stash", "list"]), 8);
        assert_eq!(found, ["git.stash", "git.status"]);
    }

    /// Covers the case: unknown name error lists expected.
    #[test]
    fn unknown_name_error_lists_expected() {
        let error = unknown("group", "documnts", &names(&["documents", "text"]));
        assert_eq!(error.code(), ErrorCode::UnknownName);
        assert_eq!(error.expected, Some(serde_json::json!(["documents"])));
        assert_eq!(error.found.as_deref(), Some("documnts"));
        assert_eq!(error.details[SUBJECT_DETAIL], serde_json::json!("group"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
