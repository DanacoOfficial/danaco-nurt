// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::request
// Responsibility:   What a test run asks for and what is prepared for it before it starts.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! What a test run asks for and what is prepared for it before it starts.

use std::path::PathBuf;
use std::time::Duration;

use nurt_contracts::error::Result;
use nurt_contracts::record::TestResult;
use nurt_contracts::stage::ExecCtx;
use serde::{Deserialize, Serialize};

use super::reuse::{Reuse, find};
use super::selection::{Chosen, choose};
use crate::test::Framework;

/// What a run needs, gathered from the arguments.
#[derive(Debug, Clone)]
pub(super) struct Request {
    pub(super) dir: PathBuf,
    /// `None` detects the framework from the project.
    pub(super) framework: Option<Framework>,
    pub(super) targets: Vec<String>,
    pub(super) filter: Option<String>,
    pub(super) bail: bool,
    /// Results to run again.
    pub(super) only: Vec<TestResult>,
    pub(super) command: Option<Vec<String>>,
    pub(super) coverage: bool,
    pub(super) coverage_file: Option<PathBuf>,
    pub(super) timeout: Duration,
    pub(super) wait: Option<Duration>,
    pub(super) shape: Shape,
    pub(super) retry_of: Option<String>,
    /// Options that choose what runs.
    pub(super) modes: Modes,
}

/// Options of a run that choose what runs.
#[derive(Debug, Clone, Default)]
pub(super) struct Modes {
    /// Runs the tests of the packages that the changed files affect.
    pub(super) affected: bool,
    /// Revision the changed files are counted from; `None` is `HEAD`.
    pub(super) affected_since: Option<String>,
    /// Answers with a stored run that passed for the same code and command.
    pub(super) cache: bool,
    /// Number of times the same command runs; 0 and 1 run it once.
    pub(super) repetitions: u32,
}

/// How much of a run is shown in the output.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct Shape {
    pub(super) failures: usize,
    pub(super) message_lines: usize,
    pub(super) slowest: usize,
}

/// Request after the framework was chosen.
#[derive(Debug, Clone)]
pub(super) struct Prepared {
    pub(super) request: Request,
    pub(super) framework: Framework,
    /// Packages chosen for a run that asked for `affected`.
    pub(super) selection: Option<Chosen>,
    /// Stored run that answers a run that asked for `cache`.
    pub(super) reuse: Option<Reuse>,
}

/// Adds the stored run that a call with `cache` reuses, when there is one.
///
/// # Errors
///
/// Fails with the error of the history store.
pub(super) fn with_reuse(ctx: &ExecCtx, mut prepared: Prepared) -> Result<Prepared> {
    prepared.reuse = find(ctx, &prepared)?;
    Ok(prepared)
}

/// Adds the choice of the affected packages to a prepared run that asked for
/// it.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when `affected_since` is not a revision.
pub(super) fn with_selection(ctx: &ExecCtx, mut prepared: Prepared) -> Result<Prepared> {
    prepared.selection = choose(ctx, &prepared)?;
    Ok(prepared)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
