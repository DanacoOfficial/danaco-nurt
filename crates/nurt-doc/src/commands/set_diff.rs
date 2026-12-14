// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::commands::set_diff
// Responsibility:   Difference of the text of a document before and after a change of `set` and `remove`.
// Dependencies:     nurt_contracts, nurt_text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Difference of the text of a document before and after a change of `set`
//! and `remove`, written into the `change` record like the difference of
//! `edit`.

use nurt_contracts::record::Hunk;
use nurt_contracts::value::Path;
use nurt_text::diff::unified_diff;

/// Lines of context around every hunk of the difference.
const DIFF_CONTEXT: usize = 3;

/// Difference of a change of a document: the hunks, at most `max_hunks`, and
/// the numbers of added and removed lines of the whole difference.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TextDiff {
    /// Hunks of the difference.
    pub(super) hunks: Vec<Hunk>,
    /// Number of lines added.
    pub(super) added: u64,
    /// Number of lines removed.
    pub(super) removed: u64,
}

/// Difference between `before` and `after` of the file `path`, with at most
/// `max_hunks` hunks; `None` when either side is not valid UTF-8, because a
/// document in another encoding has no line difference to show.
pub(super) fn text_diff(
    path: &str,
    before: &[u8],
    after: &[u8],
    max_hunks: usize,
) -> Option<TextDiff> {
    let old = std::str::from_utf8(before).ok()?;
    let new = std::str::from_utf8(after).ok()?;
    let hunks = unified_diff(old, new, DIFF_CONTEXT, false);
    let (added, removed) = hunks.iter().fold((0, 0), |(added, removed), hunk| {
        let (plus, minus) = hunk.counts();
        (added + plus, removed + minus)
    });
    let shown = hunks
        .iter()
        .take(max_hunks)
        .map(|hunk| Hunk {
            path: Path::new(path.to_owned()),
            old_start: count(hunk.old_start),
            old_len: count(hunk.old_len),
            new_start: count(hunk.new_start),
            new_len: count(hunk.new_len),
            lines: hunk.prefixed_lines(),
            header: hunk.header.clone(),
            ..Hunk::default()
        })
        .collect();
    Some(TextDiff {
        hunks: shown,
        added: count(added),
        removed: count(removed),
    })
}

/// Converts a count of lines to the width of the records.
fn count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A changed value is one hunk with the counts of the whole difference.
    #[test]
    fn a_changed_value_is_one_hunk_with_its_counts() {
        let diff = text_diff("/srv/app.toml", b"a = 1\nb = 2\n", b"a = 1\nb = 3\n", 10).unwrap();
        assert_eq!((diff.added, diff.removed), (1, 1));
        assert_eq!(diff.hunks.len(), 1);
        assert_eq!(diff.hunks[0].lines, [" a = 1", "-b = 2", "+b = 3"]);
    }

    /// A document that is not UTF-8 has no difference to show.
    #[test]
    fn a_document_that_is_not_utf8_has_no_difference() {
        assert!(text_diff("/srv/app.toml", &[0xff, 0xfe], b"a = 1\n", 10).is_none());
    }

    /// Only `max_hunks` hunks are kept, and the counts stay those of all.
    #[test]
    fn the_hunks_are_limited_and_the_counts_are_not() {
        let filler = "x\n".repeat(20);
        let old = format!("1\n{filler}2\n");
        let new = format!("a\n{filler}b\n");
        let diff = text_diff("/srv/f", old.as_bytes(), new.as_bytes(), 1).unwrap();
        assert_eq!(diff.hunks.len(), 1);
        assert_eq!((diff.added, diff.removed), (2, 2));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
