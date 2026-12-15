// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::named
// Responsibility:   Paths named in the command line of a program outside the watched directories.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Paths named in the command line of a program outside the watched
//! directories.
//!
//! A run watches its working directory, or the directories of `watch`. A
//! program that names a file elsewhere (`rm /var/tmp/a/old.log`,
//! `sed -i s/a/b/ /srv/app/app.conf`, `sh -c "echo x > /var/tmp/a/out"`)
//! changes it outside the watch, where nothing keeps its previous content and
//! `undo` has nothing to restore. The paths that the command line names are
//! therefore added to the watched scope: their previous content is kept
//! before the start and the changes are recorded after the end, as for a file
//! that the program writes through a descriptor.
//!
//! A device, a pipe, a socket and a path below `/proc` or `/sys` is never
//! added: `curl -o /dev/null` names no file whose content could be kept.
//!
//! A path is added when it is not inside a watched directory, lies in a
//! directory that exists and is not a system directory, and, for a
//! directory, holds few entries: a scan of a large tree would cost more than
//! the run. A path that is left out because it is too large or protected is
//! returned as `skipped`, so that the plan can say that changes there are not
//! recorded.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use nurt_contracts::protect::{Facts, protection};

/// Largest number of entries below a named directory that the scope accepts.
const TREE_ENTRIES_MAX: usize = 2_000;

/// Number of leading words of a command line searched for the program, so that
/// `sudo`, `env` and `nice` in front of it are passed over.
const PROGRAM_WORDS: usize = 4;

/// Programs that start a shell on the text given after `-c`.
const SHELLS: [&str; 6] = ["sh", "bash", "dash", "zsh", "ksh", "ash"];

/// Programs whose purpose is to remove, replace or overwrite what they name,
/// so that a path of theirs that cannot be recorded makes the run irreversible.
const DESTRUCTIVE: [&str; 9] = [
    "rm", "rmdir", "unlink", "mv", "shred", "truncate", "dd", "sed", "tee",
];

/// Paths of a command line that lie outside the watched directories.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Named {
    /// Paths that the run now tracks.
    pub(super) tracked: Vec<PathBuf>,
    /// Paths left out because they are too large or protected.
    pub(super) skipped: Vec<PathBuf>,
}

impl Named {
    /// The command line starts a program that removes or overwrites what it
    /// names and names a path that is not tracked.
    pub(super) fn unrecorded_destruction(&self, command: &[String]) -> bool {
        !self.skipped.is_empty() && is_destructive(command)
    }
}

/// Returns the file name of the word.
fn base_name(word: &str) -> Option<&str> {
    Path::new(word).file_name().and_then(|name| name.to_str())
}

/// Whether the program of `command`, after the wrappers that precede it, is
/// one of the destructive programs.
fn is_destructive(command: &[String]) -> bool {
    command
        .iter()
        .take(PROGRAM_WORDS)
        .any(|word| base_name(word).is_some_and(|name| DESTRUCTIVE.contains(&name)))
}

/// Paths named in `command` that lie outside every directory of `watch`.
/// Relative names are taken from `cwd`.
pub(super) fn outside(command: &[String], cwd: &Path, watch: &[PathBuf]) -> Named {
    let mut found: BTreeSet<PathBuf> = BTreeSet::new();
    for word in words(command) {
        let Some(path) = resolve(&word, cwd) else {
            continue;
        };
        if watch.iter().any(|root| path.starts_with(root)) {
            continue;
        }
        found.insert(path);
    }
    let mut named = Named::default();
    for path in found {
        if named
            .tracked
            .iter()
            .chain(&named.skipped)
            .any(|outer| path.starts_with(outer))
        {
            continue;
        }
        if is_special(&path) || !exists_or_creatable(&path) {
            continue;
        }
        if is_protected(&path) || !is_small(&path) {
            named.skipped.push(path);
        } else {
            named.tracked.push(path);
        }
    }
    named
}

/// The words of the command line that may name a path: its arguments, the
/// value of an option given as `--name=value` or `name=value`, and, for a
/// shell started with `-c`, the words of the script.
fn words(command: &[String]) -> Vec<String> {
    let mut words = Vec::new();
    let shell = command
        .first()
        .and_then(|program| base_name(program))
        .is_some_and(|name| SHELLS.contains(&name));
    let mut previous = "";
    for argument in command.iter().skip(1) {
        if shell && previous == "-c" {
            words.extend(script_words(argument));
        } else {
            words.extend(argument_words(argument));
        }
        previous = argument;
    }
    words
}

/// The text of an argument that may be a path: the argument itself, or the
/// part after the first `=` of an option or an assignment.
fn argument_words(argument: &str) -> Vec<String> {
    if argument.starts_with('-') && !argument.contains('=') {
        return Vec::new();
    }
    match argument.split_once('=') {
        Some((name, value)) if !value.is_empty() && !name.contains('/') => {
            vec![value.to_owned()]
        }
        _ => vec![argument.to_owned()],
    }
}

/// The words of the text of a shell script, without quotes and separators.
fn script_words(script: &str) -> Vec<String> {
    script
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '<' | '>' | '(' | ')'))
        .map(|word| word.trim_matches(|c| matches!(c, '\'' | '"' | '`')))
        .filter(|word| !word.is_empty())
        .flat_map(argument_words)
        .collect()
}

/// Characters of a regular expression or a pattern; a word with one of them
/// that names nothing on disk is an expression (`/^#\[cfg`, `/tests?/`), not
/// a path the program creates.
const PATTERN_CHARS: [char; 12] = ['^', '$', '[', ']', '*', '?', '(', ')', '{', '}', '|', '\\'];

/// The absolute path that `word` names, or `None` for a word that is no path:
/// one without a slash that names nothing in `cwd`, an empty one, a URL, or a
/// pattern that names nothing.
fn resolve(word: &str, cwd: &Path) -> Option<PathBuf> {
    if word.is_empty() || word.contains('\0') || word.contains("://") {
        return None;
    }
    if word.contains(PATTERN_CHARS) && !cwd.join(word).exists() {
        return None;
    }
    let candidate = if word.starts_with('/') {
        PathBuf::from(word)
    } else if word.contains('/') || word == ".." || word == "." || cwd.join(word).exists() {
        cwd.join(word)
    } else {
        return None;
    };
    Some(normalize(&candidate))
}

/// The path without `.` and `..` components; no file system is read.
fn normalize(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other.as_os_str()),
        }
    }
    normal
}

/// Directories whose entries the kernel makes up: they hold no content that
/// a log could keep or restore.
const KERNEL_ROOTS: [&str; 2] = ["/proc", "/sys"];

/// The path names something that is neither a file nor a directory (a
/// device such as `/dev/null`, a pipe, a socket; a link is followed, so
/// `/dev/stdout` counts by what it leads to), or lies below a directory of
/// [`KERNEL_ROOTS`]. Such a path has no previous content to keep and no
/// change to record.
fn is_special(path: &Path) -> bool {
    KERNEL_ROOTS.iter().any(|root| path.starts_with(root))
        || path
            .metadata()
            .is_ok_and(|meta| !meta.is_file() && !meta.is_dir())
}

/// The path exists, or its directory does and the program may create it.
fn exists_or_creatable(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
        || path
            .parent()
            .is_some_and(|parent| parent.symlink_metadata().is_ok_and(|meta| meta.is_dir()))
}

/// The path is the root, the home directory or a system directory, or a
/// directory of the log of the product.
fn is_protected(path: &Path) -> bool {
    protection(&Facts::default(), &path.to_string_lossy()).is_some()
}

/// A file or a link, or a directory with at most [`TREE_ENTRIES_MAX`] entries.
fn is_small(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return true;
    };
    if !meta.is_dir() {
        return true;
    }
    let mut counted = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            return false;
        };
        for entry in entries.flatten() {
            counted += 1;
            if counted > TREE_ENTRIES_MAX {
                return false;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    true
}

#[cfg(test)]
#[cfg(unix)]
#[path = "tests/named.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
