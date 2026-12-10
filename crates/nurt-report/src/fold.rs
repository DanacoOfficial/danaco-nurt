// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::fold
// Responsibility:   Folding of the changes made by a run into one line per directory.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Folding of the changes made by a run into one line per directory.
//!
//! A program such as `git init` creates dozens of files below one directory,
//! and listing each of them hides what the run did. The text of a run
//! therefore reports the files below one directory in one line, such as
//! `.git/ 42 files created`, in two cases:
//!
//! * the directory is an internal directory of a tool, named in
//!   [`TOOL_DIRECTORIES`], whatever the number of its files;
//! * at least [`FOLD_THRESHOLD`] changed files lie below the directory. The
//!   directory is the first directory below the working directory of the run;
//!   for a file outside the working directory it is the directory that holds
//!   the file.
//!
//! The full list stays in the format `json`, in the verbosity `detailed` and
//! in the other formats; only the format `text` at the verbosity `normal`
//! folds.

use nurt_contracts::record::{Change, ChangeAction};

use crate::facts::change_marker;
use crate::units::{format_size, plural};

/// Number of changed files below one directory from which the text of a run
/// reports the directory in one line instead of one line per file.
pub const FOLD_THRESHOLD: usize = 8;

/// Names of the internal directories of tools; the changed files below such a
/// directory are always reported in one line.
pub const TOOL_DIRECTORIES: [&str; 3] = [".git", ".hg", ".svn"];

/// The changes below one directory, reported in one line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoldedDirectory {
    /// Directory, relative to the working directory of the run when it lies
    /// below it, without the closing `/`.
    pub directory: String,
    /// Files created or linked.
    pub created: usize,
    /// Files modified, truncated or changed in their attributes.
    pub modified: usize,
    /// Files deleted.
    pub deleted: usize,
    /// Files renamed.
    pub renamed: usize,
    /// Sum of the sizes of the files after the change; of the size before for
    /// a deleted file.
    pub bytes: u64,
}

impl FoldedDirectory {
    /// Number of files in the line.
    #[must_use]
    pub fn files(&self) -> usize {
        self.created + self.modified + self.deleted + self.renamed
    }

    /// Counts of the actions as `(label, count)` pairs, those that occur.
    fn actions(&self) -> Vec<(&'static str, usize)> {
        [
            ("created", self.created),
            ("modified", self.modified),
            ("deleted", self.deleted),
            ("renamed", self.renamed),
        ]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .collect()
    }

    /// Marker of the line: that of the action when all files have the same
    /// one, `~` otherwise.
    #[must_use]
    pub fn marker(&self) -> &'static str {
        match self.actions().as_slice() {
            [("created", _)] => "+",
            [("deleted", _)] => "-",
            [("renamed", _)] => ">",
            _ => "~",
        }
    }

    /// The line: `.git/ 42 files created`, or `src/ 9 files 4 created, 5
    /// modified` when the actions differ.
    #[must_use]
    pub fn line(&self) -> String {
        let actions = self.actions();
        let what = match actions.as_slice() {
            [(label, _)] => (*label).to_owned(),
            many => many
                .iter()
                .map(|(label, count)| format!("{count} {label}"))
                .collect::<Vec<_>>()
                .join(", "),
        };
        format!(
            "{}/ {} {what}",
            self.directory,
            plural(self.files() as u64, "file", "files")
        )
    }

    /// The sum of the sizes as text.
    #[must_use]
    pub fn size(&self) -> String {
        format_size(self.bytes)
    }
}

/// Reports whether the name is the directory of a tool.
fn is_tool_directory(name: &str) -> bool {
    TOOL_DIRECTORIES.contains(&name)
}

/// The directory below which a change is folded, as an absolute path, and
/// whether it is folded whatever the number of files.
fn folding_directory(path: &str, base: Option<&str>) -> Option<(String, bool)> {
    let components: Vec<&str> = path.split('/').collect();
    if let Some(index) = components
        .iter()
        .enumerate()
        .skip(1)
        .find(|(index, name)| is_tool_directory(name) && *index + 1 < components.len())
        .map(|(index, _)| index)
    {
        return Some((components.get(..=index)?.join("/"), true));
    }
    if let Some(base) = base.map(|base| base.trim_end_matches('/')) {
        let relative = path.strip_prefix(base).and_then(|r| r.strip_prefix('/'));
        if let Some(relative) = relative {
            let first = relative.split('/').next().unwrap_or_default();
            return (relative.contains('/')).then(|| (format!("{base}/{first}"), false));
        }
    }
    let (parent, _) = path.rsplit_once('/')?;
    (!parent.is_empty()).then(|| (parent.to_owned(), false))
}

/// Returns the directory relative to the base when it lies within it.
fn shown_directory(directory: &str, base: Option<&str>) -> String {
    base.map(|base| base.trim_end_matches('/'))
        .and_then(|base| directory.strip_prefix(base))
        .and_then(|relative| relative.strip_prefix('/'))
        .unwrap_or(directory)
        .to_owned()
}

/// Returns the size of the change in bytes.
fn size_of(change: &Change) -> u64 {
    let size = match change.action {
        ChangeAction::Delete => change.size_before,
        _ => change.size_after,
    };
    size.map_or(0, |size| size.bytes())
}

/// Splits the changes of a run into those that stay in the list and the
/// directories that are reported in one line each.
///
/// `base` is the working directory of the run. The changes that stay keep
/// their order; the directories follow the order of their first change.
#[must_use]
pub fn fold_changes(changes: &[Change], base: Option<&str>) -> (Vec<Change>, Vec<FoldedDirectory>) {
    let keys: Vec<Option<(String, bool)>> = changes
        .iter()
        .map(|change| folding_directory(change.path.as_str(), base))
        .collect();
    let mut groups: Vec<(String, bool, Vec<usize>)> = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        let Some((directory, tool)) = key else {
            continue;
        };
        match groups.iter_mut().find(|group| &group.0 == directory) {
            Some(group) => group.2.push(index),
            None => groups.push((directory.clone(), *tool, vec![index])),
        }
    }
    groups.retain(|(_, tool, members)| *tool || members.len() >= FOLD_THRESHOLD);
    let mut folded_at = vec![false; changes.len()];
    let mut folded = Vec::with_capacity(groups.len());
    for (directory, _, members) in &groups {
        let mut line = FoldedDirectory {
            directory: shown_directory(directory, base),
            ..FoldedDirectory::default()
        };
        for &index in members {
            if let Some(slot) = folded_at.get_mut(index) {
                *slot = true;
            }
            let Some(change) = changes.get(index) else {
                continue;
            };
            line.bytes += size_of(change);
            match change_marker(change.action) {
                "+" => line.created += 1,
                "-" => line.deleted += 1,
                ">" => line.renamed += 1,
                _ => line.modified += 1,
            }
        }
        folded.push(line);
    }
    let kept = changes
        .iter()
        .zip(&folded_at)
        .filter(|(_, folded)| !**folded)
        .map(|(change, _)| change.clone())
        .collect();
    (kept, folded)
}

/// Count of one action in a folded directory.
type Counter = fn(&FoldedDirectory) -> usize;

/// Writes the counts of the markers of the changes that stay in the list and
/// of the folded directories: `+43 ~1`.
#[must_use]
pub(crate) fn marker_totals(changes: &[Change], folded: &[FoldedDirectory]) -> String {
    let counters: [(&str, Counter); 4] = [
        ("+", |line| line.created),
        ("~", |line| line.modified),
        ("-", |line| line.deleted),
        (">", |line| line.renamed),
    ];
    counters
        .into_iter()
        .filter_map(|(marker, count_of)| {
            let listed = changes
                .iter()
                .filter(|change| change_marker(change.action) == marker)
                .count();
            let count = listed + folded.iter().map(count_of).sum::<usize>();
            (count > 0).then(|| format!("{marker}{count}"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use nurt_contracts::value::Size;

    use super::*;

    /// Creates the change that creates a file of the size for the tests.
    fn created(path: &str, bytes: u64) -> Change {
        let mut change = Change::new(path, ChangeAction::Create);
        change.size_after = Some(Size::from_bytes(bytes));
        change
    }

    /// Returns the changes of a repository initialisation for the tests.
    fn git_init() -> Vec<Change> {
        let mut changes: Vec<Change> = (0..42)
            .map(|index| created(&format!("/home/user/repo/.git/objects/{index:02}/o"), 100))
            .collect();
        changes.push(created("/home/user/repo/notes.txt", 7));
        changes
    }

    /// Covers the case: folds the files of a tool directory into one line.
    #[test]
    fn folds_the_files_of_a_tool_directory_into_one_line() {
        let (kept, folded) = fold_changes(&git_init(), Some("/home/user/repo"));
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].path.as_str(), "/home/user/repo/notes.txt");
        assert_eq!(folded.len(), 1);
        assert_eq!(folded[0].line(), ".git/ 42 files created");
        assert_eq!(folded[0].marker(), "+");
        assert_eq!(folded[0].bytes, 4200);
    }

    /// Covers the case: a tool directory is one line even for one file.
    #[test]
    fn a_tool_directory_is_one_line_even_for_one_file() {
        let changes = vec![created("/home/user/repo/.git/HEAD", 23)];
        let (kept, folded) = fold_changes(&changes, Some("/home/user/repo"));
        assert!(kept.is_empty());
        assert_eq!(folded[0].line(), ".git/ 1 file created");
    }

    /// Covers the case: folds a directory from the threshold on.
    #[test]
    fn folds_a_directory_from_the_threshold_on() {
        let few: Vec<Change> = (0..FOLD_THRESHOLD - 1)
            .map(|index| created(&format!("/home/user/repo/src/a/f{index}.rs"), 1))
            .collect();
        assert_eq!(
            fold_changes(&few, Some("/home/user/repo")).0.len(),
            few.len()
        );
        let many: Vec<Change> = (0..FOLD_THRESHOLD)
            .map(|index| created(&format!("/home/user/repo/src/a/f{index}.rs"), 1))
            .collect();
        let (kept, folded) = fold_changes(&many, Some("/home/user/repo"));
        assert!(kept.is_empty());
        assert_eq!(folded[0].directory, "src");
        assert_eq!(folded[0].files(), FOLD_THRESHOLD);
    }

    /// Covers the case: files directly in the working directory stay listed.
    #[test]
    fn files_directly_in_the_working_directory_stay_listed() {
        let changes: Vec<Change> = (0..FOLD_THRESHOLD + 2)
            .map(|index| created(&format!("/home/user/repo/f{index}.rs"), 1))
            .collect();
        let (kept, folded) = fold_changes(&changes, Some("/home/user/repo"));
        assert_eq!(kept.len(), changes.len());
        assert!(folded.is_empty());
    }

    /// Covers the case: files outside the working directory fold by their directory.
    #[test]
    fn files_outside_the_working_directory_fold_by_their_directory() {
        let changes: Vec<Change> = (0..FOLD_THRESHOLD)
            .map(|index| created(&format!("/home/user/other/f{index}.rs"), 1))
            .collect();
        let (kept, folded) = fold_changes(&changes, Some("/home/user/repo"));
        assert!(kept.is_empty());
        assert_eq!(folded[0].directory, "/home/user/other");
    }

    /// Covers the case: mixed actions are counted and totalled.
    #[test]
    fn mixed_actions_are_counted_and_totalled() {
        let mut changes = vec![created("/home/user/repo/.git/a", 10)];
        let mut modified = Change::new("/home/user/repo/.git/b", ChangeAction::Modify);
        modified.size_after = Some(Size::from_bytes(5));
        changes.push(modified);
        let mut deleted = Change::new("/home/user/repo/.git/c", ChangeAction::Delete);
        deleted.size_before = Some(Size::from_bytes(3));
        changes.push(deleted);
        let (_, folded) = fold_changes(&changes, Some("/home/user/repo"));
        assert_eq!(
            folded[0].line(),
            ".git/ 3 files 1 created, 1 modified, 1 deleted"
        );
        assert_eq!(folded[0].marker(), "~");
        assert_eq!(folded[0].bytes, 18);
        assert_eq!(marker_totals(&[], &folded), "+1 ~1 -1");
    }

    /// Covers the case: counts markers of listed changes.
    #[test]
    fn counts_markers_of_listed_changes() {
        let changes = [
            Change::new("/a", ChangeAction::Create),
            Change::new("/b", ChangeAction::Modify),
            Change::new("/c", ChangeAction::Modify),
        ];
        assert_eq!(marker_totals(&changes, &[]), "+1 ~2");
    }

    /// Covers the case: totals add the folded files to the listed ones.
    #[test]
    fn totals_add_the_folded_files_to_the_listed_ones() {
        let (kept, folded) = fold_changes(&git_init(), Some("/home/user/repo"));
        assert_eq!(marker_totals(&kept, &folded), "+43");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
