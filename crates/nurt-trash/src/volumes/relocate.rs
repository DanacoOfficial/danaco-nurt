// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::volumes::relocate
// Responsibility:   Moving the entries of a trash directory into the system trash directory that replaces it.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Moving the entries of a trash directory into the system trash directory
//! that replaces it.
//!
//! The trash `.nurt/nurt.trash` is emptied into the system trash of the
//! account on the same volume once the administrator prepared it. Every entry
//! is moved by one rename, so its content is never copied and an interrupted
//! move leaves each entry whole in one of the two directories.
//!
//! The move runs only while no transaction of the old directory is open: it
//! holds the maintenance lock of both directories and finds no marker of an
//! unfinished entry. Otherwise the old directory stays in use and the move is
//! tried again at the next lookup. An entry that cannot be renamed (a
//! directory of another user) stays where it is. The old directory is
//! removed when nothing of value is left in it.

use std::time::Duration;

use nurt_contracts::fs::{AbsPath, Follow, FsErrorKind, FsResult, FsWrite, RenameMode, TxScope};

use super::maintenance_scope;
use crate::layout::{self, TrashLayout};

/// Longest wait for the maintenance lock of a trash directory.
const LOCK_WAIT: Duration = Duration::from_millis(500);

/// Files of a trash directory that hold no entry and are recreated in the
/// new directory.
const DISPOSABLE: [&str; 7] = [
    layout::VERSION_FILE,
    layout::VOLUME_FILE,
    layout::HEARTBEAT_FILE,
    ".gitignore",
    "CACHEDIR.TAG",
    ".metadata_never_index",
    ".nosync",
];

/// Moves the entries of the trash directory `from` into `to`, which
/// already has the layout of a trash directory. The result tells whether
/// the move ran: `false` when a transaction of `from` is open or its lock is
/// held, and the caller keeps using `from`. The call fails with the error of
/// the file system for another reason than a busy or refused entry.
pub(crate) fn move_entries(fs: &dyn FsWrite, from: &AbsPath, to: &AbsPath) -> FsResult<bool> {
    let old = TrashLayout::new(from.clone());
    let new = TrashLayout::new(to.clone());
    let Ok(_old_lock) = fs.lock_exclusive(&old.log_lock()?, LOCK_WAIT) else {
        return Ok(false);
    };
    let Ok(_new_lock) = fs.lock_exclusive(&new.log_lock()?, LOCK_WAIT) else {
        return Ok(false);
    };
    if !names(fs, &old.pending_dir()?)?.is_empty() {
        return Ok(false);
    }
    let scope = maintenance_scope();
    for (source, target) in [
        (old.ops_dir()?, new.ops_dir()?),
        (old.reap_dir()?, new.reap_dir()?),
        (old.tomb_dir()?, new.tomb_dir()?),
    ] {
        move_children(fs, &scope, &source, &target)?;
    }
    let pins = new.pins()?;
    if !exists(fs, &pins)? {
        rename_kept(fs, &scope, &old.pins()?, &pins)?;
    }
    for dir in [to.clone(), new.ops_dir()?, new.reap_dir()?, new.tomb_dir()?] {
        fs.sync_dir(&scope, &dir)?;
    }
    remove_rest(fs, &scope, &old);
    Ok(true)
}

/// Moves every child of `source` into `target` under the same name. A child
/// that cannot be renamed, or whose name is taken in `target`, stays.
fn move_children(
    fs: &dyn FsWrite,
    scope: &TxScope,
    source: &AbsPath,
    target: &AbsPath,
) -> FsResult<()> {
    for name in names(fs, source)? {
        rename_kept(
            fs,
            scope,
            &source.join_name(&name)?,
            &target.join_name(&name)?,
        )?;
    }
    Ok(())
}

/// Renames `from` to `to` without replacing; a missing source, a taken name
/// and a refused rename leave both in place.
fn rename_kept(fs: &dyn FsWrite, scope: &TxScope, from: &AbsPath, to: &AbsPath) -> FsResult<()> {
    match fs.rename(scope, from, to, RenameMode::NoReplace) {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind,
                FsErrorKind::NotFound | FsErrorKind::Exists | FsErrorKind::PermissionDenied
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// Removes what is left of the old trash directory: the lock files, the
/// files recreated in the new directory and the empty directories of its
/// layout. Whatever cannot be removed, such as an entry that stayed, keeps
/// the directory and its path in place.
fn remove_rest(fs: &dyn FsWrite, scope: &TxScope, old: &TrashLayout) {
    if let Ok(lock_dir) = old.lock_dir() {
        for name in names(fs, &lock_dir).unwrap_or_default() {
            if let Ok(path) = lock_dir.join_name(&name) {
                fs.remove_file(scope, &path).ok();
            }
        }
    }
    for name in DISPOSABLE {
        if let Ok(path) = old.root().join_name(name) {
            fs.remove_file(scope, &path).ok();
        }
    }
    for dir in [
        old.lock_dir(),
        old.pending_dir(),
        old.ops_dir(),
        old.reap_dir(),
        old.tomb_dir(),
    ]
    .into_iter()
    .flatten()
    {
        fs.remove_dir(scope, &dir).ok();
    }
    fs.remove_dir(scope, old.root()).ok();
    if let Some(parent) = old.root().parent() {
        fs.sync_dir(scope, &parent).ok();
    }
}

/// Names of the children of `dir`; none when it does not exist.
fn names(fs: &dyn FsWrite, dir: &AbsPath) -> FsResult<Vec<String>> {
    let listing = match fs.read_dir(dir) {
        Ok(listing) => listing,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut names = Vec::new();
    for entry in listing {
        if let Some(name) = entry?.name.to_str() {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// Returns whether the path exists.
fn exists(fs: &dyn FsWrite, path: &AbsPath) -> FsResult<bool> {
    match fs.metadata(path, Follow::NoFollow) {
        Ok(_) => Ok(true),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::env::Os;
    use nurt_contracts::fs::{AbsPath, SpaceInfo, VolumeKind};

    use super::move_entries;
    use crate::volumes::anchor::{ensure_trash_dir, select_nested};
    use crate::volumes::location::{FALLBACK_NAME, TRASH_NAME};
    use crate::volumes::testfs::{TestFs, abs, volume_info};

    const SPACE: SpaceInfo = SpaceInfo {
        total: 1 << 30,
        available: 1 << 29,
        quota_remaining: None,
        quota_limit: None,
        purgeable_system: None,
    };

    /// Volume `/data` with the trash `.nurt/nurt.trash` chosen as the log
    /// chooses it and the prepared system trash `/data/.nurt.trash/1000`; the
    /// result holds the file system, the old trash and the system trash.
    fn trashes() -> (TestFs, AbsPath, AbsPath) {
        let fs = TestFs::new();
        let volume = volume_info(1, "/data", "ext4", VolumeKind::Fixed);
        fs.add_volume("/data", volume.clone(), SPACE);
        let old = select_nested(&fs, &volume, &[], FALLBACK_NAME, TRASH_NAME, Os::Linux)
            .unwrap()
            .unwrap();
        fs.mkdir_p("/data/.nurt.trash");
        let system =
            ensure_trash_dir(&fs, &abs("/data/.nurt.trash"), "1000", Os::Linux, &volume).unwrap();
        (fs, old, system)
    }

    /// Covers the case: entries tombstones and pins move and the old directory goes.
    #[test]
    fn entries_tombstones_and_pins_move_and_the_old_directory_goes() {
        let (fs, old, system) = trashes();
        assert_eq!(old, abs("/data/.nurt/nurt.trash"));
        assert_eq!(system, abs("/data/.nurt.trash/1000"));
        fs.mkdir_p(&format!("{old}/ops/000000000007/blobs"));
        fs.write_file(&format!("{old}/ops/000000000007/op.json"), b"{}");
        fs.write_file(&format!("{old}/tomb/000000000003.json"), b"{}");
        fs.write_file(&format!("{old}/pins.json"), b"[]");
        let moved = move_entries(&fs, &old, &system).unwrap();
        assert!(moved);
        assert!(fs.exists(&format!("{system}/ops/000000000007/op.json")));
        assert!(fs.exists(&format!("{system}/tomb/000000000003.json")));
        assert!(fs.exists(&format!("{system}/pins.json")));
        assert!(!fs.exists(&old.to_string()));
        assert!(fs.exists("/data/.nurt"));
    }

    /// Covers the case: an open transaction keeps the old directory in use.
    #[test]
    fn an_open_transaction_keeps_the_old_directory_in_use() {
        let (fs, old, system) = trashes();
        fs.write_file(&format!("{old}/pending/000000000009"), b"");
        fs.mkdir_p(&format!("{old}/ops/000000000009"));
        let moved = move_entries(&fs, &old, &system).unwrap();
        assert!(!moved);
        assert!(fs.exists(&format!("{old}/ops/000000000009")));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
