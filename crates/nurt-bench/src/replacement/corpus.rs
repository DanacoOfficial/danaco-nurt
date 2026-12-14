// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::replacement::corpus
// Responsibility:   Loading of the command, script and reference task corpora.
// Dependencies:     error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Loading of the command, script and reference task corpora.
//!
//! The corpus directory has three parts:
//!
//! | Directory | Content |
//! |---|---|
//! | `agent-commands` | JSON Lines files; one record `{command, shell, os, source, count}` per line; further directories of the same format are given as extra command directories |
//! | `scripts` | bash and PowerShell script files in any depth |
//! | `reference-tasks` | one JSON file per reference task |

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{BenchError, Result};

/// Directory of the command files below the corpus directory.
pub const COMMANDS_DIRECTORY: &str = "agent-commands";

/// Directory of the script files below the corpus directory.
pub const SCRIPTS_DIRECTORY: &str = "scripts";

/// Directory of the reference task files below the corpus directory.
pub const TASKS_DIRECTORY: &str = "reference-tasks";

/// Number of bytes of a script read to find its interpreter line.
const INTERPRETER_LINE_BYTES: u64 = 200;

/// Shell a corpus command is written for.
///
/// The variants are declared in the alphabetical order of their names, which
/// is the order of the corpus files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    /// bash and compatible POSIX shells.
    Bash,
    /// The Windows command interpreter.
    Cmd,
    /// PowerShell.
    Pwsh,
}

/// Operating system a corpus command is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SystemKind {
    /// Any system.
    Any,
    /// Linux.
    Linux,
    /// macOS.
    Macos,
    /// Windows.
    Windows,
}

/// Language of a script, as `nurt migrate` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// bash.
    Bash,
    /// PowerShell.
    PowerShell,
    /// Batch file of `cmd`.
    Cmd,
}

impl Language {
    /// Returns the value of the option `--language` of `nurt migrate`.
    #[must_use]
    pub const fn option(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::PowerShell => "powershell",
            Self::Cmd => "cmd",
        }
    }

    /// Returns the file name extension of a script in this language.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Bash => "sh",
            Self::PowerShell => "ps1",
            Self::Cmd => "bat",
        }
    }
}

/// One command of the agent command corpus with its frequency.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CommandRecord {
    /// Text of the command.
    pub command: String,
    /// Shell of the command.
    pub shell: Shell,
    /// System of the command.
    pub os: SystemKind,
    /// Name of the corpus source.
    pub source: String,
    /// Number of occurrences of the command in the source.
    pub count: u64,
}

/// One script file of the script corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptFile {
    /// Path of the file.
    pub path: PathBuf,
    /// Path below the script directory, with `/` as the separator.
    pub name: String,
    /// First component of the name: `repository` or `external`.
    pub group: String,
    /// The first two components of the name when the name has more than two
    /// components, otherwise the group.
    pub set: String,
    /// Language of the script.
    pub language: Language,
}

/// One reference task of the second measure.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReferenceTask {
    /// Identifier of the task, also the name of its file.
    pub id: String,
    /// Category of the task.
    pub category: String,
    /// Calls of the bash tool that solve the task, in order.
    pub bash: Vec<String>,
    /// Calls of the Nurt tool that solve the task, in order.
    pub nurt: Vec<String>,
}

/// Loads the command records of all `*.jsonl` files of the corpus and of the
/// extra command directories.
///
/// The extra directories hold command files of the same format that are not
/// part of the corpus, for example commands of the transcripts of the agents
/// of the user. Records with the same source, shell, system and command are
/// merged by adding their counts. The result is sorted by those four members.
///
/// # Errors
///
/// Returns [`BenchError::Io`] for an unreadable file or directory and
/// [`BenchError::Format`] for a line that is not a command record.
pub fn load_commands(corpus: &Path, extra: &[PathBuf]) -> Result<Vec<CommandRecord>> {
    let mut files = Vec::new();
    let directories = std::iter::once(corpus.join(COMMANDS_DIRECTORY)).chain(extra.iter().cloned());
    for directory in directories {
        files.extend(read_directory(&directory)?.into_iter().filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        }));
    }
    files.sort();
    let mut merged: BTreeMap<(String, Shell, SystemKind, String), u64> = BTreeMap::new();
    for path in files {
        let text = fs::read_to_string(&path).map_err(|source| BenchError::io(&path, source))?;
        for (number, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let record: CommandRecord = serde_json::from_str(line).map_err(|error| {
                BenchError::format(
                    &path,
                    "agent command record",
                    format!("line {}: {error}", number + 1),
                )
            })?;
            *merged
                .entry((record.source, record.shell, record.os, record.command))
                .or_insert(0) += record.count;
        }
    }
    Ok(merged
        .into_iter()
        .map(|((source, shell, os, command), count)| CommandRecord {
            command,
            shell,
            os,
            source,
            count,
        })
        .collect())
}

/// Loads the script files of the corpus, sorted by name; a corpus without a
/// script directory has no scripts.
///
/// A file is a script when its extension is `sh`, `bash`, `ps1` or `psm1`, or
/// when it has no extension and starts with an interpreter line of a shell.
///
/// # Errors
///
/// Returns [`BenchError::Io`] for an unreadable directory.
pub fn load_scripts(corpus: &Path) -> Result<Vec<ScriptFile>> {
    let root = corpus.join(SCRIPTS_DIRECTORY);
    let mut found = Vec::new();
    if !root.is_dir() {
        return Ok(found);
    }
    collect_scripts(&root, &root, &mut found)?;
    found.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(found)
}

/// Loads the reference tasks of the corpus, sorted by identifier; a corpus
/// without a task directory has no tasks.
///
/// # Errors
///
/// Returns [`BenchError::Io`] for an unreadable file or directory and
/// [`BenchError::Format`] for a file that is not a reference task.
pub fn load_tasks(corpus: &Path) -> Result<Vec<ReferenceTask>> {
    let directory = corpus.join(TASKS_DIRECTORY);
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = read_directory(&directory)?
        .into_iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect::<Vec<_>>();
    files.sort();
    let mut tasks = Vec::with_capacity(files.len());
    for path in files {
        let text = fs::read_to_string(&path).map_err(|source| BenchError::io(&path, source))?;
        let task: ReferenceTask = serde_json::from_str(&text)
            .map_err(|error| BenchError::format(&path, "reference task", error.to_string()))?;
        tasks.push(task);
    }
    tasks.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(tasks)
}

/// Returns the sorted entries of the directory.
fn read_directory(directory: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(directory).map_err(|source| BenchError::io(directory, source))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| BenchError::io(directory, source))?;
        paths.push(entry.path());
    }
    paths.sort();
    Ok(paths)
}

/// Collects the scripts below the directory into the list.
fn collect_scripts(root: &Path, directory: &Path, found: &mut Vec<ScriptFile>) -> Result<()> {
    for path in read_directory(directory)? {
        if path.is_dir() {
            collect_scripts(root, &path, found)?;
            continue;
        }
        let Some(language) = script_language(&path) else {
            continue;
        };
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let parts: Vec<String> = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect();
        let group = parts.first().cloned().unwrap_or_default();
        let set = if parts.len() > 2 {
            parts.get(..2).unwrap_or_default().join("/")
        } else {
            group.clone()
        };
        found.push(ScriptFile {
            path: path.clone(),
            name: parts.join("/"),
            group,
            set,
            language,
        });
    }
    Ok(())
}

/// The language of a script file, from its extension or, for a file without
/// one, from its interpreter line; `None` when the file is not a script.
fn script_language(path: &Path) -> Option<Language> {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase());
    match extension.as_deref() {
        Some("sh" | "bash") => Some(Language::Bash),
        Some("ps1" | "psm1") => Some(Language::PowerShell),
        Some("bat" | "cmd") => Some(Language::Cmd),
        Some(_) => None,
        None => language_of_interpreter_line(path),
    }
}

/// Returns the language named by the interpreter line of the file.
fn language_of_interpreter_line(path: &Path) -> Option<Language> {
    let file = fs::File::open(path).ok()?;
    let mut head = Vec::new();
    file.take(INTERPRETER_LINE_BYTES)
        .read_to_end(&mut head)
        .ok()?;
    let end = head
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(head.len(), |position| position + 1);
    let first = String::from_utf8_lossy(head.get(..end).unwrap_or_default()).into_owned();
    if !first.starts_with("#!") {
        return None;
    }
    if first.contains("pwsh") || first.contains("powershell") {
        Some(Language::PowerShell)
    } else if first.contains("sh") {
        Some(Language::Bash)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "tests/corpus.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
