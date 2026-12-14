// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::run_spec
// Responsibility:   What a started test run keeps for its finish and for the history of times.
// Dependencies:     serde, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! What a started test run keeps for its finish and for the history of times.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::launch::{Prepared, Shape};
use super::repeat::Round;
use super::selection::Chosen;
use crate::progress::history::Key;
use crate::test::{CommandPlan, Framework};

/// Command of the history of test runs.
const HISTORY_COMMAND: &str = "test.run";

/// Everything needed to finish a run once the framework has ended; passed
/// unchanged to the finisher of a background run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RunSpec {
    pub(super) run_id: String,
    pub(super) framework: String,
    pub(super) dir: String,
    pub(super) argv: Vec<String>,
    pub(super) report: Option<String>,
    pub(super) coverage_file: Option<String>,
    pub(super) targets: Vec<String>,
    pub(super) filter: Option<String>,
    pub(super) retry_of: Option<String>,
    pub(super) fingerprint: Option<String>,
    pub(super) only_ids: Vec<String>,
    pub(super) shape: Shape,
    /// Packages whose tests run; empty runs all of them.
    #[serde(default)]
    pub(super) packages: Vec<String>,
    /// Choice of the packages, when the run asked for it.
    #[serde(default)]
    pub(super) selection: Option<Chosen>,
    /// Environment that the command of the framework asks for.
    #[serde(default)]
    pub(super) env: Vec<(String, String)>,
    /// Time limit of one run of the command.
    #[serde(default)]
    pub(super) timeout: Duration,
    /// Number of times the command runs; 0 and 1 run it once.
    #[serde(default)]
    pub(super) repetitions: u32,
    /// Rounds that ended before the one this spec describes.
    #[serde(default)]
    pub(super) rounds: Vec<Round>,
}

impl RunSpec {
    /// Spec of the run `run_id` of a prepared request with the command that
    /// was planned for it and the fingerprint of the code before the run.
    pub(super) fn of(
        prepared: &Prepared,
        plan: &CommandPlan,
        run_id: String,
        fingerprint: Option<String>,
    ) -> Self {
        let request = &prepared.request;
        let coverage_file = request
            .coverage_file
            .as_ref()
            .map(|file| file.to_string_lossy().into_owned())
            .or_else(|| plan.coverage_file.clone());
        Self {
            run_id,
            framework: prepared.framework.name().to_owned(),
            dir: request.dir.to_string_lossy().into_owned(),
            argv: plan.argv.clone(),
            report: plan.report.clone(),
            coverage_file,
            targets: request.targets.clone(),
            filter: request.filter.clone(),
            retry_of: request.retry_of.clone(),
            fingerprint,
            only_ids: request.only.iter().map(|case| case.id.clone()).collect(),
            shape: request.shape,
            packages: prepared
                .selection
                .as_ref()
                .map_or_else(Vec::new, |chosen| chosen.run_packages().to_vec()),
            selection: prepared.selection.clone(),
            env: plan.env.clone(),
            timeout: request.timeout,
            repetitions: request.modes.repetitions,
            rounds: Vec::new(),
        }
    }

    /// Key of the history of the runs that are like this one: the same
    /// framework in the same directory over the same scope. A run of a few
    /// targets, of a filter, of packages, of failed tests only, or of a command
    /// of the user takes a different time than the whole suite, so it has a
    /// key of its own.
    pub(super) fn history_key(&self) -> Key {
        let scope = if !self.only_ids.is_empty() {
            Some("rerun".to_owned())
        } else if self.framework == Framework::Custom.name() {
            Some(digest(&self.argv))
        } else if self.targets.is_empty()
            && self.filter.is_none()
            && self.packages.is_empty()
            && self.repetitions <= 1
        {
            None
        } else {
            let mut parts = self.targets.clone();
            parts.push(self.filter.clone().unwrap_or_default());
            parts.extend(self.packages.iter().map(|package| format!("-p {package}")));
            if self.repetitions > 1 {
                parts.push(format!("x{}", self.repetitions));
            }
            Some(digest(&parts))
        };
        let tool = match scope {
            Some(scope) => format!("{}:{scope}", self.framework),
            None => self.framework.clone(),
        };
        Key::new(HISTORY_COMMAND, &tool, &self.dir)
    }
}

/// Eight hexadecimal digits that tell a list of arguments from another.
fn digest(parts: &[String]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hex::encode(hasher.finalize())[..8].to_owned()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
