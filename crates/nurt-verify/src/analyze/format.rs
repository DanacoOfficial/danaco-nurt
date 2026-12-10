// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::analyze::format
// Responsibility:   Preview of a formatter run: the changed lines of a file.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Preview of a formatter run: the changed lines of a file.

/// Longest sample of changed lines per file.
pub(crate) const SAMPLE_LINES_MAX: usize = 200;

/// Largest product of line counts compared by the sample diff.
const DIFF_CELLS_MAX: usize = 4_000_000;

/// Lines changed by a formatter, as `-old` and `+new` lines in file order,
/// without context; at most `limit` lines. Lines are split at `\n` only, so a
/// change of the line ending is a change of the line; a carriage return at
/// the end of a line is shown as the two characters `\r`.
pub(crate) fn changed_lines(before: &str, after: &str, limit: usize) -> Vec<String> {
    let old: Vec<&str> = before.split('\n').collect();
    let new: Vec<&str> = after.split('\n').collect();
    let (prefix, suffix) = common_edges(&old, &new);
    let old = old.get(prefix..old.len() - suffix).unwrap_or_default();
    let new = new.get(prefix..new.len() - suffix).unwrap_or_default();
    if old.len().saturating_mul(new.len()) > DIFF_CELLS_MAX {
        return replaced(old, new, limit);
    }
    diff(old, new).into_iter().take(limit).collect()
}

/// Returns the numbers of lines that the old and new text share at the start and the end.
fn common_edges(old: &[&str], new: &[&str]) -> (usize, usize) {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let shorter = old.len().min(new.len()) - prefix;
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(shorter)
        .take_while(|(a, b)| a == b)
        .count();
    (prefix, suffix)
}

/// Returns the lines of the old text that the new text replaces.
fn replaced(old: &[&str], new: &[&str], limit: usize) -> Vec<String> {
    old.iter()
        .map(|line| format!("-{}", shown(line)))
        .chain(new.iter().map(|line| format!("+{}", shown(line))))
        .take(limit)
        .collect()
}

/// Line as shown in the preview: a final carriage return is made visible.
fn shown(line: &str) -> String {
    match line.strip_suffix('\r') {
        Some(text) => format!("{text}\\r"),
        None => line.to_owned(),
    }
}

/// Longest-common-subsequence diff of two short line lists.
fn diff(old: &[&str], new: &[&str]) -> Vec<String> {
    let width = new.len() + 1;
    let mut table = vec![0u32; (old.len() + 1) * width];
    let cell = |table: &[u32], row: usize, column: usize| {
        table.get(row * width + column).copied().unwrap_or(0)
    };
    for (i, old_line) in old.iter().enumerate().rev() {
        for (j, new_line) in new.iter().enumerate().rev() {
            let value = if old_line == new_line {
                cell(&table, i + 1, j + 1) + 1
            } else {
                cell(&table, i + 1, j).max(cell(&table, i, j + 1))
            };
            if let Some(slot) = table.get_mut(i * width + j) {
                *slot = value;
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut lines = Vec::new();
    while i < old.len() || j < new.len() {
        match (old.get(i), new.get(j)) {
            (Some(left), Some(right)) if left == right => {
                i += 1;
                j += 1;
            }
            (Some(left), _)
                if j == new.len() || cell(&table, i + 1, j) >= cell(&table, i, j + 1) =>
            {
                lines.push(format!("-{}", shown(left)));
                i += 1;
            }
            (_, Some(right)) => {
                lines.push(format!("+{}", shown(right)));
                j += 1;
            }
            _ => break,
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::changed_lines;

    /// Covers the case: lists removed and added lines in order.
    #[test]
    fn lists_removed_and_added_lines_in_order() {
        let lines = changed_lines("a\nb  \nc\n", "a\nb\nc\nd\n", 10);
        assert_eq!(lines, vec!["-b  ", "+b", "+d"]);
    }

    /// Covers the case: a change of the line ending alone is visible.
    #[test]
    fn a_change_of_the_line_ending_alone_is_visible() {
        let lines = changed_lines("a\r\nb\r\n", "a\nb\n", 10);
        assert_eq!(lines, vec!["-a\\r", "-b\\r", "+a", "+b"]);
        assert_eq!(changed_lines("a\n", "a", 10), vec!["-"]);
    }

    /// Covers the case: identical texts have no changes.
    #[test]
    fn identical_texts_have_no_changes() {
        assert!(changed_lines("a\nb\n", "a\nb\n", 10).is_empty());
    }

    /// Covers the case: limits the sample.
    #[test]
    fn limits_the_sample() {
        let lines = changed_lines("1\n2\n3\n", "x\ny\nz\n", 2);
        assert_eq!(lines.len(), 2);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
