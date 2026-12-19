// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::merge
// Responsibility:   Three-way merge that undoes the changes of one operation inside the current text.
// Dependencies:     similar
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Three-way merge that undoes the changes of one operation inside the
//! current text of a file.
//!
//! The merge has three inputs: the content before the operation, the content
//! after the operation (the common ancestor) and the content now. The lines
//! the operation changed are put back to their previous text; the lines that
//! changed afterwards stay as they are. A change made afterwards that touches a
//! line the operation changed cannot be separated from it; the merge then
//! names those lines of the current content and changes nothing.

use std::ops::Range;

use nurt_contracts::log::{HunkInfo, HunkSide};
use similar::{Algorithm, DiffTag, capture_diff_slices};

/// Largest content the merge accepts per input, in bytes.
const MAX_BYTES: usize = 8 * 1024 * 1024;

/// Result of [`undo_changes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Merge {
    /// The content with the changes of the operation undone and every later
    /// change kept.
    Merged(Vec<u8>),
    /// Later changes touch the changes of the operation: the lines of the
    /// current content, first and last, counted from 1.
    Overlap(Vec<(usize, usize)>),
    /// An input is not text (binary, not UTF-8) or too large to merge.
    NotText,
}

/// One changed range: the lines `old` of the ancestor become the lines `new`
/// of the other side.
#[derive(Debug, Clone)]
struct Hunk {
    old: Range<usize>,
    new: Range<usize>,
}

/// The lines of `range` in `lines`; none when the range lies outside them.
fn span<'a, 'b>(lines: &'b [&'a str], range: &Range<usize>) -> &'b [&'a str] {
    lines.get(range.clone()).unwrap_or_default()
}

/// Result of [`undo_changes_with_hunks`]: the merge and, when it merged, the
/// hunks of the operation that it undid and the later hunks that it kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Detailed {
    /// The merge.
    pub(crate) merge: Merge,
    /// Hunks of the operation, undone.
    pub(crate) undone: Vec<HunkInfo>,
    /// Later hunks, kept.
    pub(crate) kept: Vec<HunkInfo>,
}

/// Undoes the changes that turned `before` into `after` inside `current`.
#[cfg(test)]
pub(crate) fn undo_changes(before: &[u8], after: &[u8], current: &[u8]) -> Merge {
    undo_changes_with_hunks(before, after, current).merge
}

/// Undoes the changes that turned `before` into `after` inside `current` and
/// names the hunks undone and kept.
pub(crate) fn undo_changes_with_hunks(before: &[u8], after: &[u8], current: &[u8]) -> Detailed {
    let plain = |merge| Detailed {
        merge,
        undone: Vec::new(),
        kept: Vec::new(),
    };
    let (Some(before), Some(after), Some(current)) = (text(before), text(after), text(current))
    else {
        return plain(Merge::NotText);
    };
    let before = lines(before);
    let after = lines(after);
    let current = lines(current);
    let ours = hunks(&after, &before);
    let theirs = hunks(&after, &current);
    let mut overlap = Vec::new();
    let mut kept = Vec::new();
    for later in &theirs {
        let touching = ours.iter().find(|op| touches(&op.old, &later.old));
        match touching {
            None => kept.push(later.clone()),
            Some(op)
                if op.old == later.old && span(&before, &op.new) == span(&current, &later.new) => {}
            Some(_) => overlap.push((later.new.start + 1, later.new.end.max(later.new.start + 1))),
        }
    }
    if !overlap.is_empty() {
        return plain(Merge::Overlap(overlap));
    }
    let mut chosen: Vec<(Hunk, &[&str], HunkSide)> = ours
        .iter()
        .map(|hunk| (hunk.clone(), span(&before, &hunk.new), HunkSide::Operation))
        .chain(
            kept.iter()
                .map(|hunk| (hunk.clone(), span(&current, &hunk.new), HunkSide::Later)),
        )
        .collect();
    chosen.sort_by_key(|(hunk, _, _)| (hunk.old.start, hunk.old.end));
    let mut merged = String::new();
    let mut written = 0;
    let mut position = 0;
    let mut detailed = plain(Merge::NotText);
    for (hunk, replacement, side) in chosen {
        let unchanged = after.get(position..hunk.old.start).unwrap_or_default();
        written += unchanged.len();
        merged.extend(unchanged.iter().copied());
        let info = hunk_info(&hunk, written, replacement.len(), side);
        match side {
            HunkSide::Operation => detailed.undone.push(info),
            HunkSide::Later => detailed.kept.push(info),
        }
        written += replacement.len();
        merged.extend(replacement.iter().copied());
        position = hunk.old.end;
    }
    merged.extend(after.get(position..).unwrap_or_default().iter().copied());
    detailed.merge = Merge::Merged(merged.into_bytes());
    detailed
}

/// Describes a hunk placed in the merged content after `written` lines.
fn hunk_info(hunk: &Hunk, written: usize, added: usize, side: HunkSide) -> HunkInfo {
    let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    HunkInfo {
        base_lines: (count(hunk.old.start + 1), count(hunk.old.end)),
        result_lines: (count(written + 1), count(written + added)),
        added: count(added),
        removed: count(hunk.old.len()),
        side,
    }
}

/// Number of lines that `current` changed against `after`; `None` when either
/// is not text.
pub(crate) fn changed_lines(after: &[u8], current: &[u8]) -> Option<usize> {
    let (after, current) = (text(after)?, text(current)?);
    Some(
        hunks(&lines(after), &lines(current))
            .iter()
            .map(|hunk| hunk.old.len().max(hunk.new.len()))
            .sum(),
    )
}

/// Returns the content as text when it is small and contains no null byte.
fn text(bytes: &[u8]) -> Option<&str> {
    if bytes.len() > MAX_BYTES || bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// Splits the text into lines that keep their line endings.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Returns the hunks that turn the old lines into the new lines.
fn hunks(old: &[&str], new: &[&str]) -> Vec<Hunk> {
    capture_diff_slices(Algorithm::Myers, old, new)
        .iter()
        .map(similar::DiffOp::as_tag_tuple)
        .filter(|(tag, _, _)| *tag != DiffTag::Equal)
        .map(|(_, old, new)| Hunk { old, new })
        .collect()
}

/// Whether two changed ranges of the ancestor cannot be applied independently:
/// they share a line, one inserts inside the lines the other changes, or both
/// insert at the same place. Ranges that only touch, such as a change of the
/// last line and lines appended after it, do not overlap.
fn touches(a: &Range<usize>, b: &Range<usize>) -> bool {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => a.start == b.start,
        (true, false) => b.start < a.start && a.start < b.end,
        (false, true) => a.start < b.start && b.start < a.end,
        (false, false) => a.start < b.end && b.start < a.end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8\n";

    /// Merges the changes between the two versions into the current text.
    fn merged(before: &str, after: &str, current: &str) -> String {
        match undo_changes(before.as_bytes(), after.as_bytes(), current.as_bytes()) {
            Merge::Merged(bytes) => String::from_utf8(bytes).unwrap(),
            other => panic!("not merged: {other:?}"),
        }
    }

    /// Covers the case: later changes of other lines are kept.
    #[test]
    fn later_changes_of_other_lines_are_kept() {
        let after = "l1\nl2\nl3\nOP4\nl5\nl6\nl7\nl8\n";
        let current = "LATE1\nl2\nl3\nOP4\nl5\nl6\nl7\nLATE8\n";
        assert_eq!(
            merged(BASE, after, current),
            "LATE1\nl2\nl3\nl4\nl5\nl6\nl7\nLATE8\n"
        );
    }

    /// Covers the case: an unchanged file returns to the content before.
    #[test]
    fn an_unchanged_file_returns_to_the_content_before() {
        let after = "l1\nOP2\nl3\nl4\nl5\nl6\nl7\nl8\n";
        assert_eq!(merged(BASE, after, after), BASE);
    }

    /// Covers the case: insertions and deletions of the operation are reversed in place.
    #[test]
    fn insertions_and_deletions_of_the_operation_are_reversed_in_place() {
        let after = "l1\nl3\nl4\nNEW\nl5\nl6\nl7\nl8\n";
        let current = "l1\nl3\nl4\nNEW\nl5\nl6\nl7\nl8\nTAIL\n";
        assert_eq!(merged(BASE, after, current), format!("{BASE}TAIL\n"));
    }

    /// Covers the case: a later change of a changed line is reported with its current lines.
    #[test]
    fn a_later_change_of_a_changed_line_is_reported_with_its_current_lines() {
        let after = "l1\nl2\nl3\nOP4\nl5\nl6\nl7\nl8\n";
        let current = "l1\nl2\nl3\nOP4 edited\nl5\nl6\nl7\nl8\n";
        assert_eq!(
            undo_changes(BASE.as_bytes(), after.as_bytes(), current.as_bytes()),
            Merge::Overlap(vec![(4, 4)])
        );
    }

    /// Covers the case: changes that only touch are independent.
    #[test]
    fn changes_that_only_touch_are_independent() {
        let after = "l1\nOP2\nl3\n";
        assert_eq!(
            merged("l1\nl2\nl3\n", after, "l1\nOP2\nLATE3\n"),
            "l1\nl2\nLATE3\n"
        );
        assert_eq!(
            merged("l1\nl2\nl3\n", after, "l1\nOP2\nl3\nTAIL\n"),
            "l1\nl2\nl3\nTAIL\n"
        );
    }

    /// Covers the case: insertions at the same place overlap.
    #[test]
    fn insertions_at_the_same_place_overlap() {
        let before = "l1\nX\nl2\n";
        let after = "l1\nl2\n";
        let current = "l1\nLATE\nl2\n";
        assert_eq!(
            undo_changes(before.as_bytes(), after.as_bytes(), current.as_bytes()),
            Merge::Overlap(vec![(2, 2)])
        );
    }

    /// Covers the case: a change that already reverted the line is not an overlap.
    #[test]
    fn a_change_that_already_reverted_the_line_is_not_an_overlap() {
        let after = "l1\nOP\nl3\n";
        let current = "l1\nl2\nl3\n";
        assert_eq!(merged("l1\nl2\nl3\n", after, current), "l1\nl2\nl3\n");
    }

    /// Covers the case: binary and invalid text are not merged.
    #[test]
    fn binary_and_invalid_text_are_not_merged() {
        assert_eq!(undo_changes(b"a\0b", b"a\0c", b"a\0c"), Merge::NotText);
        assert_eq!(undo_changes(b"a", b"b", &[0xff, 0xfe]), Merge::NotText);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
