// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::selection
// Responsibility:   Choice of the packages whose tests a run executes, from the files changed in the repository.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Choice of the packages whose tests a run executes, from the files changed
//! in the repository (`test.run affected: true`).
//!
//! Only the framework `cargo` is supported: the packages and their
//! dependencies come from `cargo metadata --no-deps --offline`. When the
//! choice cannot be made with certainty, all the tests run and the reason is
//! recorded in the field `selection` of the header.

use std::path::Path;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::TestSelection;
use nurt_contracts::services::EnvVar;
use nurt_contracts::stage::ExecCtx;
use nurt_proc::{ToolKind, ToolOutcome, ToolRun, run_tool};
use serde::{Deserialize, Serialize};

use super::launch::Prepared;
use crate::analyze::execute::captured_of;
use crate::test::Framework;
use crate::test::affected::{Reason, Selection, select};

/// Time limit of `cargo metadata`.
const METADATA_TIMEOUT: Duration = Duration::from_secs(30);

/// Value of `selection.mode` when only the affected packages run.
const MODE_AFFECTED: &str = "affected";

/// Value of `selection.mode` when all the tests run.
const MODE_ALL: &str = "all";

/// Outcome of the choice, as a run keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Chosen {
    /// Packages whose tests run; empty when all the tests run.
    pub(super) packages: Vec<String>,
    /// Number of packages of the workspace whose tests do not run.
    pub(super) skipped: u64,
    /// Why all the tests run; `None` when only the affected packages run.
    pub(super) reason: Option<String>,
}

impl Chosen {
    /// All the tests run, for the given reason.
    fn all(reason: &Reason) -> Self {
        Self {
            packages: Vec::new(),
            skipped: 0,
            reason: Some(reason.text()),
        }
    }

    /// The outcome of the pure choice.
    fn of(selection: Selection) -> Self {
        match selection {
            Selection::Packages { run, skipped } => Self {
                packages: run,
                skipped: u64::try_from(skipped).unwrap_or(u64::MAX),
                reason: None,
            },
            Selection::All(reason) => Self::all(&reason),
        }
    }

    /// Packages to pass to the framework; empty when all the tests run.
    pub(super) fn run_packages(&self) -> &[String] {
        &self.packages
    }

    /// The field `selection` of the header of a run.
    pub(super) fn record(&self) -> TestSelection {
        TestSelection {
            mode: if self.reason.is_some() {
                MODE_ALL
            } else {
                MODE_AFFECTED
            }
            .to_owned(),
            packages: self.packages.clone(),
            skipped_packages: self.skipped,
            reason: self.reason.clone(),
        }
    }
}

/// Chooses the packages of a run that asked for `affected`; `None` when it
/// did not ask.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when `affected_since` is not a revision of
/// the repository.
pub(super) fn choose(ctx: &ExecCtx, prepared: &Prepared) -> Result<Option<Chosen>> {
    let request = &prepared.request;
    if !request.modes.affected {
        return Ok(None);
    }
    if prepared.framework != Framework::Cargo
        || request.command.is_some()
        || request.coverage
        || !request.only.is_empty()
    {
        return Ok(Some(Chosen::all(&Reason::FrameworkUnsupported)));
    }
    let since = request.modes.affected_since.as_deref();
    let Some(git) = ctx.services().git_query() else {
        return Ok(Some(Chosen::all(&Reason::NotARepository)));
    };
    let Some(root) = git.repo_root(&request.dir).ok().flatten() else {
        return Ok(Some(Chosen::all(&Reason::NotARepository)));
    };
    let changed = match git.changed_files(&root, since) {
        Ok(files) => files,
        Err(error) if since.is_some() => {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`affected_since` must name a revision of the repository",
            )
            .with_cause(error));
        }
        Err(_) => return Ok(Some(Chosen::all(&Reason::NotARepository))),
    };
    let Some(metadata) = metadata(ctx, &request.dir) else {
        return Ok(Some(Chosen::all(&Reason::MetadataFailed)));
    };
    Ok(Some(Chosen::of(select(&metadata, &changed, &root))))
}

/// Output of `cargo metadata --no-deps` in `dir`; `None` when the command
/// fails or its output is not JSON.
fn metadata(ctx: &ExecCtx, dir: &Path) -> Option<serde_json::Value> {
    let run = ToolRun {
        command: [
            "cargo",
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--offline",
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect(),
        cwd: dir.to_path_buf(),
        env: vec![EnvVar {
            name: "NO_COLOR".to_owned(),
            value: Some("1".to_owned()),
        }],
        timeout: METADATA_TIMEOUT,
        watch: Vec::new(),
        exact: None,
        kind: ToolKind::Analyze,
        label: None,
        finish_data: None,
    };
    let Ok(ToolOutcome::Finished(result)) = run_tool(ctx, run, None) else {
        return None;
    };
    let captured = captured_of(&result);
    if captured.output.exit_code != Some(0) {
        return None;
    }
    serde_json::from_str(&captured.output.stdout).ok()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
