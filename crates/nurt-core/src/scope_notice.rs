// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::scope_notice
// Responsibility:   The note that the changes of a run are not detected, given once for a session.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-14
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The note that the changes of a run are not detected, given once for a
//! session.
//!
//! A run whose watched directories are too large to scan carries the note
//! `detection_scope` of the severity `notice`. The first report of a session
//! keeps it; a later report of the same session with the same detail gets it
//! as `info`, which the text of the verbosity `normal` leaves out and the
//! verbosity `detailed` and JSON keep.

use std::collections::BTreeSet;

use nurt_contracts::report::{ChangeAction, Notable, NotableEntry, Report, Severity};

/// Gives every note `detection_scope` of the severity `notice` that `noticed`
/// already holds for `session` and its detail the severity `info`, and records
/// the others in `noticed`.
pub(crate) fn demote_repeated(
    noticed: &mut BTreeSet<(Option<String>, String)>,
    session: Option<&String>,
    notable: &mut [NotableEntry],
) {
    for entry in notable {
        if entry.code != Notable::DetectionScope || entry.severity != Severity::Notice {
            continue;
        }
        let key = (session.cloned(), stable_detail(entry.detail.as_deref()));
        if !noticed.insert(key) {
            entry.severity = Severity::Info;
        }
    }
}

/// Adds a warning when the change deletes the directory `base` of the call,
/// or a directory that holds it: the later relative paths of the session have
/// nothing to resolve against, and the list of changes names the directory
/// in full rather than as `.`.
pub(crate) fn note_removed_base(base: Option<&str>, report: &mut Report) {
    let Some(base) = base.map(|base| base.trim_end_matches('/')) else {
        return;
    };
    if base.is_empty() {
        return;
    }
    let removed = report.changes.iter().find(|change| {
        let path = change.path.as_str().trim_end_matches('/');
        change.action == ChangeAction::Delete
            && (path == base
                || base
                    .strip_prefix(path)
                    .is_some_and(|rest| rest.starts_with('/')))
    });
    let Some(change) = removed else {
        return;
    };
    report.notable.push(NotableEntry {
        severity: Severity::Warning,
        path: Some(change.path.as_str().to_owned()),
        detail: Some(format!(
            "the change deletes the base directory {base} of the call; relative paths of later \
             calls of the session have no directory to resolve against, so set `session base:` \
             to another directory"
        )),
        ..NotableEntry::new(Notable::DeleteTree)
    });
}

/// The detail without its numbers: the note of a directory that was found
/// too large says how many seconds ago, which changes with every call and
/// must not make the same note new again.
fn stable_detail(detail: Option<&str>) -> String {
    detail
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_ascii_digit())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a note that differs only in its numbers is the same
    /// note.
    #[test]
    fn a_note_that_differs_only_in_its_numbers_is_the_same_note() {
        let mut noticed = BTreeSet::new();
        let session = Some("s".to_owned());
        let note = |seconds: u32| NotableEntry {
            severity: Severity::Notice,
            detail: Some(format!(
                "/home held more than 200000 entries when it was scanned {seconds} s ago"
            )),
            ..NotableEntry::new(Notable::DetectionScope)
        };
        let mut first = [note(3)];
        demote_repeated(&mut noticed, session.as_ref(), &mut first);
        assert_eq!(first[0].severity, Severity::Notice);
        let mut later = [note(47)];
        demote_repeated(&mut noticed, session.as_ref(), &mut later);
        assert_eq!(later[0].severity, Severity::Info);
    }

    /// The note of a skipped automatic detection of changes.
    fn skipped() -> NotableEntry {
        NotableEntry {
            severity: Severity::Notice,
            detail: Some("automatic change detection skipped".to_owned()),
            ..NotableEntry::new(Notable::DetectionScope)
        }
    }

    /// Covers the case: the note keeps its severity once for a session.
    #[test]
    fn the_note_keeps_its_severity_once_for_a_session() {
        let mut noticed = BTreeSet::new();
        let one = Some("s-one".to_owned());
        let mut first = [skipped()];
        demote_repeated(&mut noticed, one.as_ref(), &mut first);
        assert_eq!(first[0].severity, Severity::Notice);
        let mut again = [skipped()];
        demote_repeated(&mut noticed, one.as_ref(), &mut again);
        assert_eq!(again[0].severity, Severity::Info);
        let two = Some("s-two".to_owned());
        let mut other = [skipped()];
        demote_repeated(&mut noticed, two.as_ref(), &mut other);
        assert_eq!(other[0].severity, Severity::Notice);
    }

    /// Covers the case: other notes keep their severity.
    #[test]
    fn other_notes_keep_their_severity() {
        let mut noticed = BTreeSet::new();
        let shared = NotableEntry {
            severity: Severity::Warning,
            ..NotableEntry::new(Notable::DetectionScope)
        };
        for _ in 0..2 {
            let mut notes = [shared.clone(), NotableEntry::new(Notable::Ignored)];
            demote_repeated(&mut noticed, None, &mut notes);
            assert_eq!(notes[0].severity, Severity::Warning);
        }
        assert!(noticed.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
