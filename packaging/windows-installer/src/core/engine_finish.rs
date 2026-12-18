// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_finish.rs
// Responsibility:   End of an installation: the setup log is closed and put in place, or every change is rolled back after a failure.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Close, commit and rollback of an installation.

use std::fs;
use std::thread;
use std::time::Duration;

use super::engine_previous_version::remove_discarded;
use super::engine_undo_entry::{backup_of, original_of, remove_tree, undo_entry};
use super::{Install, Mode, describe};
use crate::error::SetupResult;
use crate::logfile;
use crate::model::{LogLine, ProgressEvent, StageState, Tone};
use crate::setup_log::{self, Entry, Record};

impl Install<'_> {
    /// Stage `setup-log`: takes over the entries of an earlier installation and writes the last entry.
    pub(super) fn close(&mut self) -> SetupResult<()> {
        self.carry_over();
        let entries = self.number();
        self.log.push(LogLine::command("setup-log", "close"));
        self.setup_log.push(Entry::End {
            entries,
            result: "complete".to_string(),
        });
        self.summary.entries = entries;
        self.log.push(LogLine::answer(
            format!("{entries} entries written"),
            Tone::Ok,
        ));
        Ok(())
    }

    /// Takes over the entries of the setup log of an earlier installation for changes that this run
    /// found in place and therefore did not repeat; Undo still has to reverse them.
    fn carry_over(&mut self) {
        let inherited = std::mem::take(&mut self.inherited);
        for old in inherited {
            let present = |records: &[Record], wanted: &Entry| {
                records.iter().any(|record| match (&record.entry, wanted) {
                    (
                        Entry::SetPath {
                            scope: left,
                            entry: a,
                            ..
                        },
                        Entry::SetPath {
                            scope: right,
                            entry: b,
                            ..
                        },
                    ) => left == right && a.eq_ignore_ascii_case(b),
                    (Entry::TerminalDefault { .. }, Entry::TerminalDefault { .. })
                    | (Entry::PowershellProfile { .. }, Entry::PowershellProfile { .. }) => true,
                    _ => false,
                })
            };
            if !present(self.setup_log.records(), &old) {
                self.setup_log.push(old);
            }
        }
    }

    /// Puts the setup log of a finished run in place and removes the staging folder, the backups of
    /// the replaced files and the backup of a version older than the previous one.
    pub(super) fn commit(&mut self) {
        let _ = self.setup_log.detach();
        if let Err(error) = setup_log::commit(&self.layout.root) {
            logfile::line(&format!("the setup log could not be put in place: {error}"));
        }
        let _ = remove_tree(&self.staging);
        for backup in &self.backups {
            let _ = fs::remove_file(backup);
        }
        if let Some(discarded) = self.discarded.take()
            && let Err(error) = remove_tree(&discarded)
        {
            logfile::line(&format!(
                "the earlier backup stays until the next run: {error}"
            ));
        }
        remove_discarded(&self.layout.root);
    }

    /// Removes what the run left outside the setup log: the setup log being written, the staging
    /// folder and the files that were placed before their entry was written.
    fn clear_traces(&mut self) -> bool {
        let mut clean = true;
        let _ = fs::remove_file(setup_log::writing_path(&self.layout.root));
        if remove_tree(&self.staging).is_err() {
            clean = false;
        }
        for (path, replaced) in std::mem::take(&mut self.placed).into_iter().rev() {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => clean = false,
            }
            if replaced && fs::rename(backup_of(&path), &path).is_ok() {
                self.backups.retain(|backup| *backup != backup_of(&path));
            }
        }
        clean
    }

    /// Undoes the entries of a failed run in the reverse order and puts the replaced files back;
    /// returns whether everything was undone and the number of the undone entries.
    pub(super) fn rollback(&mut self) -> (bool, u64) {
        let _ = self.setup_log.detach();
        let mut clean = self.clear_traces();
        let mut records: Vec<Record> = self.setup_log.records().to_vec();
        let total = records.len().max(1);
        let start = (self.base + self.weight * 0.5).clamp(0.0, 1.0);
        let mut done = 0usize;
        let mut undone = 0u64;
        while let Some(record) = records.pop() {
            if matches!(record.entry, Entry::Begin { .. }) {
                continue;
            }
            // The folders of an earlier installation are not this run's to remove.
            if matches!(record.entry, Entry::CreateDirs { .. })
                && record.n >= 1
                && record.n <= self.inherited_dirs as u64
            {
                continue;
            }
            done += 1;
            let text = describe(&record.entry);
            let overall = start * (1.0 - done as f32 / total as f32);
            (self.env.emit)(ProgressEvent {
                stage: self.stage.to_string(),
                state: StageState::Rollback,
                overall,
                log: vec![
                    LogLine::command("undo", &record.n.to_string()),
                    LogLine::answer(format!("undone {}  {text}", record.n), Tone::Plain),
                ],
            });
            match undo_entry(&record.entry, Mode::Rollback) {
                Ok(()) => {
                    undone += 1;
                    logfile::line(&format!("rollback: {text}"));
                }
                Err(error) => {
                    clean = false;
                    logfile::line(&format!("rollback failed: {text}: {error}"));
                }
            }
            if self.env.pace {
                thread::sleep(Duration::from_millis(70));
            }
        }
        for backup in std::mem::take(&mut self.backups) {
            let original = original_of(&backup);
            if backup.exists() {
                let _ = fs::remove_file(&original);
                if fs::rename(&backup, &original).is_err() {
                    clean = false;
                }
            }
        }
        (clean, undone)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
