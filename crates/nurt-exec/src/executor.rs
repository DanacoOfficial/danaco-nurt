// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::executor
// Responsibility:   Execution of plans.
// Dependencies:     nurt_catalog, nurt_contracts, nurt_plan, nurt_testkit, rayon, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of plans.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use nurt_contracts::bound::{BoundParam, Phase};
use nurt_contracts::env::Clock;
use nurt_contracts::error::{Error, ErrorCode, Result, STARTED_DETAIL};
use nurt_contracts::log::{MutationTx, RollbackReason};
use nurt_contracts::report::{IrreversibleEntry, Notable, NotableEntry, ReportPart, ReportStatus};
use nurt_contracts::stage::{
    BoundArgs, CancelToken, EffectPlan, Event, ExecCtx, ExecFinished, ExecStarted, ExecStep,
    Extensions, StageFrame, StageImpl, StageInput,
};
use nurt_contracts::value::{Fields, Instant, Record, RecordKind, Value};
use nurt_plan::{ConstructPlan, OperationPlan, PipelinePlan, Plan, PlanStatement, PlannedStage};
use rayon::{ThreadPool, ThreadPoolBuilder};
use serde_json::json;

use crate::approval::{self, ApprovalTotals};
use crate::context::limit_context;
use crate::effect::{
    AppliedEffect, ProgramSource, apply_effect, apply_effect_in, change_facts, target_text,
};
use crate::env::ExecEnv;
use crate::eval::ExprBinding;
use crate::flow::{
    Selection, Split, at_step, execute_split, guard_kinds, internal, read_interface, resolve,
    tag_output,
};
use crate::grouped::{Effect, plan_effect};
use crate::outcome::{
    ChangeFacts, EffectReport, OperationOutcome, Outcome, ResultData, StepTiming, TraceEntry,
};
use crate::runner::{SubpipelineRunner, named_value};

/// State of a job that has not finished.
const JOB_RUNNING: &str = "running";
/// Status of an applied effect in an `effect` record.
const EFFECT_OK: &str = "ok";

/// Executor of plans.
///
/// The executor holds no state between executions; one executor serves any
/// number of executions, also concurrently.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use nurt_catalog::Registry;
/// use nurt_contracts::kinds::{EffectKind, Reversibility};
/// use nurt_contracts::report::ReportStatus;
/// use nurt_exec::{ExecEnv, Executor};
/// use nurt_plan::Plan;
/// use nurt_testkit::{clock::VirtualClock, host::TestHost, log::NoopLog, vfs::VirtualFs};
///
/// let clock = Arc::new(VirtualClock::new());
/// let fs = Arc::new(VirtualFs::new(clock.clone()));
/// let env = ExecEnv::new(
///     Arc::new(Registry::load_embedded()?),
///     fs.clone(),
///     Arc::new(NoopLog::new(fs)),
///     clock,
///     Arc::new(TestHost::linux()),
/// );
/// let plan = Plan {
///     catalog_rev: String::new(),
///     corr_rev: String::new(),
///     statements: Vec::new(),
///     effect: EffectKind::Read,
///     reversibility: Reversibility::Read,
///     corrections: Vec::new(),
/// };
/// let outcome = Executor::new().run(&plan, &env);
/// assert_eq!(outcome.status, ReportStatus::Ok);
/// assert!(outcome.operations.is_empty());
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Executor;

impl Executor {
    /// An executor.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Executes `plan` in `env`.
    ///
    /// The statements run in program order. A named result is computed once
    /// and kept as a snapshot for every later reference. Every operation runs
    /// its pipeline: the stages before the effect as a lazy stream, the
    /// effect stage in a plan and an apply step with one log transaction,
    /// the stages after the effect on the records of the effect, and
    /// `verify`, whose failure rolls the committed operation back. With the
    /// request option `preview` an operation stops after the plan of its
    /// effect. The first error ends the execution; in a script the following
    /// operations do not run.
    ///
    /// Events [`Event::ExecStarted`] and [`Event::ExecFinished`] enclose the
    /// events of the stages. The result holds the status, the error, the
    /// result and the effect of every executed operation and the timings;
    /// the report is assembled from it by the caller.
    #[must_use]
    pub fn run(&self, plan: &Plan, env: &ExecEnv) -> Outcome {
        let start = env.clock.monotonic();
        let mut outcome = Outcome::new(Instant::saturating_from_wall(env.clock.now()));
        env.events.emit(Event::ExecStarted(ExecStarted {
            ast_hash: env.ast_hash.clone(),
            effect: plan.effect,
        }));
        match Execution::prepare(plan, env) {
            Ok(execution) => execution.execute(&mut outcome),
            Err(error) => outcome.fail(error),
        }
        outcome.finished = Instant::saturating_from_wall(env.clock.now());
        outcome.elapsed = env.clock.monotonic().saturating_sub(start);
        env.events.emit(Event::ExecFinished(ExecFinished {
            status: outcome.status,
            error: outcome.error.as_ref().map(Error::code),
        }));
        outcome
    }
}

/// Number of line numbers of skipped statements that an error names; the
/// count of all skipped statements is given in full.
const SKIPPED_LINES_SHOWN: usize = 5;

/// Implementation chosen for the input of a read stage.
enum Chosen<'a> {
    One(&'a Arc<dyn StageImpl>, StageInput<'a>),
    Split(Split),
}

/// Per-stage state of a pipeline: arguments, contexts and the selected
/// implementations, which the lazy streams borrow.
struct Stages {
    args: Vec<BoundArgs>,
    ctxs: Vec<ExecCtx>,
    impls: Vec<OnceLock<Arc<dyn StageImpl>>>,
}

impl Stages {
    /// Returns the arguments of the stage at the index.
    fn args_at(&self, index: usize) -> Result<&BoundArgs> {
        self.args
            .get(index)
            .ok_or_else(|| internal(format!("no arguments for stage {index}")))
    }

    /// Returns the context of the stage at the index.
    fn ctx_at(&self, index: usize) -> Result<&ExecCtx> {
        self.ctxs
            .get(index)
            .ok_or_else(|| internal(format!("no context for stage {index}")))
    }
}

/// Returns the planned stage at the index.
fn stage_at(stages: &[PlannedStage], index: usize) -> Result<&PlannedStage> {
    stages
        .get(index)
        .ok_or_else(|| internal(format!("no stage {index}")))
}

/// Measures the time spent per step.
struct StepClock<'c> {
    clock: &'c dyn Clock,
    timings: Vec<StepTiming>,
}

impl<'c> StepClock<'c> {
    /// Creates the timer that uses the clock.
    fn new(clock: &'c dyn Clock) -> Self {
        Self {
            clock,
            timings: Vec::new(),
        }
    }

    /// Runs the work and records the time it took for the step.
    fn time<T>(&mut self, step: ExecStep, work: impl FnOnce() -> T) -> T {
        let start = self.clock.monotonic();
        let result = work();
        let elapsed = self.clock.monotonic().saturating_sub(start);
        self.timings.push(StepTiming { step, elapsed });
        result
    }
}

mod construct;
mod verify_block;

/// The trace of an execution, shared by the parts of one program.
struct TraceLog {
    /// Whether the call asked for the trace.
    base: bool,
    /// A log that never records: the probe that plans the iterations of a
    /// loop before they run.
    muted: bool,
    /// The switches of the blocks `with trace: …` around the running
    /// statement, the innermost last.
    switches: Mutex<Vec<bool>>,
    /// Number of blocks around the running statement.
    depth: AtomicU32,
    /// The lines of the constructs that are running, the innermost last.
    lines: Mutex<Vec<u32>>,
    /// The lines written so far.
    entries: Mutex<Vec<TraceEntry>>,
}

impl TraceLog {
    /// Creates the preview state; the flag marks the base pipeline.
    fn new(base: bool) -> Self {
        Self {
            base,
            muted: false,
            switches: Mutex::new(Vec::new()),
            depth: AtomicU32::new(0),
            lines: Mutex::new(Vec::new()),
            entries: Mutex::new(Vec::new()),
        }
    }

    /// Creates the state in which the output is muted.
    fn muted() -> Self {
        Self {
            muted: true,
            ..Self::new(false)
        }
    }

    /// Whether the statement that runs now is traced.
    fn on(&self) -> bool {
        !self.muted
            && self
                .switches
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .last()
                .copied()
                .unwrap_or(self.base)
    }

    /// Writes a line for the statement at `line`, when the trace is on.
    fn push(&self, line: u32, note: Option<String>) {
        if !self.on() {
            return;
        }
        let depth = self.depth.load(Ordering::SeqCst);
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(TraceEntry { line, depth, note });
    }

    /// Notes a decision of the running construct, for example the branch of
    /// a `when` or the number of an iteration.
    fn note(&self, text: String) {
        let line = self
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .copied();
        if let Some(line) = line {
            self.push(line, Some(text));
        }
    }

    /// Enters a construct that stands at `line`.
    fn enter_construct(&self, line: Option<u32>) {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(line);
    }

    /// Leaves a construct that stood at `line`.
    fn leave_construct(&self, line: Option<u32>) {
        if line.is_some() {
            self.lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop();
        }
    }

    /// Enters a block of statements.
    fn descend(&self) {
        self.depth.fetch_add(1, Ordering::SeqCst);
    }

    /// Leaves a block of statements.
    fn ascend(&self) {
        self.depth
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |depth| {
                Some(depth.saturating_sub(1))
            })
            .ok();
    }

    /// Enters a block that switches the trace on or off.
    fn switch(&self, on: bool) {
        self.switches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(on);
    }

    /// Leaves a block that switched the trace.
    fn unswitch(&self) {
        self.switches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
    }

    /// The lines written, taken out of the log.
    fn take(&self) -> Vec<TraceEntry> {
        std::mem::take(&mut *self.entries.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

use verify_block::with_difference;

/// A function defined by the program: its parameters and its planned body.
#[derive(Clone)]
struct FunctionDef<'e> {
    params: &'e [BoundParam],
    returns: Option<&'e str>,
    body: &'e [PlanStatement],
    /// The names of the enclosing function with the values they had when the
    /// definition ran, for a function defined in the body of another one.
    captured: Option<Arc<Fields>>,
}

/// What the parts of the running control construct have produced so far.
#[derive(Default)]
struct RunState {
    /// Parts of the construct in order.
    parts: Vec<ReportPart>,
    /// Changes of every part.
    changes: Vec<ChangeFacts>,
    /// Notable effects of every part.
    notable: Vec<NotableEntry>,
    /// Irreversible effects of every part.
    irreversible: Vec<IrreversibleEntry>,
    /// Result of the last pipeline.
    last: ResultData,
    /// Value of the last statement, the result of a function.
    last_value: Option<nurt_contracts::value::Value>,
    /// Exit code of the last program run.
    exit_code: Option<i64>,
    /// The condition of a loop that reads `exit_code` ended the loop after
    /// the last program run, so the program accepted that exit code: the
    /// run is not the failure of the construct. A later run clears it.
    exit_accepted: bool,
    /// Place of the running part in the construct.
    path: Vec<String>,
    /// Nesting of the calls of functions.
    depth: u32,
    /// Irreversible parts listed from the plan before the construct runs.
    announced: Vec<IrreversibleEntry>,
    /// Number of iterations completed before a failure of a loop that is not
    /// atomic.
    completed: Option<u64>,
    /// Failure of an iteration of a loop that is not atomic: the iterations
    /// before it stay in the entry, the loop ends and the entry reports it.
    deferred: Option<Error>,
    /// Handle of the last entry committed by an iteration of a loop that is
    /// not atomic.
    handle: Option<nurt_contracts::log::OpHandle>,
    /// Value given by the `return` that ended the running function.
    returned: Option<Value>,
    /// A part restores its own changes when it fails (`try`, a member of a
    /// chain, an iteration of a loop with `atomic: false`): it sets, or in a
    /// preview would set, a savepoint of the transaction.
    restores: bool,
}

struct Execution<'e> {
    plan: &'e Plan,
    env: &'e ExecEnv,
    ctx: ExecCtx,
    binding: Arc<ExprBinding>,
    preview: bool,
    preserve_budget: Duration,
    /// Transaction of the running control construct, shared by its parts.
    shared: Arc<Mutex<Option<Box<dyn MutationTx + 'e>>>>,
    /// Functions defined so far.
    functions: Arc<Mutex<HashMap<String, FunctionDef<'e>>>>,
    /// Targets and bytes of the effects of the whole program, shared by every
    /// part of it, for the approval of large changes.
    approvals: Arc<ApprovalTotals>,
    /// What the parts of the running construct have produced.
    state: Mutex<RunState>,
    /// Exit code requested by an `exit` statement.
    exit: Mutex<Option<i64>>,
    /// Cleanups registered by `on_exit` and `on_signal`, in registration
    /// order.
    cleanups: Mutex<Vec<&'e ConstructPlan>>,
    /// The trace of the execution.
    trace: Arc<TraceLog>,
    /// Number of control constructs and blocks that are running: a stage in
    /// one is part of a sequence that depends on it.
    nesting: AtomicU32,
    /// Set while a statement of the program is followed by other statements.
    followed: AtomicBool,
}

/// Marks a block or a construct as running for the life of the guard.
struct Nested<'a>(&'a AtomicU32);

impl<'a> Nested<'a> {
    /// Increments the counter and returns the guard that decrements it on drop.
    fn enter(counter: &'a AtomicU32) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter)
    }
}

impl Drop for Nested<'_> {
    /// Decrements the counter.
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl<'e> Execution<'e> {
    /// Prepares the executor for the plan in the environment.
    fn prepare(plan: &'e Plan, env: &'e ExecEnv) -> Result<Self> {
        let binding = Arc::new(match env.seed {
            Some(seed) => ExprBinding::with_seed(seed),
            None => ExprBinding::new(),
        });
        binding.start_facts(Arc::clone(&env.host), Arc::clone(&env.clock));
        for (name, value) in &env.values {
            binding.define(name.clone(), value.clone());
        }
        for (name, expr) in &env.params {
            let value = binding
                .evaluate(expr, None, env.clock.as_ref())
                .map_err(|error| at_step(error, ExecStep::Plan))?;
            binding.define(name.clone(), value);
        }
        Self::build(
            plan,
            env,
            binding,
            env.preview(),
            Arc::new(Mutex::new(None)),
            Arc::new(Mutex::new(HashMap::new())),
            Arc::new(ApprovalTotals::default()),
            Arc::new(TraceLog::new(env.options.trace())),
        )
    }

    /// An execution for another thread of the same construct: the names of
    /// this one, its own state and the same transaction and functions. With
    /// `preview` it plans every effect and shares no transaction.
    fn fork(&self, preview: bool) -> Result<Self> {
        let binding = Arc::new(self.binding.forked());
        let shared = if preview {
            Arc::new(Mutex::new(None))
        } else {
            Arc::clone(&self.shared)
        };
        let fork = Self::build(
            self.plan,
            self.env,
            binding,
            preview || self.preview,
            shared,
            Arc::clone(&self.functions),
            Arc::clone(&self.approvals),
            if preview && !self.preview {
                Arc::new(TraceLog::muted())
            } else {
                Arc::clone(&self.trace)
            },
        )?;
        fork.with_state_path(self);
        fork.nesting
            .store(self.nesting.load(Ordering::SeqCst), Ordering::SeqCst);
        Ok(fork)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the parts of an executor are independent"
    )]
    /// Builds the executor from the prepared parts.
    fn build(
        plan: &'e Plan,
        env: &'e ExecEnv,
        binding: Arc<ExprBinding>,
        preview: bool,
        shared: Arc<Mutex<Option<Box<dyn MutationTx + 'e>>>>,
        functions: Arc<Mutex<HashMap<String, FunctionDef<'e>>>>,
        approvals: Arc<ApprovalTotals>,
        trace: Arc<TraceLog>,
    ) -> Result<Self> {
        Self::build_with_cancel(
            plan,
            env,
            binding,
            preview,
            shared,
            functions,
            approvals,
            trace,
            env.cancel.clone(),
        )
    }

    /// An execution that runs the cleanups of a program: the names of this
    /// one, a cancellation token that is not cancelled and its own time
    /// limit, so that a cleanup runs after the program was cancelled or timed
    /// out.
    fn for_cleanup(&self) -> Result<Self> {
        Self::build_with_cancel(
            self.plan,
            self.env,
            Arc::new(self.binding.forked()),
            self.preview,
            Arc::new(Mutex::new(None)),
            Arc::clone(&self.functions),
            Arc::clone(&self.approvals),
            Arc::clone(&self.trace),
            CancelToken::new(),
        )
    }

    /// Builds an executor of `plan` in `env` that stops on `cancel`, resolving the timeout and the limits and creating the execution context and the runner of the subpipelines.
    ///
    /// # Errors
    ///
    /// Returns an error when the environment cannot resolve its timeout.
    #[allow(
        clippy::too_many_arguments,
        reason = "the parts of one execution are given once"
    )]
    /// Builds the executor with the cancellation token.
    fn build_with_cancel(
        plan: &'e Plan,
        env: &'e ExecEnv,
        binding: Arc<ExprBinding>,
        preview: bool,
        shared: Arc<Mutex<Option<Box<dyn MutationTx + 'e>>>>,
        functions: Arc<Mutex<HashMap<String, FunctionDef<'e>>>>,
        approvals: Arc<ApprovalTotals>,
        trace: Arc<TraceLog>,
        cancel: CancelToken,
    ) -> Result<Self> {
        let timeout = env.resolved_timeout()?;
        let limits = env.limits();
        let preserve_budget = Duration::from_millis(env.config.run.preimage_budget.as_millis());
        let runner = SubpipelineRunner::new(Arc::clone(&env.registry), Arc::clone(&binding))
            .with_program(&plan.catalog_rev, &plan.corr_rev, plan.corrections.clone())
            .with_preserve_budget(preserve_budget)
            .with_approvals(Arc::clone(&approvals));
        let mut extensions = Extensions::new();
        env.fill_extensions(&mut extensions);
        if let Some(pool) = thread_pool(env, limits.threads) {
            extensions.insert::<ThreadPool>(pool);
        }
        let mut builder = ExecCtx::builder(Arc::clone(&env.clock), Arc::clone(&env.host))
            .fs(Arc::clone(&env.fs))
            .config(Arc::clone(&env.config))
            .options(Arc::clone(&env.options))
            .events(Arc::clone(&env.events))
            .cancel(cancel)
            .limits(limits)
            .evaluator(binding.clone())
            .pipelines(Arc::new(runner))
            .services(Arc::clone(&env.services))
            .extensions(extensions);
        if let Some(log) = &env.log {
            builder = builder.log(Arc::clone(log));
        }
        if let Some(timeout) = timeout {
            builder = builder.timeout(timeout);
        }
        if let Some(dir) = &env.state_dir {
            builder = builder.state_dir(dir.clone());
        }
        Ok(Self {
            plan,
            env,
            ctx: builder.build(),
            binding,
            preview,
            preserve_budget,
            shared,
            functions,
            approvals,
            state: Mutex::new(RunState::default()),
            exit: Mutex::new(None),
            cleanups: Mutex::new(Vec::new()),
            trace,
            nesting: AtomicU32::new(0),
            followed: AtomicBool::new(false),
        })
    }

    /// Returns `true` when the stage that runs now is part of a sequence that
    /// depends on its end: a stage inside a construct or a block, or a
    /// statement that other statements of the program follow. A program that
    /// such a stage starts is waited for; it never moves to the background in
    /// the middle of the sequence.
    fn foreground(&self) -> bool {
        self.nesting.load(Ordering::SeqCst) > 0 || self.followed.load(Ordering::SeqCst)
    }

    /// Runs the statements of the program, names the statements that did not
    /// run in the error that ended it, then runs the cleanups registered by
    /// `on_exit` and `on_signal`, and records the exit code of an `exit`.
    fn execute(&self, outcome: &mut Outcome) {
        let next = self.execute_statements(outcome);
        self.name_skipped(outcome, next);
        self.run_cleanups(outcome);
        let requested = *self.exit.lock().unwrap_or_else(PoisonError::into_inner);
        outcome.exit = requested.and_then(|code| u8::try_from(code).ok());
        outcome.trace = self.trace.take();
    }

    /// When the execution stopped before the last statement, names the
    /// statements that did not run in the error that ended it.
    fn name_skipped(&self, outcome: &mut Outcome, next: usize) {
        let skipped = self.plan.statements.get(next..).unwrap_or_default();
        if outcome.error.is_none() || skipped.is_empty() {
            return;
        }
        let lines: Vec<u32> = skipped
            .iter()
            .filter_map(|statement| match statement {
                PlanStatement::Let(binding) => binding.pipeline.span,
                PlanStatement::Operation(operation) => operation.pipeline.span,
                PlanStatement::Construct(construct) => construct.span,
                _ => None,
            })
            .map(|span| span.line)
            .collect();
        let count = skipped.len();
        let shown: Vec<u32> = lines.into_iter().take(SKIPPED_LINES_SHOWN).collect();
        let annotate = |error: Error| {
            error
                .with_detail("skipped_statements", serde_json::json!(count))
                .with_detail("skipped_lines", serde_json::json!(shown))
        };
        outcome.error = outcome.error.take().map(annotate);
        if let Some(last) = outcome.operations.last_mut() {
            last.error = last.error.take().map(annotate);
        }
    }

    /// Runs the statements in program order until one ends with an error and
    /// returns the index of the first statement that did not run.
    fn execute_statements(&self, outcome: &mut Outcome) -> usize {
        let count = self.plan.statements.len();
        for (position, statement) in self.plan.statements.iter().enumerate() {
            let next = position + 1;
            self.followed.store(next < count, Ordering::SeqCst);
            if let Err(error) = self.ctx.checkpoint() {
                outcome.fail(at_step(error, ExecStep::Read));
                return position;
            }
            self.trace_statement(statement);
            match statement {
                PlanStatement::Let(binding) if binding.pipeline.call.is_some() => {
                    match self.call_let(binding, outcome) {
                        Some(value) => {
                            self.trace_let(binding, &value);
                            self.binding.define(binding.name.clone(), value);
                            outcome.lets.push(binding.name.clone());
                        }
                        None => return next,
                    }
                }
                PlanStatement::Let(binding) => match self.snapshot(&binding.pipeline) {
                    Ok(value) => {
                        self.trace_let(binding, &value);
                        self.binding.define(binding.name.clone(), value);
                        outcome.lets.push(binding.name.clone());
                    }
                    Err(error) => {
                        outcome.fail(error);
                        return next;
                    }
                },
                PlanStatement::Operation(operation) => {
                    let result = if operation.pipeline.call.is_some() {
                        self.call_operation(operation)
                    } else {
                        self.operation(operation)
                    };
                    let failed = result.error.is_some();
                    if let Some(code) = construct::exit_code(&result.result) {
                        self.with_state(|state| state.exit_code = Some(code));
                    }
                    outcome.push(result);
                    if failed || self.ended_by_stage() {
                        return next;
                    }
                }
                PlanStatement::Construct(construct) => {
                    self.construct(construct, outcome);
                    if outcome.error.is_some() || self.exit_requested() || self.ended_by_stage() {
                        return next;
                    }
                }
                _ => {
                    outcome.fail(internal("the plan holds a statement of an unknown kind"));
                    return next;
                }
            }
        }
        self.plan.statements.len()
    }

    /// Returns the source of the program for the nested calls.
    fn program(&self) -> ProgramSource<'_> {
        ProgramSource {
            registry: &self.env.registry,
            catalog_rev: &self.plan.catalog_rev,
            corr_rev: &self.plan.corr_rev,
            corrections: &self.plan.corrections,
        }
    }

    /// Returns the limit of records of the run.
    fn max_records(&self) -> u64 {
        self.ctx.limits().max_records
    }

    /// Prepares the implementations and the arguments of the stages.
    fn stages(&self, stages: &[PlannedStage]) -> Result<Stages> {
        let args = stages
            .iter()
            .map(|stage| {
                let resolved = self
                    .with_calls_run(&stage.stage)
                    .map_err(|error| at_step(error, stage.step))?;
                self.binding
                    .bind_stage(&resolved, &self.ctx)
                    .map_err(|error| at_step(error, stage.step))
            })
            .collect::<Result<Vec<_>>>()?;
        let foreground = self.foreground()
            || stages
                .iter()
                .position(PlannedStage::is_effect)
                .is_some_and(|effect| effect + 1 < stages.len());
        Ok(Stages {
            args,
            ctxs: stages
                .iter()
                .map(|stage| {
                    self.ctx
                        .for_stage(stage.frame())
                        .with_foreground(foreground)
                })
                .collect(),
            impls: stages.iter().map(|_| OnceLock::new()).collect(),
        })
    }

    /// Returns the input of the head of the pipeline.
    fn head(&self, pipeline: &PipelinePlan) -> Result<StageInput<'static>> {
        match &pipeline.head {
            Some(reference) => {
                Ok(ResultData::from_value(named_value(&self.binding, reference)?).into_input())
            }
            None => match &pipeline.call {
                Some(call) => Ok(ResultData::from_value(self.call_function(call)?).into_input()),
                None => Ok(StageInput::none()),
            },
        }
    }

    /// Returns the implementation of the stage at the index.
    fn implementation<'a>(
        &self,
        state: &'a Stages,
        index: usize,
        command: &str,
        input: StageInput<'a>,
        limit: Option<u64>,
    ) -> Result<Chosen<'a>> {
        match resolve(
            &self.env.registry,
            command,
            input,
            limit,
            self.max_records(),
        )? {
            Selection::One(found, input) => {
                let cell = state
                    .impls
                    .get(index)
                    .ok_or_else(|| internal(format!("no state for stage {index}")))?;
                Ok(Chosen::One(cell.get_or_init(|| found), input))
            }
            Selection::Split(split) => Ok(Chosen::Split(split)),
        }
    }

    /// Chains the read stages with the given indexes into a lazy stream.
    ///
    /// A stage with several implementations reads its input before it
    /// produces output, because the records are split by their kind.
    fn chain<'a>(
        &self,
        stages: &'a [PlannedStage],
        state: &'a Stages,
        indexes: impl IntoIterator<Item = usize>,
        mut input: StageInput<'a>,
    ) -> Result<StageInput<'a>> {
        for index in indexes {
            let stage = stage_at(stages, index)?;
            let step = stage.step;
            let ctx = state.ctx_at(index)?;
            ctx.checkpoint().map_err(|error| at_step(error, step))?;
            let chosen = self
                .implementation(
                    state,
                    index,
                    stage.command(),
                    input,
                    input_limit(stages, index),
                )
                .map_err(|error| at_step(error, step))?;
            let output = match chosen {
                Chosen::One(implementation, resolved) => {
                    let read = read_interface(implementation, stage.command())?;
                    let guarded = guard_kinds(
                        resolved,
                        stage.command(),
                        &implementation.descriptor().input,
                    );
                    read.execute(state.args_at(index)?, guarded, ctx)
                }
                Chosen::Split(split) => execute_split(
                    split,
                    stage.command(),
                    state.args_at(index)?,
                    ctx,
                    self.max_records(),
                ),
            }
            .map_err(|error| at_step(error, step))?;
            input = tag_output(output, step, ctx);
        }
        Ok(input)
    }

    /// Returns the snapshot of the pipeline as a value.
    fn snapshot(&self, pipeline: &PipelinePlan) -> Result<Value> {
        let state = self.stages(&pipeline.stages)?;
        let input = self.head(pipeline)?;
        let output = self.chain(&pipeline.stages, &state, 0..pipeline.stages.len(), input)?;
        let data = ResultData::collect(output, self.max_records())
            .map_err(|error| at_step(error, ExecStep::Read))?;
        Ok(data.to_value())
    }

    /// Runs the operation and returns its outcome.
    fn operation(&self, operation: &OperationPlan) -> OperationOutcome {
        self.operation_of(operation.index, &operation.pipeline)
    }

    /// Runs the operation of the pipeline with the index and returns its outcome.
    fn operation_of(&self, index: u32, pipeline: &PipelinePlan) -> OperationOutcome {
        let mut outcome = OperationOutcome::new(index);
        let mut clock = StepClock::new(self.ctx.clock());
        self.drive(pipeline, &mut outcome, &mut clock);
        outcome.timings = clock.timings;
        let mut notes = self.ctx.take_notes();
        notes.append(&mut outcome.notable);
        outcome.notable = notes;
        outcome
    }

    /// Writes the applied effect into the report and returns the error where it stopped: an effect that changed the world and stopped, for example a merge on conflicts, is committed and listed in the report, so `undo` reverts it, and the error tells where it stopped.
    fn record_stop(
        &self,
        report: &mut EffectReport,
        applied: &mut AppliedEffect,
        planned: Vec<nurt_contracts::record::Change>,
    ) -> Option<Error> {
        record_applied(
            report,
            applied.handle.clone(),
            applied,
            planned,
            self.ctx.options().diff_context(),
        );
        applied.stopped.take()
    }

    /// Runs the stages of a pipeline that has no effect stage and keeps the collected result in the outcome, or the error of the read.
    fn drive_read(
        &self,
        stages: &[PlannedStage],
        state: &Stages,
        input: StageInput<'static>,
        outcome: &mut OperationOutcome,
        clock: &mut StepClock<'_>,
    ) {
        let collected = clock.time(ExecStep::Read, || {
            self.chain(stages, state, 0..stages.len(), input)
                .and_then(|output| ResultData::collect(output, self.max_records()))
                .map_err(|error| at_step(error, ExecStep::Read))
        });
        match collected {
            Ok(result) => outcome.result = result,
            Err(error) => outcome.fail(error),
        }
    }

    /// Decides whether a planned effect goes on to be applied. A preview, a plan that needs an approval (returned like a preview, with the error that tells how to approve it), a cancelled run and a failed `verify` stop the operation here and leave the report in the outcome. Returns the report when the effect is applied.
    fn gate_effect(
        &self,
        stages: &[PlannedStage],
        effect_stage: &PlannedStage,
        effect_args: &nurt_contracts::stage::BoundArgs,
        plan: &mut EffectPlan,
        outcome: &mut OperationOutcome,
    ) -> Option<EffectReport> {
        limit_context(&mut plan.changes, self.ctx.options().diff_context());
        let previewed = self.preview || stage_previews(effect_args);
        if previewed && let Some(note) = approval::needed_in_preview(&self.ctx, effect_stage, plan)
        {
            plan.notable.push(note);
        }
        let report = EffectReport::planned(effect_stage.command(), plan);
        if previewed {
            outcome.status = ReportStatus::Planned;
            outcome.result = ResultData::from_records(std::mem::take(&mut plan.preview));
            outcome.effect = Some(report);
            return None;
        }
        if let Some(error) = approval::required(&self.ctx, &self.approvals, effect_stage, plan) {
            outcome.status = ReportStatus::Planned;
            outcome.result = ResultData::from_records(std::mem::take(&mut plan.preview));
            outcome.effect = Some(report);
            outcome.error = Some(at_step(error, ExecStep::Plan));
            return None;
        }
        if let Err(error) = self.ctx.checkpoint() {
            outcome.effect = Some(report);
            outcome.fail(at_step(error, ExecStep::Plan));
            return None;
        }
        if let Some(verify) = stages.iter().find(|stage| stage.phase() == Phase::Verify)
            && let Err(error) = self.verify_gate_of(&verify.stage, &plan.changes)
        {
            outcome.effect = Some(report);
            outcome.fail(error);
            return None;
        }
        Some(report)
    }

    /// Binds the stages of a pipeline and prepares the input that its head gives.
    ///
    /// # Errors
    ///
    /// Returns an error when a stage cannot be bound or the head cannot be evaluated.
    fn bind_stages_and_head(
        &self,
        pipeline: &PipelinePlan,
    ) -> Result<(Stages, StageInput<'static>)> {
        let state = self.stages(&pipeline.stages)?;
        let input = self.head(pipeline)?;
        Ok((state, input))
    }

    /// Runs the stages of a pipeline into the outcome: the read-only run, or the plan, the gates, the apply and the steps after the effect, in the order of the report.
    fn drive(
        &self,
        pipeline: &PipelinePlan,
        outcome: &mut OperationOutcome,
        clock: &mut StepClock<'_>,
    ) {
        let stages = &pipeline.stages;
        let (state, input) = match self.bind_stages_and_head(pipeline) {
            Ok(prepared) => prepared,
            Err(error) => return outcome.fail(error),
        };
        let Some(effect_index) = stages.iter().position(PlannedStage::is_effect) else {
            self.drive_read(stages, &state, input, outcome, clock);
            return;
        };
        let planned = clock.time(ExecStep::Plan, || {
            self.chain(stages, &state, 0..effect_index, input)
                .and_then(|input| self.plan_effect(stages, &state, effect_index, input))
        });
        let (effect, mut plan) = match planned {
            Ok(planned) => planned,
            Err(error) => return outcome.fail(error),
        };
        let (Some(effect_stage), Some(effect_args)) =
            (stages.get(effect_index), state.args.get(effect_index))
        else {
            return outcome.fail(internal(format!("no state for stage {effect_index}")));
        };
        let Some(mut report) =
            self.gate_effect(stages, effect_stage, effect_args, &mut plan, outcome)
        else {
            return;
        };
        let planned_changes = plan.changes.clone();
        let applied = clock.time(ExecStep::Apply, || {
            self.apply(pipeline, effect_stage, &effect, &state, effect_index, plan)
        });
        let mut applied = match applied {
            Ok(applied) => applied,
            Err(error) => {
                drop_marks_of_an_effect_that_did_not_start(&mut report, &error);
                outcome.effect = Some(report);
                return outcome.fail(error);
            }
        };
        if let Some(error) = self.record_stop(&mut report, &mut applied, planned_changes) {
            outcome.effect = Some(report);
            return outcome.fail(error);
        }
        self.after_effect(
            stages,
            &state,
            effect_index,
            applied,
            report,
            outcome,
            clock,
        );
    }

    /// Plans the effect of the changing stage.
    fn plan_effect(
        &self,
        stages: &[PlannedStage],
        state: &Stages,
        index: usize,
        input: StageInput<'_>,
    ) -> Result<(Effect, EffectPlan)> {
        let stage = stage_at(stages, index)?;
        let selection = resolve(
            &self.env.registry,
            stage.command(),
            input,
            input_limit(stages, index),
            self.max_records(),
        )
        .map_err(|error| at_step(error, ExecStep::Plan))?;
        plan_effect(
            selection,
            stage.command(),
            state.args_at(index)?,
            state.ctx_at(index)?,
        )
        .map_err(|error| at_step(error, ExecStep::Plan))
    }

    /// Applies the effect of one stage, inside the shared transaction when there is one and otherwise through a new request to the log, and returns the applied effect.
    ///
    /// # Errors
    ///
    /// Returns an error when the stage needs a log and the environment has none, or when the effect fails.
    fn apply(
        &self,
        pipeline: &PipelinePlan,
        stage: &PlannedStage,
        effect: &Effect,
        state: &Stages,
        index: usize,
        plan: EffectPlan,
    ) -> Result<AppliedEffect> {
        {
            let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(tx) = shared.as_mut() {
                let ctx = state.ctx_at(index)?.for_stage(StageFrame {
                    step: ExecStep::Apply,
                    ..stage.frame()
                });
                return apply_effect_in(effect, state.args_at(index)?, plan, tx.as_mut(), &ctx);
            }
        }
        let log = self.env.log.as_deref().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                format!("`{}` needs the trash to change the world", stage.command()),
            )
            .with_stage(ExecStep::Apply)
        })?;
        let program = self.program();
        let document = program.document(
            pipeline.head.as_ref(),
            pipeline.stages.iter().map(|planned| &planned.stage),
            pipeline.span,
        );
        let budget = (stage.phase() == Phase::Run).then_some(self.preserve_budget);
        let bulk = plan.bulk || plan.changes.len() > 1;
        let ctx = state.ctx_at(index)?.for_stage(StageFrame {
            step: ExecStep::Apply,
            ..stage.frame()
        });
        let request = program.begin_request(stage.command(), document, &ctx, bulk, budget);
        apply_effect(effect, state.args_at(index)?, plan, log, request, &ctx)
    }

    /// Runs the stages after the effect (`5a`) and `verify` (`6`).
    #[allow(
        clippy::too_many_arguments,
        reason = "the step continues the state of one operation"
    )]
    /// Runs the stages that follow the effect.
    fn after_effect(
        &self,
        stages: &[PlannedStage],
        state: &Stages,
        effect_index: usize,
        applied: AppliedEffect,
        mut report: EffectReport,
        outcome: &mut OperationOutcome,
        clock: &mut StepClock<'_>,
    ) {
        let later: Vec<usize> = (effect_index + 1..stages.len()).collect();
        let records = applied.records;
        if report.detached || has_running_job(&records.records) {
            outcome.status = ReportStatus::Running;
            if !later.is_empty() {
                let mut deferred = NotableEntry::new(Notable::PostStagesDeferred);
                deferred.count = u64::try_from(later.len()).ok();
                outcome.notable.push(deferred);
            }
            outcome.result = records;
            outcome.effect = Some(report);
            return;
        }
        let (verify, after): (Vec<usize>, Vec<usize>) = later.into_iter().partition(|&index| {
            stages
                .get(index)
                .is_some_and(|stage| stage.step == ExecStep::Verify)
        });
        let effect_records = records.clone();
        if after.is_empty() {
            outcome.result = records;
        } else {
            let result = clock.time(ExecStep::After, || {
                self.chain(stages, state, after, records.into_input())
                    .and_then(|output| ResultData::collect(output, self.max_records()))
            });
            match result {
                Ok(result) => outcome.result = result,
                Err(error) => {
                    if is_stop(&error) {
                        outcome.status = ReportStatus::Failed;
                    }
                    outcome.result = effect_records;
                    outcome.error = Some(at_step(error, ExecStep::After).with_effect_applied(true));
                    outcome.effect = Some(report);
                    return;
                }
            }
        }
        for index in verify {
            let input = verify_input(&effect_records, &report);
            let Some(verify_stage) = stages.get(index).map(|planned| &planned.stage) else {
                continue;
            };
            let checked = clock.time(ExecStep::Verify, || {
                if verify_block::has_check(verify_stage) {
                    self.chain(stages, state, [index], input.into_input())
                        .and_then(|output| ResultData::collect(output, self.max_records()))
                } else {
                    self.verify_with_project_check(verify_stage, &report)
                        .map(|_| ResultData::default())
                }
            });
            if let Err(check) = checked {
                self.roll_back(&mut report, outcome, at_step(check, ExecStep::Verify));
                break;
            }
        }
        outcome.effect = Some(report);
    }

    /// Rolls back a committed operation whose verification failed.
    fn roll_back(&self, report: &mut EffectReport, outcome: &mut OperationOutcome, check: Error) {
        let difference = self.rolled_back_difference(report);
        let Some(op) = report.handle.as_ref().and_then(|handle| handle.op) else {
            outcome.status = ReportStatus::RolledBack;
            outcome.error = Some(with_difference(rolled_back(check, &[]), difference));
            return;
        };
        let Some(log) = self.env.log.as_deref() else {
            outcome.status = ReportStatus::RolledBack;
            outcome.error = Some(with_difference(rolled_back(check, &[]), difference));
            return;
        };
        match log.rollback_committed(op, RollbackReason::VerifyFailed) {
            Ok(undo) => {
                if !undo.unavailable.is_empty() {
                    let mut partial = NotableEntry::new(Notable::RollbackPartial);
                    partial.count = u64::try_from(undo.unavailable.len()).ok();
                    outcome.notable.push(partial);
                }
                report.add_irreversible(&undo.irreversible);
                // The effect was taken back: the report lists no change that
                // stays and issues no operation number to undo.
                report.applied = false;
                let restored: Vec<String> = undo
                    .restored
                    .iter()
                    .map(|target| target_text(&target.path))
                    .collect();
                outcome.status = ReportStatus::RolledBack;
                outcome.error = Some(with_difference(rolled_back(check, &restored), difference));
                report.rollback = Some(undo);
            }
            Err(failure) => {
                let error = if failure.code() == ErrorCode::RollbackFailed {
                    failure
                } else {
                    Error::new(
                        ErrorCode::RollbackFailed,
                        "the verification failed and the effect could not be rolled back",
                    )
                    .with_detail("trash", json!(failure.code().as_str()))
                };
                outcome.status = ReportStatus::Partial;
                outcome.error = Some(
                    error
                        .with_stage(ExecStep::Verify)
                        .with_effect_applied(true)
                        .with_cause(check),
                );
            }
        }
    }
}

/// Whether the stage was written with `preview` set to `true`.
fn stage_previews(args: &nurt_contracts::stage::BoundArgs) -> bool {
    matches!(
        args.get("preview"),
        Some(nurt_contracts::stage::ArgValue::Value(Value::Bool(true)))
    )
}

/// Whether the error stopped the program by the time limit, a resource limit
/// or cancellation; such a program ends with the status `failed`, also after
/// the effect was applied.
fn is_stop(error: &Error) -> bool {
    matches!(
        error.code(),
        ErrorCode::Timeout | ErrorCode::Cancelled | ErrorCode::Limit
    )
}

/// Largest number of records the stage at `index` needs from its input: the
/// demand of the stage before it.
fn input_limit(stages: &[PlannedStage], index: usize) -> Option<u64> {
    index
        .checked_sub(1)
        .and_then(|previous| stages.get(previous))
        .and_then(|stage| stage.demand.limit)
}

/// Returns the thread pool for the number of threads, if one is needed.
fn thread_pool(env: &ExecEnv, threads: u32) -> Option<Arc<ThreadPool>> {
    if threads <= 1 {
        return None;
    }
    if let Some(pool) = &env.pool {
        return Some(Arc::clone(pool));
    }
    ThreadPoolBuilder::new()
        .num_threads(usize::try_from(threads).ok()?)
        .build()
        .ok()
        .map(Arc::new)
}

/// Records the outcome of an applied effect in `report`: the changes with the context limited to `diff_context`, the notable entries, the irreversible marks, the detached flag and the handle.
fn record_applied(
    report: &mut EffectReport,
    handle: Option<nurt_contracts::log::OpHandle>,
    applied: &AppliedEffect,
    planned: Vec<nurt_contracts::record::Change>,
    diff_context: u32,
) {
    let mut changes = if applied.changes.is_empty() {
        planned
    } else {
        applied.changes.clone()
    };
    limit_context(&mut changes, diff_context);
    report.applied = true;
    report.changes = change_facts(changes, handle.as_ref());
    report.notable.extend(applied.notable.iter().cloned());
    report.add_irreversible(&applied.irreversible);
    if let Some(handle) = &handle {
        report.add_irreversible(&handle.irreversible);
        report.bulk = report.bulk || handle.bulk;
    }
    report.detached = applied.detached;
    report.handle = handle;
}

/// Leaves the irreversible marks of the plan out of the report of an effect
/// whose error states that it did not start (`started: false`, as a remote
/// engine that could not be started): nothing happened in the world, so the
/// marks would report an effect that does not exist.
fn drop_marks_of_an_effect_that_did_not_start(report: &mut EffectReport, error: &Error) {
    if error.details.get(STARTED_DETAIL) == Some(&serde_json::Value::Bool(false)) {
        report.irreversible.clear();
    }
}

/// Builds the error of a check that failed after the changes were restored.
fn rolled_back(check: Error, restored: &[String]) -> Error {
    Error::new(
        ErrorCode::RolledBack,
        "the verification failed and the effect was rolled back",
    )
    .with_stage(ExecStep::Verify)
    .with_detail("restored", json!(restored))
    .with_cause(check)
}

/// Reports whether any record describes a running job.
fn has_running_job(records: &[Record]) -> bool {
    records.iter().any(|record| {
        record.kind == RecordKind::Job
            && record
                .get("state")
                .and_then(Value::as_str)
                .is_some_and(|state| state == JOB_RUNNING)
    })
}

/// Input of `verify`: the `effect` records of the effect, or one `effect`
/// record describing the operation when the effect produced none.
fn verify_input(records: &ResultData, report: &EffectReport) -> ResultData {
    let effects: Vec<Record> = records
        .records
        .iter()
        .filter(|record| record.kind == RecordKind::Effect)
        .cloned()
        .collect();
    if !effects.is_empty() {
        return ResultData::from_records(effects);
    }
    let op = report
        .handle
        .as_ref()
        .and_then(|handle| handle.op)
        .and_then(|op| i64::try_from(op.0).ok());
    let targets = i64::try_from(report.changes.len()).unwrap_or(i64::MAX);
    let mut record = Record::new(RecordKind::Effect)
        .with("status", Value::Enum(EFFECT_OK.to_owned()))
        .with("kind", Value::Text(report.command.clone()))
        .with("targets", Value::Int(targets));
    if let Some(op) = op {
        record = record.with("op", Value::Int(op));
    }
    ResultData::from_records(vec![record])
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
