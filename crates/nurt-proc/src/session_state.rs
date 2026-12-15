// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::session_state
// Responsibility:   State of a session kept in the state directory: base directory, environment and virtual environment.
// Dependencies:     nurt_contracts, serde, sha2
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! State of a session kept in the state directory.
//!
//! The command `session` sets the state; the engine reads the base directory
//! of it for the calls of the session that give no `base`, and `run` merges
//! the environment and the virtual environment into the environment of the
//! program. The state of one session is a file `<state>/sessions/<hash>.json`
//! named by the SHA-256 of the session identifier, readable only by the
//! account of the engine, because environment values can be secrets: reports
//! and the log name the variables but never show their values. A session
//! without state has no file.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::services::EnvVar;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::spawn::Platform;

/// Directory of the state files in the state directory.
const DIR: &str = "sessions";

/// State of one session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionState {
    /// Directory against which the calls of the session resolve relative
    /// paths and `cwd` when they give no `base`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Variables added to the environment of every program of the session;
    /// `None` removes the variable.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, Option<String>>,
    /// Virtual environment that is active in the session: its directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venv: Option<String>,
    /// Limits, file mode creation mask and priority of every program of the
    /// session; the parameters of a call have precedence.
    #[serde(default, skip_serializing_if = "SessionLimits::is_empty")]
    pub limits: SessionLimits,
    /// Form of the results of the calls of the session that do not give it.
    #[serde(default, skip_serializing_if = "SessionOutput::is_empty")]
    pub output: SessionOutput,
}

/// Form of the results of a session: the call parameters `verbosity`, `diff`
/// and `format` that apply to every call of the session that does not give
/// them, so that a client does not repeat them in every call. The values are
/// the names of the call parameters (`quiet`, `stat`, `compact`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionOutput {
    /// `quiet`, `normal` or `detailed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verbosity: Option<String>,
    /// `none`, `stat` or `unified`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    /// `text`, `json`, `markdown` or `compact`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

impl SessionOutput {
    /// Names of the settings and the values each accepts.
    pub const SETTINGS: [(&'static str, &'static [&'static str]); 3] = [
        ("verbosity", &["quiet", "normal", "detailed"]),
        ("diff", &["none", "stat", "unified"]),
        ("format", &["text", "json", "markdown", "compact"]),
    ];

    /// The output sets nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The slot of the setting `name`; `None` for another name.
    pub fn slot(&mut self, name: &str) -> Option<&mut Option<String>> {
        match name {
            "verbosity" => Some(&mut self.verbosity),
            "diff" => Some(&mut self.diff),
            "format" => Some(&mut self.format),
            _ => None,
        }
    }
}

/// Limits that apply to every program of a session, in the way of `ulimit`,
/// `umask` and `nice` set in a shell. A value of `None` keeps what the program
/// inherits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLimits {
    /// File mode creation mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub umask: Option<u32>,
    /// Number of open files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_open_files: Option<u64>,
    /// Number of processes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_processes: Option<u64>,
    /// Size of a written file, in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_file_size: Option<u64>,
    /// Size of the stack, in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stack: Option<u64>,
    /// `false` forbids core files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_dump: Option<bool>,
    /// Niceness from -20 to 19.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub niceness: Option<i8>,
    /// Processor time, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cpu_seconds: Option<u64>,
    /// Memory, in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_memory: Option<u64>,
}

impl SessionLimits {
    /// The limits set nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl SessionState {
    /// The state sets nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.base.is_none()
            && self.env.is_empty()
            && self.venv.is_none()
            && self.limits.is_empty()
            && self.output.is_empty()
    }
}

impl SessionState {
    /// Changes of the environment of a program of the session: the variables
    /// of the state and, for a virtual environment, `VIRTUAL_ENV` and `PATH`
    /// with its `bin` (`Scripts` on Windows) directory first. `inherited_path`
    /// is the `PATH` the program would inherit.
    pub(crate) fn env_changes(
        &self,
        platform: Platform,
        inherited_path: Option<&OsStr>,
    ) -> Vec<EnvVar> {
        let windows = platform == Platform::Windows;
        let mut changes = Vec::new();
        for (name, value) in &self.env {
            if self.venv.is_some() && name == "PATH" {
                continue;
            }
            changes.push(EnvVar {
                name: name.clone(),
                value: value.clone(),
            });
        }
        if let Some(venv) = &self.venv {
            let (separator, slash, directory) = if windows {
                (';', '\\', "Scripts")
            } else {
                (':', '/', "bin")
            };
            let bin = format!("{}{slash}{directory}", venv.trim_end_matches(['/', '\\']));
            let rest = match self.env.get("PATH") {
                Some(path) => path.clone(),
                None => inherited_path.map(|path| path.to_string_lossy().into_owned()),
            };
            let path = match rest.filter(|rest| !rest.is_empty()) {
                Some(rest) => format!("{bin}{separator}{rest}"),
                None => bin,
            };
            changes.push(EnvVar {
                name: "VIRTUAL_ENV".to_owned(),
                value: Some(venv.clone()),
            });
            changes.push(EnvVar {
                name: "PATH".to_owned(),
                value: Some(path),
            });
        }
        changes
    }
}

/// File mode creation mask written as octal digits, `022` or `0o022`; `None`
/// for a text that is no mask from 000 to 777.
#[must_use]
pub fn parse_umask(text: &str) -> Option<u32> {
    let digits = text.trim();
    let digits = digits.strip_prefix("0o").unwrap_or(digits);
    u32::from_str_radix(digits, 8)
        .ok()
        .filter(|mask| *mask <= 0o777 && !digits.is_empty())
}

/// File of the state of `session` in `state_dir`.
#[must_use]
pub fn path(state_dir: &Path, session: &str) -> PathBuf {
    let digest = Sha256::digest(session.as_bytes());
    let name: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    state_dir.join(DIR).join(format!("{name}.json"))
}

/// State of `session`; the empty state when it has none or its file cannot be
/// read.
#[must_use]
pub fn load(state_dir: &Path, session: &str) -> SessionState {
    fs::read(path(state_dir, session))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Keeps `state` as the state of `session`; the empty state removes the file.
///
/// # Errors
///
/// Fails with `E_IO` when the file cannot be written.
pub fn store(state_dir: &Path, session: &str, state: &SessionState) -> Result<()> {
    let target = path(state_dir, session);
    if state.is_empty() {
        return match fs::remove_file(&target) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error(&target, &error)),
        };
    }
    let dir = state_dir.join(DIR);
    fs::create_dir_all(&dir).map_err(|error| io_error(&dir, &error))?;
    let bytes = serde_json::to_vec(state)
        .map_err(|error| Error::new(ErrorCode::Io, format!("session state: {error}")))?;
    let temporary = target.with_extension("json.tmp");
    write_private(&temporary, &bytes).map_err(|error| io_error(&temporary, &error))?;
    fs::rename(&temporary, &target).map_err(|error| io_error(&target, &error))
}

/// Writes the bytes to the file readable only by the owner.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Builds the input and output error for the path.
fn io_error(path: &Path, error: &std::io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!(
            "the state of the session in {} failed: {error}",
            path.display()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a sample state of the session for the tests.
    fn state() -> SessionState {
        SessionState {
            base: Some("/work".to_owned()),
            env: BTreeMap::from([
                ("TOKEN".to_owned(), Some("s3cret".to_owned())),
                ("DROP".to_owned(), None),
            ]),
            venv: Some("/work/.venv".to_owned()),
            limits: SessionLimits::default(),
            output: SessionOutput::default(),
        }
    }

    /// Covers the case: a stored state is read back and a session without state is empty.
    #[test]
    fn a_stored_state_is_read_back_and_a_session_without_state_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(dir.path(), "s-1").is_empty());
        store(dir.path(), "s-1", &state()).unwrap();
        assert_eq!(load(dir.path(), "s-1"), state());
        assert!(load(dir.path(), "s-2").is_empty());
    }

    /// Covers the case: the state of one session does not reach another.
    #[test]
    fn the_state_of_one_session_does_not_reach_another() {
        let dir = tempfile::tempdir().unwrap();
        store(dir.path(), "s-1", &state()).unwrap();
        store(
            dir.path(),
            "s-2",
            &SessionState {
                base: Some("/other".to_owned()),
                ..SessionState::default()
            },
        )
        .unwrap();
        assert_eq!(load(dir.path(), "s-1").base.as_deref(), Some("/work"));
        assert_eq!(load(dir.path(), "s-2").base.as_deref(), Some("/other"));
        assert_ne!(path(dir.path(), "s-1"), path(dir.path(), "s-2"));
    }

    /// Covers the case: the empty state removes the file.
    #[test]
    fn the_empty_state_removes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        store(dir.path(), "s-1", &state()).unwrap();
        assert!(path(dir.path(), "s-1").exists());
        store(dir.path(), "s-1", &SessionState::default()).unwrap();
        assert!(!path(dir.path(), "s-1").exists());
        store(dir.path(), "s-1", &SessionState::default()).unwrap();
    }

    /// Covers the case: the file names no session identifier and is private.
    #[test]
    fn the_file_names_no_session_identifier_and_is_private() {
        let dir = tempfile::tempdir().unwrap();
        store(dir.path(), "secret-session-name", &state()).unwrap();
        let file = path(dir.path(), "secret-session-name");
        assert!(!file.to_string_lossy().contains("secret-session-name"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "{mode:o}");
        }
    }

    /// Covers the case: a virtual environment sets virtual env and puts its bin first.
    #[test]
    fn a_virtual_environment_sets_virtual_env_and_puts_its_bin_first() {
        let state = SessionState {
            venv: Some("/work/.venv/".to_owned()),
            ..SessionState::default()
        };
        let changes = state.env_changes(Platform::Unix, Some(OsStr::new("/usr/bin:/bin")));
        assert_eq!(
            changes,
            [
                EnvVar {
                    name: "VIRTUAL_ENV".to_owned(),
                    value: Some("/work/.venv/".to_owned())
                },
                EnvVar {
                    name: "PATH".to_owned(),
                    value: Some("/work/.venv/bin:/usr/bin:/bin".to_owned())
                },
            ]
        );
        let windows = state.env_changes(Platform::Windows, Some(OsStr::new("C:\\Windows")));
        assert_eq!(
            windows[1].value.as_deref(),
            Some("/work/.venv\\Scripts;C:\\Windows")
        );
        assert_eq!(
            state.env_changes(Platform::Unix, None)[1].value.as_deref(),
            Some("/work/.venv/bin")
        );
    }

    /// Covers the case: the variables of the state come first and an empty value removes a variable.
    #[test]
    fn the_variables_of_the_state_come_first_and_an_empty_value_removes_a_variable() {
        let changes = state().env_changes(Platform::Unix, Some(OsStr::new("/bin")));
        let names: Vec<&str> = changes.iter().map(|change| change.name.as_str()).collect();
        assert_eq!(names, ["DROP", "TOKEN", "VIRTUAL_ENV", "PATH"]);
        assert_eq!(changes[0].value, None);
        assert_eq!(changes[1].value.as_deref(), Some("s3cret"));
        assert_eq!(changes[3].value.as_deref(), Some("/work/.venv/bin:/bin"));
    }

    /// Covers the case: a path of the state is the base of the virtual environment path.
    #[test]
    fn a_path_of_the_state_is_the_base_of_the_virtual_environment_path() {
        let mut with_path = state();
        with_path
            .env
            .insert("PATH".to_owned(), Some("/opt/tools".to_owned()));
        let changes = with_path.env_changes(Platform::Unix, Some(OsStr::new("/bin")));
        let paths: Vec<&EnvVar> = changes
            .iter()
            .filter(|change| change.name == "PATH")
            .collect();
        assert_eq!(paths.len(), 1);
        assert_eq!(
            paths[0].value.as_deref(),
            Some("/work/.venv/bin:/opt/tools")
        );
    }

    /// Covers the case: a state without a virtual environment leaves path alone.
    #[test]
    fn a_state_without_a_virtual_environment_leaves_path_alone() {
        let state = SessionState {
            env: BTreeMap::from([("A".to_owned(), Some("1".to_owned()))]),
            ..SessionState::default()
        };
        let changes = state.env_changes(Platform::Unix, Some(OsStr::new("/bin")));
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].name, "A");
    }

    /// Covers the case: an unreadable file is an empty state.
    #[test]
    fn an_unreadable_file_is_an_empty_state() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path(), "s-1");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"not json").unwrap();
        assert!(load(dir.path(), "s-1").is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
