// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_undo.rs
// Responsibility:   Undo of a finished installation: the entries of its setup log in the reverse order, then the setup log files and the folder.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Undo of a finished installation.
//!
//! The entries are undone in the reverse order and shown in the stages `remove` and `restore`;
//! the stage `close` removes the setup log files and the folder.

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use super::engine_previous_version::holds_installation;
use super::engine_undo_entry::{remove_tree, undo_entry};
use super::{Mode, PREVIOUS_DIR, UNDO_STAGES, describe, sleep_to};
use crate::error::SetupError;
use crate::model::{LogLine, ProgressEvent, StageState, Summary, Tone, Undone, UserPaths};
use crate::setup_log::{self, Entry, Record};
use crate::{logfile, paths};

/// What the undo needs.
pub(crate) struct UndoEnv<'a> {
    /// Root of the installation.
    pub(crate) root: &'a Path,
    /// Directories of the user.
    pub(crate) user: &'a UserPaths,
    /// Removes `nurt.toml` of the user too.
    pub(crate) remove_config: bool,
    /// Receiver of the events of progress.
    pub(crate) emit: &'a dyn Fn(ProgressEvent),
    /// Keeps every stage visible for a minimum time.
    pub(crate) pace: bool,
}

/// The stage of the undo that an entry belongs to.
fn undo_stage(entry: &Entry) -> &'static str {
    match entry {
        Entry::Registry { .. }
        | Entry::RegistryValues { .. }
        | Entry::SetPath { .. }
        | Entry::TerminalDefault { .. }
        | Entry::PowershellProfile { .. } => "restore",
        Entry::End { .. } | Entry::Begin { .. } => "close",
        _ => "remove",
    }
}

/// Share of the progress of a stage of the undo.
fn undo_weight(stage: &str) -> f32 {
    UNDO_STAGES
        .iter()
        .find(|(name, _)| *name == stage)
        .map_or(0.0, |(_, weight)| *weight)
}

/// Sends an event of progress of the undo: `fraction` of the stage that starts at `base` and
/// takes `weight` of the whole.
fn emit_undo(
    env: &UndoEnv<'_>,
    stage: &str,
    state: StageState,
    base: f32,
    weight: f32,
    fraction: f32,
    log: Vec<LogLine>,
) {
    (env.emit)(ProgressEvent {
        stage: stage.to_string(),
        state,
        overall: (base + weight * fraction).clamp(0.0, 1.0),
        log,
    });
}

/// Progress of the stages of an undo: the stage in progress, where it starts and the stages
/// shown so far.
struct UndoStages<'a> {
    /// What the undo needs.
    env: &'a UndoEnv<'a>,
    /// Progress at the start of the stage in progress.
    base: f32,
    /// The stage in progress.
    current: &'static str,
    /// When the stage in progress started.
    started: Instant,
    /// The stages shown so far.
    announced: Vec<&'static str>,
}

impl UndoStages<'_> {
    /// Sends an event of `stage` at `fraction` of the stage.
    fn emit(&self, stage: &str, state: StageState, fraction: f32, log: Vec<LogLine>) {
        emit_undo(
            self.env,
            stage,
            state,
            self.base,
            undo_weight(stage),
            fraction,
            log,
        );
    }

    /// Closes the stage in progress when `stage` is another one, and shows `stage` the first time.
    fn enter(&mut self, stage: &'static str) {
        if stage != self.current {
            if self.announced.contains(&self.current) {
                sleep_to(self.started, self.env.pace);
                self.emit(self.current, StageState::Done, 1.0, Vec::new());
                self.base += undo_weight(self.current);
            }
            self.current = stage;
            self.started = Instant::now();
        }
        if !self.announced.contains(&stage) {
            self.announced.push(stage);
            self.emit(stage, StageState::Running, 0.0, Vec::new());
        }
    }

    /// Closes the last stage and marks the stages without entries as skipped.
    fn finish(&self) {
        if self.announced.contains(&self.current) {
            sleep_to(self.started, self.env.pace);
            self.emit(self.current, StageState::Done, 1.0, Vec::new());
        }
        for skipped in ["remove", "restore"] {
            if !self.announced.contains(&skipped) {
                emit_undo(
                    self.env,
                    skipped,
                    StageState::Skipped,
                    self.base,
                    0.0,
                    1.0,
                    Vec::new(),
                );
            }
        }
    }
}

/// Reads the setup log for the undo and shows the stage `read`.
fn read_records(env: &UndoEnv<'_>, file: &Path) -> Result<Vec<Record>, SetupError> {
    let started = Instant::now();
    emit_undo(
        env,
        "read",
        StageState::Running,
        0.0,
        0.1,
        0.0,
        vec![LogLine::command("setup-log", "read")],
    );
    let records =
        setup_log::read(file).map_err(|detail| SetupError::new("setup-log-unreadable", detail))?;
    let count = records.len().saturating_sub(1) as u64;
    emit_undo(
        env,
        "read",
        StageState::Running,
        0.0,
        0.1,
        1.0,
        vec![LogLine::answer(format!("{count} entries"), Tone::Plain)],
    );
    sleep_to(started, env.pace);
    emit_undo(env, "read", StageState::Done, 0.0, 0.1, 1.0, Vec::new());
    Ok(records)
}

/// Summary of the undo before any entry is undone: the root, the number of the entries and what
/// the first entry recorded.
fn first_summary(env: &UndoEnv<'_>, records: &[Record]) -> Summary {
    let mut summary = Summary {
        root: env.root.display().to_string(),
        entries: records.len().saturating_sub(1) as u64,
        ..Summary::default()
    };
    if let Some(Record {
        entry:
            Entry::Begin {
                version,
                bin,
                options,
                ..
            },
        ..
    }) = records.first()
    {
        summary.version = version.clone();
        summary.bin = bin.clone();
        summary.scope = options.scope.name().to_string();
    }
    summary
}

/// Undoes one entry and returns the lines of the log; the summary gets the entry or the warning.
fn undo_record(record: &Record, stage: &str, summary: &mut Summary) -> Vec<LogLine> {
    let text = describe(&record.entry);
    let result = undo_entry(&record.entry, Mode::Remove);
    let mut log = vec![LogLine::command(
        if stage == "restore" {
            "restore"
        } else {
            "remove"
        },
        &text,
    )];
    match result {
        Ok(()) => {
            log.push(LogLine::answer("done", Tone::Plain));
            summary.undone.push(Undone { n: record.n, text });
        }
        Err(error) => {
            log.push(LogLine::answer(error.clone(), Tone::Alert));
            summary.warnings.push(error);
        }
    }
    log
}

/// Undoes a finished installation from its setup log; the entries are read in the reverse order.
pub(crate) fn undo(env: &UndoEnv<'_>) -> Result<Summary, SetupError> {
    let file = env.root.join(setup_log::FILE_NAME);
    logfile::line(&format!("undo root={}", env.root.display()));
    let records = read_records(env, &file)?;
    let mut summary = first_summary(env, &records);
    let mut stages = UndoStages {
        env,
        base: 0.1,
        current: "remove",
        started: Instant::now(),
        announced: Vec::new(),
    };
    let reversed: Vec<&Record> = records.iter().skip(1).rev().collect();
    let total = reversed.len().max(1);
    for (index, record) in reversed.iter().enumerate() {
        if matches!(record.entry, Entry::End { .. }) {
            continue;
        }
        let stage = undo_stage(&record.entry);
        stages.enter(stage);
        let log = undo_record(record, stage, &mut summary);
        stages.emit(
            stage,
            StageState::Running,
            (index + 1) as f32 / total as f32,
            log,
        );
        if env.pace {
            thread::sleep(Duration::from_millis(80));
        }
    }
    stages.finish();
    close_undo(env);
    Ok(summary)
}

/// Last stage of an undo: the configuration on request, then the setup log files and the folder.
fn close_undo(env: &UndoEnv<'_>) {
    let closing = Instant::now();
    emit_undo(
        env,
        "close",
        StageState::Running,
        0.9,
        0.1,
        0.0,
        vec![LogLine::command("setup-log", "close")],
    );
    if env.remove_config {
        let config = paths::user_config(env.user);
        let _ = fs::remove_file(&config);
        if let Some(parent) = config.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
    delete_setup_log_files(env.root);
    sleep_to(closing, env.pace);
    emit_undo(
        env,
        "close",
        StageState::Done,
        0.9,
        0.1,
        1.0,
        vec![LogLine::answer("setup undone", Tone::Ok)],
    );
}

/// Removes the setup log files, the previous version (a folder `backup` that holds Nurt), the
/// uninstaller and the empty root of the installation.
fn delete_setup_log_files(root: &Path) {
    let previous = root.join(PREVIOUS_DIR);
    if holds_installation(&previous)
        && let Err(error) = remove_tree(&previous)
    {
        logfile::line(&format!("the previous version stays: {error}"));
    }
    let _ = fs::remove_file(root.join(setup_log::FILE_NAME));
    let _ = fs::remove_file(setup_log::writing_path(root));
    // The uninstaller that runs from the root cannot delete itself; the caller removes it after the exit.
    let uninstaller = root.join("uninstall.exe");
    let _ = fs::remove_file(uninstaller);
    let _ = fs::remove_dir(root);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
