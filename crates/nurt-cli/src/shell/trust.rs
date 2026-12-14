// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::trust
// Responsibility:   Check of the owner and of the permissions of a startup file before it is read.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Check of the owner and of the permissions of a startup file.
//!
//! A startup file runs with the rights of the account that starts the
//! session, so a file that another account can write would let that account
//! act as this one. On Linux and macOS a startup file is read only when the
//! file and its directory belong to the account or to the administrator
//! (user 0), and neither is writable by the group or by others; a directory
//! with the sticky bit may be writable. On Windows the files are in the
//! profile of the account (`%APPDATA%`), whose access list is inherited from
//! the profile, and the check is not made.

use std::path::Path;

/// The user identifier of the account that runs the session: the owner of the
/// first of `places` that exists. The places are directories that the account
/// created for itself: its state directory and its home directory. `None` on
/// a system without user identifiers or when no place exists.
#[cfg(unix)]
#[must_use]
pub fn account_uid(places: &[Option<&Path>]) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;

    places
        .iter()
        .flatten()
        .find_map(|place| std::fs::metadata(place).ok())
        .map(|metadata| metadata.uid())
}

/// The user identifier of the account that runs the session; on this system
/// there are none.
#[cfg(not(unix))]
#[must_use]
pub fn account_uid(places: &[Option<&Path>]) -> Option<u32> {
    let _ = places;
    None
}

/// Checks the file `path` for the account whose user identifier is `owner`.
///
/// # Errors
///
/// Returns the reason when the file cannot be inspected, belongs to another
/// account or can be written by the group or by others.
#[cfg(unix)]
pub fn check(path: &Path, owner: Option<u32>) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;

    let file = std::fs::metadata(path).map_err(|error| error.to_string())?;
    verify(path, file.uid(), file.mode(), owner, false)?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        let directory = std::fs::metadata(parent).map_err(|error| error.to_string())?;
        verify(parent, directory.uid(), directory.mode(), owner, true)?;
    }
    Ok(())
}

/// Checks the file `path` for the account whose user identifier is `owner`;
/// on this system nothing is checked.
///
/// # Errors
///
/// Never fails.
#[cfg(not(unix))]
pub fn check(path: &Path, owner: Option<u32>) -> Result<(), String> {
    let _ = (path, owner);
    Ok(())
}

/// Verifies the owner and the mode of the file.
#[cfg(unix)]
fn verify(
    path: &Path,
    uid: u32,
    mode: u32,
    owner: Option<u32>,
    directory: bool,
) -> Result<(), String> {
    const GROUP_OR_OTHERS_WRITE: u32 = 0o022;
    const STICKY: u32 = 0o1000;
    if uid != 0 && Some(uid) != owner {
        return Err(format!(
            "{} belongs to the user {uid}, not to the account that starts the session or to the administrator",
            path.display()
        ));
    }
    let sticky_directory = directory && mode & STICKY != 0;
    if mode & GROUP_OR_OTHERS_WRITE != 0 && !sticky_directory {
        return Err(format!(
            "{} can be written by the group or by others (mode {:o}); run `chmod go-w`",
            path.display(),
            mode & 0o7777
        ));
    }
    Ok(())
}

#[cfg(test)]
#[cfg(unix)]
#[allow(clippy::unwrap_used, reason = "tests report a failure by panicking")]
mod tests {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    use super::*;

    /// Returns the owner of the path.
    fn own_uid(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().uid()
    }

    /// Creates a temporary directory and a file with the modes.
    fn file_in(mode_dir: u32, mode_file: u32) -> (tempfile::TempDir, std::path::PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("nurt");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode_dir)).unwrap();
        let file = dir.join("init.nurt");
        std::fs::write(&file, "x\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode_file)).unwrap();
        (root, file)
    }

    /// Covers the case: a private file of the account is trusted.
    #[test]
    fn a_private_file_of_the_account_is_trusted() {
        let (_root, file) = file_in(0o700, 0o600);
        assert_eq!(check(&file, Some(own_uid(&file))), Ok(()));
    }

    /// Covers the case: a file that others can write is not trusted.
    #[test]
    fn a_file_that_others_can_write_is_not_trusted() {
        let (_root, file) = file_in(0o700, 0o666);
        let problem = check(&file, Some(own_uid(&file))).unwrap_err();
        assert!(
            problem.contains("written by the group or by others"),
            "{problem}"
        );
        let (_root, file) = file_in(0o770, 0o644);
        assert!(check(&file, Some(own_uid(&file))).is_err());
    }

    /// Covers the case: a file of another account is not trusted.
    #[test]
    fn a_file_of_another_account_is_not_trusted() {
        let (_root, file) = file_in(0o700, 0o600);
        let other = own_uid(&file) + 1;
        if other != 0 {
            let problem = check(&file, Some(other)).unwrap_err();
            assert!(problem.contains("belongs to the user"), "{problem}");
        }
    }

    /// Covers the case: a missing file is reported.
    #[test]
    fn a_missing_file_is_reported() {
        assert!(check(Path::new("/nonexistent/nurt/init.nurt"), None).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
