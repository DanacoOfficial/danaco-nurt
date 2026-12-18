// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::ctx::temporaries
// Responsibility:   Removal of the temporary files of atomic writes that a stopped process left.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Removal of the temporary files of atomic writes that a stopped process
//! left.
//!
//! An atomic write ([`crate::manifest::write_atomic`]) writes a temporary file
//! next to its target and renames it over the target. The name of the file is
//! the hint [`TEMP_HINT`] with a unique suffix: `..nurt-write.<pid>.<n>.<clock>.tmp`
//! on Windows, `.nurt-write.<pid>-<n>-<clock>` on Linux and
//! `.nurt-write.<pid>.<n>` on macOS. A process that stops between the write and
//! the rename leaves the temporary file behind, and nothing reads it again.
//! [`discard`] removes such files from the state directory of the account and
//! from the trash directory of a volume.
//!
//! A file is removed only when it is a regular file older than [`GRACE`], so
//! that the file of a write in progress is never touched: a write of a state
//! file takes milliseconds. One pass examines at most the number of files it is
//! given, so that the start of a program does not grow with their number.

use std::time::Duration;

use nurt_contracts::error::Result;
use nurt_contracts::fs::{AbsPath, FileKind, Follow, FsWrite, ScopePurpose};

use super::{CtxStore, MAINTENANCE_OP, list_names};
use crate::manifest::TEMP_HINT;
use crate::retention::port::Area;
use crate::store::scope;

/// Age under which a temporary file is never removed.
const GRACE: Duration = Duration::from_secs(600);

/// Nanoseconds in a second.
const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// Whether `name` is the name of a temporary file of an atomic write: a dot,
/// the hint without its leading dot (`nurt-write`, after one more dot on
/// Windows) and a suffix that starts with a dot.
pub(super) fn is_temporary(name: &str) -> bool {
    let hint = TEMP_HINT.trim_start_matches('.');
    name.starts_with('.')
        && name
            .trim_start_matches('.')
            .strip_prefix(hint)
            .is_some_and(|rest| rest.len() > 1 && rest.starts_with('.'))
}

/// Whether the entry at `path` is a regular file older than [`GRACE`] by the
/// wall clock.
fn stale(fs: &dyn FsWrite, path: &AbsPath, now_ns: i128) -> bool {
    let Ok(meta) = fs.metadata(path, Follow::NoFollow) else {
        return false;
    };
    let grace = i128::from(GRACE.as_secs()) * NANOS_PER_SECOND;
    meta.kind == FileKind::File && now_ns.saturating_sub(i128::from(meta.modified_ns)) >= grace
}

/// Removes the stale temporary files of atomic writes from `area`, examining
/// at most `limit` of them in the order of their names. Returns the number of
/// files removed.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` for a volume without an active log and `E_IO` when
/// the directory cannot be listed. A file that cannot be removed is left for a
/// later pass.
pub(super) fn discard(store: &CtxStore<'_>, area: Area<'_>, limit: usize) -> Result<usize> {
    let dir = match area {
        Area::Log(volume) => store.log(volume)?.root().clone(),
        Area::State => store.0.state.root().clone(),
    };
    let fs = store.fs();
    let mut names: Vec<String> = list_names(fs, &dir)?
        .into_iter()
        .filter(|name| is_temporary(name))
        .collect();
    if limit == 0 || names.is_empty() {
        return Ok(0);
    }
    names.sort_unstable();
    let now_ns = store.0.clock.stamp().wall.unix_nanos();
    let scope = scope(MAINTENANCE_OP, ScopePurpose::Maintenance);
    Ok(names
        .iter()
        .take(limit)
        .filter_map(|name| dir.join_name(name).ok())
        .filter(|path| stale(fs, path, now_ns) && fs.remove_file(&scope, path).is_ok())
        .count())
}

#[cfg(test)]
mod tests {
    use super::is_temporary;

    /// Covers the case: the names of every platform are temporary files, other
    /// names are not.
    #[test]
    fn the_names_of_every_platform_are_temporary_files() {
        for name in [
            "..nurt-write.4242.7.1a2b.tmp",
            ".nurt-write.1092-3-0001f00d",
            ".nurt-write.1f.2",
        ] {
            assert!(is_temporary(name), "{name}");
        }
        for name in [
            "nurt-write.1.2",
            ".nurt-write",
            ".nurt-write.",
            ".nurt-writer.1.2",
            ".index.json.4242.1.tmp",
            "index.json",
            ".nurt-tmp-12-0",
        ] {
            assert!(!is_temporary(name), "{name}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
