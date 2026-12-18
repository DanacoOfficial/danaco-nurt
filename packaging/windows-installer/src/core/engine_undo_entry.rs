// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_undo_entry.rs
// Responsibility:   Undo of one entry of the setup log, used by the rollback of a run and by Undo of a finished installation.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Undo of one entry of the setup log.

use std::fs;
use std::path::{Path, PathBuf};

use super::engine_previous_version::move_merge;
use super::{BACKUP_SUFFIX, Mode};
use crate::model::Scope;
use crate::registry::{self, KeyRecord, ValueRecord};
use crate::setup_log::{Entry, FileRecord};
use crate::{logfile, terminal};

/// Path of the backup of a file.
pub(crate) fn backup_of(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}{BACKUP_SUFFIX}", path.display()))
}

/// Path of the file that a backup belongs to.
pub(super) fn original_of(backup: &Path) -> PathBuf {
    let text = backup.display().to_string();
    PathBuf::from(text.strip_suffix(BACKUP_SUFFIX).unwrap_or(&text))
}

/// Removes a directory tree; a missing directory is not an error.
pub(crate) fn remove_tree(path: &Path) -> Result<(), String> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Undoes one entry of the setup log.
pub(crate) fn undo_entry(entry: &Entry, mode: Mode) -> Result<(), String> {
    match entry {
        Entry::Begin { .. } | Entry::End { .. } => Ok(()),
        Entry::CreateDirs { paths } => {
            undo_dirs(paths);
            Ok(())
        }
        Entry::WriteFiles { dir, files } | Entry::InterpreterNames { dir, files } => {
            undo_files(dir, files, mode)
        }
        Entry::Registry { scope, keys } => undo_registry(*scope, keys, mode),
        Entry::RegistryValues { scope, values } => undo_values(*scope, values),
        Entry::SetPath {
            scope,
            entry,
            previous,
        } => undo_set_path(*scope, entry, previous.as_deref(), mode),
        Entry::Shortcuts { paths, dir_created } => undo_shortcuts(paths, dir_created.as_deref()),
        Entry::TerminalFragment { path, dir_created } => undo_fragment(path, *dir_created),
        Entry::TerminalDefault { files } => {
            terminal::release_default(files).map_err(|error| error.to_string())
        }
        Entry::PowershellProfile { files } => {
            terminal::remove_completion(files).map_err(|error| error.to_string())
        }
        Entry::ConfigFile { path, dir_created } => {
            undo_config(path, dir_created.as_deref(), mode);
            Ok(())
        }
        Entry::KeepPrevious {
            dir,
            moved,
            discarded,
            ..
        } => undo_keep_previous(Path::new(dir), moved, discarded.as_deref(), mode),
    }
}

/// Undoes the move of the earlier installation: a rollback moves it back to the root and puts the
/// backup of an even earlier version back in its place, Undo removes the previous version.
fn undo_keep_previous(
    backup: &Path,
    moved: &[String],
    discarded: Option<&str>,
    mode: Mode,
) -> Result<(), String> {
    if mode == Mode::Remove {
        if let Some(place) = discarded {
            let _ = remove_tree(Path::new(place));
        }
        return remove_tree(backup);
    }
    let Some(root) = backup.parent() else {
        return Err(format!("{}: the folder has no parent", backup.display()));
    };
    let mut failed = Vec::new();
    for name in moved {
        let from = backup.join(name);
        if fs::symlink_metadata(&from).is_ok()
            && let Err(error) = move_merge(&from, &root.join(name))
        {
            failed.push(format!("{}: {error}", from.display()));
        }
    }
    match fs::remove_dir(backup) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            failed.push(format!("{}: {error}", backup.display()));
        }
        _ => {}
    }
    if let Some(place) = discarded
        && Path::new(place).exists()
        && let Err(error) = fs::rename(place, backup)
    {
        failed.push(format!("{place}: {error}"));
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// Removes the folders that an entry created, the deepest first; a folder that is not empty stays.
fn undo_dirs(paths: &[String]) {
    for path in paths.iter().rev() {
        match fs::remove_dir(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => logfile::line(&format!("the folder stays: {path}: {error}")),
        }
    }
}

/// Removes the shortcuts of an entry and the folder that the entry created.
fn undo_shortcuts(paths: &[String], dir_created: Option<&str>) -> Result<(), String> {
    for path in paths {
        remove_file_quietly(path)?;
    }
    if let Some(dir) = dir_created {
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}

/// Removes the Windows Terminal fragment and, when the entry created it, its folder.
fn undo_fragment(path: &str, dir_created: bool) -> Result<(), String> {
    remove_file_quietly(path)?;
    if dir_created && let Some(parent) = Path::new(path).parent() {
        let _ = fs::remove_dir(parent);
    }
    Ok(())
}

/// The configuration of the user is never removed by Undo; a rollback removes the file that the
/// run wrote and the folder that it created.
fn undo_config(path: &str, dir_created: Option<&str>, mode: Mode) {
    if mode == Mode::Rollback {
        let _ = fs::remove_file(path);
        if let Some(dir) = dir_created {
            let _ = fs::remove_dir(dir);
        }
    }
}

/// Undoes a change of `PATH`: a rollback writes the previous value back, Undo removes the entry.
fn undo_set_path(
    scope: Scope,
    entry: &str,
    previous: Option<&str>,
    mode: Mode,
) -> Result<(), String> {
    if mode == Mode::Rollback {
        registry::write_path(scope, previous).map_err(|error| error.to_string())
    } else {
        registry::path_delete(scope, entry)
            .and_then(|_| remove_empty_path(scope, previous))
            .map_err(|error| error.to_string())
    }
}

/// Removes `PATH` of the scope when it did not exist before the setup and Undo left it empty,
/// so that the account is as it was before the setup.
fn remove_empty_path(scope: Scope, previous: Option<&str>) -> std::io::Result<()> {
    if previous.is_none() && registry::read_path(scope)?.is_some_and(|text| text.is_empty()) {
        registry::write_path(scope, None)?;
    }
    Ok(())
}

/// Removes a file; a missing file is not an error.
fn remove_file_quietly(path: &str) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{path}: {error}"))
        }
        _ => Ok(()),
    }
}

/// Removes the files of an entry; a rollback puts the replaced files back from their backups.
fn undo_files(dir: &str, files: &[FileRecord], mode: Mode) -> Result<(), String> {
    let mut failed = Vec::new();
    for file in files {
        let path = Path::new(dir).join(&file.path);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error)
                if mode == Mode::Remove
                    && file.path.eq_ignore_ascii_case("uninstall.exe")
                    && matches!(error.raw_os_error(), Some(5 | 32)) =>
            {
                // The uninstaller that started this run still holds the file: a helper deletes it after the exit.
                logfile::line(&format!("deferred until the exit: {}", path.display()));
                crate::app::delete_file_after_exit(&path);
                continue;
            }
            Err(error) => {
                failed.push(format!("{}: {error}", path.display()));
                continue;
            }
        }
        if mode == Mode::Rollback && file.replaced {
            let backup = backup_of(&path);
            if backup.exists() {
                let _ = fs::rename(&backup, &path);
            }
        }
        remove_empty_parents(&path, Path::new(dir));
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// Undoes the keys of an entry: a rollback restores them, Undo deletes them.
fn undo_registry(scope: Scope, keys: &[KeyRecord], mode: Mode) -> Result<(), String> {
    let mut failed = Vec::new();
    for record in keys {
        let result = if mode == Mode::Rollback {
            registry::restore(scope, &record.key, &record.previous)
        } else {
            registry::delete_tree(scope, &record.key)
        };
        if let Err(error) = result {
            failed.push(format!("{}: {error}", record.key));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// Puts registry values back. A value that somebody else changed after the setup wrote it stays
/// as it is.
fn undo_values(scope: Scope, values: &[ValueRecord]) -> Result<(), String> {
    let mut failed = Vec::new();
    let mut environment = false;
    for record in values {
        if let Err(error) = registry::restore_value(scope, record) {
            failed.push(format!("{}: {error}", record.key));
        }
        environment |= record.key == registry::environment_path(scope);
    }
    if environment {
        crate::sys::broadcast_environment_change();
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// Removes the empty folders between a removed file and `stop`.
fn remove_empty_parents(path: &Path, stop: &Path) {
    let mut current = path.parent();
    while let Some(directory) = current {
        if directory == stop || !directory.starts_with(stop) {
            break;
        }
        if fs::remove_dir(directory).is_err() {
            break;
        }
        current = directory.parent();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
