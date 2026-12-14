// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::spawn::resolve
// Responsibility:   Lookup of the program file in the search path of the child environment.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Lookup of the program file in the search path of the child environment.
//!
//! The search uses `PATH` of the environment the program receives, not of the
//! console process, so a `PATH` given in `env` takes effect. Empty entries of
//! `PATH` are skipped; the working directory is searched only when the
//! program is written with a directory, such as `./tool`.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use nurt_contracts::error::{Candidate, Error, ErrorCode, Result};
use nurt_contracts::record::Launcher;

use super::{ChildEnv, Platform, program_text};

/// Extensions tried on Windows when `PATHEXT` is not set.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";
/// Largest number of similar names offered when a program is not found.
const MAX_CANDIDATES: usize = 5;
/// Names of up to this many characters are offered only at one edit: a
/// short name is close to many unrelated programs (`nurt`: `cut`, `curl`).
const SHORT_NAME_CHARS: usize = 4;
/// A longer similar name may differ in one character of every this many.
const DISTANCE_RATIO: usize = 4;
/// Largest distance at which the first similar name becomes the `fix`: a
/// call that the correction may run again must not start another program.
const FIX_DISTANCE: usize = 1;

/// Program file found for a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Resolved {
    /// The program file.
    pub(crate) path: PathBuf,
    /// How the program is started.
    pub(crate) launcher: Launcher,
}

/// State of a possible program file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileState {
    Runnable,
    NotExecutable,
    Directory,
    Missing,
}

/// Finds the program named by the first element of `command`.
///
/// A name with a directory is taken relative to `cwd`; any other name is
/// looked up in `PATH` of `env`. On Windows the extensions of `PATHEXT` are
/// tried after the name as written, and `.bat` and `.cmd` files are started
/// through the command interpreter.
///
/// # Errors
///
/// Fails with `E_PROGRAM_NOT_FOUND`, listing similar names of the search path
/// as candidates, and with `E_SPAWN` when the named file is a directory or
/// lacks execute permission.
pub(crate) fn resolve(command: &[String], cwd: &Path, env: &ChildEnv) -> Result<Resolved> {
    let name = command.first().map_or("", String::as_str);
    let platform = env.platform();
    let extensions = extensions(env);
    let path = if has_directory(name, platform) {
        find_explicit(name, cwd, platform, &extensions)?
    } else {
        search_path(env, cwd)
            .iter()
            .flat_map(|dir| variants(&dir.join(name), platform, &extensions))
            .find(|candidate| file_state(candidate, platform) == FileState::Runnable)
            .ok_or_else(|| not_found(command, cwd, env, &extensions))?
    };
    Ok(Resolved {
        launcher: launcher_of(&path, platform),
        path,
    })
}

/// Finds the program that a name with a directory part (`./tool`, `/usr/bin/tool`)
/// points to, taken against the working directory of the program (`cwd`), and
/// fails with `E_PROGRAM_NOT_FOUND` when the file does not exist.
fn find_explicit(
    name: &str,
    cwd: &Path,
    platform: Platform,
    extensions: &[String],
) -> Result<PathBuf> {
    let base = cwd.join(name);
    let mut blocked = None;
    for candidate in variants(&base, platform, extensions) {
        match file_state(&candidate, platform) {
            FileState::Runnable => return Ok(candidate),
            FileState::Missing => {}
            state => {
                blocked.get_or_insert((candidate, state));
            }
        }
    }
    match blocked {
        Some((path, FileState::Directory)) => Err(Error::new(
            ErrorCode::Spawn,
            format!(
                "{} is a directory; give the program file as the first element",
                path.display()
            ),
        )
        .with_problem("program_is_directory")),
        Some((path, _)) => Err(Error::new(
            ErrorCode::Spawn,
            format!(
                "{} has no execute permission; grant it or start the file through its interpreter",
                path.display()
            ),
        )
        .with_problem("not_executable")),
        None => Err(Error::new(
            ErrorCode::ProgramNotFound,
            format!(
                "program {} does not exist; check the path relative to the working directory of the program (`cwd`); the console has no current directory",
                base.display()
            ),
        )
        .with_found(name)
        .with_problem("missing_file")),
    }
}

/// Returns `true` when `name` names a directory, so `PATH` is not searched.
fn has_directory(name: &str, platform: Platform) -> bool {
    match platform {
        Platform::Unix => name.contains('/'),
        Platform::Windows => {
            name.contains(['/', '\\']) || name.as_bytes().get(1).is_some_and(|byte| *byte == b':')
        }
    }
}

/// Directories of `PATH` in the child environment. A relative entry is taken
/// against `cwd`, the directory the program starts in, so that the file found
/// is the file the program is started from.
fn search_path(env: &ChildEnv, cwd: &Path) -> Vec<PathBuf> {
    let Some(value) = env.get("PATH") else {
        return Vec::new();
    };
    let entries = match env.platform() {
        Platform::Unix => split_unix(value),
        Platform::Windows => value
            .to_string_lossy()
            .split(';')
            .map(|entry| entry.trim().trim_matches('"'))
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from)
            .collect(),
    };
    entries.into_iter().map(|entry| cwd.join(entry)).collect()
}

/// Splits the search path into directories.
#[cfg(unix)]
fn split_unix(value: &OsStr) -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    value
        .as_bytes()
        .split(|byte| *byte == b':')
        .filter(|entry| !entry.is_empty())
        .map(|entry| PathBuf::from(OsStr::from_bytes(entry)))
        .collect()
}

/// Splits the search path into directories.
#[cfg(not(unix))]
fn split_unix(value: &OsStr) -> Vec<PathBuf> {
    value
        .to_string_lossy()
        .split(':')
        .filter(|entry| !entry.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Extensions of `PATHEXT` on Windows, in order; none on other systems.
fn extensions(env: &ChildEnv) -> Vec<String> {
    if env.platform() == Platform::Unix {
        return Vec::new();
    }
    let value = env
        .get("PATHEXT")
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PATHEXT.to_owned());
    value
        .split(';')
        .map(str::trim)
        .filter(|extension| extension.starts_with('.') && extension.len() > 1)
        .map(str::to_owned)
        .collect()
}

/// Files tried for one program path, in order.
fn variants(base: &Path, platform: Platform, extensions: &[String]) -> Vec<PathBuf> {
    let mut list = Vec::new();
    if platform == Platform::Unix || base.extension().is_some() {
        list.push(base.to_path_buf());
    }
    if platform == Platform::Windows {
        for extension in extensions {
            let mut name = base.as_os_str().to_owned();
            name.push(extension);
            list.push(PathBuf::from(name));
        }
    }
    list
}

/// Returns the state of the file at the path for the platform.
fn file_state(path: &Path, platform: Platform) -> FileState {
    match fs::metadata(path) {
        Err(_) => FileState::Missing,
        Ok(metadata) if metadata.is_dir() => FileState::Directory,
        Ok(metadata) if platform == Platform::Unix && !is_executable(&metadata) => {
            FileState::NotExecutable
        }
        Ok(_) => FileState::Runnable,
    }
}

/// Returns whether the file has an execute permission.
#[cfg(unix)]
fn is_executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    /// Execute permission of the account, the group and others.
    const EXECUTE_BITS: u32 = 0o111;
    metadata.permissions().mode() & EXECUTE_BITS != 0
}

/// Returns true because executability is decided by the extension on this platform.
#[cfg(not(unix))]
fn is_executable(_metadata: &fs::Metadata) -> bool {
    true
}

/// Returns the launcher that is required to run the file.
fn launcher_of(path: &Path, platform: Platform) -> Launcher {
    let batch = path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("bat") || extension.eq_ignore_ascii_case("cmd")
    });
    if platform == Platform::Windows && batch {
        Launcher::Cmd
    } else {
        Launcher::Direct
    }
}

/// Name used to compare program names: on Windows without case and without
/// an extension of `PATHEXT`. `None` when the file name cannot name a
/// program on Windows.
fn comparable_name(file_name: &str, platform: Platform, extensions: &[String]) -> Option<String> {
    match platform {
        Platform::Unix => Some(file_name.to_owned()),
        Platform::Windows => {
            let lower = file_name.to_lowercase();
            extensions.iter().find_map(|extension| {
                lower
                    .strip_suffix(&extension.to_lowercase())
                    .filter(|stem| !stem.is_empty())
                    .map(str::to_owned)
            })
        }
    }
}

/// Builds the error for the command that was not found.
fn not_found(command: &[String], cwd: &Path, env: &ChildEnv, extensions: &[String]) -> Error {
    let name = command.first().map_or("", String::as_str);
    let platform = env.platform();
    let wanted = match platform {
        Platform::Unix => name.to_owned(),
        Platform::Windows => {
            comparable_name(name, platform, extensions).unwrap_or_else(|| name.to_lowercase())
        }
    };
    let mut error = Error::new(
        ErrorCode::ProgramNotFound,
        format!(
            "program `{name}` was not found in PATH; give its full path or add its directory to PATH in `env`"
        ),
    )
    .with_found(name)
    .with_problem("not_in_path");
    let local = variants(&cwd.join(name), platform, extensions)
        .into_iter()
        .any(|path| file_state(&path, platform) == FileState::Runnable);
    if local {
        let mut replaced = command.to_vec();
        if let Some(first) = replaced.first_mut() {
            *first = format!("./{name}");
        }
        error = error.with_fix(program_text(&replaced));
    }
    let similar = similar_names(&wanted, cwd, env, extensions);
    // The best name is the `fix` only when it is one edit away and the only
    // name at that distance: the correction may run the fix at once.
    let sure = similar.first().is_some_and(|(distance, _, _)| {
        *distance <= FIX_DISTANCE && similar.get(1).is_none_or(|(next, _, _)| next > distance)
    });
    for (rank, (_, display, path)) in similar.into_iter().enumerate() {
        let mut replaced = command.to_vec();
        if let Some(first) = replaced.first_mut() {
            first.clone_from(&display);
        }
        let program = program_text(&replaced);
        if rank == 0 && !local && sure {
            error = error.with_fix(program.clone());
        }
        error = error.with_candidate(Candidate {
            rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
            reference: None,
            program,
            why: Some(format!(
                "similar name in the search path: {}",
                path.display()
            )),
        });
    }
    error
}

/// Largest edit distance at which a name is similar to a name of `length`
/// characters: one edit for a name of up to [`SHORT_NAME_CHARS`] characters,
/// else one in every [`DISTANCE_RATIO`] characters.
fn distance_limit(length: usize) -> usize {
    if length <= SHORT_NAME_CHARS {
        1
    } else {
        (length / DISTANCE_RATIO).max(1)
    }
}

/// Whether two names start with the same character. A name that shares
/// nothing at the start with the wanted one is not offered, even when the edit
/// distance is small.
fn starts_alike(wanted: &str, name: &str) -> bool {
    matches!((wanted.chars().next(), name.chars().next()), (Some(a), Some(b)) if a == b)
}

/// Up to [`MAX_CANDIDATES`] program names of the search path closest to
/// `wanted`, with their distance and their files, best first.
fn similar_names(
    wanted: &str,
    cwd: &Path,
    env: &ChildEnv,
    extensions: &[String],
) -> Vec<(usize, String, PathBuf)> {
    let platform = env.platform();
    let limit = distance_limit(wanted.chars().count());
    let mut scored: Vec<(usize, String, String, PathBuf)> = Vec::new();
    for dir in search_path(env, cwd) {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let Some(key) = comparable_name(&file_name, platform, extensions) else {
                continue;
            };
            let distance = edit_distance(wanted, &key);
            if distance == 0 || distance > limit || !starts_alike(wanted, &key) {
                continue;
            }
            let path = entry.path();
            if file_state(&path, platform) != FileState::Runnable {
                continue;
            }
            let display = match platform {
                Platform::Unix => file_name,
                Platform::Windows => file_name
                    .get(..key.len())
                    .map_or_else(|| key.clone(), str::to_owned),
            };
            scored.push((distance, key, display, path));
        }
    }
    scored.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
    scored.dedup_by(|later, earlier| later.1 == earlier.1);
    scored
        .into_iter()
        .take(MAX_CANDIDATES)
        .map(|(distance, _, display, path)| (distance, display, path))
        .collect()
}

/// Levenshtein distance between two texts, counted in characters.
fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    for (row, left_char) in left.chars().enumerate() {
        let mut current = Vec::with_capacity(previous.len());
        current.push(row + 1);
        for (right_char, pair) in right.iter().zip(previous.windows(2)) {
            let [diagonal, above] = pair else {
                continue;
            };
            let before = current.last().copied().unwrap_or(row + 1);
            let substitution = diagonal + usize::from(left_char != *right_char);
            current.push(substitution.min(above + 1).min(before + 1));
        }
        previous = current;
    }
    previous.last().copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::edit_distance;

    /// Covers the case: counts insertions deletions and substitutions.
    #[test]
    fn counts_insertions_deletions_and_substitutions() {
        assert_eq!(edit_distance("cargo", "cargo"), 0);
        assert_eq!(edit_distance("carg", "cargo"), 1);
        assert_eq!(edit_distance("cargoo", "cargo"), 1);
        assert_eq!(edit_distance("crago", "cargo"), 2);
        assert_eq!(edit_distance("", "ls"), 2);
        assert_eq!(edit_distance("naïve", "naive"), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
