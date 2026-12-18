// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::volumes::command_log
// Responsibility:   Selection of the directory of the command log of an account and moving its files there.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Selection of the directory of the command log of an account and moving
//! its files there.
//!
//! The command log (`nurt.log`) holds the sequence of operation numbers
//! (`seq`), the index of the operations (`ops.jsonl`, one line per command)
//! and the lock of the account. Its directory is the system directory of the
//! account when the administrator prepared it, otherwise `nurt.log` in the
//! directory `.nurt` at the highest writable directory of the volume of the
//! state directory, next to the trash of that volume. Where no such directory
//! can be used, the files stay in the state directory.
//!
//! When the selected directory differs from the one recorded in the registry,
//! the sequence and the index move there under the lock of the account: by
//! renaming on the same volume, by copying and removing across volumes. A
//! directory that already holds a sequence keeps it, and a recorded directory
//! that no longer exists has nothing to move.
//!
//! An instance under the setting `nurt-trash.anchors` keeps its command log
//! in the first listed directory on the volume of the state directory,
//! otherwise in the state directory, and never moves the files of the account
//! nor records its directory: the sequence and the index of the account stay
//! where the account keeps them, also when the listed directories are removed.

use std::time::Duration;

use nurt_contracts::config::NurtTrashConfig;
use nurt_contracts::fs::{AbsPath, Follow, FsErrorKind, FsResult, FsWrite, RenameMode};

use super::registry::Registry;
use super::{anchor, location, maintenance_scope};
use crate::layout::{ACCOUNT_LOCK_FILE, INDEX_FILE, SEQ_FILE};
use crate::manifest;

/// Longest wait for the lock of the account while the files move.
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// Directory of the command log of the account whose state directory is
/// `state_dir`, with the sequence and the index moved there from the
/// directory recorded earlier. The state directory itself is the result when
/// no other directory can be used. The call fails with the error of the file
/// system when the state directory or a recorded directory cannot be read.
pub fn log_dir(
    fs: &dyn FsWrite,
    config: &NurtTrashConfig,
    registry: &Registry,
    state_dir: &AbsPath,
) -> FsResult<AbsPath> {
    let selected = select(fs, config, state_dir)?;
    if !config.anchors.is_empty() {
        return Ok(selected);
    }
    let recorded = registry.log(fs).unwrap_or_else(|| state_dir.clone());
    if recorded == selected {
        return Ok(selected);
    }
    if !exists(fs, &recorded)? {
        registry.store_log(fs, &selected)?;
        return Ok(selected);
    }
    if move_files(fs, &recorded, &selected)? {
        registry.store_log(fs, &selected)?;
        Ok(selected)
    } else {
        Ok(recorded)
    }
}

/// Preferred directory of the command log: the system directory of the
/// account, otherwise `.nurt/nurt.log` on the volume of the state directory,
/// otherwise the state directory.
fn select(fs: &dyn FsWrite, config: &NurtTrashConfig, state_dir: &AbsPath) -> FsResult<AbsPath> {
    let holder = anchor::trash_dir_name(&config.dir_name, anchor::HOST_OS);
    if !config.anchors.is_empty() {
        let volume = fs.volume(state_dir)?;
        let listed = super::listed_anchors(config);
        return Ok(
            anchor::select_plain_listed(fs, &volume, &listed, &holder, location::LOG_NAME)?
                .unwrap_or_else(|| state_dir.clone()),
        );
    }
    if let (Some(owner), Some(root)) = (fs.log_owner(), location::system_log_root(anchor::HOST_OS))
        && let Some(dir) = location::account_dir(fs, &root, owner)?
    {
        return Ok(dir);
    }
    let volume = fs.volume(state_dir)?;
    let within = [state_dir.clone()];
    Ok(
        anchor::select_plain(fs, &volume, &within, &holder, location::LOG_NAME)?
            .unwrap_or_else(|| state_dir.clone()),
    )
}

/// Moves the sequence and the index from `from` to `to` under the locks of
/// the account in both directories. The result is `false` when a lock is held
/// by another process, and the caller keeps `from`. A sequence already
/// present in `to` keeps both files of `to`.
fn move_files(fs: &dyn FsWrite, from: &AbsPath, to: &AbsPath) -> FsResult<bool> {
    let Ok(_old) = fs.lock_exclusive(&from.join_name(ACCOUNT_LOCK_FILE)?, LOCK_WAIT) else {
        return Ok(false);
    };
    let Ok(_new) = fs.lock_exclusive(&to.join_name(ACCOUNT_LOCK_FILE)?, LOCK_WAIT) else {
        return Ok(false);
    };
    if exists(fs, &to.join_name(SEQ_FILE)?)? {
        return Ok(true);
    }
    for name in [INDEX_FILE, SEQ_FILE] {
        move_file(fs, &from.join_name(name)?, &to.join_name(name)?)?;
    }
    fs.sync_dir(&maintenance_scope(), to)?;
    Ok(true)
}

/// Moves one file; a missing source moves nothing. Across volumes the file is
/// written atomically at the target and only then removed at the source.
fn move_file(fs: &dyn FsWrite, from: &AbsPath, to: &AbsPath) -> FsResult<()> {
    let scope = maintenance_scope();
    match fs.rename(&scope, from, to, RenameMode::NoReplace) {
        Ok(()) => Ok(()),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(()),
        Err(error) if error.kind == FsErrorKind::CrossDevice => {
            let bytes = manifest::read_bytes(fs, from)?;
            let dir = to.parent().unwrap_or_else(|| to.clone());
            manifest::write_atomic(fs, &scope, &dir, to, &bytes)?;
            fs.remove_file(&scope, from)
        }
        Err(error) => Err(error),
    }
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
    use nurt_contracts::config::NurtTrashConfig;
    use nurt_contracts::fs::{FsErrorKind, SpaceInfo, VolumeKind};

    use super::log_dir;
    use crate::volumes::anchor;
    use crate::volumes::registry::Registry;
    use crate::volumes::testfs::{TestFs, abs, volume_info};

    const SPACE: SpaceInfo = SpaceInfo {
        total: 1 << 30,
        available: 1 << 29,
        quota_remaining: None,
        quota_limit: None,
        purgeable_system: None,
    };

    /// The command log in the home directory, in the directory of the log
    /// of the host system: `.nurt`, and `.nurt.noindex` on macOS.
    fn log_in_home(name: &str) -> String {
        let holder = anchor::trash_dir_name(&NurtTrashConfig::default().dir_name, anchor::HOST_OS);
        format!("/home/user/{holder}/nurt.log{name}")
    }

    /// Builds the test file system with a home volume.
    fn home() -> TestFs {
        let fs = TestFs::new();
        fs.add_volume(
            "/home",
            volume_info(1, "/home", "ext4", VolumeKind::Fixed),
            SPACE,
        );
        fs.mkdir_p("/home/user/.local/state/nurt");
        fs.deny_write("/home");
        fs
    }

    /// Checks that the command log lies next to the trash and takes the files of the state directory.
    #[test]
    fn the_command_log_lies_next_to_the_trash_and_takes_the_files_of_the_state_directory() {
        let fs = home();
        fs.write_file("/home/user/.local/state/nurt/seq", b"sequence");
        fs.write_file("/home/user/.local/state/nurt/ops.jsonl", b"{}\n");
        let state = abs("/home/user/.local/state/nurt");
        let registry = Registry::new(state.clone());
        let config = NurtTrashConfig::default();
        let dir = log_dir(&fs, &config, &registry, &state).unwrap();
        assert_eq!(dir, abs(&log_in_home("")));
        assert_eq!(fs.read(&log_in_home("/seq")), Some(b"sequence".to_vec()));
        assert_eq!(fs.read(&log_in_home("/ops.jsonl")), Some(b"{}\n".to_vec()));
        assert!(!fs.exists("/home/user/.local/state/nurt/seq"));
        assert_eq!(registry.log(&fs), Some(dir.clone()));
        assert_eq!(log_dir(&fs, &config, &registry, &state).unwrap(), dir);
    }

    /// Checks that an instance with anchors keeps its own command log and
    /// moves no file of the account, wherever the account keeps them.
    #[test]
    fn an_instance_with_anchors_leaves_the_command_log_of_the_account_alone() {
        let fs = home();
        fs.mkdir_p("/home/user/sandbox");
        let state = abs("/home/user/.local/state/nurt");
        let registry = Registry::new(state.clone());
        let plain = NurtTrashConfig::default();
        let mut anchored = NurtTrashConfig::default();
        anchored.anchors = vec![nurt_testkit::paths::abs("/home/user/sandbox")];
        let holder = anchor::trash_dir_name(&plain.dir_name, anchor::HOST_OS);
        let sandbox = format!("/home/user/sandbox/{holder}/nurt.log");

        fs.write_file("/home/user/.local/state/nurt/seq", b"state");
        let dir = log_dir(&fs, &anchored, &registry, &state).unwrap();
        assert_eq!(dir.to_string(), nurt_testkit::paths::abs(&sandbox));
        assert_eq!(
            fs.read("/home/user/.local/state/nurt/seq"),
            Some(b"state".to_vec())
        );
        assert_eq!(registry.log(&fs), None);
        fs.remove_all("/home/user/.local/state/nurt/seq");

        let account = log_dir(&fs, &plain, &registry, &state).unwrap();
        fs.write_file(&log_in_home("/seq"), b"sequence");
        fs.write_file(&log_in_home("/ops.jsonl"), b"{}\n");
        let sandboxed = Registry::for_trash(state.clone(), &anchored);
        assert_eq!(log_dir(&fs, &anchored, &sandboxed, &state).unwrap(), dir);
        assert_eq!(log_dir(&fs, &anchored, &registry, &state).unwrap(), dir);
        assert_eq!(fs.read(&log_in_home("/seq")), Some(b"sequence".to_vec()));
        assert_eq!(fs.read(&log_in_home("/ops.jsonl")), Some(b"{}\n".to_vec()));
        assert!(!fs.exists(&format!("{sandbox}/seq")));
        assert_eq!(registry.log(&fs), Some(account.clone()));
        assert_eq!(log_dir(&fs, &plain, &registry, &state).unwrap(), account);
    }

    /// Checks that a recorded directory that no longer exists, such as one
    /// in a removed sandbox, gives way to the selected one.
    #[test]
    fn a_recorded_directory_that_is_gone_gives_way_to_the_selected_one() {
        let fs = home();
        let state = abs("/home/user/.local/state/nurt");
        let registry = Registry::new(state.clone());
        registry
            .store_log(&fs, &abs("/home/user/sandbox/.nurt/nurt.log"))
            .unwrap();
        // As on a real file system, no lock can be taken in a directory that
        // does not exist.
        fs.fail(
            "lock_exclusive",
            "/home/user/sandbox",
            FsErrorKind::NotFound,
        );
        let dir = log_dir(&fs, &NurtTrashConfig::default(), &registry, &state).unwrap();
        assert_eq!(dir, abs(&log_in_home("")));
        assert_eq!(registry.log(&fs), Some(dir));
    }

    /// Checks that a prepared system directory is not used without user comparison.
    #[test]
    fn a_prepared_system_directory_is_not_used_without_user_comparison() {
        let fs = home();
        fs.mkdir_p("/var/lib/nurt.log/1000");
        let state = abs("/home/user/.local/state/nurt");
        let registry = Registry::new(state.clone());
        let dir = log_dir(&fs, &NurtTrashConfig::default(), &registry, &state).unwrap();
        assert_eq!(dir, abs(&log_in_home("")));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
