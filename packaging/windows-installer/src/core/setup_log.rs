// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/setup_log.rs
// Responsibility:   Setup log: a JSON Lines file with one entry for every change of an installation, read in reverse by Repair and Undo.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Setup log.
//!
//! The setup log is a file of the setup and not the setup log of `nurt`. It is written
//! next to the program, in `setup-log.jsonl` of the root of the installation.
//! Every line is one JSON object: the number of the entry `n`, the UTC time `t`,
//! the kind of the change `op` and the fields of that kind. The format is
//! `nurt-setup-log/1`; `packaging/windows-installer/README.md` describes every
//! kind.
//!
//! A run writes `setup-log.jsonl.new`; the run that ends well replaces the
//! setup log of an earlier installation with it, so that a failed run leaves the
//! earlier setup log untouched.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::logfile;
use crate::model::{Options, Scope};
use crate::registry::{KeyRecord, ValueRecord};

/// Name of the setup log in the root of the installation.
pub(crate) const FILE_NAME: &str = "setup-log.jsonl";

/// Suffix of the setup log that a run is writing.
pub(crate) const WRITING_SUFFIX: &str = ".new";

/// Identifier of the format of the setup log.
pub(crate) const FORMAT: &str = "nurt-setup-log/1";

/// A file that the setup wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileRecord {
    /// Path relative to the folder of the entry.
    pub(crate) path: String,
    /// SHA-256 sum of the content that was written.
    pub(crate) sha256: String,
    /// Size in bytes.
    pub(crate) size: u64,
    /// A file of an earlier installation was replaced.
    pub(crate) replaced: bool,
}

/// A settings file of Windows Terminal whose default profile was changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SettingsRecord {
    /// Path of `settings.json`.
    pub(crate) path: String,
    /// The default profile before the change; `None` when the file named none.
    pub(crate) previous: Option<String>,
}

/// A PowerShell profile that got the block of the completion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProfileRecord {
    /// Path of the profile.
    pub(crate) path: String,
    /// The profile existed before.
    pub(crate) existed: bool,
}

/// One change of an installation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum Entry {
    /// Start of a run: the facts that Repair needs to run it again.
    Begin {
        /// Identifier of the format.
        format: String,
        /// Version that the run installs.
        version: String,
        /// Target of the setup.
        target: String,
        /// Folder of `nurt.exe`.
        bin: String,
        /// Root of the installation.
        root: String,
        /// Choices of the user.
        options: Options,
    },
    /// Folders that the run created, parents first.
    CreateDirs {
        /// Paths.
        paths: Vec<String>,
    },
    /// Files that the run wrote below a folder.
    WriteFiles {
        /// The folder.
        dir: String,
        /// The files.
        files: Vec<FileRecord>,
    },
    /// Registry keys that the run wrote, with their state before.
    Registry {
        /// Hive: the scope of the installation.
        scope: Scope,
        /// The keys.
        keys: Vec<KeyRecord>,
    },
    /// The names of the compatibility interpreters that the run made next to `nurt.exe`: hard
    /// links to it, or copies where the volume cannot link.
    InterpreterNames {
        /// The folder of `nurt.exe`.
        dir: String,
        /// The files.
        files: Vec<FileRecord>,
    },
    /// Registry values that the run wrote, with their state before.
    RegistryValues {
        /// Hive: the scope of the installation.
        scope: Scope,
        /// The values.
        values: Vec<ValueRecord>,
    },
    /// The folder of `nurt.exe` was added to `PATH`.
    SetPath {
        /// Scope of the `PATH`.
        scope: Scope,
        /// The entry that was added.
        entry: String,
        /// The value before; `None` when `PATH` did not exist.
        previous: Option<String>,
    },
    /// Shortcuts that the run created.
    Shortcuts {
        /// Paths of the `.lnk` files.
        paths: Vec<String>,
        /// A folder of the Start menu that the run created.
        dir_created: Option<String>,
    },
    /// The fragment of Windows Terminal with the profile.
    TerminalFragment {
        /// Path of the fragment file.
        path: String,
        /// The folder of the fragment was created by the run.
        dir_created: bool,
    },
    /// The profile became the default profile of Windows Terminal.
    TerminalDefault {
        /// The settings files that changed.
        files: Vec<SettingsRecord>,
    },
    /// The block of the completion was added to PowerShell profiles.
    PowershellProfile {
        /// The profiles that changed.
        files: Vec<ProfileRecord>,
    },
    /// The first configuration of the program.
    ConfigFile {
        /// Path of `nurt.toml`.
        path: String,
        /// The folder was created by the run.
        dir_created: Option<String>,
    },
    /// The earlier installation of another version was moved to the folder of the previous
    /// version, so that the root holds exactly the files of the new version.
    KeepPrevious {
        /// The folder of the previous version, `<root>\backup`.
        dir: String,
        /// Version of the earlier installation; empty when its setup log was unreadable.
        version: String,
        /// Names of the files and folders of the root that were moved.
        moved: Vec<String>,
        /// Folder that holds the backup of an even earlier version until the run is committed.
        discarded: Option<String>,
    },
    /// End of a run.
    End {
        /// Number of the entries written before this one.
        entries: u64,
        /// `complete`.
        result: String,
    },
}

/// A line of the file: the entry with its number and time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Record {
    /// Number of the entry; the beginning is 0.
    pub(crate) n: u64,
    /// UTC time, ISO 8601.
    pub(crate) t: String,
    /// The change.
    #[serde(flatten)]
    pub(crate) entry: Entry,
}

/// A setup log that a run writes.
#[derive(Debug, Default)]
pub(crate) struct SetupLog {
    records: Vec<Record>,
    file: Option<File>,
    path: Option<PathBuf>,
}

impl SetupLog {
    /// An empty setup log that keeps its entries in memory.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Appends an entry and returns its number.
    pub(crate) fn push(&mut self, entry: Entry) -> u64 {
        let n = self.records.len() as u64;
        let record = Record {
            n,
            t: logfile::timestamp(),
            entry,
        };
        self.write_line(&record);
        self.records.push(record);
        n
    }

    /// Appends `record` as a line to the attached file and flushes it, so that
    /// a run that stops leaves every entry written so far; without a file it
    /// does nothing.
    fn write_line(&mut self, record: &Record) {
        if let Some(file) = self.file.as_mut()
            && let Ok(line) = serde_json::to_string(record)
        {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }

    /// Starts to write the entries to a file; the entries so far are written first.
    pub(crate) fn attach(&mut self, path: &Path) -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(path)?;
        for record in &self.records {
            if let Ok(line) = serde_json::to_string(record) {
                writeln!(file, "{line}")?;
            }
        }
        file.flush()?;
        self.file = Some(file);
        self.path = Some(path.to_path_buf());
        Ok(())
    }

    /// Tells whether the entries are written to a file.
    pub(crate) fn is_attached(&self) -> bool {
        self.file.is_some()
    }

    /// Closes the file and returns its path.
    pub(crate) fn detach(&mut self) -> Option<PathBuf> {
        self.file = None;
        self.path.take()
    }

    /// The entries written so far.
    pub(crate) fn records(&self) -> &[Record] {
        &self.records
    }
}

/// Reads a setup log; a line that cannot be read makes the setup log unreadable.
pub(crate) fn read(path: &Path) -> Result<Vec<Record>, String> {
    let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut records = Vec::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|error| format!("{}: {error}", path.display()))?;
        if line.trim().is_empty() {
            continue;
        }
        let record: Record = serde_json::from_str(&line)
            .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))?;
        records.push(record);
    }
    match records.first() {
        Some(Record {
            entry: Entry::Begin { format, .. },
            ..
        }) if format == FORMAT => Ok(records),
        Some(_) => Err(format!(
            "{}: the first entry is not a beginning of the format {FORMAT}",
            path.display()
        )),
        None => Err(format!("{}: the setup log is empty", path.display())),
    }
}

/// The setup log ended with the entry `end`.
pub(crate) fn is_complete(records: &[Record]) -> bool {
    matches!(
        records.last(),
        Some(Record {
            entry: Entry::End { .. },
            ..
        })
    )
}

/// Replaces the setup log of an installation with the one that a run wrote.
pub(crate) fn commit(root: &Path) -> std::io::Result<()> {
    let writing = root.join(format!("{FILE_NAME}{WRITING_SUFFIX}"));
    fs::rename(writing, root.join(FILE_NAME))
}

/// Path of the setup log that a run writes.
pub(crate) fn writing_path(root: &Path) -> PathBuf {
    root.join(format!("{FILE_NAME}{WRITING_SUFFIX}"))
}

#[cfg(test)]
#[path = "tests/setup_log.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
