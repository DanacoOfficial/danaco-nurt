// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine.rs
// Responsibility:   Installation engine: runs an installation or an undo as stages, writes the setup log of every change and rolls back when a stage fails.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Installation engine.
//!
//! An installation is six stages: `verify`, `extract`, `copy`, `path`, `shortcuts` and
//! `setup_log`. An update of a root of Nurt alone to another version first moves the earlier
//! installation to `<root>\backup`, so that the root holds exactly the new version and the
//! earlier one can be restored. Every change is written to the setup log before the next change
//! is made; when a stage fails or the user cancels, the entries written so far are undone
//! in the reverse order. The undo of a finished installation uses the same function with
//! the entries read from the setup log file.
//!
//! Problems of the optional parts (shortcuts, Windows Terminal, completion, configuration)
//! become warnings and do not stop the installation.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{SetupError, SetupResult};
use crate::model::{
    FinishEvent, Layout, LogLine, Options, ProgressEvent, Scope, StageState, Summary, Tone,
    UserPaths,
};
use crate::setup_log::{self, Entry, SetupLog};
use crate::{location, logfile, payload};

#[path = "engine_files.rs"]
mod engine_files;
#[path = "engine_finish.rs"]
mod engine_finish;
#[path = "engine_integration.rs"]
mod engine_integration;
#[path = "engine_plan.rs"]
mod engine_plan;
#[path = "engine_previous_installation.rs"]
mod engine_previous_installation;
#[path = "engine_previous_version.rs"]
mod engine_previous_version;
#[path = "engine_registry.rs"]
mod engine_registry;
#[path = "engine_undo.rs"]
mod engine_undo;
#[path = "engine_undo_entry.rs"]
mod engine_undo_entry;

pub(crate) use engine_plan::{describe, plan};
pub(crate) use engine_previous_installation::{
    damaged_files, inspect, installed_options, recorded_options,
};
use engine_previous_installation::{earlier_folders, inheritable, inherited_dirs};
pub(crate) use engine_previous_version::{
    PREVIOUS_DIR, RestoreEnv, previous_version, restore_previous,
};
pub(crate) use engine_undo::{UndoEnv, undo};

/// Stages of an installation with their share of the progress.
pub(crate) const INSTALL_STAGES: [(&str, f32); 6] = [
    ("verify", 0.08),
    ("extract", 0.34),
    ("copy", 0.22),
    ("path", 0.10),
    ("shortcuts", 0.16),
    ("setup-log", 0.10),
];

/// Stages of an undo with their share of the progress.
pub(crate) const UNDO_STAGES: [(&str, f32); 4] = [
    ("read", 0.10),
    ("remove", 0.50),
    ("restore", 0.30),
    ("close", 0.10),
];

/// Shortest time a stage stays visible in the window.
const MIN_STAGE: Duration = Duration::from_millis(480);

/// Suffix of the copy that a replaced file keeps until the installation is complete.
pub(crate) const BACKUP_SUFFIX: &str = ".setup-bak";

/// Prefix of the folder that holds the extracted files until they are placed.
const STAGING_PREFIX: &str = ".setup-staging-";

/// How an entry is undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The run failed or was cancelled: put back what the run replaced.
    Rollback,
    /// The user undoes a finished installation: remove what the setup installed.
    Remove,
}

/// Everything a run needs.
pub(crate) struct Env<'a> {
    /// Choices of the user.
    pub(crate) options: &'a Options,
    /// Directories of the user.
    pub(crate) user: &'a UserPaths,
    /// Version of the program in the archive.
    pub(crate) version: &'a str,
    /// Receiver of the events of progress.
    pub(crate) emit: &'a dyn Fn(ProgressEvent),
    /// Tells whether the user cancelled.
    pub(crate) cancel: &'a dyn Fn() -> bool,
    /// Keeps every stage visible for a minimum time; off in the silent mode.
    pub(crate) pace: bool,
    /// Tells whether PowerShell runs a profile file of the user under its execution policy.
    pub(crate) profile_runs: &'a dyn Fn(&Path) -> bool,
}

/// A failed installation.
#[derive(Debug)]
pub(crate) struct Failure {
    /// The cause.
    pub(crate) error: SetupError,
    /// Stage that failed.
    pub(crate) stage: String,
    /// Every change was undone.
    pub(crate) rolled_back: bool,
    /// Number of the entries that were undone.
    pub(crate) undone: u64,
    /// The user cancelled.
    pub(crate) cancelled: bool,
}

impl Failure {
    /// The event that tells the interface about the failure.
    pub(crate) fn event(&self) -> FinishEvent {
        FinishEvent {
            ok: false,
            cancelled: self.cancelled,
            code: self.error.code.to_string(),
            detail: self.error.detail.clone(),
            stage: self.stage.clone(),
            rolled_back: self.rolled_back,
            undone: self.undone,
            summary: None,
        }
    }
}

/// Waits until the stage that started at `started` was visible for the minimum time, when `pace` is on.
fn sleep_to(started: Instant, pace: bool) {
    if pace {
        let elapsed = started.elapsed();
        if elapsed < MIN_STAGE {
            thread::sleep(MIN_STAGE - elapsed);
        }
    }
}

// ------------------------------------------------------------------------------------------
// Installation

/// One installation run: its state between the stages and what it changed so far.
struct Install<'a> {
    /// Everything the run needs.
    env: &'a Env<'a>,
    /// Folders and files of the installation.
    layout: Layout,
    /// Scope of the installation.
    scope: Scope,
    /// The setup log being written.
    setup_log: SetupLog,
    /// Summary shown at the end.
    summary: Summary,
    /// The stage in progress.
    stage: &'static str,
    /// Progress at the start of the stage in progress.
    base: f32,
    /// Share of the progress of the stage in progress.
    weight: f32,
    /// When the stage in progress started.
    started: Instant,
    /// The stage in progress had nothing to do.
    skipped: bool,
    /// Folder of the extracted files until they are placed.
    staging: PathBuf,
    /// Files extracted to the staging folder.
    extracted: Vec<payload::Extracted>,
    /// Backups of the replaced files.
    backups: Vec<PathBuf>,
    /// Files of an earlier installation that the new archive no longer has.
    obsolete: Vec<PathBuf>,
    /// Backup of an even earlier version, set aside until the commit removes it.
    discarded: Option<PathBuf>,
    /// Files placed so far, with whether each replaced a file.
    placed: Vec<(PathBuf, bool)>,
    /// Entries of the setup log of an earlier installation that the run keeps.
    inherited: Vec<Entry>,
    /// Number of the folder entries taken over from the earlier setup log.
    inherited_dirs: usize,
    /// Folders that an earlier installation created.
    earlier_folders: Vec<PathBuf>,
    /// Bytes written.
    size: u64,
    /// Lines of the log not sent yet.
    log: Vec<LogLine>,
}

/// Runs the installation: writes every change to the setup log and undoes them when the run fails.
pub(crate) fn install(env: &Env<'_>) -> Result<Summary, Failure> {
    let mut run = Install::new(env);
    logfile::line(&format!(
        "install {} scope={} bin={}",
        env.version,
        run.scope.name(),
        run.layout.bin.display()
    ));
    match run.execute() {
        Ok(()) => {
            run.commit();
            logfile::line("install done");
            Ok(run.summary)
        }
        Err(error) => {
            logfile::line(&format!("install failed in {}: {error}", run.stage));
            let cancelled = error.code == "cancelled";
            let stage = run.stage.to_string();
            let (rolled_back, undone) = run.rollback();
            Err(Failure {
                error,
                stage,
                rolled_back,
                undone,
                cancelled,
            })
        }
    }
}

impl<'a> Install<'a> {
    /// A run before its first stage, in the folder that the options choose.
    fn new(env: &'a Env<'a>) -> Self {
        let bin = location::resolve(env.options, env.user);
        let layout = Layout::of(&bin, env.options.docs);
        let staging = layout
            .root
            .join(format!("{STAGING_PREFIX}{}", std::process::id()));
        Install {
            env,
            scope: env.options.scope,
            setup_log: SetupLog::new(),
            summary: Summary {
                bin: layout.bin.display().to_string(),
                root: layout.root.display().to_string(),
                version: env.version.to_string(),
                scope: env.options.scope.name().to_string(),
                ..Summary::default()
            },
            layout,
            stage: "verify",
            base: 0.0,
            weight: 0.0,
            started: Instant::now(),
            skipped: false,
            staging,
            extracted: Vec::new(),
            backups: Vec::new(),
            obsolete: Vec::new(),
            discarded: None,
            placed: Vec::new(),
            inherited: Vec::new(),
            inherited_dirs: 0,
            earlier_folders: Vec::new(),
            size: 0,
            log: Vec::new(),
        }
    }
}

impl Install<'_> {
    /// Runs the stages in their order; the first error stops the run.
    fn execute(&mut self) -> SetupResult<()> {
        self.inherited = inheritable(&self.layout.setup_log());
        self.earlier_folders = earlier_folders(&self.layout.setup_log());
        self.setup_log.push(Entry::Begin {
            format: setup_log::FORMAT.to_string(),
            version: self.env.version.to_string(),
            target: crate::app::TARGET.to_string(),
            bin: self.layout.bin.display().to_string(),
            root: self.layout.root.display().to_string(),
            options: self.env.options.clone(),
        });
        for entry in inherited_dirs(&self.layout.setup_log()) {
            self.setup_log.push(entry);
            self.inherited_dirs += 1;
        }
        self.stage("verify", Self::verify)?;
        self.stage("extract", Self::extract)?;
        self.stage("copy", Self::copy)?;
        self.stage("path", Self::registry)?;
        self.stage("shortcuts", Self::integrate)?;
        self.stage("setup-log", Self::close)
    }

    /// Runs one stage: checks the cancel, sends its events of progress and keeps it visible for the minimum time.
    fn stage(
        &mut self,
        id: &'static str,
        action: fn(&mut Self) -> SetupResult<()>,
    ) -> SetupResult<()> {
        if (self.env.cancel)() {
            return Err(SetupError::new("cancelled", ""));
        }
        self.stage = id;
        self.base += self.weight;
        self.weight = INSTALL_STAGES
            .iter()
            .find(|(name, _)| *name == id)
            .map_or(0.0, |(_, weight)| *weight);
        self.started = Instant::now();
        self.skipped = false;
        self.emit(StageState::Running, 0.0);
        let result = action(self);
        if let Err(error) = &result {
            self.log
                .push(LogLine::answer(error_line(error), Tone::Alert));
            self.emit(StageState::Failed, 0.0);
            return result;
        }
        sleep_to(self.started, self.env.pace && !self.skipped);
        self.emit(
            if self.skipped {
                StageState::Skipped
            } else {
                StageState::Done
            },
            1.0,
        );
        Ok(())
    }

    /// Sends an event of progress of the stage in progress with the lines of the log not sent yet.
    fn emit(&mut self, state: StageState, fraction: f32) {
        let overall = (self.base + self.weight * fraction.clamp(0.0, 1.0)).clamp(0.0, 1.0);
        let log = std::mem::take(&mut self.log);
        (self.env.emit)(ProgressEvent {
            stage: self.stage.to_string(),
            state,
            overall,
            log,
        });
    }

    /// Sends the progress of the stage in progress.
    fn tick(&mut self, fraction: f32) {
        self.emit(StageState::Running, fraction);
    }

    /// Records a warning: the problem of an optional part, which does not stop the run.
    fn warn(&mut self, text: impl Into<String>) {
        let text = text.into();
        logfile::line(&format!("warning: {text}"));
        self.log
            .push(LogLine::answer(format!("warning  {text}"), Tone::Plain));
        self.summary.warnings.push(text);
    }

    /// Number of the entries written to the setup log so far.
    fn number(&self) -> u64 {
        self.setup_log.records().len() as u64
    }
}

/// Line of the log that shows an error: its code and, when present, its detail.
fn error_line(error: &SetupError) -> String {
    if error.detail.is_empty() {
        error.code.to_string()
    } else {
        format!("{}  {}", error.code, error.detail)
    }
}

#[cfg(test)]
#[path = "engine_test.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
