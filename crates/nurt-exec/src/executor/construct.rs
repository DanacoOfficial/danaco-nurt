// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::executor::construct
// Responsibility:   Execution of the control constructs: conditions, loops, `steps` and functions.
// Dependencies:     nurt_contracts, nurt_plan, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of the control constructs: conditions, loops, `steps` and
//! functions.
//!
//! A construct that changes the world is one log entry. The executor
//! opens one transaction for it, every effect of its parts is applied in that
//! transaction, and one commit closes it. A failure of any part rolls the
//! transaction back, so the state after equals the state before, except for
//! the parts the catalog marks irreversible, which the report lists. A
//! construct that only reads opens no transaction. In a preview every part
//! is planned and nothing is applied.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use nurt_contracts::ast::ChainOp;
use nurt_contracts::bound::{
    BoundArg, BoundCall, BoundExpr, BoundLimit, BoundParam, BoundRef, BoundStage, BoundStatement,
    CALL_BY_NAME,
};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::kinds::{EffectKind, Reversibility};
use nurt_contracts::log::{BeginRequest, MutationTx, OpHandle, OpKind, RollbackReason, SessionId};
use nurt_contracts::record::ChangeAction;
use nurt_contracts::report::{
    Irreversible, IrreversibleEntry, Notable, NotableEntry, ReportPart, ReportStatus,
};
use nurt_contracts::spec::ParamType;
use nurt_contracts::stage::{CancelReason, ExecStep, StageInput};
use nurt_contracts::value::{Fields, Record, RecordKind, Value};
use nurt_plan::{
    ConstructPlan, ConstructShape, HandlerPlan, LetPlan, OperationPlan, PipelinePlan, PlanStatement,
};
use serde_json::json;

use super::{Execution, FunctionDef, Nested, RunState};
use crate::effect::target_text;
use crate::flow::{at_step, internal};
use crate::outcome::{ConstructOutcome, EffectReport, OperationOutcome, Outcome, ResultData};
use crate::substitute::scalar_of;

/// State and outcome of one iteration that ran on its own thread.
type Finished = (RunState, Result<()>);

/// What a block asks of the loop around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Control {
    Next,
    Break,
    Continue,
    /// A `return` ended the running function; its value is in the state.
    Return,
    /// An `exit` ended the program; its code is in the execution.
    Exit,
}

const EXIT_CODE: &str = "exit_code";
/// Largest number of items of a range that `each` visits.
const MAX_RANGE_ITEMS: i128 = 100_000;
const SUB_PREFIX: &str = "~sub";
/// Prefix of the names that hold the values of the calls of functions that
/// stand in the arguments of a stage.
const CALL_PREFIX: &str = "~call";
/// Number of the next name of a call of a function in an argument of a stage;
/// the names are unique in the process, so no stage reads the value of
/// another.
static NEXT_CALL: AtomicU64 = AtomicU64::new(0);
const POLL: Duration = Duration::from_millis(50);

/// The number of changes and of parts that the state of the run held when a
/// savepoint of the transaction was set.
#[derive(Debug, Clone, Copy)]
struct SavepointMark {
    changes: usize,
    parts: usize,
}

/// How the transaction of an entry ended: the handle of a commit, the failure that is left, and the targets that a rollback restored and did not restore.
struct TxEnd {
    handle: Option<OpHandle>,
    failure: Option<Error>,
    rolled: Option<Vec<String>>,
    not_restored: Vec<String>,
}

/// The failures of an entry that decide its status: the failure of the body, the failure that a part deferred, and what a rollback restored.
struct Failures {
    failure: Option<Error>,
    deferred: Option<Error>,
    rolled: Option<Vec<String>>,
    not_restored: Vec<String>,
}

/// Sets the status and the error of the operation of an entry from its `failures`: a deferred failure, or the failure of the body with a rollback (the parts that ran are marked rolled back unless they were irreversible) or without one; `made_progress` tells that a part completed, which makes the status partial instead of failed.
fn record_failures(
    operation: &mut OperationOutcome,
    parts: &mut [ReportPart],
    failures: Failures,
    irreversible: &[IrreversibleEntry],
    made_progress: bool,
) {
    let Failures {
        failure,
        deferred,
        rolled,
        not_restored,
    } = failures;
    if failure.is_none()
        && let Some(error) = deferred
    {
        let kept = handle_op(&operation.effect);
        operation.status = if kept && made_progress {
            ReportStatus::Partial
        } else {
            ReportStatus::Failed
        };
        operation.error = Some(error);
    }
    if let Some(error) = failure {
        match rolled {
            Some(restored) => {
                for part in parts.iter_mut() {
                    if part.kind == "step" || part.kind == "iteration" {
                        part.rolled_back = !part.irreversible;
                    }
                }
                operation.status = if not_restored.is_empty() {
                    ReportStatus::RolledBack
                } else {
                    ReportStatus::Failed
                };
                operation.error = Some(construct_rolled_back(
                    error,
                    &restored,
                    &not_restored,
                    irreversible,
                ));
            }
            None => {
                operation.status = if made_progress {
                    ReportStatus::Partial
                } else {
                    ReportStatus::Failed
                };
                operation.error = Some(error);
            }
        }
    }
}

/// The report of the effect of an entry of a construct: one operation for all the changes of its parts. The changes get the kinds of their entries from the committed log entry, so that a directory is counted as a directory.
fn bulk_effect(
    name: &str,
    applied: bool,
    mut changes: Vec<crate::outcome::ChangeFacts>,
    irreversible: Vec<IrreversibleEntry>,
    handle: Option<OpHandle>,
) -> EffectReport {
    if let Some(handle) = &handle {
        crate::effect::fill_entry_kinds(&mut changes, handle);
    }
    EffectReport {
        command: name.to_owned(),
        applied,
        changes,
        notable: Vec::new(),
        irreversible,
        preview: Vec::new(),
        bulk: true,
        detached: false,
        handle,
        rollback: None,
    }
}

/// Whether a condition reads `exit_code`, the exit code of the last program
/// run: by itself, or inside a comparison, a negation, a call or a list.
fn reads_exit_code(condition: &BoundExpr) -> bool {
    match condition {
        BoundExpr::Ref(reference) => reference.name == EXIT_CODE,
        BoundExpr::Un { x, .. } | BoundExpr::Spread { x, .. } => reads_exit_code(x),
        BoundExpr::Bin { l, r, .. } => reads_exit_code(l) || reads_exit_code(r),
        BoundExpr::Call { args, .. } => args.iter().any(reads_exit_code),
        BoundExpr::List { items, .. } => items.iter().any(reads_exit_code),
        _ => false,
    }
}

/// The notes of an entry of a construct without the note `unchanged` of a path that a part of the entry changed: a loop that creates a file and then writes the same content again changed the file, as the list of changes says, so the note would contradict it.
fn without_unchanged_of_changed(
    notable: Vec<NotableEntry>,
    changes: &[crate::outcome::ChangeFacts],
) -> Vec<NotableEntry> {
    notable
        .into_iter()
        .filter(|entry| {
            entry.code != Notable::Unchanged
                || !entry.path.as_deref().is_some_and(|path| {
                    changes
                        .iter()
                        .any(|facts| facts.change.path.as_str() == path)
                })
        })
        .collect()
}

/// The irreversible entries of an entry of a construct: the parts that the plan marks irreversible are listed whether or not they ran, and the entries that the parts reported are added.
fn listed_irreversible(
    announced: Vec<IrreversibleEntry>,
    reported: Vec<IrreversibleEntry>,
) -> Vec<IrreversibleEntry> {
    let mut listed = announced;
    for entry in reported {
        if !listed_has(&listed, &entry) {
            listed.push(entry);
        }
    }
    listed
}

/// What the entry of a construct left behind.
struct Settled {
    handle: Option<OpHandle>,
    failures: Failures,
    state: RunState,
    opened: bool,
}

impl<'e> Execution<'e> {
    /// Runs a control construct at the top of the program.
    pub(super) fn construct(&self, plan: &'e ConstructPlan, outcome: &mut Outcome) {
        match &plan.shape {
            ConstructShape::Define { .. } => {
                self.register(plan);
                return;
            }
            ConstructShape::Params { .. } => return,
            ConstructShape::OnExit { .. } | ConstructShape::OnSignal { .. } => {
                self.cleanups
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(plan);
                return;
            }
            _ => {}
        }
        let _nested = Nested::enter(&self.nesting);
        let verify = match &plan.shape {
            ConstructShape::Steps {
                verify: Some(verify),
                ..
            } => Some(verify),
            _ => None,
        };
        if let Some(verify) = verify
            && let Err(error) = self.verify_gate(plan, verify)
        {
            let mut operation = OperationOutcome::new(plan.index);
            operation.fail(error);
            outcome.push(operation);
            return;
        }
        let mut operation = self.entry(
            plan.name(),
            &plan.program,
            plan.changes(),
            plan.index,
            announce_construct(plan),
            || self.run_construct(plan).map(drop),
        );
        if let Some(verify) = verify
            && operation.error.is_none()
        {
            if self.preview {
                if let Err(error) = self.verify_planned(plan, verify, &mut operation) {
                    operation.fail(error);
                }
            } else {
                self.verify_committed(plan, verify, &mut operation);
            }
        }
        outcome.push(operation);
    }

    /// Runs a pipeline that starts with a call of a function at the top of
    /// the program: the call is one operation, one log entry.
    pub(super) fn call_operation(&self, operation: &'e OperationPlan) -> OperationOutcome {
        let program = bound_pipeline(&operation.pipeline);
        let name = operation
            .pipeline
            .call
            .as_ref()
            .map_or("call", |call| call.name.as_str());
        let changes = operation.pipeline.effect != nurt_contracts::kinds::EffectKind::Read;
        let mut result = ResultData::default();
        let announced = announce_pipeline(&operation.pipeline);
        let mut finished = self.entry(name, &program, changes, operation.index, announced, || {
            let outcome = self.operation(operation);
            result = outcome.result.clone();
            match outcome.error {
                Some(error) => Err(error),
                None => Ok(()),
            }
        });
        if finished.error.is_none() {
            finished.result = result;
        }
        finished
    }

    /// Runs a `let` whose pipeline starts with a call of a function. A call
    /// that changes the world is one log entry, like any construct;
    /// `None` when it failed, with the failure in the outcome.
    pub(super) fn call_let(&self, binding: &'e LetPlan, outcome: &mut Outcome) -> Option<Value> {
        let changes = binding.pipeline.effect != nurt_contracts::kinds::EffectKind::Read;
        if !changes {
            return match self.snapshot(&binding.pipeline) {
                Ok(value) => Some(value),
                Err(error) => {
                    outcome.fail(error);
                    None
                }
            };
        }
        let program = bound_pipeline(&binding.pipeline);
        let name = binding
            .pipeline
            .call
            .as_ref()
            .map_or("call", |call| call.name.as_str());
        let mut value = None;
        let announced = announce_pipeline(&binding.pipeline);
        let operation = self.entry(name, &program, true, u32::MAX, announced, || {
            value = Some(self.snapshot(&binding.pipeline)?);
            Ok(())
        });
        let failed = operation.error.is_some();
        outcome.push(operation);
        if failed { None } else { value }
    }

    /// Registers the function defined by the plan.
    fn register(&self, plan: &'e ConstructPlan) {
        if let ConstructShape::Define {
            name,
            params,
            returns,
            body,
        } = &plan.shape
        {
            self.functions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(
                    name.clone(),
                    FunctionDef {
                        params,
                        returns: returns.as_deref(),
                        body,
                        captured: (self.with_state(|state| state.depth) > 0)
                            .then(|| self.binding.names()),
                    },
                );
        }
    }

    /// Runs `body` as one log entry when it changes the world and as a
    /// plain run when it only reads, previews or already is part of an entry.
    fn entry(
        &self,
        name: &str,
        program: &BoundStatement,
        changes: bool,
        index: u32,
        announced: Vec<IrreversibleEntry>,
        body: impl FnOnce() -> Result<()>,
    ) -> OperationOutcome {
        let mut operation = OperationOutcome::new(index);
        let opened = changes && !self.preview && !self.transaction_is_open();
        let outer = self.take_state();
        if opened && let Err(error) = self.begin_transaction(name, program) {
            self.restore_state(outer);
            operation.fail(error);
            return operation;
        }
        self.restore_state(RunState {
            path: outer.path.clone(),
            depth: outer.depth,
            exit_code: outer.exit_code,
            announced,
            ..RunState::default()
        });
        let TxEnd {
            handle,
            failure,
            rolled,
            not_restored,
        } = self.end_transaction(body().err(), opened);
        let mut finished = self.take_state();
        let deferred = finished.deferred.take();
        let mut parts = std::mem::take(&mut finished.parts);
        let mut kept = outer;
        kept.last_value = finished.last_value.clone();
        kept.exit_code = finished.exit_code;
        kept.exit_accepted = finished.exit_accepted;
        kept.completed = finished.completed.or(kept.completed);
        kept.handle = finished.handle.clone().or(kept.handle.take());
        self.restore_state(kept);
        self.settle(
            &mut operation,
            name,
            &mut parts,
            Settled {
                handle,
                failures: Failures {
                    failure,
                    deferred,
                    rolled,
                    not_restored,
                },
                state: finished,
                opened,
            },
        );
        operation
    }

    /// Whether an entry that is running already holds the log transaction, so that a nested entry joins it.
    fn transaction_is_open(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Opens the log transaction of the entry `name` and keeps it for the parts that run.
    ///
    /// # Errors
    ///
    /// Returns an error when there is no log to open the transaction in.
    fn begin_transaction(&self, name: &str, program: &BoundStatement) -> Result<()> {
        let Some(log) = self.env.log.as_deref() else {
            return Err(Error::new(
                ErrorCode::StageFailed,
                format!("`{name}` needs the trash to change the world"),
            )
            .with_stage(ExecStep::Apply));
        };
        let source = self.program();
        let request = BeginRequest {
            kind: OpKind::command(name),
            session: self.ctx.options().session.clone().map(SessionId),
            program: source.construct_document(program),
            corrections: self.plan.corrections.clone(),
            bulk: true,
            counts_as_step: true,
            preserve_budget: Some(self.preserve_budget),
        };
        let mut tx = log.begin(request);
        tx.allow_incremental();
        *self.shared.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
        Ok(())
    }

    /// Ends the transaction of an entry that was `opened`: commits it when the body succeeded, otherwise rolls it back for the reason (cancelled or failed target) and reports what was and was not restored.
    fn end_transaction(&self, failure: Option<Error>, opened: bool) -> TxEnd {
        let mut end = TxEnd {
            handle: None,
            failure,
            rolled: None,
            not_restored: Vec::new(),
        };
        if !opened {
            return end;
        }
        let tx = self
            .shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(tx) = tx else {
            return end;
        };
        match end.failure.take() {
            None => match tx.commit() {
                Ok(done) => end.handle = Some(done),
                Err(error) => end.failure = Some(at_step(error, ExecStep::Apply)),
            },
            Some(cause) => {
                let reason = if self.ctx.cancel().is_cancelled() {
                    RollbackReason::Cancelled
                } else {
                    RollbackReason::TargetFailed
                };
                match tx.rollback(reason) {
                    Ok(report) => {
                        end.rolled = Some(report.restored.iter().map(target_text).collect());
                        end.not_restored = report.failed.iter().map(target_text).collect();
                        end.failure = Some(cause);
                    }
                    Err(error) => {
                        end.failure = Some(at_step(error, ExecStep::Apply).with_cause(cause));
                    }
                }
            }
        }
        end
    }

    /// Writes the outcome of an entry into the operation.
    fn settle(
        &self,
        operation: &mut OperationOutcome,
        name: &str,
        parts: &mut Vec<ReportPart>,
        settled: Settled,
    ) {
        let Settled {
            handle,
            failures,
            state,
            opened,
        } = settled;
        let RunState {
            changes,
            notable,
            irreversible,
            announced,
            last,
            handle: kept_handle,
            completed,
            exit_accepted,
            ..
        } = state;
        let handle = handle.or(kept_handle);
        let irreversible = listed_irreversible(announced, irreversible);
        let changed = !changes.is_empty() || !irreversible.is_empty() || handle.is_some();
        operation.result = last;
        operation.notable = without_unchanged_of_changed(notable, &changes);
        if changed {
            let applied = opened && handle.is_some() && failures.rolled.is_none() && !self.preview;
            operation.effect = Some(bulk_effect(
                name,
                applied,
                changes,
                irreversible.clone(),
                handle,
            ));
        }
        if self.preview {
            operation.status = ReportStatus::Planned;
        }
        record_failures(
            operation,
            parts,
            failures,
            &irreversible,
            completed.is_some_and(|done| done > 0),
        );
        if !parts.is_empty() {
            operation.construct = Some(ConstructOutcome {
                name: name.to_owned(),
                parts: std::mem::take(parts),
                exit_accepted,
            });
        }
    }

    /// Takes the state of the run and leaves the default in its place.
    pub(super) fn take_state(&self) -> RunState {
        std::mem::take(&mut *self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Restores the state of the run.
    fn restore_state(&self, state: RunState) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }

    /// Applies the change to the state of the run under the lock.
    pub(super) fn with_state<T>(&self, change: impl FnOnce(&mut RunState) -> T) -> T {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Appends the part to the report.
    fn push_part(&self, part: ReportPart) {
        self.with_state(|state| state.parts.push(part));
    }

    /// Returns the path of the current construct extended with the tail.
    fn at(&self, tail: &str) -> String {
        self.with_state(|state| {
            let mut at = state.path.join(".");
            if !at.is_empty() && !tail.is_empty() {
                at.push('.');
            }
            at.push_str(tail);
            at
        })
    }

    /// Enters the segment of the path of the construct.
    fn enter_path(&self, segment: impl Into<String>) {
        self.with_state(|state| state.path.push(segment.into()));
    }

    /// Leaves the last segment of the path of the construct.
    fn leave_path(&self) {
        self.with_state(|state| {
            state.path.pop();
        });
    }

    /// Runs the construct and returns what it asks of the loop around it.
    pub(super) fn run_construct(&self, plan: &'e ConstructPlan) -> Result<Control> {
        let line = plan.span.map(|span| span.line);
        self.trace.enter_construct(line);
        let control = self.run_shape(plan);
        self.trace.leave_construct(line);
        control
    }

    /// Runs the construct of a plan by its shape: a branch, a loop, a block, a declaration, a jump or a cleanup.
    ///
    /// # Errors
    ///
    /// Returns an error when the construct fails or its shape is unknown.
    fn run_shape(&self, plan: &'e ConstructPlan) -> Result<Control> {
        match &plan.shape {
            ConstructShape::When {
                branches,
                otherwise,
            } => self.run_when(branches, otherwise.as_deref()),
            ConstructShape::Each {
                source,
                name,
                parallel,
                atomic,
                step,
                body,
            } => self.run_each(
                source,
                name,
                (*parallel, *atomic, *step),
                body,
                plan.effect == EffectKind::Read,
            ),
            ConstructShape::Repeat {
                until,
                every_ms,
                limit,
                atomic,
                body,
            } => self.run_repeat(until, *every_ms, *limit, *atomic, body),
            ConstructShape::While {
                cond,
                limit,
                atomic,
                body,
            } => self.run_while(cond, *limit, *atomic, body),
            ConstructShape::Steps { body, verify } => self.run_steps(body, verify.is_some()),
            ConstructShape::Define { .. } | ConstructShape::Params { .. } => {
                self.run_declaration(plan)
            }
            ConstructShape::Break => Ok(Control::Break),
            ConstructShape::Continue => Ok(Control::Continue),
            ConstructShape::Chain { items, ops } => self.run_chain(items, ops),
            ConstructShape::Try {
                body,
                on_error,
                finally,
            } => self.run_try(body, on_error.as_ref(), finally.as_deref()),
            ConstructShape::With { trace, body } => self.run_with(*trace, body),
            ConstructShape::OnExit { .. } | ConstructShape::OnSignal { .. } => Err(internal(
                "a cleanup is registered at the top of the program",
            )),
            ConstructShape::Return { .. } | ConstructShape::Exit { .. } => {
                self.run_jump(&plan.shape)
            }
            _ => Err(internal("the plan holds a construct of an unknown kind")),
        }
    }

    /// Runs a declaration: a function is registered, and the parameters of the program need nothing at this point.
    fn run_declaration(&self, plan: &'e ConstructPlan) -> Result<Control> {
        if matches!(plan.shape, ConstructShape::Define { .. }) {
            self.register(plan);
        }
        Ok(Control::Next)
    }

    /// Runs a `return` or an `exit`.
    ///
    /// # Errors
    ///
    /// Returns an error when the value or the code cannot be evaluated, or when the shape is neither of the two.
    fn run_jump(&self, shape: &ConstructShape) -> Result<Control> {
        match shape {
            ConstructShape::Return { value } => self.run_return(value.as_ref()),
            ConstructShape::Exit { code } => self.run_exit(code.as_ref()),
            _ => Err(internal("the plan holds a construct of an unknown kind")),
        }
    }

    /// Runs a `steps` block; a failed step of a block that ends with `verify` carries the step that failed.
    fn run_steps(&self, body: &'e [PlanStatement], verified: bool) -> Result<Control> {
        self.enter_path("steps");
        let control = self.run_block(body);
        self.leave_path();
        match control {
            Err(error) if verified => Err(self.with_failed_step(error)),
            other => other,
        }
    }

    /// Runs a `with` block, switching the trace on or off inside it when it says.
    fn run_with(&self, trace: Option<bool>, body: &'e [PlanStatement]) -> Result<Control> {
        if let Some(on) = trace {
            self.trace.switch(on);
        }
        self.enter_path("with");
        let control = self.run_block(body);
        self.leave_path();
        if trace.is_some() {
            self.trace.unswitch();
        }
        control
    }

    /// Evaluates the value of a `return` and keeps it for the end of the function.
    ///
    /// # Errors
    ///
    /// Returns an error when the value cannot be evaluated.
    fn run_return(&self, value: Option<&BoundExpr>) -> Result<Control> {
        let given = match value {
            Some(expr) => Some(self.evaluate_raw(expr, false)?),
            None => None,
        };
        self.with_state(|state| state.returned = given);
        Ok(Control::Return)
    }

    /// Evaluates the code of an `exit` (0 without one) and keeps it unless the run is a preview.
    ///
    /// # Errors
    ///
    /// Returns an error when the code cannot be evaluated or is not an integer from 0 to 255.
    fn run_exit(&self, code: Option<&BoundExpr>) -> Result<Control> {
        let number = match code {
            Some(expr) => match self.evaluate_raw(expr, false)? {
                Value::Int(number) if (0..=255).contains(&number) => number,
                other => {
                    return Err(Error::new(
                        ErrorCode::Type,
                        format!(
                            "an exit code is an integer from 0 to 255, found {}",
                            other.type_name()
                        ),
                    )
                    .with_stage(ExecStep::Plan));
                }
            },
            None => 0,
        };
        if !self.preview {
            *self.exit.lock().unwrap_or_else(PoisonError::into_inner) = Some(number);
        }
        Ok(Control::Exit)
    }

    /// Runs the first branch whose condition holds, or the otherwise branch.
    fn run_when(
        &self,
        branches: &'e [nurt_plan::BranchPlan],
        otherwise: Option<&'e [PlanStatement]>,
    ) -> Result<Control> {
        for (index, branch) in branches.iter().enumerate() {
            if self.evaluate_condition(&branch.cond)? {
                let number = u64::try_from(index + 1).unwrap_or(u64::MAX);
                self.trace.note(format!("when: branch {number}"));
                let mut part = ReportPart::done(self.at("when"), "branch");
                part.condition = Some(true);
                part.branch = Some(number);
                self.push_part(part);
                self.enter_path(format!("when.branch[{number}]"));
                let control = self.run_block(&branch.body);
                self.leave_path();
                return control;
            }
        }
        let mut part = ReportPart::done(self.at("when"), "branch");
        match otherwise {
            Some(body) => {
                let number = u64::try_from(branches.len() + 1).unwrap_or(u64::MAX);
                self.trace.note("when: otherwise".to_owned());
                part.branch = Some(number);
                self.push_part(part);
                self.enter_path(format!("when.branch[{number}]"));
                let control = self.run_block(body);
                self.leave_path();
                control
            }
            None => {
                self.trace.note("when: no branch holds".to_owned());
                part.condition = Some(false);
                self.push_part(part);
                Ok(Control::Next)
            }
        }
    }

    /// Runs the iterations of an `each`. A loop that only reads gathers the
    /// records that every iteration produced, in order, as its result; a loop
    /// that changes the world reports the effects of its iterations.
    fn run_each(
        &self,
        source: &BoundExpr,
        name: &str,
        (parallel, atomic, step): (Option<u32>, bool, Option<u64>),
        body: &'e [PlanStatement],
        gather: bool,
    ) -> Result<Control> {
        let items = match source {
            BoundExpr::Range {
                lo: Some(first),
                hi: Some(last),
            } => self.range_items(*first, *last, step)?,
            _ => self.evaluate_sequence(source)?,
        };
        let (ran, note) = self.each_parallel(name, &items, (parallel, atomic), body, gather)?;
        if ran {
            return Ok(Control::Next);
        }
        let mut count: u64 = 0;
        let mut ended = Control::Next;
        let mut gathered: Vec<Record> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        for item in items {
            self.checkpoint()?;
            count += 1;
            let outer = self.binding.names();
            self.binding.define(name.to_owned(), item);
            self.enter_path(format!("each.iteration[{count}]"));
            let control = self.iteration(atomic, count, body);
            self.leave_path();
            self.binding.restore_scope(outer, Some(name));
            let control = control?;
            if gather || self.last_is_exec() {
                self.gather_results(&mut gathered, &mut values);
            }
            match control {
                Control::Break => break,
                Control::Return | Control::Exit => {
                    ended = control;
                    break;
                }
                Control::Next | Control::Continue => {}
            }
        }
        self.keep_gathered(gathered, values);
        let mut part = ReportPart::done(self.at("each"), "loop");
        part.iterations = Some(count);
        part.note = note;
        self.push_part(part);
        Ok(ended)
    }

    /// Runs the iterations of an `each` in parallel when the loop asks for it and is atomic. Returns whether they ran, and otherwise the note that says why they run in order.
    ///
    /// # Errors
    ///
    /// Returns an error when an iteration fails.
    fn each_parallel(
        &self,
        name: &str,
        items: &[Value],
        (parallel, atomic): (Option<u32>, bool),
        body: &'e [PlanStatement],
        gather: bool,
    ) -> Result<(bool, Option<String>)> {
        let mut note = None;
        if let Some(workers) = parallel.filter(|workers| *workers > 1 && atomic) {
            // A preview runs the iterations in order, as it changes nothing,
            // and tells what the run would do: the same checks decide.
            if self.preview
                && items.len() >= 2
                && !contains_jump(body)
                && self.disjoint_claims(name, items, body)?
            {
                return Ok((
                    false,
                    Some(format!("parallel: the run runs up to {workers} iterations at a time")),
                ));
            }
            match self.try_parallel(name, items, workers, body, gather)? {
                Some(count) => {
                    let mut part = ReportPart::done(self.at("each"), "loop");
                    part.iterations = Some(count);
                    part.note = Some(format!("ran up to {workers} iterations at a time"));
                    self.push_part(part);
                    return Ok((true, None));
                }
                None => {
                    note = Some(
                        "parallel: ran in order, because an iteration runs a program, changes something irreversible or restores its own changes after a failure, or the targets of the iterations overlap"
                            .to_owned(),
                    );
                }
            }
        } else if parallel.is_some_and(|workers| workers > 1) {
            note = Some("parallel: atomic: false runs in order".to_owned());
        }
        Ok((false, note))
    }

    /// Whether the last pipeline of an iteration ended in the records of
    /// programs that ran (`run`): a loop keeps the record of every iteration
    /// then, so the result shows every program and not only the last one.
    fn last_is_exec(&self) -> bool {
        self.with_state(|state| {
            state
                .last
                .records
                .iter()
                .any(|record| record.kind == RecordKind::Exec)
        })
    }

    /// Keeps the results of the iterations of an `each`: a loop that only reads returns the results of all its iterations, a loop whose iterations run programs returns the record of every program, and another loop that changes returns the result of the last one.
    fn keep_gathered(&self, gathered: Vec<Record>, values: Vec<Value>) {
        if !gathered.is_empty() {
            self.with_state(|state| state.last.records = gathered);
        } else if !values.is_empty() {
            self.with_state(|state| {
                state.last = ResultData {
                    value: Some(Value::List(values)),
                    ..ResultData::default()
                };
            });
        }
    }

    /// Moves the result of the last pipeline into the results of the loop: a
    /// value goes to `values`, the records go to `into`, up to the limit of
    /// records of a result.
    fn gather_results(&self, into: &mut Vec<Record>, values: &mut Vec<Value>) {
        let limit = usize::try_from(self.max_records()).unwrap_or(usize::MAX);
        let (value, produced) = self.with_state(|state| {
            (
                state.last.value.take(),
                std::mem::take(&mut state.last.records),
            )
        });
        if let Some(value) = value {
            values.push(value);
            return;
        }
        let room = limit.saturating_sub(into.len());
        into.extend(produced.into_iter().take(room));
    }

    /// The integers of a range source of `each`, from `first` to `last`
    /// inclusive in steps of `step`; empty when `first` is greater than
    /// `last`.
    fn range_items(&self, first: i64, last: i64, step: Option<u64>) -> Result<Vec<Value>> {
        let distance = i64::try_from(step.unwrap_or(1)).unwrap_or(i64::MAX).max(1);
        let limit = self.env.config.loop_limits.max_iterations;
        let mut items = Vec::new();
        let mut next = first;
        while next <= last {
            if u64::try_from(items.len()).unwrap_or(u64::MAX) >= limit {
                return Err(limit_error(
                    "each",
                    limit,
                    "the range holds more integers than loop.max_iterations",
                ));
            }
            items.push(Value::Int(next));
            match next.checked_add(distance) {
                Some(following) => next = following,
                None => break,
            }
        }
        Ok(items)
    }

    /// Runs the iterations of an `each` concurrently, at most `workers` at a
    /// time, when their targets are disjoint; `None` when they are not or
    /// cannot be known, and the caller runs them in order. The targets are
    /// found before the start by planning every iteration without applying
    /// it. The effects of all iterations are applied in the one transaction
    /// of the loop.
    fn try_parallel(
        &self,
        name: &str,
        items: &[Value],
        workers: u32,
        body: &'e [PlanStatement],
        gather: bool,
    ) -> Result<Option<u64>> {
        if self.preview || items.len() < 2 || contains_jump(body) {
            return Ok(None);
        }
        if !self.disjoint_claims(name, items, body)? {
            return Ok(None);
        }
        let (started, results) = self.run_workers(name, items, workers, body);
        self.merge_iterations(started, results, gather)
    }

    /// Plans every iteration without applying it and tells whether their targets are disjoint and known: false when an iteration fails to plan, changes something irreversible, sets an exit code, restores its own changes after a failure, since the iterations that run at the same time share the savepoints of the one transaction, or claims a target that another one claims.
    ///
    /// # Errors
    ///
    /// Returns an error when the plan of an iteration cannot be started.
    fn disjoint_claims(
        &self,
        name: &str,
        items: &[Value],
        body: &'e [PlanStatement],
    ) -> Result<bool> {
        let mut claimed: Vec<(String, usize)> = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let probe = self.fork(true)?;
            probe.binding.define(name.to_owned(), item.clone());
            if probe.run_block(body).is_err() {
                return Ok(false);
            }
            let state = probe.take_state();
            if !state.irreversible.is_empty() || state.exit_code.is_some() || state.restores {
                return Ok(false);
            }
            for change in &state.changes {
                claimed.push((change.change.path.to_string(), index));
            }
        }
        Ok(!overlapping(&claimed))
    }

    /// Runs the iterations on at most `workers` threads, each on a fork of the execution, and returns the first failure of a worker with the finished state and outcome of every iteration that ran, in the order of the items.
    fn run_workers(
        &self,
        name: &str,
        items: &[Value],
        workers: u32,
        body: &'e [PlanStatement],
    ) -> (Result<()>, Vec<Option<Finished>>) {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let failed = std::sync::atomic::AtomicBool::new(false);
        let results: Mutex<Vec<Option<Finished>>> =
            Mutex::new((0..items.len()).map(|_| None).collect());
        let width = usize::try_from(workers).unwrap_or(1).min(items.len());
        let started: Result<()> = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for _ in 0..width {
                let worker = || -> Result<()> {
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        let Some(item) = items.get(index) else {
                            return Ok(());
                        };
                        if failed.load(std::sync::atomic::Ordering::SeqCst) {
                            return Ok(());
                        }
                        let fork = self.fork(false)?;
                        fork.binding.define(name.to_owned(), item.clone());
                        fork.enter_path(format!("each.iteration[{}]", index + 1));
                        let outcome = fork
                            .checkpoint()
                            .and_then(|()| fork.run_block(body).map(drop));
                        if outcome.is_err() {
                            failed.store(true, std::sync::atomic::Ordering::SeqCst);
                        }
                        let state = fork.take_state();
                        if let Some(slot) = results
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .get_mut(index)
                        {
                            *slot = Some((state, outcome));
                        }
                    }
                };
                handles.push(scope.spawn(worker));
            }
            let mut first = Ok(());
            for handle in handles {
                match handle.join() {
                    Ok(Err(error)) if first.is_ok() => first = Err(error),
                    Err(_) if first.is_ok() => first = Err(internal("an iteration panicked")),
                    _ => {}
                }
            }
            first
        });
        let results = results.into_inner().unwrap_or_else(PoisonError::into_inner);
        (started, results)
    }

    /// Merges the states of the iterations that ran in parallel into the state of the loop, in the order of the items, and returns their number; the first failure, with its iteration, ends the merge in an error. A loop that only reads (`gather`) keeps the results of all its iterations in the order of the items, as a loop that runs in order does.
    ///
    /// # Errors
    ///
    /// Returns the failure of a worker or of an iteration.
    fn merge_iterations(
        &self,
        started: Result<()>,
        results: Vec<Option<Finished>>,
        gather: bool,
    ) -> Result<Option<u64>> {
        let mut count = 0;
        let mut failure = started.err();
        let mut gathered: Vec<Record> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        for (index, slot) in results.into_iter().enumerate() {
            let Some((state, outcome)) = slot else {
                continue;
            };
            count += 1;
            self.with_state(|mine| {
                mine.parts.extend(state.parts);
                mine.changes.extend(state.changes);
                mine.notable.extend(state.notable);
                mine.irreversible.extend(state.irreversible);
                mine.last = state.last;
            });
            if gather || self.last_is_exec() {
                self.gather_results(&mut gathered, &mut values);
            }
            if let Err(error) = outcome
                && failure.is_none()
            {
                failure = Some(error.with_detail("iteration", json!(index + 1)));
            }
        }
        if gather || !gathered.is_empty() {
            self.keep_gathered(gathered, values);
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(Some(count)),
        }
    }

    /// Checks for cancellation and the time limit of the run.
    fn checkpoint(&self) -> Result<()> {
        self.ctx
            .checkpoint()
            .map_err(|error| at_step(error, ExecStep::Read))
    }

    /// Runs the body of one iteration. In a loop with `atomic: false` the
    /// iteration sets a savepoint of the transaction of the loop: when it
    /// fails, only its own changes are restored, the loop ends, and the
    /// iterations completed before stay in the one entry, which reports the
    /// failure.
    fn iteration(&self, atomic: bool, number: u64, body: &'e [PlanStatement]) -> Result<Control> {
        self.trace.note(format!("iteration {number}"));
        let kept = !atomic && self.savepoint();
        if !kept {
            return self.run_block(body);
        }
        let mark = self.savepoint_mark();
        let failed_before = self.loop_failed();
        match self.run_block(body) {
            Ok(control) => {
                self.with_tx(|tx| tx.release_savepoint());
                self.with_state(|state| state.completed = Some(number));
                // A nested loop that failed has ended the whole construct.
                let failed = !failed_before && self.loop_failed();
                Ok(if failed { Control::Break } else { control })
            }
            Err(error) => {
                if let Some(Err(failure)) = self.with_tx(|tx| tx.rollback_to_savepoint()) {
                    return Err(failure.with_cause(error));
                }
                self.rolled_back_to(mark);
                let mut part = ReportPart::done(self.at(""), "iteration");
                part.ok = false;
                part.rolled_back = true;
                part.error = Some(error.code().as_str().to_owned());
                self.push_part(part);
                self.with_state(|state| {
                    state.completed = Some(number - 1);
                    state.deferred = Some(error.with_detail("iteration", json!(number)));
                });
                Ok(Control::Break)
            }
        }
    }

    /// Sets a savepoint of the transaction for a part that restores its own
    /// changes when it fails, and tells whether it was set: a preview and a
    /// construct without a transaction have none. The state remembers the
    /// part even then, so that the probe of `parallel: N` runs such
    /// iterations in order.
    fn savepoint(&self) -> bool {
        self.with_state(|state| state.restores = true);
        !self.preview && self.with_tx(|tx| tx.savepoint()).is_some()
    }

    /// The place in the state of the run that a savepoint marks: the number
    /// of changes and of parts recorded before it.
    fn savepoint_mark(&self) -> SavepointMark {
        self.with_state(|state| SavepointMark {
            changes: state.changes.len(),
            parts: state.parts.len(),
        })
    }

    /// Forgets what the parts after `mark` changed, once the transaction was
    /// rolled back to the savepoint of `mark`: their changes are no longer
    /// listed, since they were restored, and their steps are marked rolled
    /// back unless they were irreversible, which the report keeps listing.
    fn rolled_back_to(&self, mark: SavepointMark) {
        self.with_state(|state| {
            state.changes.truncate(mark.changes);
            for part in state.parts.iter_mut().skip(mark.parts) {
                if part.kind == "step" {
                    part.rolled_back = !part.irreversible;
                }
            }
        });
    }

    /// Runs `change` on the transaction of the construct, when there is one.
    fn with_tx<T>(&self, change: impl FnOnce(&mut dyn MutationTx) -> T) -> Option<T> {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        shared.as_mut().map(|tx| change(tx.as_mut()))
    }

    /// Copies the place of the construct of `parent` into this fork.
    pub(super) fn with_state_path(&self, parent: &Self) {
        let path = parent.with_state(|state| state.path.clone());
        self.with_state(|state| state.path = path);
    }

    /// Returns the iteration limit and the time limit of a loop.
    fn loop_limits(&self, limit: Option<BoundLimit>) -> (u64, Duration) {
        let config = &self.env.config.loop_limits;
        let mut iterations = config.max_iterations;
        let mut time = Duration::from_millis(config.max_time.as_millis());
        // An explicit limit replaces both defaults: the other dimension is
        // then not limited by the configuration.
        match limit {
            Some(BoundLimit::Iterations { n }) => {
                iterations = n;
                time = Duration::MAX;
            }
            Some(BoundLimit::Time { ms }) => {
                time = Duration::from_millis(ms);
                iterations = u64::MAX;
            }
            _ => {}
        }
        (iterations, time)
    }

    /// Runs the repeat loop until its condition holds.
    fn run_repeat(
        &self,
        until: &BoundExpr,
        every_ms: Option<u64>,
        limit: Option<BoundLimit>,
        atomic: bool,
        body: &'e [PlanStatement],
    ) -> Result<Control> {
        let (max_iterations, max_time) = self.loop_limits(limit);
        let started = self.ctx.clock().monotonic();
        let mut count: u64 = 0;
        let mut ended = Control::Next;
        loop {
            self.checkpoint()?;
            if count >= max_iterations || self.elapsed(started) >= max_time {
                self.repeat_at_limit(atomic, count)?;
                break;
            }
            count += 1;
            self.enter_path(format!("repeat.iteration[{count}]"));
            let control = self.iteration(atomic, count, body);
            self.leave_path();
            let control = control?;
            match control {
                Control::Break => break,
                Control::Return | Control::Exit => {
                    ended = control;
                    break;
                }
                Control::Next | Control::Continue => {}
            }
            if self.preview {
                break;
            }
            if self.evaluate_condition(until)? {
                self.accept_exit_code(until);
                break;
            }
            if let Some(interval) = every_ms {
                let left = max_time.saturating_sub(self.elapsed(started));
                self.pause(Duration::from_millis(interval).min(left))?;
            }
        }
        let mut part = ReportPart::done(self.at("repeat"), "loop");
        part.iterations = Some(count);
        if self.preview {
            part.note = Some("preview plans one iteration".to_owned());
        }
        self.push_part(part);
        Ok(ended)
    }

    /// Ends a `repeat` whose condition was never met within its limit with
    /// `E_LIMIT`. A loop with `atomic: false` that changes the world keeps
    /// the iterations it completed, as after a failed iteration: the error is
    /// left for the entry to report and the loop ends.
    ///
    /// # Errors
    ///
    /// Returns `E_LIMIT` when the iterations are not kept.
    fn repeat_at_limit(&self, atomic: bool, count: u64) -> Result<()> {
        let error = limit_error("repeat", count, "the condition was never met");
        if atomic || self.preview || !self.transaction_is_open() {
            return Err(error);
        }
        self.with_state(|state| state.deferred = Some(error));
        Ok(())
    }

    /// Runs the while loop while its condition holds.
    fn run_while(
        &self,
        cond: &BoundExpr,
        limit: Option<BoundLimit>,
        atomic: bool,
        body: &'e [PlanStatement],
    ) -> Result<Control> {
        let (max_iterations, max_time) = self.loop_limits(limit);
        let started = self.ctx.clock().monotonic();
        let mut count: u64 = 0;
        let mut note = None;
        let mut ended = Control::Next;
        loop {
            self.checkpoint()?;
            if count >= max_iterations || self.elapsed(started) >= max_time {
                if self.evaluate_condition(cond)? {
                    note =
                        Some("the limit ended the loop while the condition still held".to_owned());
                }
                break;
            }
            if !self.evaluate_condition(cond)? {
                if count > 0 && !self.preview {
                    self.accept_exit_code(cond);
                }
                break;
            }
            count += 1;
            self.enter_path(format!("while.iteration[{count}]"));
            let control = self.iteration(atomic, count, body);
            self.leave_path();
            let control = control?;
            match control {
                Control::Break => break,
                Control::Return | Control::Exit => {
                    ended = control;
                    break;
                }
                Control::Next | Control::Continue => {}
            }
            if self.preview {
                note = Some("preview plans one iteration".to_owned());
                break;
            }
        }
        let mut part = ReportPart::done(self.at("while"), "loop");
        part.iterations = Some(count);
        part.note = note;
        self.push_part(part);
        Ok(ended)
    }

    /// Notes that the condition of a loop ended the loop and that it reads
    /// `exit_code`: the program stated which exit code it waits for, so the
    /// last program run did not fail the construct. Only an exit code other
    /// than 0 is noted: a run that ended with 0 fails nothing, and its report
    /// keeps the usual shape (`repeat until: exit_code == 0`).
    fn accept_exit_code(&self, condition: &BoundExpr) {
        if reads_exit_code(condition) {
            self.with_state(|state| {
                state.exit_accepted = state.exit_code.is_some_and(|code| code != 0);
            });
        }
    }

    /// Returns the time that has passed since the moment.
    fn elapsed(&self, since: Duration) -> Duration {
        self.ctx.clock().monotonic().saturating_sub(since)
    }

    /// Pauses the run for the duration, checking for cancellation.
    fn pause(&self, duration: Duration) -> Result<()> {
        let mut left = duration;
        while !left.is_zero() {
            let slice = left.min(POLL);
            if self.ctx.clock().sleep(slice, self.ctx.cancel()).is_err() {
                return Err(match self.ctx.checkpoint() {
                    Err(error) => at_step(error, ExecStep::Read),
                    Ok(()) => internal("the pause was interrupted"),
                });
            }
            left = left.saturating_sub(slice);
        }
        Ok(())
    }

    /// Runs statements in a scope of their own: names defined inside are
    /// gone after the block.
    pub(super) fn run_block(&self, body: &'e [PlanStatement]) -> Result<Control> {
        let outer = self.binding.names();
        self.trace.descend();
        let control = self.run_statements(body);
        self.trace.ascend();
        self.binding.restore_scope(outer, None);
        control
    }

    /// Writes the line of a statement that starts to the trace.
    pub(super) fn trace_statement(&self, statement: &PlanStatement) {
        let span = match statement {
            PlanStatement::Let(binding) => binding.span,
            PlanStatement::Operation(operation) => operation.pipeline.span,
            PlanStatement::Construct(construct) => construct.span,
            _ => None,
        };
        if let Some(span) = span {
            self.trace.push(span.line, None);
        }
    }

    /// Writes the value that a `let` gave to the trace.
    pub(super) fn trace_let(&self, binding: &LetPlan, value: &Value) {
        if let Some(span) = binding.span {
            self.trace.push(
                span.line,
                Some(format!("let {} = {}", binding.name, trace_text(value))),
            );
        }
    }

    /// Runs the statements of the body in order and returns the control result.
    fn run_statements(&self, body: &'e [PlanStatement]) -> Result<Control> {
        let _nested = Nested::enter(&self.nesting);
        for (index, statement) in body.iter().enumerate() {
            self.checkpoint()?;
            self.trace_statement(statement);
            let failed_before = self.loop_failed();
            match statement {
                PlanStatement::Let(binding) if binding.pipeline.effect_stage().is_some() => {
                    let outcome = self.operation_of(0, &binding.pipeline);
                    let value = self.record_step(&binding.pipeline, &outcome, index + 1)?;
                    self.trace_let(binding, &value);
                    self.binding.define(binding.name.clone(), value);
                }
                PlanStatement::Let(binding) => {
                    let value = self.snapshot(&binding.pipeline)?;
                    self.trace_let(binding, &value);
                    self.binding.define(binding.name.clone(), value.clone());
                    self.with_state(|state| state.last_value = Some(value));
                }
                PlanStatement::Operation(operation) => self.step(operation, index + 1)?,
                PlanStatement::Construct(inner) => match self.run_construct(inner)? {
                    Control::Next => {}
                    other => return Ok(other),
                },
                _ => return Err(internal("the plan holds a statement of an unknown kind")),
            }
            if self.ended_by_stage() {
                return Ok(Control::Exit);
            }
            // A loop with `atomic: false` that failed in the statement has
            // ended the whole construct: nothing after it runs, as after a
            // failure at the top of the program.
            if !failed_before && self.loop_failed() {
                return Ok(Control::Break);
            }
        }
        Ok(Control::Next)
    }

    /// Whether an iteration of a loop with `atomic: false` failed in the
    /// running entry, leaving its failure for the entry to report.
    fn loop_failed(&self) -> bool {
        self.with_state(|state| state.deferred.is_some())
    }

    /// Whether a stage ended the program, as `exec` does when it replaces the
    /// console process. The program then ends as with `exit 0`: nothing after
    /// the statement runs, the cleanups do.
    pub(super) fn ended_by_stage(&self) -> bool {
        if !self.ctx.program_ended() {
            return false;
        }
        self.exit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert(0);
        true
    }

    /// Whether an `exit` asked to end the program.
    pub(super) fn exit_requested(&self) -> bool {
        self.exit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Runs the cleanups registered by `on_exit` and `on_signal`, the last
    /// registered first. A cleanup runs once the program has ended, whether
    /// it succeeded, failed, was cancelled or called `exit`, in an execution
    /// that is not cancelled; a cleanup of `on_signal` runs only when the
    /// program was ended by that signal. Each cleanup is an entry of the
    /// log of its own, so the failure of the program, already rolled
    /// back, does not undo it, and its failure does not replace the error of
    /// the program.
    pub(super) fn run_cleanups(&self, outcome: &mut Outcome) {
        let registered: Vec<&'e ConstructPlan> =
            std::mem::take(&mut *self.cleanups.lock().unwrap_or_else(PoisonError::into_inner));
        if registered.is_empty() {
            return;
        }
        let raised = match self.ctx.cancel().reason() {
            Some(CancelReason::Requested) => Some("interrupt"),
            Some(CancelReason::Shutdown) => Some("terminate"),
            Some(CancelReason::Hangup) => Some("hangup"),
            _ => None,
        };
        let cleaner = match self.for_cleanup() {
            Ok(cleaner) => cleaner,
            Err(error) => {
                if outcome.error.is_none() {
                    outcome.fail(error);
                }
                return;
            }
        };
        for plan in registered.into_iter().rev() {
            let body = match &plan.shape {
                ConstructShape::OnExit { body } => body,
                ConstructShape::OnSignal { signal, body }
                    if raised.is_some_and(|raised| signal_matches(signal, raised)) =>
                {
                    body
                }
                _ => continue,
            };
            let operation = cleaner.entry(
                plan.name(),
                &plan.program,
                plan.changes(),
                plan.index,
                announce_construct(plan),
                || cleaner.run_block(body).map(drop),
            );
            let status = outcome.status;
            let error = outcome.error.clone();
            outcome.push(operation);
            if error.is_some() {
                outcome.status = status;
                outcome.error = error;
            }
        }
    }

    /// Runs `run` so that its own changes are restored when it fails: it sets
    /// a savepoint of the transaction of the construct, releases it after a
    /// success and rolls back to it after a failure. Without a transaction
    /// (a construct that only reads, or a preview) nothing needs restoring.
    fn guarded(&self, run: impl FnOnce() -> Result<Control>) -> Result<Control> {
        let kept = self.savepoint();
        let mark = self.savepoint_mark();
        let result = run();
        if !kept {
            return result;
        }
        match result {
            Ok(control) => {
                self.with_tx(|tx| tx.release_savepoint());
                Ok(control)
            }
            Err(error) => match self.with_tx(|tx| tx.rollback_to_savepoint()) {
                Some(Err(failure)) => Err(failure.with_cause(error)),
                _ => {
                    self.rolled_back_to(mark);
                    Err(error)
                }
            },
        }
    }

    /// Runs the members of a chain from left to right. A member succeeds when
    /// it ends without an error and, for a program run, with the exit code
    /// 0. `&&` runs the next member after a success and `||` after a
    /// failure; a member that is skipped leaves the outcome of the one
    /// before it. A member that fails with an error is rolled back before the
    /// next one runs; cancellation and the time limit end the chain. The chain
    /// ends with the error of its last member when that member failed with
    /// one.
    fn run_chain(&self, items: &'e [PlanStatement], ops: &[ChainOp]) -> Result<Control> {
        let mut failed = false;
        let mut failure: Option<Error> = None;
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                let run = match ops.get(index - 1) {
                    Some(ChainOp::Or) => failed,
                    _ => !failed,
                };
                if !run {
                    continue;
                }
            }
            let before = self.with_state(|state| state.exit_code.take());
            let ran = self.guarded(|| self.run_statements(std::slice::from_ref(item)));
            let code = self.with_state(|state| {
                let code = state.exit_code;
                if code.is_none() {
                    state.exit_code = before;
                }
                code
            });
            match ran {
                Ok(Control::Next) => {
                    failed = code.is_some_and(|code| code != 0);
                    failure = None;
                }
                Ok(control) => return Ok(control),
                Err(error) if is_fatal(&error) => return Err(error),
                Err(error) => {
                    let mut part = ReportPart::done(self.at("chain"), "step");
                    part.ok = false;
                    part.error = Some(error.code().as_str().to_owned());
                    self.push_part(part);
                    failed = true;
                    failure = Some(error);
                }
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(Control::Next),
        }
    }

    /// Runs `try { … } on_error as e { … } finally { … }`. The guarded block
    /// restores its own changes when it fails; then the handler runs with the
    /// error record bound to its name, and the `finally` block runs last in
    /// every case. Cancellation and the time limit skip the handler. An error
    /// of the handler ends the construct after `finally`; an error of
    /// `finally` ends it with the earlier error as its cause.
    fn run_try(
        &self,
        body: &'e [PlanStatement],
        on_error: Option<&'e HandlerPlan>,
        finally: Option<&'e [PlanStatement]>,
    ) -> Result<Control> {
        self.enter_path("try");
        let mut outcome = self.guarded(|| self.run_block(body));
        self.leave_path();
        let caught = match &outcome {
            Err(error) if !is_fatal(error) => Some(error.clone()),
            _ => None,
        };
        if let (Some(error), Some(handler)) = (caught, on_error) {
            let mut part = ReportPart::done(self.at("try"), "branch");
            part.branch = Some(2);
            part.error = Some(error.code().as_str().to_owned());
            self.push_part(part);
            outcome = self.run_handler(handler, &error);
        }
        let Some(cleanup) = finally else {
            return outcome;
        };
        self.enter_path("finally");
        let cleaned = self.run_block(cleanup);
        self.leave_path();
        match cleaned {
            Ok(_) => outcome,
            Err(error) => Err(match outcome {
                Err(earlier) => error.with_cause(earlier),
                Ok(_) => error,
            }),
        }
    }

    /// Runs the handler of a `try` with the error bound to its name.
    fn run_handler(&self, handler: &'e HandlerPlan, error: &Error) -> Result<Control> {
        let outer = self.binding.names();
        if let Some(name) = &handler.name {
            self.binding.define(name.clone(), error_record(error));
        }
        self.enter_path("on_error");
        let control = self.run_block(&handler.body);
        self.leave_path();
        self.binding.restore_names(outer);
        control
    }

    /// The stage with its calls of functions run: a call in an argument runs
    /// once, before the stage, and its value takes the place of the call.
    /// A stage without such a call is returned as it is.
    pub(super) fn with_calls_run<'s>(&self, stage: &'s BoundStage) -> Result<Cow<'s, BoundStage>> {
        if !stage
            .args
            .iter()
            .any(|arg| self.calls_a_function(&arg.value))
        {
            return Ok(Cow::Borrowed(stage));
        }
        let mut resolved = stage.clone();
        for arg in &mut resolved.args {
            arg.value = self.run_calls(&arg.value)?;
        }
        Ok(Cow::Owned(resolved))
    }

    /// Whether an expression calls a function defined by the program.
    fn calls_a_function(&self, expr: &BoundExpr) -> bool {
        match expr {
            BoundExpr::Call { function, args } => {
                self.is_function(function)
                    || function == CALL_BY_NAME
                    || args.iter().any(|arg| self.calls_a_function(arg))
            }
            BoundExpr::Un { x, .. } | BoundExpr::Spread { x } => self.calls_a_function(x),
            BoundExpr::Bin { l, r, .. } => self.calls_a_function(l) || self.calls_a_function(r),
            BoundExpr::Field { of: Some(of), .. } => self.calls_a_function(of),
            BoundExpr::List { items } => items.iter().any(|item| self.calls_a_function(item)),
            BoundExpr::Map { entries } => {
                entries.iter().any(|entry| self.calls_a_function(&entry.v))
            }
            _ => false,
        }
    }

    /// Runs a call of a function or `call(name, …)` with its arguments run first, and returns the reference to the value that the call gave.
    ///
    /// # Errors
    ///
    /// Returns an error when an argument or the function fails.
    fn run_function_call(&self, function: &str, args: &[BoundExpr]) -> Result<BoundExpr> {
        let value = if function == CALL_BY_NAME {
            self.call_by_name(args, |arg| self.run_calls(arg))?
        } else {
            let mut given = Vec::with_capacity(args.len());
            for arg in args {
                given.push(self.run_calls(arg)?);
            }
            let call = self.function_call(function, given)?;
            self.call_function(&call)?
        };
        let name = format!("{CALL_PREFIX}{}", NEXT_CALL.fetch_add(1, Ordering::SeqCst));
        self.binding.define(name.clone(), value);
        Ok(BoundExpr::Ref(BoundRef {
            name,
            fields: Vec::new(),
        }))
    }

    /// The expression with every call of a function replaced by a reference
    /// to the value that the call gave.
    fn run_calls(&self, expr: &BoundExpr) -> Result<BoundExpr> {
        Ok(match expr {
            BoundExpr::Call { function, args }
                if self.is_function(function) || function == CALL_BY_NAME =>
            {
                self.run_function_call(function, args)?
            }
            BoundExpr::Call { function, args } => BoundExpr::Call {
                function: function.clone(),
                args: args
                    .iter()
                    .map(|arg| self.run_calls(arg))
                    .collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::Un { op, x } => BoundExpr::Un {
                op: *op,
                x: Box::new(self.run_calls(x)?),
            },
            BoundExpr::Bin { op, l, r } => BoundExpr::Bin {
                op: *op,
                l: Box::new(self.run_calls(l)?),
                r: Box::new(self.run_calls(r)?),
            },
            BoundExpr::Field { name, of: Some(of) } => BoundExpr::Field {
                name: name.clone(),
                of: Some(Box::new(self.run_calls(of)?)),
            },
            BoundExpr::List { items } => BoundExpr::List {
                items: items
                    .iter()
                    .map(|item| self.run_calls(item))
                    .collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::Spread { x } => BoundExpr::Spread {
                x: Box::new(self.run_calls(x)?),
            },
            BoundExpr::Map { entries } => BoundExpr::Map {
                entries: entries
                    .iter()
                    .map(|entry| {
                        Ok(nurt_contracts::bound::BoundMapEntry {
                            k: entry.k.clone(),
                            v: self.run_calls(&entry.v)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            },
            other => other.clone(),
        })
    }

    /// `call(name, argument, …)`: the value of the function that the text
    /// `name` names. `resolve` prepares an expression for evaluation; the
    /// name is evaluated, and so is every argument when the call runs.
    fn call_by_name(
        &self,
        args: &[BoundExpr],
        mut resolve: impl FnMut(&BoundExpr) -> Result<BoundExpr>,
    ) -> Result<Value> {
        let Some((first, rest)) = args.split_first() else {
            return Err(Error::new(
                ErrorCode::Arity,
                "`call` takes the name of a function and its arguments",
            )
            .with_stage(ExecStep::Plan));
        };
        let prepared = resolve(first)?;
        let name = match self
            .binding
            .evaluate(&prepared, None, self.ctx.clock())
            .map_err(|error| at_step(error, ExecStep::Plan))?
        {
            Value::Text(name) => name,
            other => {
                return Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`call` takes the name of a function as text, found {}",
                        other.type_name()
                    ),
                )
                .with_stage(ExecStep::Plan));
            }
        };
        let changes = self
            .functions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&name)
            .is_some_and(|definition| definition.body.iter().any(statement_changes));
        if changes {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`{name}` changes the world; call it as a statement, not through `call` in an expression"
                ),
            )
            .with_stage(ExecStep::Plan));
        }
        let mut given = Vec::with_capacity(rest.len());
        for arg in rest {
            given.push(resolve(arg)?);
        }
        let call = self.function_call(&name, given)?;
        self.call_function(&call)
    }

    /// Whether `name` is a function defined by the program.
    fn is_function(&self, name: &str) -> bool {
        self.functions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(name)
    }

    /// The call of the function `name` with the arguments `given` in the
    /// order of its parameters.
    fn function_call(&self, name: &str, given: Vec<BoundExpr>) -> Result<BoundCall> {
        let definition = self
            .functions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .cloned()
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::UnknownName,
                    format!("the function `{name}` is not defined"),
                )
                .with_stage(ExecStep::Plan)
            })?;
        let args = definition
            .params
            .iter()
            .zip(given)
            .map(|(param, value)| BoundArg::given(param.name.clone(), value))
            .collect();
        Ok(BoundCall {
            name: name.to_owned(),
            args,
            span: None,
        })
    }

    /// Runs one pipeline of a construct and records its effects.
    fn step(&self, operation: &'e OperationPlan, number: usize) -> Result<()> {
        let outcome = self.operation(operation);
        self.record_step(&operation.pipeline, &outcome, number)
            .map(drop)
    }

    /// Records the part of a step and its effects; returns the value the step
    /// gives to a `let`: the only record of its result, or the list.
    fn record_step(
        &self,
        pipeline: &PipelinePlan,
        outcome: &OperationOutcome,
        number: usize,
    ) -> Result<Value> {
        let command = pipeline
            .effect_stage()
            .map(|stage| stage.command().to_owned())
            .or_else(|| pipeline.call.as_ref().map(|call| call.name.clone()))
            .or_else(|| {
                pipeline
                    .stages
                    .first()
                    .map(|stage| stage.command().to_owned())
            });
        let mut part = ReportPart::done(self.at(&format!("step[{number}]")), "step");
        part.command = command;
        // A stage written with `preview` only plans: its changes are not part
        // of the effects of the construct.
        let planned = outcome.status == ReportStatus::Planned && !self.preview;
        if let Some(effect) = &outcome.effect {
            part.targets = Some(u64::try_from(effect.changes.len()).unwrap_or(u64::MAX));
            part.irreversible = !effect.irreversible.is_empty();
        }
        part.irreversible |= !announce_pipeline(pipeline).is_empty();
        if planned {
            part.note = Some("planned, not applied".to_owned());
        }
        let exit = exit_code(&outcome.result);
        let failure = outcome.error.clone();
        self.with_state(|state| {
            if let Some(effect) = outcome.effect.as_ref().filter(|_| !planned) {
                // A preview applies nothing, so every iteration plans again
                // the directory that the first one would create: it is
                // listed once.
                let preview = self.preview;
                for change in &effect.changes {
                    let repeated = preview
                        && change.change.action == ChangeAction::Create
                        && state.changes.iter().any(|known| {
                            known.change.action == ChangeAction::Create
                                && known.change.path == change.change.path
                        });
                    if !repeated {
                        state.changes.push(change.clone());
                    }
                }
                state.irreversible.extend(effect.irreversible.clone());
                state.notable.extend(effect.notable.clone());
            }
            state.notable.extend(outcome.notable.clone());
            if let Some(code) = exit {
                state.exit_code = Some(code);
                state.exit_accepted = false;
            }
            state.last_value = Some(outcome.result.to_value());
            state.last = outcome.result.clone();
        });
        if let Some(error) = &failure {
            part.ok = false;
            part.error = Some(error.code().as_str().to_owned());
        }
        self.push_part(part);
        match failure {
            Some(error) => Err(error),
            None => Ok(match outcome.result.records.as_slice() {
                [record] if outcome.result.value.is_none() => Value::Record(record.clone()),
                _ => outcome.result.to_value(),
            }),
        }
    }

    /// Calls a defined function with the arguments of the call and returns
    /// the value of its last statement.
    pub(super) fn call_function(&self, call: &BoundCall) -> Result<Value> {
        let definition = self
            .functions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&call.name)
            .cloned()
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::UnknownName,
                    format!("the function `{}` is not defined", call.name),
                )
                .with_stage(ExecStep::Plan)
            })?;
        let max_depth = u64::from(self.env.config.function.max_depth);
        let depth = self.with_state(|state| {
            state.depth += 1;
            state.depth
        });
        let result = if u64::from(depth) > max_depth {
            Err(Error::new(
                ErrorCode::Limit,
                format!(
                    "the function `{}` is nested deeper than function.max_depth ({max_depth})",
                    call.name
                ),
            )
            .with_stage(ExecStep::Plan)
            .with_detail("depth", json!(depth)))
        } else {
            self.invoke(call, definition)
        };
        self.with_state(|state| state.depth -= 1);
        result
    }

    /// Invokes the function definition with the call arguments.
    fn invoke(&self, call: &BoundCall, definition: FunctionDef<'e>) -> Result<Value> {
        let mut names = definition.captured.as_deref().cloned().unwrap_or_default();
        for param in definition.params {
            let value = match call.args.iter().find(|arg| arg.name == param.name) {
                Some(arg) => self
                    .binding
                    .evaluate(&arg.value, None, self.ctx.clock())
                    .map_err(|error| at_step(error, ExecStep::Plan))?,
                None => default_of(param, &self.binding, self.ctx.clock())?,
            };
            names.insert(param.name.clone(), value);
        }
        let outer = self.binding.replace_names(names);
        let (saved, saved_exit) = self.with_state(|state| {
            state.path.push(format!("call {}", call.name));
            (state.last_value.take(), state.exit_code.take())
        });
        let control = self.run_block(definition.body);
        let (value, returned) = self.with_state(|state| {
            state.path.pop();
            state.exit_code = saved_exit;
            (
                std::mem::replace(&mut state.last_value, saved),
                state.returned.take(),
            )
        });
        self.binding.restore_names(outer);
        let result = match control? {
            Control::Return => returned.unwrap_or(Value::Null),
            _ => value.unwrap_or(Value::Null),
        };
        check_returned(&call.name, definition.returns, &result)?;
        Ok(result)
    }

    /// Value of a `bool` expression before a branch or an iteration.
    fn evaluate_condition(&self, expr: &BoundExpr) -> Result<bool> {
        match self.evaluate_raw(expr, false)? {
            Value::Bool(value) => Ok(value),
            other => Err(Error::new(
                ErrorCode::Type,
                format!("a condition is `bool`, found {}", other.type_name()),
            )
            .with_stage(ExecStep::Plan)),
        }
    }

    /// The items an `each` visits.
    fn evaluate_sequence(&self, expr: &BoundExpr) -> Result<Vec<Value>> {
        match self.evaluate_raw(expr, true)? {
            Value::List(items) => Ok(items),
            Value::Range(range) => range_items(range),
            Value::Null => Ok(Vec::new()),
            other => Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`each` visits a list of records or a range, found {}",
                    other.type_name()
                ),
            )
            .with_stage(ExecStep::Plan)),
        }
    }

    /// Evaluates an expression of a construct: a reading pipeline in
    /// parentheses is run and its result is the value, `exists` asks the
    /// file system, `exit_code` is the exit code of the last program run.
    fn evaluate_raw(&self, expr: &BoundExpr, whole_list: bool) -> Result<Value> {
        let outer = self.binding.names();
        let mut counter = 0usize;
        let value = self
            .resolve(expr, &mut counter, whole_list)
            .and_then(|resolved| {
                if let Some(code) = self.with_state(|state| state.exit_code) {
                    self.binding.define(EXIT_CODE.to_owned(), Value::Int(code));
                }
                self.binding
                    .evaluate(&resolved, None, self.ctx.clock())
                    .map_err(|error| at_step(error, ExecStep::Plan))
            });
        self.binding.restore_names(outer);
        value
    }

    /// Runs a sub-pipeline of an expression and returns the reference to the value that it gave: the whole list for the first sub-pipeline of a list, otherwise the scalar of its result.
    ///
    /// # Errors
    ///
    /// Returns an error when the sub-pipeline fails or its result cannot be collected.
    fn resolve_subpipeline(
        &self,
        pipeline: &nurt_contracts::bound::BoundPipeline,
        counter: &mut usize,
        whole_list: bool,
    ) -> Result<BoundExpr> {
        let output = self
            .ctx
            .pipelines()?
            .run(pipeline, StageInput::none(), &self.ctx)
            .map_err(|error| at_step(error, ExecStep::Read))?;
        let data = ResultData::collect(output.into(), self.max_records())
            .map_err(|error| at_step(error, ExecStep::Read))?;
        let value = if whole_list && *counter == 0 {
            data.to_value()
        } else {
            scalar_of(&data)
        };
        let name = format!("{SUB_PREFIX}{counter}");
        *counter += 1;
        self.binding.define(name.clone(), value);
        Ok(BoundExpr::Ref(nurt_contracts::bound::BoundRef {
            name,
            fields: Vec::new(),
        }))
    }

    /// Answers a call of `exists` with the path that it names.
    ///
    /// # Errors
    ///
    /// Returns an error when the call does not take exactly one path or the check of the path fails.
    fn resolve_exists(&self, args: &[BoundExpr]) -> Result<BoundExpr> {
        let [BoundExpr::Path { v }] = args else {
            return Err(internal("`exists` takes one path"));
        };
        Ok(BoundExpr::Bool { v: self.exists(v)? })
    }

    /// Runs a call of a function or `call(name, …)` of an expression and returns the reference to the value that it gave.
    ///
    /// # Errors
    ///
    /// Returns an error when an argument or the function fails.
    fn resolve_function_call(
        &self,
        function: &str,
        args: &[BoundExpr],
        counter: &mut usize,
    ) -> Result<BoundExpr> {
        let value = if function == CALL_BY_NAME {
            self.call_by_name(args, |arg| self.resolve(arg, counter, false))?
        } else {
            let mut given = Vec::with_capacity(args.len());
            for arg in args {
                given.push(self.resolve(arg, counter, false)?);
            }
            let call = self.function_call(function, given)?;
            self.call_function(&call)?
        };
        let name = format!("{SUB_PREFIX}{counter}");
        *counter += 1;
        self.binding.define(name.clone(), value);
        Ok(BoundExpr::Ref(nurt_contracts::bound::BoundRef {
            name,
            fields: Vec::new(),
        }))
    }

    /// The expression with every sub-pipeline and every call of a function replaced by a reference to the value that it gave; `exists` is answered at once.
    ///
    /// # Errors
    ///
    /// Returns an error when a sub-pipeline, a call or the check of a path fails.
    fn resolve(
        &self,
        expr: &BoundExpr,
        counter: &mut usize,
        whole_list: bool,
    ) -> Result<BoundExpr> {
        Ok(match expr {
            BoundExpr::Sub { p } => self.resolve_subpipeline(p, counter, whole_list)?,
            BoundExpr::Call { function, args }
                if self.is_function(function) || function == CALL_BY_NAME =>
            {
                self.resolve_function_call(function, args, counter)?
            }
            BoundExpr::Call { function, args } if function == "exists" => {
                self.resolve_exists(args)?
            }
            BoundExpr::Un { op, x } => BoundExpr::Un {
                op: *op,
                x: Box::new(self.resolve(x, counter, false)?),
            },
            BoundExpr::Bin { op, l, r } => BoundExpr::Bin {
                op: *op,
                l: Box::new(self.resolve(l, counter, false)?),
                r: Box::new(self.resolve(r, counter, false)?),
            },
            BoundExpr::Field { name, of: Some(of) } => BoundExpr::Field {
                name: name.clone(),
                of: Some(Box::new(self.resolve(of, counter, false)?)),
            },
            BoundExpr::Call { function, args } => BoundExpr::Call {
                function: function.clone(),
                args: args
                    .iter()
                    .map(|arg| self.resolve(arg, counter, false))
                    .collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::List { items } => BoundExpr::List {
                items: items
                    .iter()
                    .map(|item| self.resolve(item, counter, false))
                    .collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::Spread { x } => BoundExpr::Spread {
                x: Box::new(self.resolve(x, counter, false)?),
            },
            BoundExpr::Map { entries } => BoundExpr::Map {
                entries: entries
                    .iter()
                    .map(|entry| {
                        Ok(nurt_contracts::bound::BoundMapEntry {
                            k: entry.k.clone(),
                            v: self.resolve(&entry.v, counter, false)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            },
            other => other.clone(),
        })
    }

    /// Reports whether the path exists.
    fn exists(&self, path: &str) -> Result<bool> {
        let absolute = nurt_contracts::fs::AbsPath::new(path)
            .map_err(|error| Error::new(ErrorCode::InvalidValue, error.to_string()))?;
        match self
            .env
            .fs
            .metadata(&absolute, nurt_contracts::fs::Follow::NoFollow)
        {
            Ok(_) => Ok(true),
            Err(error) if error.kind == nurt_contracts::fs::FsErrorKind::NotFound => Ok(false),
            Err(error) => Err(Error::new(ErrorCode::Io, format!("{path}: {error}"))),
        }
    }
}

mod outcome_handling;
pub(crate) use self::outcome_handling::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
