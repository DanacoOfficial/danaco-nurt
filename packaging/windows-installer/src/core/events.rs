// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/events.rs
// Responsibility:   Events, results and jobs of a run of the setup, shared by the interface, the engine and the elevated worker.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Events, results and jobs of a run of the setup.
//!
//! Every type here crosses to the elevated worker as JSON and is serialised
//! with serde.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{Options, Scope, UserPaths};

/// Tone of a line of the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Tone {
    /// Plain answer.
    Plain,
    /// Success: silver.
    Ok,
    /// Failure: alert.
    Alert,
}

/// A line of the log of a run, drawn like a session of `nurt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum LogLine {
    /// `nurt> name "argument"`.
    Command {
        /// Command name.
        name: String,
        /// Argument; empty for none.
        arg: String,
    },
    /// An answer indented by two spaces.
    Answer {
        /// Text.
        text: String,
        /// Tone.
        tone: Tone,
    },
}

impl LogLine {
    /// A command line.
    pub(crate) fn command(name: &str, arg: &str) -> Self {
        Self::Command {
            name: name.to_string(),
            arg: arg.to_string(),
        }
    }

    /// An answer line.
    pub(crate) fn answer(text: impl Into<String>, tone: Tone) -> Self {
        Self::Answer {
            text: text.into(),
            tone,
        }
    }
}

/// State of a stage of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum StageState {
    /// The stage runs.
    Running,
    /// The stage is done.
    Done,
    /// The stage had nothing to do.
    Skipped,
    /// The stage failed.
    Failed,
    /// The entries of the stage are being undone.
    Rollback,
}

/// Event of the progress of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ProgressEvent {
    /// Identifier of the stage.
    pub(crate) stage: String,
    /// State of the stage.
    pub(crate) state: StageState,
    /// Progress of the whole run, 0 to 1.
    pub(crate) overall: f32,
    /// Lines for the log.
    pub(crate) log: Vec<LogLine>,
}

/// One entry of the setup log that was undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Undone {
    /// Number of the entry.
    pub(crate) n: u64,
    /// Description of the entry.
    pub(crate) text: String,
}

/// Result of a finished run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub(crate) struct Summary {
    /// Folder of `nurt.exe`.
    pub(crate) bin: String,
    /// Root of the installation.
    pub(crate) root: String,
    /// Version.
    pub(crate) version: String,
    /// Scope: `user` or `machine`.
    pub(crate) scope: String,
    /// Number of the entries of the setup log.
    pub(crate) entries: u64,
    /// `PATH` was changed.
    pub(crate) path_changed: bool,
    /// The entries that were undone, in the order of the undo.
    pub(crate) undone: Vec<Undone>,
    /// Problems that did not stop the run.
    pub(crate) warnings: Vec<String>,
}

/// Event that ends a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FinishEvent {
    /// The run succeeded.
    pub(crate) ok: bool,
    /// The user cancelled the run.
    pub(crate) cancelled: bool,
    /// Code of the failure; see `error.rs`.
    pub(crate) code: String,
    /// Detail of the failure.
    pub(crate) detail: String,
    /// Stage that failed.
    pub(crate) stage: String,
    /// The changes were rolled back completely.
    pub(crate) rolled_back: bool,
    /// Number of the entries that were undone.
    pub(crate) undone: u64,
    /// Result of a successful run.
    pub(crate) summary: Option<Summary>,
}

/// What a worker sends to the interface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub(crate) enum WorkerEvent {
    /// Progress of a stage.
    Progress(ProgressEvent),
    /// The run ended.
    Finish(FinishEvent),
}

/// What the run does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum JobKind {
    /// Installs, repairs or updates.
    Install,
    /// Undoes the setup.
    Undo,
    /// Puts the previous version back.
    Restore,
}

/// Job handed to the elevated worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Job {
    /// What to do.
    pub(crate) kind: JobKind,
    /// Choices of the user (for an installation).
    pub(crate) options: Options,
    /// Directories of the user who started the setup.
    pub(crate) user: UserPaths,
    /// Root of the installation to undo.
    pub(crate) root: PathBuf,
    /// Scope of the installation to undo.
    pub(crate) scope: Scope,
    /// File that receives the events as JSON lines.
    pub(crate) events: PathBuf,
    /// File whose existence cancels the run.
    pub(crate) cancel: PathBuf,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
