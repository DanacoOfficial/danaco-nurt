// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-text::moved
// Responsibility:   Removal of the hunks that only move blocks of lines within a text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Removal of the hunks that only move blocks of lines within a text.
//!
//! A moved block is a run of at least [`MOVED_MIN_LINES`] consecutive removed
//! lines that appears as a run of consecutive added lines elsewhere in the
//! same difference. Lines are compared with all white space removed, a block of
//! blank lines is not a move, and each added line belongs to at most one block.
//! [`without_moved`] drops every hunk whose changed lines all belong to moved
//! blocks, the rule of `ignore_moved` of `git.diff`; a hunk that also holds
//! another change stays whole.

use std::collections::{HashMap, HashSet};

use crate::diff::{Hunk, LineKind};

/// Fewest lines of a moved block.
pub const MOVED_MIN_LINES: usize = 3;

/// Largest number of added lines with one key tried as the start of a moved
/// block; it bounds the work for keys that occur very often, such as a closing
/// brace.
const MOVED_MAX_CANDIDATES: usize = 128;

/// A changed line with its place.
#[derive(Debug, Clone)]
struct Located {
    key: String,
    hunk: usize,
    line: usize,
    run: usize,
}

/// Place of a changed line: the hunk and the line within it.
type Place = (usize, usize);

/// Returns the hunks without those that only move blocks of lines.
///
/// # Examples
///
/// ```
/// use nurt_text::diff::unified_diff;
/// use nurt_text::moved::without_moved;
///
/// let old = "a\nb\nc\nx1\nx2\nx3\nx4\nx5\nx6\nx7\nx8\n";
/// let new = "x1\nx2\nx3\nx4\nx5\nx6\nx7\nx8\na\nb\nc\n";
/// let hunks = unified_diff(old, new, 0, false);
/// assert!(!hunks.is_empty());
/// assert!(without_moved(hunks).is_empty());
/// ```
///
/// A hunk that also holds another change stays whole.
#[must_use]
pub fn without_moved(hunks: Vec<Hunk>) -> Vec<Hunk> {
    let (removed, added) = collect(&hunks);
    let moved = moved_places(&removed, &added);
    hunks
        .into_iter()
        .enumerate()
        .filter(|(index, hunk)| !only_moved(*index, hunk, &moved))
        .map(|(_, hunk)| hunk)
        .collect()
}

/// The changed lines of the hunks, removed and added apart, in order; the run
/// of a line numbers the consecutive lines of one kind.
fn collect(hunks: &[Hunk]) -> (Vec<Located>, Vec<Located>) {
    let mut removed = Vec::new();
    let mut added = Vec::new();
    let mut run = 0;
    for (hunk_index, hunk) in hunks.iter().enumerate() {
        let mut previous = LineKind::Context;
        for (line_index, line) in hunk.lines.iter().enumerate() {
            if line.kind != previous {
                run += 1;
                previous = line.kind;
            }
            let located = Located {
                key: line.text.chars().filter(|c| !c.is_whitespace()).collect(),
                hunk: hunk_index,
                line: line_index,
                run,
            };
            match line.kind {
                LineKind::Removed => removed.push(located),
                LineKind::Added => added.push(located),
                LineKind::Context => {}
            }
        }
    }
    (removed, added)
}

/// Places of the lines that belong to a moved block, on both sides.
fn moved_places(removed: &[Located], added: &[Located]) -> HashSet<Place> {
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, line) in added.iter().enumerate() {
        by_key.entry(line.key.as_str()).or_default().push(index);
    }
    let mut used = vec![false; added.len()];
    let mut places = HashSet::new();
    let mut index = 0;
    while index < removed.len() {
        let found = best_match(removed, index, added, &by_key, &used);
        let Some((start, length)) = found.filter(|(_, length)| *length >= MOVED_MIN_LINES) else {
            index += 1;
            continue;
        };
        let from = removed.get(index..index + length).unwrap_or_default();
        if from.iter().all(|line| line.key.is_empty()) {
            index += 1;
            continue;
        }
        for slot in used.get_mut(start..start + length).unwrap_or_default() {
            *slot = true;
        }
        let to = added.get(start..start + length).unwrap_or_default();
        places.extend(from.iter().chain(to).map(|line| (line.hunk, line.line)));
        index += length;
    }
    places
}

/// Start and length of the longest run of added lines that equals the run of
/// removed lines from `at`.
fn best_match(
    removed: &[Located],
    at: usize,
    added: &[Located],
    by_key: &HashMap<&str, Vec<usize>>,
    used: &[bool],
) -> Option<(usize, usize)> {
    let first = removed.get(at)?;
    let candidates = by_key.get(first.key.as_str())?;
    let mut best: Option<(usize, usize)> = None;
    for &start in candidates
        .iter()
        .filter(|&&start| !used.get(start).copied().unwrap_or(true))
        .take(MOVED_MAX_CANDIDATES)
    {
        let Some(start_line) = added.get(start) else {
            continue;
        };
        let mut length = 0;
        while let (Some(from), Some(to)) = (removed.get(at + length), added.get(start + length)) {
            let continues = length == 0 || (from.run == first.run && to.run == start_line.run);
            let taken = used.get(start + length).copied().unwrap_or(true);
            if !continues || taken || from.key != to.key {
                break;
            }
            length += 1;
        }
        if best.is_none_or(|(_, found)| length > found) {
            best = Some((start, length));
        }
    }
    best
}

/// Whether the hunk has changed lines and all of them are in moved blocks.
fn only_moved(index: usize, hunk: &Hunk, moved: &HashSet<Place>) -> bool {
    let mut changed = hunk
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.kind != LineKind::Context)
        .peekable();
    changed.peek().is_some() && changed.all(|(line, _)| moved.contains(&(index, line)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::unified_diff;

    /// Text of numbered lines `from..=to` with the prefix.
    fn lines(prefix: &str, from: usize, to: usize) -> String {
        (from..=to).map(|n| format!("{prefix}{n}\n")).collect()
    }

    /// A block moved within a file, without other changes, leaves no hunk.
    #[test]
    fn a_moved_block_leaves_no_hunk() {
        let block = lines("move", 1, 4);
        let old = format!("{block}{}", lines("keep", 1, 30));
        let new = format!("{}{block}", lines("keep", 1, 30));
        let hunks = unified_diff(&old, &new, 0, false);
        assert_eq!(hunks.len(), 2);
        assert!(without_moved(hunks).is_empty());
    }

    /// Moved lines compare without white space.
    #[test]
    fn white_space_is_ignored_when_lines_are_compared() {
        let old = format!("a b\nc d\ne f\n{}", lines("keep", 1, 30));
        let new = format!("{}a  b\n c d\ne f \n", lines("keep", 1, 30));
        let hunks = unified_diff(&old, &new, 0, false);
        assert!(!hunks.is_empty());
        assert!(without_moved(hunks).is_empty());
    }

    /// A hunk with a change that is not a move stays, with the moved block.
    #[test]
    fn a_real_change_keeps_its_hunk() {
        let block = lines("move", 1, 4);
        let old = format!("{block}{}", lines("keep", 1, 30));
        let new = format!("{}{block}changed\n", lines("keep", 1, 30));
        let hunks = unified_diff(&old, &new, 0, false);
        let kept = without_moved(hunks.clone());
        assert!(!kept.is_empty());
        assert!(kept.len() <= hunks.len());
    }

    /// A block shorter than the minimum, and a block of blank lines, are not
    /// moves.
    #[test]
    fn short_and_blank_blocks_are_not_moves() {
        let old = format!("one\ntwo\n{}", lines("keep", 1, 30));
        let new = format!("{}one\ntwo\n", lines("keep", 1, 30));
        assert!(!without_moved(unified_diff(&old, &new, 0, false)).is_empty());
        let old = format!("\n\n\n{}", lines("keep", 1, 30));
        let new = format!("{}\n\n\n", lines("keep", 1, 30));
        assert!(!without_moved(unified_diff(&old, &new, 0, false)).is_empty());
    }

    /// A text without a move keeps all its hunks.
    #[test]
    fn a_text_without_a_move_keeps_all_hunks() {
        let hunks = unified_diff("a\nb\nc\n", "a\nB\nc\n", 3, false);
        assert_eq!(without_moved(hunks.clone()), hunks);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
