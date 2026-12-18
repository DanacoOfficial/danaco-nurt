// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::volumes::registry
// Responsibility:   Registry of trash directories of the account (`volumes.json` in the state directory).
// Dependencies:     nurt_contracts, nurt_testkit, serde
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Registry of trash directories of the account (`volumes.json` in the
//! state directory).
//!
//! The registry maps each mounted volume to the trash directory chosen for
//! it, so that later operations find the log without selecting the anchor
//! again. It is a cache: a missing or unreadable registry is rebuilt by
//! resolution. Writers serialise on `volumes.json.lock` and replace the file
//! atomically (temporary file, flush, rename, directory flush); readers need
//! no lock.
//!
//! An instance under the setting `nurt-trash.anchors`, such as a test harness
//! or a sandbox, shares the state directory of the account but neither its
//! registry nor its trash: its registry is read from the directories that the
//! setting lists, where the trash of each volume lies in the first listed
//! directory on it, and nothing is recorded in `volumes.json`.

use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use nurt_contracts::config::{NurtTrashConfig, StateConfig};
use nurt_contracts::env::{Host, Os};
use nurt_contracts::fs::{
    AbsPath, FileKind, Follow, Fs, FsError, FsErrorKind, FsResult, FsWrite, RenameMode, TxScope,
    VolumeId, VolumeInfo,
};
use serde::{Deserialize, Serialize};

use super::anchor::{discard, io_failure, write_temp};
use super::{anchor, location, maintenance_scope};
use crate::layout::{LOCK_SUFFIX, StateLayout, VOLUMES_FILE};

/// Version of the registry format.
const FORMAT_VERSION: u32 = 1;

/// Longest wait for the registry lock held by another process.
const LOCK_TIMEOUT: Duration = Duration::from_secs(2);

/// Permission bits of state directories created for the registry.
const STATE_DIR_MODE: u32 = 0o700;

/// Trash directory recorded for one mounted volume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeRecord {
    /// Volume identity at the time of recording.
    pub id: VolumeId,
    /// Mount point of the volume.
    pub mount: AbsPath,
    /// File system type name.
    pub fs_type: String,
    /// Trash directory of the volume; the member keeps the name under which
    /// earlier releases wrote it in the registry files.
    #[serde(rename = "journal")]
    pub log: AbsPath,
    /// Earlier trash directories of the volume whose entries were moved
    /// into `log`. Manifests and the index keep the directory they were
    /// written in, so a recorded directory is translated to the current one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previous: Vec<AbsPath>,
}

#[derive(Default, Serialize, Deserialize)]
struct RegistryFile {
    version: u32,
    volumes: Vec<VolumeRecord>,
    /// Directory of the command log (`nurt.log`) of the account; absent while
    /// the command log is kept in the state directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    log: Option<AbsPath>,
}

/// Difference between the registry and the mounted volume, found while
/// resolving a trash directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryChange {
    /// The volume had no trash directory; one was created.
    Created,
    /// Another volume is mounted where the recorded one was; its log
    /// entries are not available on the current volume.
    VolumeReplaced {
        /// Identity of the volume recorded at this mount point.
        previous: VolumeId,
    },
    /// The recorded trash directory no longer exists; it was created again
    /// and the entries it held are lost.
    LogMissing {
        /// Trash directory that disappeared.
        previous: AbsPath,
    },
    /// The volume is mounted at another place than recorded.
    Remounted {
        /// Mount point recorded earlier.
        previous: AbsPath,
    },
    /// The entries of the recorded trash directory were moved into the
    /// system trash of the account.
    Moved {
        /// Trash directory recorded earlier.
        previous: AbsPath,
    },
}

/// Result of looking a mounted volume up in the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// The recorded trash directory exists.
    Current(AbsPath),
    /// The volume was recorded at another mount point and its log
    /// directory exists at the corresponding place under the new mount.
    Relocated {
        /// Trash directory under the current mount point.
        dir: AbsPath,
        /// Mount point recorded earlier.
        previous: AbsPath,
    },
    /// The record no longer matches; a trash directory must be selected.
    Changed(RegistryChange),
    /// The volume is not recorded.
    Unknown,
}

/// Registry of trash directories in the state directory of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registry {
    dir: AbsPath,
    /// The directories of the setting `nurt-trash.anchors`, when it lists
    /// any: the registry is then read from them, not from `volumes.json`.
    anchored: Option<Anchored>,
}

/// The trash directories that the setting `nurt-trash.anchors` allows.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Anchored {
    /// Listed directories, in the order of the setting.
    anchors: Vec<AbsPath>,
    /// Name of the hidden directory that holds the trash in an anchor.
    holder: String,
}

impl Registry {
    /// Registry kept in `state_dir`; nothing is read or created until used.
    #[must_use]
    pub fn new(state_dir: AbsPath) -> Self {
        Self {
            dir: state_dir,
            anchored: None,
        }
    }

    /// Registry of an instance with the `[nurt-trash]` settings `config`:
    /// the one of the account in `state_dir`, or, when the setting
    /// `nurt-trash.anchors` lists directories, the one read from them, so that
    /// the instance neither uses nor records a trash directory of the account.
    #[must_use]
    pub fn for_trash(state_dir: AbsPath, config: &NurtTrashConfig) -> Self {
        let anchored = (!config.anchors.is_empty()).then(|| Anchored {
            anchors: super::listed_anchors(config),
            holder: anchor::trash_dir_name(&config.dir_name, anchor::HOST_OS),
        });
        Self {
            dir: state_dir,
            anchored,
        }
    }

    /// Returns the path of the registry file.
    fn file(&self) -> FsResult<AbsPath> {
        StateLayout::new(self.dir.clone()).volumes()
    }

    /// Recorded trash directories, in mount point order.
    ///
    /// The list is empty when the registry is missing, cannot be parsed or has
    /// another format version.
    ///
    /// # Errors
    ///
    /// Fails with the error of opening or reading the registry file, other
    /// than [`FsErrorKind::NotFound`].
    pub fn load(&self, fs: &dyn Fs) -> FsResult<Vec<VolumeRecord>> {
        match &self.anchored {
            Some(anchored) => anchored.records(fs),
            None => self.load_file(fs).map(|registry| registry.volumes),
        }
    }

    /// Recorded directory of the command log; `None` when the registry names
    /// none or cannot be read, and under the setting `nurt-trash.anchors`,
    /// which records no command log.
    pub fn log(&self, fs: &dyn Fs) -> Option<AbsPath> {
        if self.anchored.is_some() {
            return None;
        }
        self.load_file(fs).ok().and_then(|registry| registry.log)
    }

    /// Records the directory of the command log and keeps the volumes. The call
    /// fails as [`Registry::store`] does; under the setting
    /// `nurt-trash.anchors` it records nothing.
    pub(crate) fn store_log(&self, fs: &dyn FsWrite, dir: &AbsPath) -> FsResult<()> {
        if self.anchored.is_some() {
            return Ok(());
        }
        self.update(fs, |registry| registry.log = Some(dir.clone()))
    }

    /// Loads the registry file.
    fn load_file(&self, fs: &dyn Fs) -> FsResult<RegistryFile> {
        let file = self.file()?;
        let mut handle = match fs.open_read(&file) {
            Ok(handle) => handle,
            Err(error) if error.kind == FsErrorKind::NotFound => return Ok(RegistryFile::default()),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        handle
            .read_to_end(&mut bytes)
            .map_err(|error| io_failure("read", &file, &error))?;
        Ok(serde_json::from_slice::<RegistryFile>(&bytes)
            .ok()
            .filter(|registry| registry.version == FORMAT_VERSION)
            .unwrap_or_default())
    }

    /// Looks up the trash directory of a mounted volume.
    pub(crate) fn lookup(&self, fs: &dyn Fs, volume: &VolumeInfo) -> FsResult<Lookup> {
        if let Some(anchored) = &self.anchored {
            return anchored.lookup(fs, volume);
        }
        let records = self.load(fs)?;
        if let Some(record) = records.iter().find(|record| record.mount == volume.mount) {
            if !same_identity(&record.id, &volume.id) {
                return Ok(Lookup::Changed(RegistryChange::VolumeReplaced {
                    previous: record.id.clone(),
                }));
            }
            return Ok(if is_own_dir(fs, &record.log)? {
                Lookup::Current(record.log.clone())
            } else {
                Lookup::Changed(RegistryChange::LogMissing {
                    previous: record.log.clone(),
                })
            });
        }
        let moved = records
            .iter()
            .find(|record| record.id.uuid.is_some() && same_identity(&record.id, &volume.id));
        let Some(record) = moved else {
            return Ok(Lookup::Unknown);
        };
        if let Some(dir) = relocate(&record.log, &record.mount, &volume.mount)
            && is_dir(fs, &dir)?
        {
            return Ok(Lookup::Relocated {
                dir,
                previous: record.mount.clone(),
            });
        }
        Ok(Lookup::Changed(RegistryChange::Remounted {
            previous: record.mount.clone(),
        }))
    }

    /// Earlier trash directories recorded for the mount point `mount`; empty
    /// when there are none or the registry cannot be read.
    pub(crate) fn previous_of(&self, fs: &dyn Fs, mount: &AbsPath) -> Vec<AbsPath> {
        self.load(fs)
            .unwrap_or_default()
            .into_iter()
            .find(|record| &record.mount == mount)
            .map(|record| record.previous)
            .unwrap_or_default()
    }

    /// Current trash directory of a directory recorded in a manifest or in
    /// the index: the directory itself, or the trash directory that took
    /// over its entries. An unreadable registry translates nothing.
    pub fn current_dir(&self, fs: &dyn Fs, recorded: &AbsPath) -> AbsPath {
        self.load(fs)
            .unwrap_or_default()
            .into_iter()
            .find(|record| record.previous.contains(recorded))
            .map_or_else(|| recorded.clone(), |record| record.log)
    }

    /// Records the trash directory of a mount point, replacing an earlier
    /// record of the same mount point.
    ///
    /// Records of other mount points are kept, also when they name the same
    /// volume: a volume may be mounted at several places at once (bind
    /// mounts), and renames do not cross mounts.
    ///
    /// Under the setting `nurt-trash.anchors` nothing is recorded: the trash
    /// directory in the anchor is the record.
    pub(crate) fn store(&self, fs: &dyn FsWrite, record: VolumeRecord) -> FsResult<()> {
        if self.anchored.is_some() {
            return Ok(());
        }
        self.update(fs, |registry| {
            registry
                .volumes
                .retain(|existing| existing.mount != record.mount);
            registry.volumes.push(record);
            registry
                .volumes
                .sort_by(|left, right| left.mount.cmp(&right.mount));
        })
    }

    /// Changes the registry under its lock and replaces the file atomically.
    fn update(&self, fs: &dyn FsWrite, change: impl FnOnce(&mut RegistryFile)) -> FsResult<()> {
        let scope = maintenance_scope();
        let file = self.file()?;
        ensure_dir_all(fs, &scope, &self.dir)?;
        let lock = self
            .dir
            .join_name(&format!("{VOLUMES_FILE}{LOCK_SUFFIX}"))?;
        let _lock = fs.lock_exclusive(&lock, LOCK_TIMEOUT)?;
        let mut registry = self.load_file(fs)?;
        registry.version = FORMAT_VERSION;
        change(&mut registry);
        let bytes = serde_json::to_vec_pretty(&registry)
            .map_err(|_| FsError::new(FsErrorKind::Io, "encode", Some(file.as_path())))?;
        let temp = write_temp(fs, &scope, &self.dir, VOLUMES_FILE, &bytes)?;
        if let Err(error) = fs.rename(&scope, &temp, &file, RenameMode::Replace) {
            discard(fs, &scope, &temp);
            return Err(error);
        }
        fs.sync_dir(&scope, &self.dir)
    }
}

impl Anchored {
    /// Trash directory that `anchor` holds or would hold.
    fn trash_dir(&self, anchor: &AbsPath) -> FsResult<AbsPath> {
        anchor
            .join_name(&self.holder)?
            .join_name(location::TRASH_NAME)
    }

    /// Trash directory of `volume`: the one in the first listed directory on
    /// the volume, the only place where the trash of the volume may lie; the
    /// volume is unknown while that directory holds no trash.
    fn lookup(&self, fs: &dyn Fs, volume: &VolumeInfo) -> FsResult<Lookup> {
        for listed in &self.anchors {
            if !anchor::is_candidate(fs, listed, volume)? {
                continue;
            }
            let dir = self.trash_dir(listed)?;
            return Ok(if is_own_dir(fs, &dir)? {
                Lookup::Current(dir)
            } else {
                Lookup::Unknown
            });
        }
        Ok(Lookup::Unknown)
    }

    /// Trash directories that the listed directories hold, one per volume:
    /// that of the first listed directory on it, as [`Anchored::lookup`]
    /// finds it. A listed directory that does not exist is left out.
    fn records(&self, fs: &dyn Fs) -> FsResult<Vec<VolumeRecord>> {
        let mut seen: Vec<AbsPath> = Vec::new();
        let mut records = Vec::new();
        for listed in &self.anchors {
            let volume = match fs.volume(listed) {
                Ok(volume) => volume,
                Err(error) if anchor::is_absent(error.kind) => continue,
                Err(error) => return Err(error),
            };
            if seen.contains(&volume.mount) || !anchor::is_candidate(fs, listed, &volume)? {
                continue;
            }
            seen.push(volume.mount.clone());
            let dir = self.trash_dir(listed)?;
            if is_own_dir(fs, &dir)? {
                records.push(VolumeRecord {
                    id: volume.id,
                    mount: volume.mount,
                    fs_type: volume.fs_type,
                    log: dir,
                    previous: Vec::new(),
                });
            }
        }
        records.sort_by(|left, right| left.mount.cmp(&right.mount));
        Ok(records)
    }
}

/// Whether two identities denote the same volume: by UUID and subvolume when
/// both carry a UUID (device numbers may change between boots), otherwise by
/// device number and subvolume.
fn same_identity(left: &VolumeId, right: &VolumeId) -> bool {
    let same_device = match (&left.uuid, &right.uuid) {
        (Some(left_uuid), Some(right_uuid)) => left_uuid == right_uuid,
        _ => left.dev == right.dev,
    };
    same_device && left.subvolume == right.subvolume
}

/// Moves the trash directory `log` from below `from` to the same relative place below `to`, and returns nothing when `log` is not below `from` or the result is not an absolute path.
fn relocate(log: &AbsPath, from: &AbsPath, to: &AbsPath) -> Option<AbsPath> {
    let relative = log.as_path().strip_prefix(from.as_path()).ok()?;
    AbsPath::new(to.as_path().join(relative)).ok()
}

/// Whether `path` is a directory of the user the log writes as; a
/// directory of another user is treated as missing, so that a new log
/// directory of the right user is selected.
fn is_own_dir(fs: &dyn Fs, path: &AbsPath) -> FsResult<bool> {
    match (fs.log_owner(), is_dir(fs, path)?) {
        (_, false) => Ok(false),
        (None, true) => Ok(true),
        (Some(owner), true) => super::location::owned_dir(fs, path, owner),
    }
}

/// Returns whether the path is a directory.
fn is_dir(fs: &dyn Fs, path: &AbsPath) -> FsResult<bool> {
    match fs.metadata(path, Follow::NoFollow) {
        Ok(meta) => Ok(meta.kind == FileKind::Directory),
        Err(error)
            if matches!(
                error.kind,
                FsErrorKind::NotFound | FsErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// Creates `dir` and its missing ancestors.
fn ensure_dir_all(fs: &dyn FsWrite, scope: &TxScope, dir: &AbsPath) -> FsResult<()> {
    let mut missing = Vec::new();
    let mut current = Some(dir.clone());
    while let Some(path) = current {
        match fs.metadata(&path, Follow::Follow) {
            Ok(meta) if meta.kind == FileKind::Directory => break,
            Ok(_) => {
                return Err(FsError::new(
                    FsErrorKind::NotADirectory,
                    "create_dir",
                    Some(path.as_path()),
                ));
            }
            Err(error) if error.kind == FsErrorKind::NotFound => {
                current = path.parent();
                missing.push(path);
            }
            Err(error) => return Err(error),
        }
    }
    for path in missing.iter().rev() {
        if let Err(error) = fs.create_dir(scope, path, STATE_DIR_MODE)
            && error.kind != FsErrorKind::Exists
        {
            return Err(error);
        }
    }
    Ok(())
}

/// State directory of the account.
///
/// The setting `state.dir` decides when set. Otherwise the directory is
/// `$XDG_STATE_HOME/nurt` on Linux and other Unix systems (default
/// `$HOME/.local/state/nurt`), `$HOME/Library/Application Support/Nurt` on
/// macOS and `%LOCALAPPDATA%\Nurt` on Windows (default
/// `%USERPROFILE%\AppData\Local\Nurt`). Relative values of the variables are
/// ignored, as the XDG base directory specification requires.
///
/// # Errors
///
/// Fails with [`FsErrorKind::InvalidPath`] when the resulting directory is
/// not absolute, for example when `state.dir` is a relative path.
pub fn state_dir(host: &dyn Host, config: &StateConfig) -> FsResult<AbsPath> {
    if let Some(dir) = &config.dir {
        return AbsPath::new(PathBuf::from(dir));
    }
    let info = host.info();
    let home = &info.home;
    let dir = match info.os {
        Os::Macos => home
            .join("Library")
            .join("Application Support")
            .join("Nurt"),
        Os::Windows => absolute_var(host, "LOCALAPPDATA")
            .unwrap_or_else(|| home.join("AppData").join("Local"))
            .join("Nurt"),
        _ => absolute_var(host, "XDG_STATE_HOME")
            .unwrap_or_else(|| home.join(".local").join("state"))
            .join("nurt"),
    };
    AbsPath::new(dir)
}

/// Returns the absolute path held by the environment variable when it is set.
fn absolute_var(host: &dyn Host, name: &str) -> Option<PathBuf> {
    host.env_var(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

#[cfg(test)]
#[path = "tests/registry.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
