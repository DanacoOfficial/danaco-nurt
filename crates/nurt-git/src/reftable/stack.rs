// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::stack
// Responsibility:   The stack of tables of a repository: reading of the merged references and logs, adding of a table and compaction.
// Dependencies:     crc32fast, crate::reftable
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stack of the tables of a repository.
//!
//! The file `tables.list` of the directory `reftable/` names the tables, the
//! oldest first. A reference has the value of the newest table that holds a
//! record of it, and a deletion record hides the older records. A change is a
//! new table at the end of the list; the list is replaced through the lock
//! file `tables.list.lock`, as Git does, so that a reader sees the old stack
//! or the new one. Tables that are about the same size are merged into one.

use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use nurt_contracts::error::{Error, ErrorCode, Result};

use super::model::{LogRecord, RefRecord, RefValue};
use super::table::Table;
use super::write::{DEFAULT_BLOCK_SIZE, write_table};
use crate::repo::error::locked;

/// Name of the list of the tables.
const LIST: &str = "tables.list";

/// Name of the lock file of the list.
const LOCK: &str = "tables.list.lock";

/// The error of a file operation on `path`.
fn io_error(path: &Path, error: &std::io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!("reftable: {}: {error}", path.display()),
    )
}

/// The names of the tables of the list in `dir`; none when the list is
/// missing.
fn read_names(dir: &Path) -> Result<Vec<String>> {
    let path = dir.join(LIST);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(io_error(&path, &error)),
    }
}

/// The references of `tables`, the newest record of each name; deletions are
/// kept when `keep_deletions` is set.
fn merge_refs(tables: &[Table], keep_deletions: bool) -> Result<Vec<RefRecord>> {
    let mut merged: BTreeMap<String, RefRecord> = BTreeMap::new();
    for table in tables {
        for record in table.refs()? {
            merged.insert(record.name.clone(), record);
        }
    }
    if !keep_deletions {
        merged.retain(|_, record| record.value != RefValue::Deleted);
    }
    Ok(merged.into_values().collect())
}

/// The log records of `tables`: the newest record of each name and update
/// index, without the records that delete an entry, newest entry first.
fn merge_logs(tables: &[Table]) -> Result<Vec<LogRecord>> {
    let mut merged: BTreeMap<(String, u64), LogRecord> = BTreeMap::new();
    for table in tables {
        for record in table.logs()? {
            merged.insert(
                (record.name.clone(), u64::MAX - record.update_index),
                record,
            );
        }
    }
    merged.retain(|_, record| record.entry.is_some());
    Ok(merged.into_values().collect())
}

/// A suffix that no other table of this process or of another one has had.
fn unique_suffix() -> u32 {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut seed = nanos.to_be_bytes().to_vec();
    seed.extend_from_slice(&std::process::id().to_be_bytes());
    seed.extend_from_slice(&COUNTER.fetch_add(1, Ordering::Relaxed).to_be_bytes());
    crc32fast::hash(&seed)
}

/// File name of a table of the update indexes `min` to `max`.
fn table_name(min: u64, max: u64) -> String {
    format!("0x{min:012x}-0x{max:012x}-{:08x}.ref", unique_suffix())
}

/// The stack of the tables of one repository.
#[derive(Debug)]
pub(crate) struct Stack {
    dir: PathBuf,
    names: Vec<String>,
    tables: Vec<Table>,
}

impl Stack {
    /// Reads the stack of the directory `dir` (`reftable/`); a directory
    /// without a list is an empty stack.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` for a list or a table that cannot be read and with
    /// `E_FORMAT` for a table that is damaged.
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        let names = read_names(dir)?;
        let mut tables = Vec::with_capacity(names.len());
        for name in &names {
            let path = dir.join(name);
            let bytes = fs::read(&path).map_err(|error| io_error(&path, &error))?;
            tables.push(Table::parse(bytes)?);
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            names,
            tables,
        })
    }

    /// The references of the stack, sorted by name, without the deleted ones.
    ///
    /// # Errors
    ///
    /// Fails with `E_FORMAT` for a block that is damaged.
    pub(crate) fn refs(&self) -> Result<Vec<RefRecord>> {
        merge_refs(&self.tables, false)
    }

    /// The log records of the stack, by name and newest first.
    ///
    /// # Errors
    ///
    /// Fails with `E_FORMAT` for a block that is damaged.
    #[cfg(test)]
    pub(crate) fn logs(&self) -> Result<Vec<LogRecord>> {
        merge_logs(&self.tables)
    }

    /// The update index of the next change: one more than the largest.
    pub(crate) fn next_update_index(&self) -> u64 {
        self.tables
            .iter()
            .map(Table::max_update_index)
            .max()
            .map_or(1, |largest| largest + 1)
    }

    /// Number of the tables of the stack; the tests check the compaction with it.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.names.len()
    }

    /// Writes the file of a table; it is not listed yet.
    fn write_file(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let path = self.dir.join(name);
        fs::File::create_new(&path)
            .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
            .map_err(|error| io_error(&path, &error))
    }

    /// Replaces the list by `names` through the lock file. The list is read
    /// again under the lock: when another writer changed it since this stack
    /// was read, nothing is replaced.
    fn replace_list(&self, names: &[String]) -> Result<()> {
        let lock = self.dir.join(LOCK);
        let mut file = fs::File::create_new(&lock).map_err(|error| {
            if error.kind() == ErrorKind::AlreadyExists {
                locked(&lock)
            } else {
                io_error(&lock, &error)
            }
        })?;
        let outcome = (|| {
            if read_names(&self.dir)? != self.names {
                return Err(Error::new(
                    ErrorCode::Stale,
                    "reftable: the stack of tables changed since it was read",
                ));
            }
            let text: String = names.iter().map(|name| format!("{name}\n")).collect();
            file.write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|error| io_error(&lock, &error))?;
            fs::rename(&lock, self.dir.join(LIST)).map_err(|error| io_error(&lock, &error))
        })();
        if outcome.is_err() {
            let _ = fs::remove_file(&lock);
        }
        outcome
    }

    /// Adds a table with the changes of one transaction: every record gets
    /// the next update index. Then tables of about the same size are merged.
    ///
    /// # Errors
    ///
    /// Fails with `E_GIT_LOCKED` while another writer holds the list, with
    /// `E_STALE` when the stack changed since it was read and with `E_IO`.
    pub(crate) fn commit(
        &mut self,
        mut refs: Vec<RefRecord>,
        mut logs: Vec<LogRecord>,
    ) -> Result<()> {
        let index = self.next_update_index();
        refs.iter_mut()
            .for_each(|record| record.update_index = index);
        logs.iter_mut()
            .for_each(|record| record.update_index = index);
        let bytes = write_table(index, index, &refs, &logs, DEFAULT_BLOCK_SIZE)?;
        let name = table_name(index, index);
        self.write_file(&name, &bytes)?;
        let mut names = self.names.clone();
        names.push(name);
        if let Err(error) = self.replace_list(&names) {
            let _ = fs::remove_file(self.dir.join(names.last().map_or("", String::as_str)));
            return Err(error);
        }
        self.tables.push(Table::parse(bytes)?);
        self.names = names;
        self.compact()
    }

    /// Size in bytes of the file of the table `index`.
    fn size_of(&self, index: usize) -> u64 {
        self.names
            .get(index)
            .and_then(|name| fs::metadata(self.dir.join(name)).ok())
            .map_or(0, |meta| meta.len())
    }

    /// Merges the newest tables while the newest is at least half as large as
    /// the one before it, so that the stack stays short and each record is
    /// rewritten a logarithmic number of times.
    ///
    /// # Errors
    ///
    /// Fails as [`Stack::commit`] does.
    pub(crate) fn compact(&mut self) -> Result<()> {
        while self.names.len() >= 2 {
            let last = self.names.len() - 1;
            if self.size_of(last) * 2 <= self.size_of(last - 1) {
                break;
            }
            self.merge_last_two()?;
        }
        Ok(())
    }

    /// Replaces the two newest tables by one.
    fn merge_last_two(&mut self) -> Result<()> {
        let split = self.tables.len() - 2;
        let pair = self.tables.get(split..).unwrap_or_default();
        let (min, max) = (
            pair.first().map_or(1, Table::min_update_index),
            pair.last().map_or(1, Table::max_update_index),
        );
        let refs = merge_refs(pair, split != 0)?;
        let logs = merge_logs(pair)?;
        let bytes = write_table(min, max, &refs, &logs, DEFAULT_BLOCK_SIZE)?;
        let name = table_name(min, max);
        self.write_file(&name, &bytes)?;
        let mut names: Vec<String> = self.names.get(..split).unwrap_or_default().to_vec();
        names.push(name.clone());
        if let Err(error) = self.replace_list(&names) {
            let _ = fs::remove_file(self.dir.join(&name));
            return Err(error);
        }
        for old in self.names.get(split..).unwrap_or_default() {
            let _ = fs::remove_file(self.dir.join(old));
        }
        self.tables.truncate(split);
        self.tables.push(Table::parse(bytes)?);
        self.names = names;
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
