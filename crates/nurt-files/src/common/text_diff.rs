// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::text_diff
// Responsibility:   Difference of the text of a file before and after a change, written into the `change` record.
// Dependencies:     nurt_contracts, nurt_text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Difference of the text of a file before and after a change, written into
//! the `change` record.
//!
//! `edit`, `write` over an existing file and `convert` show the difference of
//! their change in the same form: the hunks, at most the configured number of
//! them, and the numbers of the lines added and removed in the whole
//! difference.

use nurt_contracts::fs::AbsPath;
use nurt_contracts::record::{Change, Hunk};
use nurt_text::diff::unified_diff;

use super::path::path_field;

/// Lines of context around every hunk of the difference.
const DIFF_CONTEXT: usize = 3;

/// Difference of a change of a text: the hunks that are shown and the counts
/// of the whole difference.
#[derive(Debug, Clone, PartialEq)]
pub struct TextDiff {
    /// Hunks of the difference, at most the number that was asked for.
    pub hunks: Vec<Hunk>,
    /// Number of lines added.
    pub added: u64,
    /// Number of lines removed.
    pub removed: u64,
}

impl TextDiff {
    /// Difference between `old` and `new` of the file `path`, with at most
    /// `max_hunks` hunks.
    #[must_use]
    pub fn between(path: &AbsPath, old: &str, new: &str, max_hunks: usize) -> Self {
        let hunks = unified_diff(old, new, DIFF_CONTEXT, false);
        let (added, removed) = hunks.iter().fold((0, 0), |(added, removed), hunk| {
            let (plus, minus) = hunk.counts();
            (added + plus, removed + minus)
        });
        let path = path_field(path);
        let shown = hunks
            .iter()
            .take(max_hunks)
            .map(|hunk| Hunk {
                path: path.clone(),
                old_start: count(hunk.old_start),
                old_len: count(hunk.old_len),
                new_start: count(hunk.new_start),
                new_len: count(hunk.new_len),
                lines: hunk.prefixed_lines(),
                header: hunk.header.clone(),
                ..Hunk::default()
            })
            .collect();
        Self {
            hunks: shown,
            added: count(added),
            removed: count(removed),
        }
    }

    /// Writes the difference into `change`: `diff`, `added` and `removed`.
    pub fn write_into(self, change: &mut Change) {
        change.added = Some(self.added);
        change.removed = Some(self.removed);
        change.diff = Some(self.hunks);
    }
}

/// Converts a count of lines to the width of the records.
fn count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use nurt_contracts::fs::AbsPath;
    use nurt_contracts::record::ChangeAction;

    use super::*;

    /// A changed line is one hunk with the counts of the whole difference.
    #[test]
    fn a_changed_line_is_one_hunk_with_the_counts() {
        let path = AbsPath::for_test("/srv/a.txt");
        let diff = TextDiff::between(&path, "a\nb\n", "a\nc\n", 10);
        assert_eq!((diff.added, diff.removed), (1, 1));
        assert_eq!(diff.hunks.len(), 1);
        assert_eq!(diff.hunks[0].lines, [" a", "-b", "+c"]);
    }

    /// Only `max_hunks` hunks are kept and the counts stay those of all of them.
    #[test]
    fn the_hunks_are_limited_and_the_counts_are_not() {
        let path = AbsPath::for_test("/srv/a.txt");
        let filler = "x\n".repeat(20);
        let diff = TextDiff::between(
            &path,
            &format!("1\n{filler}2\n"),
            &format!("a\n{filler}b\n"),
            1,
        );
        assert_eq!(diff.hunks.len(), 1);
        assert_eq!((diff.added, diff.removed), (2, 2));
    }

    /// The difference lands in the fields of the `change` record.
    #[test]
    fn the_difference_is_written_into_the_change() {
        let path = AbsPath::for_test("/srv/a.txt");
        let mut change = Change::new(path_field(&path), ChangeAction::Modify);
        TextDiff::between(&path, "a\n", "b\n", 10).write_into(&mut change);
        assert_eq!((change.added, change.removed), (Some(1), Some(1)));
        assert_eq!(change.diff.map(|diff| diff.len()), Some(1));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
