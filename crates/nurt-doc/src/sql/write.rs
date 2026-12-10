// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::sql::write
// Responsibility:   Changes of a database through the operation log.
// Dependencies:     nurt_contracts, rusqlite
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Changes of a database through the operation log.
//!
//! The order is fixed: the database file and its log files are
//! preserved, the statements run (see [`Database::run_write`]), every
//! write-ahead log is checkpointed into its database file with `TRUNCATE`,
//! the connection is closed and the new state of the files is reported to
//! the log. A database that the statements attach, and the file that
//! `VACUUM INTO` creates, are declared to the log before the statement
//! that changes them. A failure rolls the SQLite transaction back and reports
//! nothing, so the executor rolls the log transaction back and the files
//! return to their state before the call.

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::report::{Change, ChangeAction, IrreversibleEntry};
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value::{Record, Size};
use rusqlite::InterruptHandle;

use super::SqlRequest;
use std::path::PathBuf;

use nurt_contracts::report::Irreversible;

use super::guard::Effects;
use super::log::{DatabaseFiles, FileState};
use super::session::{self, Database, Files, Summary};
use super::{names, split, target};

/// Longest wait of the cancellation watcher before it checks the deadline.
const WATCH_INTERVAL: Duration = Duration::from_millis(20);

/// Result of a change.
#[derive(Debug)]
pub(crate) struct WriteOutcome {
    /// Rows returned by the statements, for example by `RETURNING`.
    pub(crate) rows: Vec<Record>,
    /// Change of the database file; `rows_changed` holds the number of rows
    /// inserted, updated or deleted.
    pub(crate) change: Change,
    /// Changes of the other database files of the call: attached databases
    /// and the files that `VACUUM INTO` creates.
    pub(crate) others: Vec<Change>,
    /// Files whose previous content the log did not keep.
    pub(crate) irreversible: Vec<IrreversibleEntry>,
}

/// Planned changes shown by a preview: the database file, and the file of
/// every `ATTACH` and `VACUUM INTO` whose name is a literal, resolved like a
/// path argument. A file that is only known when the statement runs is listed
/// as an unknown file.
///
/// # Errors
///
/// Fails with `E_PATH_RELATIVE` for a relative file without a base.
pub(crate) fn planned_changes(request: &SqlRequest) -> Result<Vec<Change>> {
    let existing = fs::metadata(&request.path).ok();
    let action = if existing.is_some() {
        ChangeAction::Modify
    } else {
        ChangeAction::Create
    };
    let mut change = Change::new(request.display.clone(), action);
    change.size_before = existing.map(|metadata| Size::from_bytes(metadata.len()));
    let mut changes = vec![change];
    for (index, text) in split::statement_texts(&request.query)
        .into_iter()
        .enumerate()
    {
        let (expression, creates) = match (target::attach_parts(text), target::vacuum_parts(text)) {
            (Some(parts), _) => (parts.expression, false),
            (None, Some(parts)) => (parts.expression, true),
            (None, None) => continue,
        };
        let literal = target::literal_of(&expression).map(|value| names::database_name(&value));
        match literal {
            Some(names::DatabaseName::Memory) => {}
            Some(names::DatabaseName::File { path, .. }) => {
                let file = names::absolute(request.base.as_deref(), &path)?;
                let action = if file.exists() {
                    ChangeAction::Modify
                } else {
                    ChangeAction::Create
                };
                changes.push(Change::new(file.to_string_lossy().into_owned(), action));
            }
            _ => changes.push(Change::new(
                format!("(file named by statement {})", index + 1),
                if creates {
                    ChangeAction::Create
                } else {
                    ChangeAction::Modify
                },
            )),
        }
    }
    Ok(changes)
}

/// Effects that a preview can name before the statements run: calls of
/// `load_extension` and pragmas that set `temp_store_directory` or
/// `data_store_directory`. The list is read from the text of the statements,
/// so it is preliminary: the run reports what the authorizer saw.
pub(crate) fn planned_irreversible(request: &SqlRequest) -> Vec<IrreversibleEntry> {
    let mut effects = Effects::default();
    for text in split::statement_texts(&request.query) {
        match split::statement_kinds(text).first() {
            Some(split::StatementKind::Extension) => effects.extension = true,
            Some(split::StatementKind::Pragma) => {
                let lower = text.to_ascii_lowercase();
                for name in ["temp_store_directory", "data_store_directory"] {
                    if lower.contains(name)
                        && (lower.contains('=') || lower.contains('('))
                        && !effects.process_pragmas.iter().any(|seen| seen == name)
                    {
                        effects.process_pragmas.push(name.to_owned());
                    }
                }
            }
            _ => {}
        }
    }
    effects
        .describe()
        .into_iter()
        .map(|note| {
            let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
            entry.detail = Some(format!("{note} (from the text of the statements)"));
            entry
        })
        .collect()
}

/// Runs the statements as one change preserved by `tx`.
pub(crate) fn write(
    request: &SqlRequest,
    tx: &mut dyn MutationTx,
    ctx: &ExecCtx,
) -> Result<WriteOutcome> {
    session::check_file(request)?;
    let mut log = Logged::new(tx, request);
    log.declare(DatabaseFiles::locate(request)?)?;
    let created = log.creates_database();
    let mut rows = Vec::new();
    let summary = match execute(request, ctx, &mut log, &mut rows) {
        Ok(summary) => summary,
        Err(failure) => {
            // SQLite creates the file when it opens it, so a statement that
            // fails must not leave the new empty database behind.
            log.remove_created();
            return Err(failure);
        }
    };
    let (size_before, size_after, others) = log.finish(summary.wrote)?;
    let action = if created {
        ChangeAction::Create
    } else {
        ChangeAction::Modify
    };
    let mut change = Change::new(request.display.clone(), action);
    change.size_before = size_before.map(Size::from_bytes);
    change.size_after = size_after.map(Size::from_bytes);
    change.rows_changed = Some(summary.changes);
    Ok(WriteOutcome {
        rows,
        change,
        others,
        irreversible: log.irreversible,
    })
}

/// Declarations of the database files of one change and their states before
/// it.
struct Logged<'a> {
    tx: &'a mut dyn MutationTx,
    request: &'a SqlRequest,
    sets: Vec<Watched>,
    /// Index of the next declared target.
    next: u32,
    irreversible: Vec<IrreversibleEntry>,
}

/// One database with its side files, declared to the log.
struct Watched {
    files: DatabaseFiles,
    before: Vec<FileState>,
    /// Index of the database file among the targets of the transaction.
    base: u32,
}

impl<'a> Logged<'a> {
    /// Creates the recorder of the mutations.
    fn new(tx: &'a mut dyn MutationTx, request: &'a SqlRequest) -> Self {
        Self {
            tx,
            request,
            sets: Vec::new(),
            next: 0,
            irreversible: Vec::new(),
        }
    }

    /// Whether the database file of the call did not exist when it was
    /// declared.
    fn creates_database(&self) -> bool {
        self.sets
            .first()
            .and_then(|set| set.before.first())
            .is_some_and(|state| !state.exists())
    }

    /// Removes the files that the call created, after a failure.
    fn remove_created(&self) {
        for set in &self.sets {
            set.files.remove_created(&set.before);
        }
    }

    /// Preserves the files of a database that the log does not know yet.
    fn declare(&mut self, files: DatabaseFiles) -> Result<()> {
        if self.sets.iter().any(|set| set.files.same_database(&files)) {
            return Ok(());
        }
        let before = files.snapshot();
        let preserved = self.tx.preserve(&files.specs(&before))?;
        self.irreversible.extend(files.irreversible(&preserved));
        let base = self.next;
        self.next += u32::try_from(before.len()).unwrap_or(u32::MAX);
        self.sets.push(Watched {
            files,
            before,
            base,
        });
        Ok(())
    }

    /// Reports the changes of every declared file to the log and
    /// returns the size of the database of the call before and after, and
    /// the changes of the other database files.
    fn finish(&mut self, wrote: bool) -> Result<(Option<u64>, Option<u64>, Vec<Change>)> {
        let mut changes = Vec::new();
        let mut sizes = (None, None);
        let mut others = Vec::new();
        for (position, set) in self.sets.iter().enumerate() {
            let after = set.files.snapshot();
            let own = set
                .files
                .changes(&set.before, &after, wrote && position == 0, set.base);
            let changed = !own.is_empty();
            changes.extend(own);
            if position == 0 {
                // A file that does not exist has no size, not the size zero.
                sizes = (
                    set.before
                        .first()
                        .filter(|state| state.exists())
                        .map(FileState::len),
                    after
                        .first()
                        .filter(|state| state.exists())
                        .map(FileState::len),
                );
            } else if let (true, Some(old), Some(new)) =
                (changed, set.before.first(), after.first())
            {
                others.push(set.files.change_of(old, new));
            }
        }
        if !changes.is_empty() {
            self.tx.observe_external(&changes)?;
        }
        Ok((sizes.0, sizes.1, others))
    }
}

impl Files for Logged<'_> {
    /// Starts the observation of the file.
    fn watch(&mut self, file: PathBuf, label: &str) -> Result<()> {
        let files = DatabaseFiles::at(&file, label, self.request)?;
        self.declare(files)
    }

    /// Returns the notes of the irreversible effects.
    fn notes(&self) -> Vec<String> {
        self.irreversible
            .iter()
            .filter_map(|entry| entry.detail.clone())
            .collect()
    }

    /// Records an effect of the statement that cannot be undone.
    fn untracked(&mut self, number: usize, what: &str) {
        let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
        entry.detail = Some(if number == 0 {
            what.to_owned()
        } else {
            format!("statement {number}: {what}")
        });
        self.irreversible.push(entry);
    }
}

/// Executes the request that writes.
fn execute(
    request: &SqlRequest,
    ctx: &ExecCtx,
    files: &mut dyn Files,
    rows: &mut Vec<Record>,
) -> Result<Summary> {
    let database = Database::open(request)?;
    let interrupt = database.connection().get_interrupt_handle();
    let finished = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        scope.spawn(|| watch(ctx, &interrupt, &finished));
        let result = statements(&database, request, ctx, files, rows);
        finished.store(true, Ordering::Release);
        result
    });
    let effects = database.effects();
    let summary = result.map_err(|error| {
        let error = ctx.checkpoint().err().unwrap_or(error);
        let mut kept = files.notes();
        kept.extend(effects.describe());
        with_kept(error, kept)
    })?;
    for note in effects.describe() {
        files.untracked(0, &note);
    }
    database.close(request)?;
    Ok(summary)
}

/// Interrupts the running statement when the execution is cancelled or its
/// deadline passes.
///
/// An interrupt of SQLite reaches only the statements that run at that
/// moment, so a cancellation between two statements of the transaction
/// would be lost; the watcher repeats it until the transaction ends.
fn watch(ctx: &ExecCtx, interrupt: &InterruptHandle, finished: &AtomicBool) {
    while !finished.load(Ordering::Acquire) {
        let cancelled = ctx.cancel().wait_timeout(WATCH_INTERVAL).is_some();
        if cancelled || ctx.checkpoint().is_err() {
            interrupt.interrupt();
            thread::park_timeout(WATCH_INTERVAL);
        }
    }
}

/// Adds the effects that cannot be undone to the list of the error, keeping
/// the entries the error already has.
fn with_kept(error: Error, kept: Vec<String>) -> Error {
    let mut list: Vec<String> = error
        .details
        .get("irreversible")
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for note in kept {
        if !list.contains(&note) {
            list.push(note);
        }
    }
    if list.is_empty() {
        error
    } else {
        error.with_detail("irreversible", serde_json::json!(list))
    }
}

/// Executes the statements of the request.
fn statements(
    database: &Database,
    request: &SqlRequest,
    ctx: &ExecCtx,
    files: &mut dyn Files,
    rows: &mut Vec<Record>,
) -> Result<Summary> {
    let max = ctx.limits().max_records;
    let mut sink = |record: Record| {
        if u64::try_from(rows.len()).unwrap_or(u64::MAX) >= max {
            return Err(Error::new(
                ErrorCode::Limit,
                format!(
                    "the statements return more than {max} rows; return fewer rows from RETURNING or SELECT"
                ),
            ));
        }
        rows.push(record);
        Ok(())
    };
    database.run_write(request, files, &mut sink)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
