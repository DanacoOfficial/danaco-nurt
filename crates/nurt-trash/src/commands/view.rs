// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::view
// Responsibility:   Net changes of a session with their line counts and differences, shared by the stages of the session commands.
// Dependencies:     nurt_contracts, globset, similar
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Net changes of a session with their line counts and differences, shared
//! by the stages of the session commands.
//!
//! The log gives, for every file the session changed, the content before
//! the first operation and the current content. This module turns the pair
//! into the number of lines added and removed and, on request, into one
//! unified difference for the file; the difference is between the first
//! content and the current one, not a sequence of the differences of the
//! operations.

use globset::{Glob, GlobBuilder, GlobMatcher};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{
    LogStore, OpId, SessionChange, SessionChangeKind, SessionChangesQuery, SessionId,
};
use nurt_contracts::record::{Hunk, HunkStatus, NO_NEWLINE_MARKER};
use nurt_contracts::value::{Bytes, Path};
use similar::{ChangeTag, TextDiff};

use super::{Point, resolve_point};
use crate::session::MAX_CONTENT_BYTES;

/// Unchanged lines shown around a change in a difference.
const CONTEXT_LINES: usize = 3;

/// Selection of the files of a session.
#[derive(Debug, Clone, Default)]
pub(super) struct Selection {
    /// Point after which operations are taken into account.
    pub(super) since: Option<Point>,
    /// File or directory the files must lie in.
    pub(super) path: Option<AbsPath>,
    /// Pattern the path of a file must match.
    pub(super) glob: Option<String>,
    /// Build the differences, not only the counts.
    pub(super) hunks: bool,
}

/// Net change of one file with the facts computed from its content.
#[derive(Debug, Clone)]
pub(super) struct FileView {
    /// The change as the log reports it.
    pub(super) change: SessionChange,
    /// Lines added and removed; `None` when the content is binary, too large
    /// or not kept.
    pub(super) counts: Option<(u64, u64)>,
    /// The content is not text.
    pub(super) binary: bool,
    /// A side of the comparison is larger than the limit for reading.
    pub(super) too_large: bool,
    /// Difference between the content before the first operation and the
    /// current one; empty unless requested and the content is text.
    pub(super) hunks: Vec<Hunk>,
}

/// Net changes of the files of one session.
#[derive(Debug, Clone)]
pub(super) struct SessionView {
    /// Session.
    pub(super) session: SessionId,
    /// Operation after which the operations were taken into account.
    pub(super) after: Option<OpId>,
    /// Operations of the session taken into account, oldest first.
    pub(super) operations: Vec<OpId>,
    /// Operations of the range that no longer hold their data.
    pub(super) expired: Vec<OpId>,
    /// Files, ordered by path.
    pub(super) files: Vec<FileView>,
}

/// Matcher of the `glob` parameter. A pattern without a separator matches the
/// name of a file at any depth, as `*.rs` does in a directory listing.
fn matcher(pattern: &str) -> Result<GlobMatcher> {
    let full = if pattern.contains('/') || pattern.contains('\\') {
        pattern.to_owned()
    } else {
        format!("**/{pattern}")
    };
    GlobBuilder::new(&full)
        .literal_separator(true)
        .build()
        .map(|glob: Glob| glob.compile_matcher())
        .map_err(|error| {
            Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`glob` `{pattern}` is not a valid pattern: {}",
                    error.kind()
                ),
            )
        })
}

/// Text of a content: `None` for binary content (a zero byte or bytes that
/// are not UTF-8).
pub(super) fn as_text(bytes: &[u8]) -> Option<&str> {
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// Lines added and removed from `old` to `new`, and the hunks of the
/// difference when `with_hunks`.
pub(super) fn compare(
    path: &str,
    raw_path: Option<Bytes>,
    old: &str,
    new: &str,
    status: HunkStatus,
    with_hunks: bool,
) -> (u64, u64, Vec<Hunk>) {
    let diff = TextDiff::from_lines(old, new);
    let mut added = 0u64;
    let mut removed = 0u64;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    if !with_hunks {
        return (added, removed, Vec::new());
    }
    let mut hunks = Vec::new();
    for (number, group) in diff.grouped_ops(CONTEXT_LINES).iter().enumerate() {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        let old_range = first.old_range().start..last.old_range().end;
        let new_range = first.new_range().start..last.new_range().end;
        let mut lines = Vec::new();
        for op in group {
            for change in diff.iter_changes(op) {
                let prefix = match change.tag() {
                    ChangeTag::Insert => '+',
                    ChangeTag::Delete => '-',
                    ChangeTag::Equal => ' ',
                };
                let value = change.value();
                let text = value.strip_suffix('\n').unwrap_or(value);
                lines.push(format!("{prefix}{text}"));
                if !value.ends_with('\n') {
                    lines.push(NO_NEWLINE_MARKER.to_owned());
                }
            }
        }
        let start = |range: &std::ops::Range<usize>| {
            let start = u64::try_from(range.start).unwrap_or(u64::MAX);
            if range.is_empty() { start } else { start + 1 }
        };
        let length =
            |range: &std::ops::Range<usize>| u64::try_from(range.len()).unwrap_or(u64::MAX);
        hunks.push(Hunk {
            path: Path::from(path),
            raw_path: raw_path.clone(),
            old_start: start(&old_range),
            old_len: length(&old_range),
            new_start: start(&new_range),
            new_len: length(&new_range),
            lines,
            id: Some(format!("{path}#{}", number + 1)),
            status: Some(status),
            ..Hunk::default()
        });
    }
    (added, removed, hunks)
}

/// Facts computed from the content of one change.
pub(super) fn analyse(change: &SessionChange, with_hunks: bool) -> FileView {
    let mut view = FileView {
        change: change.clone(),
        counts: None,
        binary: false,
        too_large: change
            .size_before
            .into_iter()
            .chain(change.size_after)
            .any(|size| size > MAX_CONTENT_BYTES),
        hunks: Vec::new(),
    };
    if change.directory {
        return view;
    }
    let empty: &[u8] = b"";
    let before = match change.kind {
        SessionChangeKind::Create => Some(empty),
        _ => change.content_before.as_deref(),
    };
    let after = match change.kind {
        SessionChangeKind::Delete => Some(empty),
        _ => change.content_after.as_deref(),
    };
    let (Some(before), Some(after)) = (before, after) else {
        return view;
    };
    let (Some(old), Some(new)) = (as_text(before), as_text(after)) else {
        view.binary = true;
        return view;
    };
    let status = match change.kind {
        SessionChangeKind::Create => HunkStatus::Added,
        SessionChangeKind::Delete => HunkStatus::Deleted,
        SessionChangeKind::Rename => HunkStatus::Renamed,
        SessionChangeKind::Modify => HunkStatus::Modified,
    };
    let (added, removed, hunks) = compare(
        &change.path.to_language_string(),
        change.path.raw_bytes(),
        old,
        new,
        status,
        with_hunks,
    );
    view.counts = Some((added, removed));
    view.hunks = hunks;
    view
}

/// Net changes of the files of `session` that the selection names.
///
/// Fails with `E_NOT_FOUND` for a mark the session does not have, with
/// `E_INVALID_VALUE` for a pattern that is not valid, and with the errors of
/// [`LogStore::session_changes`].
pub(super) fn load(
    store: &dyn LogStore,
    session: &SessionId,
    selection: &Selection,
) -> Result<SessionView> {
    let after = selection
        .since
        .as_ref()
        .map(|point| resolve_point(store, Some(session), point))
        .transpose()?;
    let filter = selection.glob.as_deref().map(matcher).transpose()?;
    let found = store.session_changes(&SessionChangesQuery {
        session: session.clone(),
        after,
        path: selection.path.clone(),
        with_content: true,
    })?;
    let files = found
        .files
        .iter()
        .filter(|change| {
            filter.as_ref().is_none_or(|filter| {
                filter.is_match(change.path.to_language_string())
                    || change
                        .from
                        .as_ref()
                        .is_some_and(|from| filter.is_match(from.to_language_string()))
            })
        })
        .map(|change| analyse(change, selection.hunks))
        .collect();
    Ok(SessionView {
        session: session.clone(),
        after,
        operations: found.operations,
        expired: found.expired,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: counts added and removed lines and builds one hunk.
    #[test]
    fn counts_added_and_removed_lines_and_builds_one_hunk() {
        let (added, removed, hunks) = compare(
            "/home/user/a.txt",
            None,
            "one\ntwo\nthree\n",
            "one\n2\nthree\nfour\n",
            HunkStatus::Modified,
            true,
        );
        assert_eq!((added, removed), (2, 1));
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines, [" one", "-two", "+2", " three", "+four"]);
        assert_eq!((hunks[0].old_start, hunks[0].old_len), (1, 3));
        assert_eq!((hunks[0].new_start, hunks[0].new_len), (1, 4));
        assert_eq!(hunks[0].id.as_deref(), Some("/home/user/a.txt#1"));
    }

    /// Covers the case: marks a missing line feed and empty sides.
    #[test]
    fn marks_a_missing_line_feed_and_empty_sides() {
        let (added, removed, hunks) =
            compare("/home/user/a.txt", None, "", "x", HunkStatus::Added, true);
        assert_eq!((added, removed), (1, 0));
        assert_eq!(hunks[0].lines, ["+x", NO_NEWLINE_MARKER]);
        assert_eq!((hunks[0].old_start, hunks[0].old_len), (0, 0));
        assert!(
            compare("/a", None, "same\n", "same\n", HunkStatus::Modified, true)
                .2
                .is_empty()
        );
    }

    /// Covers the case: binary content has no text.
    #[test]
    fn binary_content_has_no_text() {
        assert!(as_text(b"a\0b").is_none());
        assert!(as_text(&[0xff, 0xfe]).is_none());
        assert_eq!(
            as_text("za\u{17c}\u{f3}\u{142}\u{107}".as_bytes()),
            Some("za\u{17c}\u{f3}\u{142}\u{107}")
        );
    }

    /// Covers the case: a pattern without a separator matches names at any depth.
    #[test]
    fn a_pattern_without_a_separator_matches_names_at_any_depth() {
        let rust = matcher("*.rs").unwrap();
        assert!(rust.is_match("/home/user/app/src/main.rs"));
        assert!(!rust.is_match("/home/user/app/src/main.go"));
        let tree = matcher("/home/user/app/src/**").unwrap();
        assert!(tree.is_match("/home/user/app/src/a/b.rs"));
        assert!(!tree.is_match("/home/user/app/docs/a.md"));
        assert_eq!(matcher("[").unwrap_err().code, ErrorCode::InvalidValue);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
