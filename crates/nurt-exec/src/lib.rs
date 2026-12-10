// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec
// Responsibility:   Pipeline executor of Danaco Nurt.
// Dependencies:     env, eval, events, executor, nurt_plan, outcome, parallel, runner
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pipeline executor of Danaco Nurt.
//!
//! The executor runs execution plans as streams of records with parallelism,
//! cancellation, entity tags, assertions and verification, and implements the
//! record stages `filter`, `select`, `sort`, `first`, `last`, `skip`,
//! `count`, `assert`, `verify`, `group`, `summarize`, `distinct`, `parse`
//! and `split`.
//!
//! [`Executor::run`] executes a [`nurt_plan::Plan`] in the environment of an
//! [`ExecEnv`] and returns an [`Outcome`]. Each statement of the plan runs in
//! program order: a named result (`let`) is computed once and kept as a
//! snapshot; every operation runs its pipeline in the execution steps of the
//! language:
//!
//! | Step | Stages | Failure |
//! |---|---|---|
//! | read (`2`), check (`3`) | sources, transformations, assertions | nothing changed |
//! | plan (`4`) | effect stage computes its targets; a preview ends here, and so does a change that reaches `scope.approve_targets` or `scope.approve_bytes` without an approval, summed over the program, and an effect that the rule of the zones holds back (`planned` with `E_APPROVAL_REQUIRED`, see [`ApprovalPolicy`] and [`ProjectRoots`]) | nothing changed |
//! | apply (`5`) | the free space is checked, then the effect stage changes the world through one log transaction | a write that does not fit is refused with `E_NO_SPACE` before the first change; otherwise the transaction is rolled back |
//! | after (`5a`) | stages on the records of the effect | the effect stays |
//! | verify (`6`) | `verify` runs its check pipeline | the operation is rolled back |
//!
//! Records flow lazily between the stages before the effect. Per-record
//! expressions of the arguments are evaluated by [`ExprBinding`], pipeline
//! arguments run through [`SubpipelineRunner`], and stages may spread work
//! over the thread pool of the execution with [`ordered_filter_map`] without
//! changing the order of their output.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod approval;
mod critical;
mod context;
mod effect;
mod env;
mod eval;
mod events;
mod executor;
mod facts;
mod flow;
mod forecast;
mod grouped;
mod guard;
mod outcome;
mod parallel;
mod preflight;
mod runner;
mod space;
pub mod stages;
mod substitute;
mod zones;

pub use approval::{APPROVAL_ENV, ApprovalPolicy};
pub use env::ExecEnv;
pub use eval::{ExprBinding, is_per_record};
pub use events::SequencedEvents;
pub use executor::Executor;
pub use outcome::{
    ChangeFacts, EffectReport, OperationOutcome, Outcome, ResultData, StepTiming, TraceEntry,
};
pub use parallel::{BATCH_PER_THREAD, ordered_filter_map};
pub use runner::SubpipelineRunner;
pub use zones::ProjectRoots;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
