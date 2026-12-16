// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::spawn::internal
// Responsibility:   Fallback of `run` to the compatibility interpreters of the Nurt executable.
// Dependencies:     nurt_interp_host
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Fallback of `run` to the compatibility interpreters of the Nurt executable.
//!
//! The names `sh`, `bash`, `cmd`, `pwsh`, `powershell`, `node`, `npm` and
//! `npx` start a program of the system when `PATH` has one. When it has none,
//! `run` starts the Nurt executable itself with the variable
//! `NURT_PERSONALITY` set to the canonical name of the interpreter, so a
//! machine without bash, PowerShell or Node.js still runs `run ["bash", ...]`.
//! The variable `NURT_PREFER_INTERNAL` with the value `1` reverses the order:
//! the interpreter of Nurt is started even when `PATH` has the program.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_interp_host::{MARKER_VARIABLE, PERSONALITY_VARIABLE, Personality, WATCH_VARIABLE};

use super::{ChildEnv, Platform};

/// Name of the variable that makes `run` prefer the interpreters of Nurt.
pub(crate) const PREFER_VARIABLE: &str = "NURT_PREFER_INTERNAL";

/// Value of [`PREFER_VARIABLE`] that turns the preference on.
const PREFER_VALUE: &str = "1";

/// Canonical name of the interpreter of Nurt that stands for the program name
/// `name`, or `None` when the name is not one of the eight names.
///
/// A name with a directory never stands for an interpreter. On Windows the
/// comparison ignores case and an extension `.exe`.
pub(crate) fn interpreter_of(name: &str, platform: Platform) -> Option<&'static str> {
    let lowered;
    let bare = match platform {
        Platform::Unix => name,
        Platform::Windows => {
            lowered = name.to_lowercase();
            lowered.strip_suffix(".exe").unwrap_or(&lowered)
        }
    };
    if bare == "powershell" {
        return Some(Personality::Pwsh.name());
    }
    Personality::from_name(OsStr::new(bare))
        .filter(|personality| *personality != Personality::Nurt)
        .map(Personality::name)
}

/// Whether the environment of the program turns the preference for the
/// interpreters of Nurt on.
pub(crate) fn prefers_internal(env: &ChildEnv) -> bool {
    env.get(PREFER_VARIABLE)
        .is_some_and(|value| value == OsStr::new(PREFER_VALUE))
}

/// The running executable when it is the Nurt executable, `None` when the
/// process is another program that embeds the engine.
pub(crate) fn executable() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?;
    is_nurt_executable(&path).then_some(path)
}

/// Whether the file name of `path` is `nurt` or the name of an interpreter, in
/// any case and with or without an extension.
pub(crate) fn is_nurt_executable(path: &Path) -> bool {
    // A Windows path is read on every system, so both separators count.
    let text = path.to_string_lossy();
    let name = text.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = Path::new(name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    stem == "nurt" || Personality::from_program_name(OsStr::new(&stem)) != Personality::Nurt
}

/// The environment `vars` with [`PERSONALITY_VARIABLE`] set to `personality`.
pub(crate) fn with_personality(
    vars: Arc<[(OsString, OsString)]>,
    personality: &str,
) -> Arc<[(OsString, OsString)]> {
    with_variable(&vars, PERSONALITY_VARIABLE, OsString::from(personality))
}

/// The environment `vars` with the variable `variable` set to `value`; an
/// earlier value of the variable, in any case of its name, is replaced.
pub(crate) fn with_variable(
    vars: &[(OsString, OsString)],
    variable: &str,
    value: OsString,
) -> Arc<[(OsString, OsString)]> {
    let mut changed: Vec<(OsString, OsString)> = vars
        .iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case(variable))
        .cloned()
        .collect();
    changed.push((OsString::from(variable), value));
    Arc::from(changed)
}

/// The environment `vars` with [`WATCH_VARIABLE`] naming the directories
/// `watch` whose changes the run records and [`MARKER_VARIABLE`] naming the
/// marker file `marker` of the run; `None` when there are no directories or
/// one cannot be joined into the value.
pub(crate) fn with_watch_marker(
    vars: &[(OsString, OsString)],
    watch: &[PathBuf],
    marker: &OsStr,
) -> Option<Arc<[(OsString, OsString)]>> {
    let joined = std::env::join_paths(watch)
        .ok()
        .filter(|_| !watch.is_empty())?;
    let with_watch = with_variable(vars, WATCH_VARIABLE, joined);
    Some(with_variable(
        &with_watch,
        MARKER_VARIABLE,
        marker.to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the eight names stand for interpreters.
    #[test]
    fn the_eight_names_stand_for_interpreters() {
        let cases = [
            ("sh", "sh"),
            ("bash", "bash"),
            ("cmd", "cmd"),
            ("pwsh", "pwsh"),
            ("powershell", "pwsh"),
            ("node", "node"),
            ("npm", "npm"),
            ("npx", "npx"),
        ];
        for platform in [Platform::Unix, Platform::Windows] {
            for (name, expected) in cases {
                assert_eq!(interpreter_of(name, platform), Some(expected), "{name}");
            }
        }
    }

    /// Covers the case: other names do not.
    #[test]
    fn other_names_do_not() {
        for name in [
            "nurt",
            "dash",
            "zsh",
            "nodejs",
            "pwsh-preview",
            "",
            "./sh",
            "/bin/sh",
        ] {
            assert_eq!(interpreter_of(name, Platform::Unix), None, "{name}");
        }
        assert_eq!(interpreter_of("dir\\sh", Platform::Windows), None);
    }

    /// Covers the case: case and extension count only on windows.
    #[test]
    fn case_and_extension_count_only_on_windows() {
        assert_eq!(interpreter_of("CMD.EXE", Platform::Windows), Some("cmd"));
        assert_eq!(
            interpreter_of("PowerShell.exe", Platform::Windows),
            Some("pwsh")
        );
        assert_eq!(interpreter_of("Node", Platform::Windows), Some("node"));
        assert_eq!(interpreter_of("CMD", Platform::Unix), None);
        assert_eq!(interpreter_of("sh.exe", Platform::Unix), None);
    }

    /// Covers the case: executable names of nurt are recognised.
    #[test]
    fn executable_names_of_nurt_are_recognised() {
        for name in [
            "/usr/bin/nurt",
            "C:\\Nurt\\nurt.exe",
            "/bin/sh",
            "bash",
            "CMD.EXE",
            "/x/npx",
        ] {
            assert!(is_nurt_executable(Path::new(name)), "{name}");
        }
        for name in [
            "/usr/bin/python3",
            "nurt_proc-1a2b3c",
            "/x/process-9f",
            "tool",
        ] {
            assert!(!is_nurt_executable(Path::new(name)), "{name}");
        }
    }

    /// Covers the case: the watched directories and the marker file are passed
    /// to the program, and no variable is set without directories.
    #[test]
    fn the_watched_directories_and_the_marker_are_passed_to_the_program() {
        let vars: Arc<[(OsString, OsString)]> = Arc::from(vec![(
            OsString::from(WATCH_VARIABLE),
            OsString::from("/old"),
        )]);
        let watch = [PathBuf::from("/srv/app"), PathBuf::from("/srv/lib")];
        let marker = OsStr::new("/state/run-markers/1-0.run");
        let changed = with_watch_marker(&vars, &watch, marker).unwrap();
        assert_eq!(changed.len(), 2);
        let value = |name: &str| {
            changed
                .iter()
                .find(|(found, _)| found == name)
                .map(|(_, value)| value.clone())
                .unwrap()
        };
        let paths: Vec<PathBuf> = std::env::split_paths(&value(WATCH_VARIABLE)).collect();
        assert_eq!(paths, watch);
        assert_eq!(value(MARKER_VARIABLE), marker.to_owned());
        assert!(with_watch_marker(&vars, &[], marker).is_none());
    }

    /// Covers the case: personality replaces an earlier value.
    #[test]
    fn personality_replaces_an_earlier_value() {
        let vars: Arc<[(OsString, OsString)]> = Arc::from(vec![
            (OsString::from("A"), OsString::from("1")),
            (OsString::from(PERSONALITY_VARIABLE), OsString::from("node")),
        ]);
        let changed = with_personality(vars, "bash");
        let names: Vec<&OsString> = changed.iter().map(|(name, _)| name).collect();
        assert_eq!(
            names,
            [&OsString::from("A"), &OsString::from(PERSONALITY_VARIABLE)]
        );
        assert_eq!(changed[1].1, OsString::from("bash"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
