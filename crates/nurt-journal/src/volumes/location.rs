// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-journal::volumes::location
// Responsibility:   Locations of the command log (`nurt.log`) and of the trash (`nurt.trash`) of an account.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Locations of the command log (`nurt.log`) and of the trash (`nurt.trash`)
//! of an account.
//!
//! The journal of Danaco Nurt has two parts. The command log holds the
//! sequence of operation numbers, the index of the operations of the account
//! (one line per command) and the lock of the account; it is small and kept
//! in one place. The trash holds the entries of the operations with the
//! previous content of every changed, moved or removed file. Content enters
//! the trash by renaming, which works only within one file system, so every
//! volume has a trash of its own.
//!
//! The administrator prepares system directories once (`sudo nurt setup`):
//!
//! | System | Command log | Trash of the system volume | Trash of another volume |
//! |---|---|---|---|
//! | Linux | `/var/lib/nurt.log/<uid>` | `/var/lib/nurt.trash/<uid>` | `<mount>/.nurt.trash/<uid>` |
//! | macOS | `/Library/Application Support/Nurt/nurt.log/<uid>` | `/.nurt.trash/<uid>` | `<mount>/.nurt.trash/<uid>` |
//!
//! The roots belong to the administrator with mode `0711`; the directory of an
//! account belongs to the account with mode `0700`. Where a system directory
//! is missing (an installation without the administrator, Windows), the
//! journal keeps both parts next to each other in the directory `.nurt` at the
//! highest writable directory of the volume, for example
//! `/data/.nurt/nurt.log` and `/data/.nurt/nurt.trash`.
//!
//! Journals of earlier releases lie in `.nurt-journal` (`.nurt-journal.noindex`
//! on macOS); their entries are moved into the trash at the first use.

use nurt_contracts::env::Os;
use nurt_contracts::fs::{
    AbsPath, FileKind, Follow, Fs, FsErrorKind, FsResult, FsWrite, VolumeInfo,
};

use super::maintenance_scope;

/// Name of the command log directory.
pub const LOG_NAME: &str = "nurt.log";
/// Name of the trash directory.
pub const TRASH_NAME: &str = "nurt.trash";
/// Name of the root of the trash directories at the mount point of a volume.
pub const VOLUME_TRASH_NAME: &str = ".nurt.trash";
/// Name of the directory that holds `nurt.log` and `nurt.trash` where no
/// system directory exists.
pub const FALLBACK_NAME: &str = ".nurt";
/// Names of the journal directories of earlier releases.
pub const LEGACY_NAMES: [&str; 2] = [".nurt-journal", ".nurt-journal.noindex"];

/// Root of the command logs on Linux.
pub const LINUX_LOG_ROOT: &str = "/var/lib/nurt.log";
/// Root of the trash directories of the system volume on Linux.
pub const LINUX_TRASH_ROOT: &str = "/var/lib/nurt.trash";
/// Directory whose volume is the system volume on Linux.
const LINUX_SYSTEM_STATE: &str = "/var/lib";
/// Root of the command logs on macOS.
pub const MACOS_LOG_ROOT: &str = "/Library/Application Support/Nurt/nurt.log";

/// Permission bits of the directory of an account below a system root.
pub(crate) const ACCOUNT_DIR_MODE: u32 = 0o700;

/// Root of the command logs of the accounts on `os`; `None` where the system
/// has no such directory.
#[must_use]
pub fn system_log_root(os: Os) -> Option<AbsPath> {
    let root = match os {
        Os::Linux => LINUX_LOG_ROOT,
        Os::Macos => MACOS_LOG_ROOT,
        _ => return None,
    };
    AbsPath::new(root).ok()
}

/// Root of the trash directories of the accounts on `volume`. The result is
/// `None` where the system has no such directory. The call fails with the
/// error of the file system when the volume of the system state directory
/// cannot be determined for another reason than its absence.
pub(crate) fn system_trash_root(
    fs: &dyn Fs,
    volume: &VolumeInfo,
    os: Os,
) -> FsResult<Option<AbsPath>> {
    match os {
        Os::Linux => {
            if let Ok(state) = AbsPath::new(LINUX_SYSTEM_STATE) {
                match fs.volume(&state) {
                    Ok(found) if found.id == volume.id && found.mount == volume.mount => {
                        return Ok(AbsPath::new(LINUX_TRASH_ROOT).ok());
                    }
                    Ok(_) => {}
                    Err(error) if is_absent(error.kind) => {}
                    Err(error) => return Err(error),
                }
            }
            volume.mount.join_name(VOLUME_TRASH_NAME).map(Some)
        }
        Os::Macos => volume.mount.join_name(VOLUME_TRASH_NAME).map(Some),
        _ => Ok(None),
    }
}

/// Directory of the account with the numeric user `uid` below the system root
/// `root`, created when it is missing and the process may create it. The
/// result is `None` when the root does not exist, is not a directory, or the
/// directory of the account cannot be used (taken by another user, a link, a
/// file). The call fails with the error of the file system for another reason
/// than an absent root or a refused creation.
pub(crate) fn account_dir(fs: &dyn FsWrite, root: &AbsPath, uid: u32) -> FsResult<Option<AbsPath>> {
    match fs.metadata(root, Follow::NoFollow) {
        Ok(meta) if meta.kind == FileKind::Directory => {}
        Ok(_) => return Ok(None),
        Err(error) if is_absent(error.kind) => return Ok(None),
        Err(error) => return Err(error),
    }
    let dir = root.join_name(&uid.to_string())?;
    match fs.metadata(&dir, Follow::NoFollow) {
        Ok(_) => {}
        Err(error) if error.kind == FsErrorKind::NotFound => {
            if !fs.can_write_dir(root)? {
                return Ok(None);
            }
            match fs.create_dir(&maintenance_scope(), &dir, ACCOUNT_DIR_MODE) {
                Ok(()) => fs.sync_dir(&maintenance_scope(), root)?,
                Err(error) if error.kind == FsErrorKind::Exists => {}
                Err(error) if refused(error.kind) => return Ok(None),
                Err(error) => return Err(error),
            }
        }
        Err(error) if is_absent(error.kind) => return Ok(None),
        Err(error) => return Err(error),
    }
    Ok(owned_dir(fs, &dir, uid)?.then_some(dir))
}

/// Whether `dir` is a directory (not a link) of the numeric user `uid`. A file
/// system that reports no user of a file accepts any directory. The call fails
/// with the error of the file system for another reason than absence.
pub(crate) fn owned_dir(fs: &dyn Fs, dir: &AbsPath, uid: u32) -> FsResult<bool> {
    match fs.metadata(dir, Follow::NoFollow) {
        Ok(meta) => {
            Ok(meta.kind == FileKind::Directory && meta.uid.is_none_or(|found| found == uid))
        }
        Err(error) if is_absent(error.kind) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `dir` is a journal directory of an earlier release.
#[must_use]
pub fn is_legacy(dir: &AbsPath) -> bool {
    dir.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| LEGACY_NAMES.contains(&name))
}

/// Errors of a creation that leave the system directory unused without
/// making the volume unusable.
fn refused(kind: FsErrorKind) -> bool {
    matches!(
        kind,
        FsErrorKind::PermissionDenied | FsErrorKind::ReadOnly | FsErrorKind::NotADirectory
    )
}

fn is_absent(kind: FsErrorKind) -> bool {
    matches!(
        kind,
        FsErrorKind::NotFound | FsErrorKind::NotADirectory | FsErrorKind::PermissionDenied
    )
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use nurt_contracts::env::Os;
    use nurt_contracts::fs::{SpaceInfo, VolumeKind};

    use super::{account_dir, is_legacy, owned_dir};
    #[cfg(unix)]
    use super::{system_log_root, system_trash_root};
    use crate::volumes::testfs::{TestFs, abs, volume_info};

    const SPACE: SpaceInfo = SpaceInfo {
        total: 1 << 30,
        available: 1 << 29,
        quota_remaining: None,
        quota_limit: None,
        purgeable_system: None,
    };

    // The paths of the Unix layout are not absolute paths on Windows.
    #[cfg(unix)]
    #[test]
    fn the_system_volume_keeps_its_trash_in_var_lib() {
        let fs = TestFs::new();
        let root = volume_info(1, "/", "ext4", VolumeKind::Fixed);
        fs.add_volume("/", root.clone(), SPACE);
        fs.mkdir_p("/var/lib");
        let data = volume_info(2, "/data", "ext4", VolumeKind::Fixed);
        fs.add_volume("/data", data.clone(), SPACE);
        assert_eq!(
            system_trash_root(&fs, &root, Os::Linux).unwrap(),
            Some(abs("/var/lib/nurt.trash"))
        );
        assert_eq!(
            system_trash_root(&fs, &data, Os::Linux).unwrap(),
            Some(abs("/data/.nurt.trash"))
        );
        assert_eq!(
            system_trash_root(&fs, &data, Os::Macos).unwrap(),
            Some(abs("/data/.nurt.trash"))
        );
        assert_eq!(system_trash_root(&fs, &data, Os::Windows).unwrap(), None);
    }

    // The paths of the Unix layout are not absolute paths on Windows.
    #[cfg(unix)]
    #[test]
    fn the_command_log_has_a_system_root_on_linux_and_macos() {
        assert_eq!(system_log_root(Os::Linux), Some(abs("/var/lib/nurt.log")));
        assert_eq!(
            system_log_root(Os::Macos),
            Some(abs("/Library/Application Support/Nurt/nurt.log"))
        );
        assert_eq!(system_log_root(Os::Windows), None);
    }

    #[test]
    fn the_directory_of_the_account_is_used_only_below_an_existing_root() {
        let fs = TestFs::new();
        fs.add_volume("/", volume_info(1, "/", "ext4", VolumeKind::Fixed), SPACE);
        assert_eq!(
            account_dir(&fs, &abs("/var/lib/nurt.log"), 1000).unwrap(),
            None
        );
        fs.mkdir_p("/var/lib/nurt.log/1000");
        assert_eq!(
            account_dir(&fs, &abs("/var/lib/nurt.log"), 1000).unwrap(),
            Some(abs("/var/lib/nurt.log/1000"))
        );
        assert!(owned_dir(&fs, &abs("/var/lib/nurt.log/1000"), 1000).unwrap());
    }

    #[test]
    fn a_missing_directory_of_the_account_is_created_when_the_root_allows_it() {
        let fs = TestFs::new();
        fs.add_volume("/", volume_info(1, "/", "ext4", VolumeKind::Fixed), SPACE);
        fs.mkdir_p("/var/lib/nurt.trash");
        assert_eq!(
            account_dir(&fs, &abs("/var/lib/nurt.trash"), 1000).unwrap(),
            Some(abs("/var/lib/nurt.trash/1000"))
        );
        fs.mkdir_p("/var/lib/nurt.log");
        fs.deny_write("/var/lib/nurt.log");
        assert_eq!(
            account_dir(&fs, &abs("/var/lib/nurt.log"), 1000).unwrap(),
            None
        );
    }

    #[test]
    fn journals_of_earlier_releases_are_recognised_by_name() {
        assert!(is_legacy(&abs("/data/.nurt-journal")));
        assert!(is_legacy(&abs("/Volumes/x/.nurt-journal.noindex")));
        assert!(!is_legacy(&abs("/data/.nurt/nurt.trash")));
    }
}
