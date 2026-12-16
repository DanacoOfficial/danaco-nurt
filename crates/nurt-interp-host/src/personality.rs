// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-interp-host::personality
// Responsibility:   Selection of the interpreter by the program name and by the override variable.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Selection of the interpreter for one start of the Nurt executable.

use std::ffi::OsStr;

/// Name of the environment variable that overrides the selection by program name.
pub const PERSONALITY_VARIABLE: &str = "NURT_PERSONALITY";

/// Name of the environment variable in which `run` passes the directories
/// whose changes it records, joined as `PATH` is. An interpreter of Nurt
/// started under such a run does not record its changes in a log entry of its
/// own when they lie in one of the directories, so that each change is
/// recorded once, in the entry of the run.
pub const WATCH_VARIABLE: &str = "NURT_RUN_WATCH";

/// Name of the environment variable in which `run` passes, with
/// [`WATCH_VARIABLE`], the path of a marker file that exists while the run
/// tracks the changes. A process that outlives the run, and inherited the
/// variables, finds the file gone: its interpreter of Nurt then records its
/// changes in an entry of its own.
pub const MARKER_VARIABLE: &str = "NURT_RUN_MARKER";

/// Extension of the file of the users of a marker, next to the marker file
/// (`<pid>-<n>.users` beside `<pid>-<n>.run`): an interpreter that leaves its
/// changes to the run holds a shared lock on it while it works, and the run
/// waits for the exclusive lock before its last scan.
pub const MARKER_USERS_EXTENSION: &str = "users";

/// Name of the directory of the marker files below the state directory.
pub const MARKER_DIRECTORY: &str = "run-markers";

/// Extension of the marker file of a live run.
pub const MARKER_EXTENSION: &str = "run";

/// The marker file that `value`, the value of [`MARKER_VARIABLE`], names,
/// when it has the shape that `run` gives: an absolute path in a directory
/// [`MARKER_DIRECTORY`], with the name `<pid>-<n>.run`.
///
/// The variable is inherited and can be set by anyone, and an interpreter
/// removes a marker that no run locks any more; a value of another shape is
/// therefore no marker, so no other file is ever locked or removed.
#[must_use]
pub fn marker_file(value: &std::ffi::OsStr) -> Option<&std::path::Path> {
    let path = std::path::Path::new(value);
    if !path.is_absolute() {
        return None;
    }
    let in_directory = path
        .parent()
        .and_then(std::path::Path::file_name)
        .is_some_and(|name| name == MARKER_DIRECTORY);
    let named = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .and_then(|name| name.strip_suffix(MARKER_EXTENSION))
        .and_then(|stem| stem.strip_suffix('.'))
        .and_then(|stem| stem.split_once('-'))
        .is_some_and(|(pid, n)| {
            [pid, n]
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        });
    (in_directory && named).then_some(path)
}

/// Interpreter selected for one start of the Nurt executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Personality {
    /// The language and the commands of Nurt.
    Nurt,
    /// POSIX `sh` (also `dash` and `ash`).
    Sh,
    /// GNU `bash`.
    Bash,
    /// `cmd.exe` batch interpreter.
    Cmd,
    /// PowerShell (`pwsh`, `powershell`, `pwsh-preview`).
    Pwsh,
    /// Node.js (`node`, `nodejs`).
    Node,
    /// The `npm` package manager.
    Npm,
    /// The `npx` package runner.
    Npx,
}

impl Personality {
    /// Every personality in the order of the canonical names.
    pub const ALL: [Personality; 8] = [
        Personality::Nurt,
        Personality::Sh,
        Personality::Bash,
        Personality::Cmd,
        Personality::Pwsh,
        Personality::Node,
        Personality::Npm,
        Personality::Npx,
    ];

    /// Selection by the file name of `argv[0]`: stem without extension, lower case.
    ///
    /// `sh`, `dash`, `ash` give [`Personality::Sh`]; `bash` gives
    /// [`Personality::Bash`]; `cmd` gives [`Personality::Cmd`]; `pwsh`,
    /// `powershell`, `pwsh-preview` give [`Personality::Pwsh`]; `node`,
    /// `nodejs` give [`Personality::Node`]; `npm` and `npx` give their own
    /// personalities; every other name gives [`Personality::Nurt`]. Both `/`
    /// and `\` separate directories on every platform.
    pub fn from_program_name(argv0: &OsStr) -> Personality {
        let lossy = argv0.to_string_lossy();
        let file_name = lossy.rsplit(['/', '\\']).next().unwrap_or("");
        let stem = match file_name.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem,
            _ => file_name,
        };
        match stem.to_lowercase().as_str() {
            "sh" | "dash" | "ash" => Personality::Sh,
            "bash" => Personality::Bash,
            "cmd" => Personality::Cmd,
            "pwsh" | "powershell" | "pwsh-preview" => Personality::Pwsh,
            "node" | "nodejs" => Personality::Node,
            "npm" => Personality::Npm,
            "npx" => Personality::Npx,
            _ => Personality::Nurt,
        }
    }

    /// Selection with the override: a value of [`PERSONALITY_VARIABLE`] equal to
    /// a name returned by [`Personality::name`] wins over `argv[0]`; an empty or
    /// unknown value is ignored.
    pub fn select(argv0: &OsStr, overriding: Option<&OsStr>) -> Personality {
        overriding
            .and_then(Personality::from_name)
            .unwrap_or_else(|| Personality::from_program_name(argv0))
    }

    /// Canonical name: `nurt`, `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm`, `npx`.
    pub fn name(self) -> &'static str {
        match self {
            Personality::Nurt => "nurt",
            Personality::Sh => "sh",
            Personality::Bash => "bash",
            Personality::Cmd => "cmd",
            Personality::Pwsh => "pwsh",
            Personality::Node => "node",
            Personality::Npm => "npm",
            Personality::Npx => "npx",
        }
    }

    /// The personality whose canonical name equals `name` exactly, or `None`.
    pub fn from_name(name: &OsStr) -> Option<Personality> {
        let name = name.to_str()?;
        Personality::ALL
            .into_iter()
            .find(|personality| personality.name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the personality that the program name selects.
    fn pick(argv0: &str) -> Personality {
        Personality::from_program_name(OsStr::new(argv0))
    }

    /// Covers the case: every name selects its personality.
    #[test]
    fn every_name_selects_its_personality() {
        let cases = [
            ("sh", Personality::Sh),
            ("dash", Personality::Sh),
            ("ash", Personality::Sh),
            ("bash", Personality::Bash),
            ("cmd", Personality::Cmd),
            ("pwsh", Personality::Pwsh),
            ("powershell", Personality::Pwsh),
            ("pwsh-preview", Personality::Pwsh),
            ("node", Personality::Node),
            ("nodejs", Personality::Node),
            ("npm", Personality::Npm),
            ("npx", Personality::Npx),
            ("nurt", Personality::Nurt),
            ("anything-else", Personality::Nurt),
        ];
        for (name, expected) in cases {
            assert_eq!(pick(name), expected, "name {name}");
        }
    }

    /// Covers the case: extension is ignored.
    #[test]
    fn extension_is_ignored() {
        assert_eq!(pick("cmd.exe"), Personality::Cmd);
        assert_eq!(pick("pwsh.exe"), Personality::Pwsh);
        assert_eq!(pick("powershell.exe"), Personality::Pwsh);
        assert_eq!(pick("node.exe"), Personality::Node);
        assert_eq!(pick("npm.cmd"), Personality::Npm);
        assert_eq!(pick("sh.exe"), Personality::Sh);
        assert_eq!(pick("nurt.exe"), Personality::Nurt);
    }

    /// Covers the case: case is ignored.
    #[test]
    fn case_is_ignored() {
        assert_eq!(pick("CMD.EXE"), Personality::Cmd);
        assert_eq!(pick("PowerShell.exe"), Personality::Pwsh);
        assert_eq!(pick("Bash"), Personality::Bash);
        assert_eq!(pick("NODE"), Personality::Node);
    }

    /// Covers the case: directories are ignored.
    #[test]
    fn directories_are_ignored() {
        assert_eq!(pick("/bin/sh"), Personality::Sh);
        assert_eq!(pick("/usr/bin/bash"), Personality::Bash);
        assert_eq!(pick("./npx"), Personality::Npx);
        assert_eq!(pick(r"C:\Windows\System32\cmd.exe"), Personality::Cmd);
        assert_eq!(pick(r"C:\Program Files\Nurt\pwsh.exe"), Personality::Pwsh);
        assert_eq!(pick("/opt/node/bin/nurt"), Personality::Nurt);
        assert_eq!(pick("/opt/bash/nurt"), Personality::Nurt);
    }

    /// Covers the case: only the last extension is removed.
    #[test]
    fn only_the_last_extension_is_removed() {
        assert_eq!(pick("bash.old"), Personality::Bash);
        assert_eq!(pick("sh.tar.gz"), Personality::Nurt);
        assert_eq!(pick(".sh"), Personality::Nurt);
        assert_eq!(pick(""), Personality::Nurt);
    }

    /// Covers the case: override wins over program name.
    #[test]
    fn override_wins_over_program_name() {
        let selected = Personality::select(OsStr::new("nurt"), Some(OsStr::new("bash")));
        assert_eq!(selected, Personality::Bash);
        let selected = Personality::select(OsStr::new("cmd.exe"), Some(OsStr::new("node")));
        assert_eq!(selected, Personality::Node);
        let selected = Personality::select(OsStr::new("sh"), Some(OsStr::new("nurt")));
        assert_eq!(selected, Personality::Nurt);
    }

    /// Covers the case: empty override is ignored.
    #[test]
    fn empty_override_is_ignored() {
        let selected = Personality::select(OsStr::new("bash"), Some(OsStr::new("")));
        assert_eq!(selected, Personality::Bash);
    }

    /// Covers the case: unknown override is ignored.
    #[test]
    fn unknown_override_is_ignored() {
        let selected = Personality::select(OsStr::new("cmd"), Some(OsStr::new("zsh")));
        assert_eq!(selected, Personality::Cmd);
        let selected = Personality::select(OsStr::new("cmd"), Some(OsStr::new("powershell")));
        assert_eq!(selected, Personality::Cmd);
        let selected = Personality::select(OsStr::new("cmd"), Some(OsStr::new("BASH")));
        assert_eq!(selected, Personality::Cmd);
    }

    /// Covers the case: absent override uses program name.
    #[test]
    fn absent_override_uses_program_name() {
        assert_eq!(
            Personality::select(OsStr::new("npm"), None),
            Personality::Npm
        );
    }

    /// Covers the case: names are canonical and round trip.
    #[test]
    fn names_are_canonical_and_round_trip() {
        let names: Vec<&str> = Personality::ALL.iter().map(|p| p.name()).collect();
        assert_eq!(
            names,
            ["nurt", "sh", "bash", "cmd", "pwsh", "node", "npm", "npx"]
        );
        for personality in Personality::ALL {
            assert_eq!(
                Personality::from_name(OsStr::new(personality.name())),
                Some(personality)
            );
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
