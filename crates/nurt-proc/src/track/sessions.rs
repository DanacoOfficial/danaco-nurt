// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::sessions
// Responsibility:   Changes of other sessions in a watched directory, found through the journal.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.3, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Changes of other sessions in a watched directory, found through the
//! journal.
//!
//! The change tracker watches directories, not the process: every file that
//! changed in a watched directory between the two scans is reported, whoever
//! changed it. Without following system calls the tracker cannot tell the
//! program from another process, but the journal can tell its own sessions
//! apart: an operation of another session that was committed while the
//! program ran names the paths it changed. A detected change below such a
//! path is not the change of the program and is left out of the list; the
//! report counts it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nurt_contracts::journal::{HistoryQuery, OpId, TargetPath};
use nurt_contracts::stage::ExecCtx;

/// Directories that are shared with other processes on a POSIX system, in
/// addition to the temporary directory the host reports.
const SHARED_DIRECTORIES: [&str; 2] = ["/tmp", "/var/tmp"];

/// The newest entry of the journal when a run starts, the point after which
/// the operations of other sessions count as made while the program ran.
///
/// `None` when the journal cannot be read, so that the operations of other
/// sessions cannot be told from older ones; `Some(None)` when the journal is
/// empty.
pub(super) fn journal_mark(ctx: &ExecCtx) -> Option<Option<OpId>> {
    let journal = ctx.journal()?;
    let query = HistoryQuery {
        limit: Some(1),
        ..HistoryQuery::default()
    };
    let newest = journal.history(&query).ok()?;
    Some(newest.first().map(|entry| OpId(entry.id)))
}

/// Paths that operations of other sessions changed after `mark`.
///
/// The session of the run is the session of the request; an operation of the
/// same session, or one of a request without a session when the run has none,
/// is not another session.
pub(super) fn other_session_paths(ctx: &ExecCtx, mark: Option<OpId>) -> HashSet<PathBuf> {
    let mut paths = HashSet::new();
    let Some(journal) = ctx.journal() else {
        return paths;
    };
    let own = ctx.options().session.as_deref();
    let query = HistoryQuery {
        since: mark,
        ..HistoryQuery::default()
    };
    let Ok(entries) = journal.history(&query) else {
        return paths;
    };
    for entry in entries
        .iter()
        .filter(|entry| entry.session.as_deref() != own)
    {
        let Ok(details) = journal.details(OpId(entry.id)) else {
            continue;
        };
        for item in details.items {
            if let TargetPath::Fs(path) = item.path {
                paths.insert(path.as_path().to_path_buf());
            }
        }
    }
    paths
}

/// Whether `path` is one of `others` or lies below one of them.
pub(super) fn covered(others: &HashSet<PathBuf>, path: &Path) -> bool {
    path.ancestors().any(|ancestor| others.contains(ancestor))
}

/// Whether a watched directory is shared with other processes: the temporary
/// directory of the system.
pub(super) fn is_shared(ctx: &ExecCtx, watch: &[PathBuf]) -> bool {
    is_shared_directory(&ctx.host().info().temp, watch)
}

/// Whether one of the watched directories is `temp` or one of the shared
/// directories of the system.
pub(super) fn is_shared_directory(temp: &Path, watch: &[PathBuf]) -> bool {
    watch.iter().any(|directory| {
        directory == temp
            || SHARED_DIRECTORIES
                .iter()
                .any(|shared| directory == Path::new(shared))
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
