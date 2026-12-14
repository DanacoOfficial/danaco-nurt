// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::persist
// Responsibility:   The state of a shell session that outlives one call of `nurt -c`: the base directory, the exported variables, the aliases and the functions.
// Dependencies:     serde, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The state of a shell session that outlives one call.
//!
//! A person keeps the directory, the variables and the aliases of a session
//! while the session runs. A program that calls `nurt -c` once per command,
//! such as the Bash tool of an agent, starts a new process each time, so the
//! state is written to a file between the calls. The file belongs to the
//! session named by `session.id` (the variable `NURT_SESSION`), lies in the
//! directory `shell-sessions` of the state directory, is readable by the
//! account only and is removed when it has not been used for `session.ttl`.
//!
//! Without a session identifier nothing is kept: `cd`, `export` and the other
//! words change the state of the one call only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

/// Name of the directory of the state directory that holds the files of the
/// sessions.
pub const DIRECTORY: &str = "shell-sessions";

/// Longest name of a file of a session, without the extension.
const NAME_LIMIT: usize = 120;

/// The state of a session that is kept between calls.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The base directory set by `cd`.
    pub base: Option<String>,
    /// The variables set by `export`.
    pub env: BTreeMap<String, String>,
    /// The aliases, by name.
    pub aliases: BTreeMap<String, String>,
    /// The definitions of the functions, in the order they were made.
    pub functions: Vec<String>,
}

/// The name of the file of the session `id`: the characters that are not
/// letters, digits, `.`, `_` or `-` are written as `_`, so that no identifier
/// reaches outside the directory of the sessions.
fn file_name(id: &str) -> String {
    let safe: String = id
        .chars()
        .take(NAME_LIMIT)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    format!("{}.json", safe.trim_start_matches('.'))
}

/// The path of the file of the session `id` below the state directory `state`.
#[must_use]
pub fn path(state: &Path, id: &str) -> PathBuf {
    state.join(DIRECTORY).join(file_name(id))
}

/// Reads the state of the session `id`. A file that is missing, cannot be read
/// or has not been used for `ttl` gives the empty state, and an expired file is
/// removed.
#[must_use]
pub fn load(state: &Path, id: &str, ttl: Duration, now: SystemTime) -> Saved {
    let file = path(state, id);
    let expired = std::fs::metadata(&file)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| now.duration_since(modified).is_ok_and(|age| age > ttl));
    if expired {
        std::fs::remove_file(&file).ok();
        return Saved::default();
    }
    std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Writes the state of the session `id`: to a new file that then replaces the
/// old one, so that a call that reads the file never sees half of it.
///
/// # Errors
///
/// Returns the reason when the file cannot be written.
pub fn save(state: &Path, id: &str, saved: &Saved) -> Result<(), String> {
    let file = path(state, id);
    let directory = file
        .parent()
        .ok_or_else(|| "the file of the session has no directory".to_owned())?;
    create_private_directory(directory)?;
    let text = serde_json::to_string_pretty(saved)
        .map_err(|error| format!("cannot encode the state of the session: {error}"))?;
    let temporary = directory.join(format!(".{}.{}.tmp", file_name(id), std::process::id()));
    write_private_file(&temporary, text.as_bytes())?;
    std::fs::rename(&temporary, &file).map_err(|error| {
        std::fs::remove_file(&temporary).ok();
        format!("cannot replace {}: {error}", file.display())
    })
}

/// Creates the directory readable only by the owner.
#[cfg(unix)]
fn create_private_directory(directory: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;

    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))
}

/// Creates the directory.
#[cfg(not(unix))]
fn create_private_directory(directory: &Path) -> Result<(), String> {
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))
}

/// Writes the file readable only by the owner.
#[cfg(unix)]
fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Writes the file.
#[cfg(not(unix))]
fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a sample saved state for the tests.
    fn sample() -> Saved {
        Saved {
            base: Some("/srv/app".to_owned()),
            env: BTreeMap::from([("CI".to_owned(), "1".to_owned())]),
            aliases: BTreeMap::from([("ll".to_owned(), "list -l".to_owned())]),
            functions: vec!["define hi() { list \"/srv\" }".to_owned()],
        }
    }

    /// Covers the case: identifiers cannot leave the directory.
    #[test]
    fn identifiers_cannot_leave_the_directory() {
        assert_eq!(file_name("agent-7"), "agent-7.json");
        assert_eq!(file_name("../../etc/x"), "_.._etc_x.json");
        assert_eq!(file_name(".hidden"), "hidden.json");
        assert_eq!(file_name("a b/c"), "a_b_c.json");
        assert!(file_name(&"x".repeat(500)).len() <= NAME_LIMIT + ".json".len());
    }

    /// Covers the case: a saved state is read back.
    #[test]
    fn a_saved_state_is_read_back() {
        let state = tempfile::tempdir().unwrap();
        save(state.path(), "s1", &sample()).unwrap();
        let loaded = load(
            state.path(),
            "s1",
            Duration::from_secs(60),
            SystemTime::now(),
        );
        assert_eq!(loaded, sample());
        assert_eq!(
            load(
                state.path(),
                "other",
                Duration::from_secs(60),
                SystemTime::now()
            ),
            Saved::default()
        );
    }

    /// Covers the case: a state that was not used for the ttl is dropped.
    #[test]
    fn a_state_that_was_not_used_for_the_ttl_is_dropped() {
        let state = tempfile::tempdir().unwrap();
        save(state.path(), "s1", &sample()).unwrap();
        let later = SystemTime::now() + Duration::from_secs(3600);
        assert_eq!(
            load(state.path(), "s1", Duration::from_secs(60), later),
            Saved::default()
        );
        assert!(!path(state.path(), "s1").exists());
    }

    /// Covers the case: a damaged file gives the empty state.
    #[test]
    fn a_damaged_file_gives_the_empty_state() {
        let state = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(state.path().join(DIRECTORY)).unwrap();
        std::fs::write(path(state.path(), "s1"), "not json").unwrap();
        assert_eq!(
            load(
                state.path(),
                "s1",
                Duration::from_secs(60),
                SystemTime::now()
            ),
            Saved::default()
        );
    }

    /// Covers the case: the file is private and leaves no temporary file.
    #[cfg(unix)]
    #[test]
    fn the_file_is_private_and_leaves_no_temporary_file() {
        use std::os::unix::fs::PermissionsExt;

        let state = tempfile::tempdir().unwrap();
        save(state.path(), "s1", &sample()).unwrap();
        let file = path(state.path(), "s1");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
        let names: Vec<_> = std::fs::read_dir(file.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(names.len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
