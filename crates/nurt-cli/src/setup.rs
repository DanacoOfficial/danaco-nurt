// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::setup
// Responsibility:   The subcommand `setup`, which prepares the system directories of the command log and of the trash.
// Dependencies:     rustix
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The subcommand `setup`, which prepares the system directories of the
//! command log (`nurt.log`) and of the trash (`nurt.trash`).
//!
//! The administrator runs it once, `sudo nurt setup`. It creates the roots
//! that belong to the administrator with mode `0711`, so that an account can
//! reach its own directory and cannot list or remove the directories of the
//! others, and in every root the directory of the account that called
//! `sudo` (`SUDO_UID`, `SUDO_GID`) with mode `0700`:
//!
//! | Root | Holds |
//! |---|---|
//! | `/var/lib/nurt.log` | the command log of every account |
//! | `/var/lib/nurt.trash` | the trash of the system volume |
//! | `<mount>/.nurt.trash` | the trash of another local volume |
//!
//! The volumes are the mount points given as arguments, or every local
//! volume of `/proc/self/mounts` without them. The log of an account uses
//! the directories at its next operation and moves its earlier entries there.
//! A second run changes nothing that is already right.

use crate::app::{CliError, Io};

/// Root of the command logs; the same path as
/// `nurt_trash::volumes::location::LINUX_LOG_ROOT`.
#[cfg(target_os = "linux")]
const LOG_ROOT: &str = "/var/lib/nurt.log";
/// Root of the trash of the system volume; the same path as
/// `nurt_trash::volumes::location::LINUX_TRASH_ROOT`.
#[cfg(target_os = "linux")]
const SYSTEM_TRASH_ROOT: &str = "/var/lib/nurt.trash";
/// Name of the root of the trash at a mount point.
#[cfg(target_os = "linux")]
const VOLUME_TRASH_NAME: &str = ".nurt.trash";
/// Directory whose volume is the system volume.
#[cfg(target_os = "linux")]
const SYSTEM_STATE: &str = "/var/lib";

/// File system types of local volumes that receive a trash root.
#[cfg(target_os = "linux")]
const LOCAL_TYPES: [&str; 7] = ["ext4", "ext3", "xfs", "btrfs", "f2fs", "zfs", "bcachefs"];

/// Mount points below these directories are never given a trash root.
#[cfg(target_os = "linux")]
const SKIPPED_MOUNTS: [&str; 6] = ["/boot", "/snap", "/proc", "/sys", "/dev", "/run"];

/// Runs `nurt setup [MOUNT...]`. The call fails with a usage error when the
/// process is not the administrator, and with the error of a directory that
/// cannot be created or given its user, group and mode.
pub fn run(args: &[String], io: &mut Io<'_>) -> Result<u8, CliError> {
    platform::run(args, io)
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs;
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, chown};
    use std::path::{Path, PathBuf};

    use super::{
        CliError, Io, LOCAL_TYPES, LOG_ROOT, SKIPPED_MOUNTS, SYSTEM_STATE, SYSTEM_TRASH_ROOT,
        VOLUME_TRASH_NAME,
    };
    use crate::exit;

    /// Mode of a root: the administrator writes, every account passes.
    const ROOT_MODE: u32 = 0o711;
    /// Mode of the directory of an account.
    const ACCOUNT_MODE: u32 = 0o700;

    /// Runs the setup command.
    pub(super) fn run(args: &[String], io: &mut Io<'_>) -> Result<u8, CliError> {
        if let Some(flag) = args.iter().find(|arg| arg.starts_with('-')) {
            return Err(CliError::Usage(format!("`setup` has no option `{flag}`")));
        }
        if !rustix::process::geteuid().is_root() {
            return Err(CliError::Usage(
                "`setup` prepares directories of the system; run it as the administrator: \
                 sudo nurt setup"
                    .to_owned(),
            ));
        }
        let account = account()?;
        let mut roots = vec![PathBuf::from(LOG_ROOT), PathBuf::from(SYSTEM_TRASH_ROOT)];
        let system_dev = fs::metadata(SYSTEM_STATE).map(|meta| meta.dev()).ok();
        let mounts = if args.is_empty() {
            local_mounts()
        } else {
            args.iter().map(PathBuf::from).collect()
        };
        for mount in mounts {
            let same_as_system = fs::metadata(&mount)
                .ok()
                .is_some_and(|meta| Some(meta.dev()) == system_dev);
            if !same_as_system {
                roots.push(mount.join(VOLUME_TRASH_NAME));
            }
        }
        for root in &roots {
            let state = prepare(root, account)?;
            writeln!(io.out, "{state:<9} {}", root.display())?;
            let own = root.join(account.0.to_string());
            let state = prepare_account(&own, account)?;
            writeln!(io.out, "{state:<9} {}", own.display())?;
        }
        Ok(exit::SUCCESS)
    }

    /// User and group of the account that called `sudo`, or of the
    /// administrator itself.
    fn account() -> Result<(u32, u32), CliError> {
        let number = |name: &str| -> Result<Option<u32>, CliError> {
            match std::env::var(name) {
                Ok(text) => text
                    .parse()
                    .map(Some)
                    .map_err(|_| CliError::Usage(format!("{name} is not a number: {text}"))),
                Err(_) => Ok(None),
            }
        };
        Ok((
            number("SUDO_UID")?.unwrap_or(0),
            number("SUDO_GID")?.unwrap_or(0),
        ))
    }

    /// Mount points of local volumes in `/proc/self/mounts`, without the
    /// directories of the system that never hold data of an account.
    fn local_mounts() -> Vec<PathBuf> {
        let Ok(text) = fs::read_to_string("/proc/self/mounts") else {
            return Vec::new();
        };
        let mut mounts: Vec<PathBuf> = text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let (_, mount, kind) = (fields.next()?, fields.next()?, fields.next()?);
                let mount = mount.replace("\\040", " ");
                let skipped = SKIPPED_MOUNTS
                    .iter()
                    .any(|skip| Path::new(&mount).starts_with(skip));
                (LOCAL_TYPES.contains(&kind) && !skipped).then(|| PathBuf::from(mount))
            })
            .collect();
        mounts.sort();
        mounts.dedup();
        mounts
    }

    /// Creates the root `dir` of the administrator with mode `0711`, or gives
    /// an existing one that mode and the user and group `0`.
    fn prepare(dir: &Path, _account: (u32, u32)) -> Result<&'static str, CliError> {
        let state = create(dir, ROOT_MODE)?;
        chown(dir, Some(0), Some(0)).map_err(|error| failure(dir, &error))?;
        fs::set_permissions(dir, fs::Permissions::from_mode(ROOT_MODE))
            .map_err(|error| failure(dir, &error))?;
        Ok(state)
    }

    /// Creates the directory `dir` of the account with mode `0700`, or gives
    /// an existing one that mode and the user and group of the account.
    fn prepare_account(dir: &Path, account: (u32, u32)) -> Result<&'static str, CliError> {
        let state = create(dir, ACCOUNT_MODE)?;
        chown(dir, Some(account.0), Some(account.1)).map_err(|error| failure(dir, &error))?;
        fs::set_permissions(dir, fs::Permissions::from_mode(ACCOUNT_MODE))
            .map_err(|error| failure(dir, &error))?;
        Ok(state)
    }

    /// Creates `dir` with `mode`; a directory that exists is kept, a link or
    /// a file under its name is refused.
    fn create(dir: &Path, mode: u32) -> Result<&'static str, CliError> {
        match fs::symlink_metadata(dir) {
            Ok(meta) if meta.is_dir() => return Ok("kept"),
            Ok(_) => {
                return Err(CliError::Usage(format!(
                    "{} exists and is not a directory",
                    dir.display()
                )));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(failure(dir, &error)),
        }
        fs::DirBuilder::new()
            .mode(mode)
            .create(dir)
            .map_err(|error| failure(dir, &error))?;
        Ok("created")
    }

    /// Builds the error for the failed access to the directory.
    fn failure(dir: &Path, error: &io::Error) -> CliError {
        CliError::Usage(format!("{}: {error}", dir.display()))
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use super::{CliError, Io};

    /// Reports that the setup is not available on this platform.
    pub(super) fn run(_args: &[String], _io: &mut Io<'_>) -> Result<u8, CliError> {
        Err(CliError::Usage(
            "`setup` prepares the system directories on Linux; on this system Nurt \
             keeps `.nurt/nurt.log` and `.nurt/nurt.trash` on each volume"
                .to_owned(),
        ))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
