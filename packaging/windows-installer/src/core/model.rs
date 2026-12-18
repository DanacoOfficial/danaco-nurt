// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/model.rs
// Responsibility:   Data model shared by the interface and the engine: scope, options, layout and checks; events and results in events.rs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Data model of the setup program.
//!
//! The types that cross to the elevated worker or into the setup log are serialised
//! with serde; the others are plain data.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub(crate) use crate::events::{
    FinishEvent, Job, JobKind, LogLine, ProgressEvent, StageState, Summary, Tone, Undone,
    WorkerEvent,
};

/// Scope of an installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Scope {
    /// For the current user: no administrator rights.
    #[default]
    User,
    /// For all users: administrator rights, `%ProgramFiles%`.
    Machine,
}

impl Scope {
    /// Name used in messages and in the setup log.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Machine => "machine",
        }
    }
}

/// Names of the files that the setup makes next to `nurt.exe` so that the program runs as the
/// compatibility interpreters `cmd`, `pwsh`, `powershell`, `node`, `npm`, `npx`, `sh` and `bash`.
pub(crate) const INTERPRETER_NAMES: [&str; 8] = [
    "cmd.exe",
    "pwsh.exe",
    "powershell.exe",
    "node.exe",
    "npm.exe",
    "npx.exe",
    "sh.exe",
    "bash.exe",
];

/// First configuration of the program, written to `nurt.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ConfigChoices {
    /// `output.language`: `en` or `pl`.
    pub(crate) language: String,
    /// `output.color`: `auto`, `always` or `never`.
    pub(crate) color: String,
    /// `syntax.variant`: `a`, `b` or `c`.
    pub(crate) syntax: String,
}

impl Default for ConfigChoices {
    /// English output, colour when the terminal supports it, syntax variant A.
    fn default() -> Self {
        Self {
            language: "en".into(),
            color: "auto".into(),
            syntax: "a".into(),
        }
    }
}

/// Choices of the user for one installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    /// Scope of the installation.
    pub(crate) scope: Scope,
    /// Folder of `nurt.exe`; empty selects the default of the scope.
    pub(crate) dir: String,
    /// Adds the folder to `PATH`.
    pub(crate) path: bool,
    /// Installs the documentation (effective when the folder is named `bin`).
    pub(crate) docs: bool,
    /// Shortcuts in the Start menu.
    pub(crate) start_menu: bool,
    /// Profile of Windows Terminal.
    pub(crate) terminal_profile: bool,
    /// The profile becomes the default profile of Windows Terminal.
    pub(crate) terminal_default: bool,
    /// Shortcut on the desktop.
    pub(crate) desktop: bool,
    /// Shortcut in the Quick Launch folder.
    pub(crate) quick_launch: bool,
    /// Tab completion in PowerShell.
    pub(crate) completions: bool,
    /// Writes the first configuration.
    pub(crate) write_config: bool,
    /// Values of the first configuration.
    pub(crate) config: ConfigChoices,
    /// Registers the program as the compatibility interpreters: the names of
    /// [`INTERPRETER_NAMES`] next to `nurt.exe`, the folder at the start of `PATH`, `ComSpec` and
    /// the file types `.bat`, `.cmd` and `.ps1`; off by default.
    pub(crate) interpreters: bool,
    /// Replaces `cmd.exe` through Image File Execution Options. Effective only for all users and
    /// together with `interpreters`; off by default.
    pub(crate) replace_cmd: bool,
}

impl Options {
    /// The replacement of `cmd.exe` is chosen and possible: for all users, with the names.
    pub(crate) fn replaces_cmd(&self) -> bool {
        self.replace_cmd && self.interpreters && self.scope == Scope::Machine
    }
}

impl Default for Options {
    /// The choices of the wizard before the user changes any: the scope of the
    /// user, the default folder, `PATH`, documentation, Start menu, first
    /// configuration.
    fn default() -> Self {
        Self {
            scope: Scope::User,
            dir: String::new(),
            path: true,
            docs: true,
            start_menu: true,
            terminal_profile: false,
            terminal_default: false,
            desktop: false,
            quick_launch: false,
            completions: false,
            write_config: true,
            config: ConfigChoices::default(),
            interpreters: false,
            replace_cmd: false,
        }
    }
}

/// Directories of the user for whom the program is installed.
///
/// An elevated process may run as another account than the user who started
/// the wizard, so the directories are passed to it explicitly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct UserPaths {
    /// `%USERPROFILE%`.
    pub(crate) profile: PathBuf,
    /// `%APPDATA%`.
    pub(crate) appdata: PathBuf,
    /// `%LOCALAPPDATA%`.
    pub(crate) local_appdata: PathBuf,
    /// The Documents folder.
    pub(crate) documents: PathBuf,
    /// The desktop folder.
    pub(crate) desktop: PathBuf,
}

/// Places of one installation, derived from the folder of `nurt.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Layout {
    /// Folder of `nurt.exe`.
    pub(crate) bin: PathBuf,
    /// Root of the installation: the parent of a folder named `bin`, otherwise the folder itself.
    pub(crate) root: PathBuf,
    /// The documentation goes to `root\doc`.
    pub(crate) docs: bool,
    /// The root belongs to Nurt alone: `nurt.exe` is in a folder named `bin` below it. Only such
    /// a root gets the product texts and keeps the previous version on an update.
    pub(crate) dedicated: bool,
}

impl Layout {
    /// Derives the places from the folder of `nurt.exe`; `docs` is the choice of the user.
    pub(crate) fn of(bin: &Path, docs: bool) -> Self {
        let named_bin = bin
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("bin"));
        let root = if named_bin {
            bin.parent()
                .map_or_else(|| bin.to_path_buf(), Path::to_path_buf)
        } else {
            bin.to_path_buf()
        };
        Self {
            bin: bin.to_path_buf(),
            root,
            docs: docs && named_bin,
            dedicated: named_bin,
        }
    }

    /// Folder of the documentation.
    pub(crate) fn doc(&self) -> PathBuf {
        self.root.join("doc")
    }

    /// Place of `nurt.exe`.
    pub(crate) fn exe(&self) -> PathBuf {
        self.bin.join("nurt.exe")
    }

    /// Icon of the program written by the setup.
    pub(crate) fn icon(&self) -> PathBuf {
        self.root.join("nurt.ico")
    }

    /// The uninstaller: a copy of the setup.
    pub(crate) fn uninstaller(&self) -> PathBuf {
        self.root.join("uninstall.exe")
    }

    /// File of the setup log.
    pub(crate) fn setup_log(&self) -> PathBuf {
        self.root.join(crate::setup_log::FILE_NAME)
    }

    /// Script of the PowerShell completion.
    pub(crate) fn completion(&self) -> PathBuf {
        if self.docs {
            self.doc().join("completions").join("_nurt.ps1")
        } else {
            self.root.join("completions").join("_nurt.ps1")
        }
    }
}

/// An installation found on the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Existing {
    /// Installed version.
    pub(crate) version: String,
    /// Root of the installation.
    pub(crate) root: PathBuf,
    /// Scope of the installation.
    pub(crate) scope: Scope,
    /// Number of the entries of its setup log; 0 when the setup log is missing.
    pub(crate) entries: usize,
    /// The setup log exists and can be read.
    pub(crate) setup_log_ok: bool,
    /// Version kept in `<root>\backup` by the last update, which Restore can put back; empty when
    /// there is none.
    #[serde(default)]
    pub(crate) previous: String,
}

/// Result of one check of the requirements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Requirement {
    /// `windows`, `architecture`, `space` or `package`.
    pub(crate) id: &'static str,
    /// The requirement is met.
    pub(crate) ok: bool,
    /// Value found.
    pub(crate) found: String,
    /// Value required.
    pub(crate) required: String,
}

/// Result of the check of the folder of `nurt.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocationReport {
    /// Folder after expansion of the variables.
    pub(crate) dir: String,
    /// The first problem; `None` when the folder is acceptable.
    pub(crate) issue: Option<Issue>,
    /// Free space of the volume in bytes; 0 when unknown.
    pub(crate) free: u64,
    /// Space that the installation needs in bytes.
    pub(crate) required: u64,
}

/// A problem of the folder of `nurt.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Issue {
    /// Not a full path or with characters Windows does not accept.
    NotFullPath,
    /// For all users the folder must be inside `%ProgramFiles%`.
    OutsideProgramFiles,
    /// The path is a file.
    IsFile,
    /// The folder cannot be written.
    NotWritable,
    /// Not enough free space.
    NoSpace,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
