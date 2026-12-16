// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine::scheduled
// Responsibility:   Execution contexts of the runs of scheduled pipelines in the background service.
// Dependencies:     nurt_exec, nurt_sched
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution contexts of the runs of scheduled pipelines in the background
//! service.
//!
//! The schedule module of the service runs the pipeline of a definition in a
//! context that [`ScheduledRuns`] builds from the engine of the service: the
//! same file system, log, state directory, services and configuration as a
//! program of the console, the base directory saved with the schedule, the
//! session `schedule:<id>` and the time limit of the schedule. Its pipeline
//! runner plans and applies the effect stage of the action as an operation of
//! that session, so a run can be listed with `history` and reversed with
//! `undo` like any other change.

use std::fmt;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions};
use nurt_contracts::error::Result;
use nurt_contracts::stage::{ExecCtx, Extensions};
use nurt_exec::{ExprBinding, SubpipelineRunner};
use nurt_sched::module::{RunContextFactory, RunContextRequest};

use super::Engine;

/// Program of the request that resolves the configuration, the session and
/// the options of a run; it is never executed, the pipeline of the schedule
/// runs instead.
const RESOLVING_PROGRAM: &str = "context";

/// Builds the execution context of every run of a scheduled pipeline from
/// the engine of the service.
#[derive(Clone)]
pub struct ScheduledRuns {
    engine: Engine,
}

impl ScheduledRuns {
    /// Contexts built from `engine`.
    #[must_use]
    pub fn new(engine: Engine) -> Self {
        Self { engine }
    }

    /// Adds the factory to the facilities that the service hands to its
    /// modules, where the schedule module looks it up.
    pub fn register(self, extensions: &mut Extensions) {
        extensions.insert::<dyn RunContextFactory>(Arc::new(self));
    }
}

impl fmt::Debug for ScheduledRuns {
    /// Writes the factory for debugging.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScheduledRuns").finish_non_exhaustive()
    }
}

impl RunContextFactory for ScheduledRuns {
    /// The context of one run: the options of the schedule resolved as for a
    /// request of the console, with an evaluator and a pipeline runner of its
    /// own.
    fn context(&self, request: &RunContextRequest) -> Result<ExecCtx> {
        let options = RequestOptions {
            base: request.base.clone(),
            session: Some(request.session.clone()),
            ..RequestOptions::default()
        };
        let prepared = self
            .engine
            .prepare(&Request::program(RESOLVING_PROGRAM).with_options(options))?;
        let binding = Arc::new(ExprBinding::new());
        let runner = SubpipelineRunner::new(
            Arc::clone(&self.engine.inner.registry),
            Arc::clone(&binding),
        );
        Ok(self
            .engine
            .context_builder(&prepared, request.cancel.clone())
            .timeout(request.timeout)
            .evaluator(binding)
            .pipelines(Arc::new(runner))
            .build())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
