// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::sync
// Responsibility:   Writing back of the changes made in a shadow directory to the tables of the repository.
// Dependencies:     crate::reftable
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Writing back of the changes made in a shadow directory.
//!
//! The references that differ from the tables become the records of a new
//! table, a reference that is gone becomes a deletion, and the lines of the
//! reflog files become log records, the first line of each reference in the
//! first table and the following ones in tables of their own, because a
//! table holds one entry of a reference for each update index. A file that the
//! repository library created in the shadow, where the shadow has a link, is
//! moved to the repository directory.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use nurt_contracts::error::{ErrorCode, Result};

use super::model::{LogEntry, LogRecord, RefRecord, RefValue};
use super::shadow::{REFERENCE_ENTRIES, Shadow, io_error, read_logs, read_refs};
use super::stack::Stack;

/// Number of times a change is written again after another writer changed the
/// stack first.
const ATTEMPTS: usize = 3;

/// The log entries grouped in rounds: the first entry of each reference, then
/// the second entry of each reference that has one, and so on.
fn rounds(logs: BTreeMap<String, Vec<LogEntry>>) -> Vec<Vec<LogRecord>> {
    let longest = logs.values().map(Vec::len).max().unwrap_or(0);
    (0..longest)
        .map(|round| {
            logs.iter()
                .filter_map(|(name, entries)| {
                    entries.get(round).map(|entry| LogRecord {
                        name: name.clone(),
                        update_index: 0,
                        entry: Some(entry.clone()),
                    })
                })
                .collect()
        })
        .collect()
}

/// Whether the two values name the same thing; a peeled reference and a plain
/// one of the same object do.
fn same(old: &RefValue, new: &RefValue) -> bool {
    match (old, new) {
        (RefValue::Peeled { id, .. }, RefValue::Id(other)) => id == other,
        _ => old == new,
    }
}

impl Shadow {
    /// The reference records that turn the tables into the references of the
    /// shadow: a new or changed reference, and a deletion for a reference that
    /// is gone.
    fn changes(&self, after: &BTreeMap<String, RefValue>) -> Vec<RefRecord> {
        let record = |name: &String, value: RefValue| RefRecord {
            name: name.clone(),
            update_index: 0,
            value,
        };
        let changed = after
            .iter()
            .filter(|(name, value)| self.before.get(*name).is_none_or(|old| !same(old, value)))
            .map(|(name, value)| record(name, value.clone()));
        let gone = self
            .before
            .keys()
            .filter(|name| !after.contains_key(*name))
            .map(|name| record(name, RefValue::Deleted));
        changed.chain(gone).collect()
    }

    /// Writes the changes as tables, one for the references and the first
    /// log entries and one for each later round of log entries.
    fn write_tables(&self, changes: &[RefRecord], rounds: &[Vec<LogRecord>]) -> Result<()> {
        for attempt in 1..=ATTEMPTS {
            let mut stack = Stack::open(&self.real.join("reftable"))?;
            let mut first = rounds.first().cloned().unwrap_or_default();
            first.shrink_to_fit();
            let mut outcome = stack.commit(changes.to_vec(), first);
            for round in rounds.iter().skip(1) {
                if outcome.is_ok() {
                    outcome = stack.commit(Vec::new(), round.clone());
                }
            }
            match outcome {
                Err(error) if error.code == ErrorCode::Stale && attempt < ATTEMPTS => {}
                other => return other,
            }
        }
        Ok(())
    }

    /// Moves what the repository library created in the shadow, in place of
    /// a link, to the repository directory.
    fn move_back(&self) -> Result<()> {
        let entries = fs::read_dir(&self.dir).map_err(|error| io_error(&self.dir, &error))?;
        for entry in entries {
            let entry = entry.map_err(|error| io_error(&self.dir, &error))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry
                .file_type()
                .map_err(|error| io_error(&entry.path(), &error))?;
            if kind.is_symlink() || REFERENCE_ENTRIES.contains(&name.as_str()) {
                continue;
            }
            let target = self.real.join(&name);
            if target.is_dir() {
                fs::remove_dir_all(&target).map_err(|error| io_error(&target, &error))?;
            } else if target.exists() || target.is_symlink() {
                fs::remove_file(&target).map_err(|error| io_error(&target, &error))?;
            }
            fs::rename(entry.path(), &target).map_err(|error| io_error(&target, &error))?;
        }
        Ok(())
    }

    /// Writes the changes of the shadow to the tables and moves the files that
    /// the library created to the repository directory.
    ///
    /// # Errors
    ///
    /// Fails with `E_GIT_LOCKED` while another writer holds the list of
    /// tables, with `E_STALE` when the stack kept changing and with `E_IO`.
    pub(crate) fn sync(&self) -> Result<()> {
        let after = read_refs(&self.dir)?;
        let changes = self.changes(&after);
        let rounds = rounds(read_logs(&self.dir));
        if !changes.is_empty() || !rounds.is_empty() {
            self.write_tables(&changes, &rounds)?;
        }
        self.move_back()
    }

    /// Removes the shadow directory; the links are removed, not followed.
    fn remove(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let _ = match entry.file_type() {
                Ok(kind) if kind.is_symlink() => remove_link(&path),
                Ok(kind) if kind.is_dir() => fs::remove_dir_all(&path),
                _ => fs::remove_file(&path),
            };
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

/// Removes the link `path`, not its target. Windows removes a link to a
/// directory as a directory.
fn remove_link(path: &Path) -> std::io::Result<()> {
    fs::remove_file(path).or_else(|error| {
        if cfg!(windows) {
            fs::remove_dir(path)
        } else {
            Err(error)
        }
    })
}

impl Drop for Shadow {
    /// Writes the changes back and removes the shadow. A failure leaves the
    /// tables as they were; the repository is unchanged by the failed write.
    fn drop(&mut self) {
        let _ = self.sync();
        self.remove();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
