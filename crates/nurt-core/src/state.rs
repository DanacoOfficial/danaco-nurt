// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::state
// Responsibility:   State directory of the engine.
// Dependencies:     nurt_contracts, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! State directory of the engine.
//!
//! The state directory holds what the engine keeps between calls and between
//! processes: complete output of programs (`spool`), background jobs
//! (`jobs`), result files and stored pages of results (`results`), the read
//! cache (`readcache`), test and analysis runs (`verify`) and the facts of
//! sessions (`context`). Its location is `state.dir` (variable
//! `NURT_STATE_DIR`) or the state directory of the operating system
//! ([`crate::paths`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

use crate::error::EngineError;

/// Permissions of the directories created by the engine on Unix systems:
/// the state can contain content of user files, so only the account reads it.
#[cfg(unix)]
const PRIVATE_DIR_MODE: u32 = 0o700;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Area of the state directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StateArea {
    /// Complete output of programs.
    Spool,
    /// Background jobs.
    Jobs,
    /// Result files and stored pages of results.
    Results,
    /// Content kept by the read cache.
    ReadCache,
    /// Test and analysis runs kept for comparison.
    Verify,
    /// Facts of sessions: the last result, the changed files and the failed
    /// calls.
    Context,
}

impl StateArea {
    /// Every area, in the order of creation.
    pub const ALL: [Self; 6] = [
        Self::Spool,
        Self::Jobs,
        Self::Results,
        Self::ReadCache,
        Self::Verify,
        Self::Context,
    ];

    /// Name of the subdirectory of the area.
    #[must_use]
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Spool => "spool",
            Self::Jobs => "jobs",
            Self::Results => "results",
            Self::ReadCache => "readcache",
            Self::Verify => "verify",
            Self::Context => "context",
        }
    }
}

/// An open state directory with all its areas.
///
/// # Examples
///
/// ```
/// use nurt_core::state::{StateArea, StateDir};
///
/// let temp = tempfile::tempdir()?;
/// let state = StateDir::open(temp.path().join("state")).map_err(std::io::Error::other)?;
/// assert!(state.area(StateArea::Results).is_dir());
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDir {
    root: PathBuf,
}

impl StateDir {
    /// Opens the state directory at `root`, creating it and its areas when
    /// they are missing.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] when `root` is not absolute or a directory
    /// cannot be created.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, EngineError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(EngineError::relative_path("state directory", &root));
        }
        create_private_dir(&root)
            .map_err(|error| EngineError::io("create the state directory", &root, &error))?;
        for area in StateArea::ALL {
            let dir = root.join(area.dir_name());
            create_private_dir(&dir)
                .map_err(|error| EngineError::io("create the state directory", &dir, &error))?;
        }
        Ok(Self { root })
    }

    /// Opens the state directory of an account for a process that runs with
    /// the rights of the administrator, so that a request the process runs
    /// uses the same state directory as the call that sent it.
    ///
    /// The state directory of the account must exist and belong to the
    /// account. The areas are created with the user and the group of the
    /// account and without following a link (Unix systems); what the process
    /// writes below them as the administrator is given to the account by
    /// [`StateDir::hand_over_to_account`].
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] when the directory is not absolute, is not a
    /// directory of the account or an area cannot be created.
    pub fn open_for_account(
        account: &crate::elevation::AccountLog,
    ) -> Result<Self, EngineError> {
        #[cfg(unix)]
        {
            let root = account.state_dir.clone();
            let identity = account_identity(account)?;
            let names: Vec<&str> = StateArea::ALL.iter().map(|area| area.dir_name()).collect();
            nurt_fs::account::ensure_state_dirs(&identity, &names)
                .map_err(|error| EngineError::io("open the state directory", &root, &error))?;
            Ok(Self { root })
        }
        #[cfg(not(unix))]
        {
            Self::open(account.state_dir.clone())
        }
    }

    /// Gives what a process that runs as the administrator wrote below this
    /// state directory to `account`, and returns how many entries were
    /// changed. Nothing is changed on systems without user identities.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] when the directory is not a directory of the
    /// account or a system call fails.
    pub fn hand_over_to_account(
        &self,
        account: &crate::elevation::AccountLog,
    ) -> Result<u64, EngineError> {
        #[cfg(unix)]
        {
            let identity = account_identity(account)?;
            nurt_fs::account::hand_over_state(&identity).map_err(|error| {
                EngineError::io("hand over the state directory", &self.root, &error)
            })
        }
        #[cfg(not(unix))]
        {
            let _ = account;
            Ok(0)
        }
    }

    /// Root of the state directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Directory of one area.
    #[must_use]
    pub fn area(&self, area: StateArea) -> PathBuf {
        self.root.join(area.dir_name())
    }
}

/// Converts the description of the account log into the identity under which the file system of the account writes.
///
/// # Errors
///
/// Returns an error when the state directory of the account is not an absolute path.
#[cfg(unix)]
fn account_identity(
    account: &crate::elevation::AccountLog,
) -> Result<nurt_fs::account::AccountIdentity, EngineError> {
    let state_dir = nurt_contracts::fs::AbsPath::new(account.state_dir.clone())
        .map_err(|_| EngineError::relative_path("state directory", &account.state_dir))?;
    Ok(nurt_fs::account::AccountIdentity {
        uid: account.uid,
        gid: account.gid,
        state_dir,
    })
}

/// Creates the directory with owner-only access.
fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(PRIVATE_DIR_MODE);
    }
    builder.create(path)
}

/// Writes `bytes` to `path` through a temporary file in the same directory,
/// so that readers never see a partly written file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
    })?;
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&temp, bytes)
        .and_then(|()| fs::rename(&temp, path))
        .inspect_err(|_| {
            fs::remove_file(&temp).ok();
        })
}

/// Content of `path`, or `None` when the file does not exist.
pub(crate) fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Lowercase hexadecimal SHA-256 digest of `data`.
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest.iter() {
        for nibble in [byte >> 4, byte & 0x0f] {
            text.push(char::from_digit(u32::from(nibble), 16).unwrap_or('0'));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: open creates every area.
    #[test]
    fn open_creates_every_area() {
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::open(temp.path().join("nurt")).unwrap();
        for area in StateArea::ALL {
            assert!(state.area(area).is_dir(), "{}", area.dir_name());
        }
        assert_eq!(state.root(), temp.path().join("nurt"));
    }

    /// Covers the case: state directory is private.
    #[cfg(unix)]
    #[test]
    fn state_directory_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::open(temp.path().join("nurt")).unwrap();
        let mode = fs::metadata(state.root()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, PRIVATE_DIR_MODE);
    }

    /// Covers the case: relative root is rejected.
    #[test]
    fn relative_root_is_rejected() {
        let error = StateDir::open("state").unwrap_err();
        assert!(error.message().contains("absolute"));
    }

    /// Covers the case: unwritable root is an io error.
    #[test]
    fn unwritable_root_is_an_io_error() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        fs::write(&file, b"x").unwrap();
        let error = StateDir::open(file.join("state")).unwrap_err();
        assert_eq!(error.status(), nurt_contracts::error::AbiStatus::Io);
    }

    /// Covers the case: atomic write replaces content.
    #[test]
    fn atomic_write_replaces_content() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("dir").join("value.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(read_optional(&path).unwrap().unwrap(), b"two");
        let leftovers = fs::read_dir(temp.path().join("dir")).unwrap().count();
        assert_eq!(leftovers, 1);
    }

    /// Covers the case: a failed write leaves no temporary file.
    #[test]
    fn a_failed_write_leaves_no_temporary_file() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("value.json");
        fs::create_dir(&target).unwrap();
        assert!(write_atomic(&target, b"x").is_err());
        let names: Vec<_> = fs::read_dir(temp.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, [std::ffi::OsString::from("value.json")]);
    }

    /// Covers the case: missing file reads as none.
    #[test]
    fn missing_file_reads_as_none() {
        let temp = tempfile::tempdir().unwrap();
        assert!(
            read_optional(&temp.path().join("absent"))
                .unwrap()
                .is_none()
        );
    }

    /// Covers the case: reading a directory is an error and not a missing file.
    #[test]
    fn reading_a_directory_is_an_error_and_not_a_missing_file() {
        let temp = tempfile::tempdir().unwrap();
        assert!(read_optional(temp.path()).is_err());
    }

    /// Covers the case: atomic write to a path without a parent is an error.
    #[test]
    fn atomic_write_to_a_path_without_a_parent_is_an_error() {
        let error = write_atomic(Path::new("/"), b"x").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    /// Covers the case: digest of empty input is the known value.
    #[test]
    fn digest_of_empty_input_is_the_known_value() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    /// Covers the case: digest is lowercase hexadecimal.
    #[test]
    fn digest_is_lowercase_hexadecimal() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
