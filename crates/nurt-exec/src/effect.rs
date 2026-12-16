// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::effect
// Responsibility:   The apply step: one log transaction per operation.
// Dependencies:     nurt_catalog, nurt_contracts, nurt_testkit, serde_json
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The apply step: one log transaction per operation.

use std::time::Duration;

use nurt_catalog::Registry;
use nurt_contracts::ast::Span;
use nurt_contracts::bound::{
    BoundDocument, BoundExpr, BoundHead, BoundPipeline, BoundProgram, BoundRef, BoundStage,
    BoundStatement,
};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::FileKind;
use nurt_contracts::log::{
    BeginRequest, LogStore, MutationTx, OpHandle, OpKind, RollbackReason, SessionId, TargetAction,
    TargetOutcome, TargetPath,
};
use nurt_contracts::record::Change;
use nurt_contracts::report::{
    Correction, FLAG_DIRECTORY, IrreversibleEntry, NotableEntry, tree_counts,
};
use nurt_contracts::stage::{BoundArgs, EffectOutcome, EffectPlan, ElevatedRun, ExecCtx, ExecStep};
use nurt_contracts::value::{RecordKind, Value};
use serde_json::json;

use crate::flow::at_step;
use crate::grouped::Effect;
use crate::guard::GuardTx;
use crate::outcome::{ChangeFacts, ResultData};

/// Text that replaces the value of a secret parameter in the program stored
/// by the log.
pub(crate) const MASKED: &str = "***";

/// Flag of a change that replaced an existing entry.
const OVERWROTE_EXISTING: &str = "overwrote_existing";

/// A committed effect.
#[derive(Debug)]
pub(crate) struct AppliedEffect {
    pub(crate) records: ResultData,
    /// Handle of the committed operation; absent when the effect was applied
    /// in the transaction of a control construct, which commits once.
    pub(crate) handle: Option<OpHandle>,
    pub(crate) changes: Vec<Change>,
    pub(crate) notable: Vec<NotableEntry>,
    pub(crate) irreversible: Vec<IrreversibleEntry>,
    pub(crate) detached: bool,
    /// Error of an effect that stopped after it changed the world, for
    /// example a merge with conflicts; the operation is committed and can be
    /// undone.
    pub(crate) stopped: Option<Error>,
}

/// What the log records about the program of an operation.
pub(crate) struct ProgramSource<'a> {
    pub(crate) registry: &'a Registry,
    pub(crate) catalog_rev: &'a str,
    pub(crate) corr_rev: &'a str,
    pub(crate) corrections: &'a [Correction],
}

impl ProgramSource<'_> {
    /// Bound program of one pipeline with the values of secret parameters
    /// masked.
    pub(crate) fn document<'s>(
        &self,
        head: Option<&BoundRef>,
        stages: impl Iterator<Item = &'s BoundStage>,
        span: Option<Span>,
    ) -> BoundDocument {
        let mut stages: Vec<BoundStage> = stages.map(|stage| self.masked(stage)).collect();
        let head = match head {
            Some(reference) => BoundHead::Ref(reference.clone()),
            None if stages.is_empty() => BoundHead::Ref(BoundRef {
                name: String::new(),
                fields: Vec::new(),
            }),
            None => BoundHead::Stage(stages.remove(0)),
        };
        BoundDocument::new(
            self.catalog_rev,
            self.corr_rev,
            BoundProgram {
                statements: vec![BoundStatement::Pipeline(BoundPipeline {
                    head,
                    stages,
                    span,
                })],
            },
        )
    }

    /// The program of a control construct with the secret arguments of every
    /// stage inside masked, as the log records it.
    pub(crate) fn construct_document(&self, statement: &BoundStatement) -> BoundDocument {
        BoundDocument::new(
            self.catalog_rev,
            self.corr_rev,
            BoundProgram {
                statements: vec![self.masked_statement(statement)],
            },
        )
    }

    /// Returns a copy of the statement with the effects masked.
    fn masked_statement(&self, statement: &BoundStatement) -> BoundStatement {
        let mut statement = statement.clone();
        self.mask_statement(&mut statement);
        statement
    }

    /// Masks the effects of the statement in place.
    fn mask_statement(&self, statement: &mut BoundStatement) {
        match statement {
            BoundStatement::Let(binding) => self.mask_pipeline(&mut binding.value),
            BoundStatement::Pipeline(pipeline) => self.mask_pipeline(pipeline),
            BoundStatement::When(construct) => {
                for branch in &mut construct.branches {
                    self.mask_expr(&mut branch.cond);
                    self.mask_block(&mut branch.body);
                }
                if let Some(body) = &mut construct.otherwise {
                    self.mask_block(body);
                }
            }
            BoundStatement::Each(construct) => {
                self.mask_expr(&mut construct.source);
                self.mask_block(&mut construct.body);
            }
            BoundStatement::Repeat(construct) => {
                self.mask_expr(&mut construct.until);
                self.mask_block(&mut construct.body);
            }
            BoundStatement::While(construct) => {
                self.mask_expr(&mut construct.cond);
                self.mask_block(&mut construct.body);
            }
            BoundStatement::Steps(construct) => {
                self.mask_block(&mut construct.body);
                if let Some(verify) = &mut construct.verify {
                    *verify = self.masked(verify);
                }
            }
            BoundStatement::Return(construct) => {
                if let Some(value) = &mut construct.value {
                    self.mask_expr(value);
                }
            }
            BoundStatement::Define(construct) => self.mask_block(&mut construct.body),
            BoundStatement::Chain(construct) => self.mask_block(&mut construct.items),
            BoundStatement::With(construct) => {
                for expr in [&mut construct.cwd, &mut construct.env]
                    .into_iter()
                    .flatten()
                {
                    self.mask_expr(expr);
                }
                self.mask_block(&mut construct.body);
            }
            BoundStatement::OnExit(construct) => self.mask_block(&mut construct.body),
            BoundStatement::OnSignal(construct) => self.mask_block(&mut construct.body),
            BoundStatement::Try(construct) => {
                self.mask_block(&mut construct.body);
                if let Some(handler) = &mut construct.on_error {
                    self.mask_block(&mut handler.body);
                }
                if let Some(body) = &mut construct.finally {
                    self.mask_block(body);
                }
            }
            _ => {}
        }
    }

    /// Masks the effects of every statement of the block.
    fn mask_block(&self, body: &mut [BoundStatement]) {
        for statement in body {
            self.mask_statement(statement);
        }
    }

    /// Masks the secret arguments of the pipelines that stand inside an
    /// expression, such as the check pipeline of `verify`.
    fn mask_expr(&self, expr: &mut BoundExpr) {
        match expr {
            BoundExpr::Sub { p } => self.mask_pipeline(p),
            BoundExpr::List { items } => items.iter_mut().for_each(|item| self.mask_expr(item)),
            BoundExpr::Map { entries } => entries
                .iter_mut()
                .for_each(|entry| self.mask_expr(&mut entry.v)),
            BoundExpr::Call { args, .. } => args.iter_mut().for_each(|arg| self.mask_expr(arg)),
            BoundExpr::Un { x, .. } | BoundExpr::Spread { x } => self.mask_expr(x),
            BoundExpr::Bin { l, r, .. } => {
                self.mask_expr(l);
                self.mask_expr(r);
            }
            BoundExpr::Field { of: Some(base), .. } => self.mask_expr(base),
            _ => {}
        }
    }

    /// Masks the effects of the stages of the pipeline.
    fn mask_pipeline(&self, pipeline: &mut BoundPipeline) {
        if let BoundHead::Stage(stage) = &mut pipeline.head {
            *stage = self.masked(stage);
        }
        for stage in &mut pipeline.stages {
            *stage = self.masked(stage);
        }
    }

    /// Returns a copy of the stage with the effects masked.
    fn masked(&self, stage: &BoundStage) -> BoundStage {
        let mut stage = stage.clone();
        if let Some(spec) = self.registry.command(&stage.name) {
            for arg in &mut stage.args {
                if spec.param(&arg.name).is_some_and(|param| param.secret) {
                    arg.value = BoundExpr::Text {
                        v: MASKED.to_owned(),
                    };
                }
            }
        }
        for arg in &mut stage.args {
            self.mask_expr(&mut arg.value);
        }
        stage
    }

    /// Parameters of the transaction of an operation.
    pub(crate) fn begin_request(
        &self,
        command: &str,
        program: BoundDocument,
        ctx: &ExecCtx,
        bulk: bool,
        preserve_budget: Option<Duration>,
    ) -> BeginRequest {
        let mut kind = OpKind::command(command);
        if let Some(run) = ctx.extensions().get::<ElevatedRun>() {
            kind.action = Some(format!("elevated:{}", run.backend));
        }
        BeginRequest {
            kind,
            session: ctx.options().session.clone().map(SessionId),
            program,
            corrections: self.corrections.to_vec(),
            bulk,
            counts_as_step: true,
            preserve_budget,
        }
    }
}

/// Checks the free space, opens the transaction, applies the planned effect,
/// collects the records of the effect and commits.
///
/// # Errors
///
/// Fails with `E_NO_SPACE` before the first change when the planned changes
/// add more bytes to a volume than it has free (see [`crate::space`]), and
/// with the error of the effect or of the transaction after rolling the
/// transaction back; a rollback that leaves targets unrestored is
/// `E_ROLLBACK_FAILED` with the targets in the detail `failed`.
pub(crate) fn apply_effect(
    effect: &Effect,
    args: &BoundArgs,
    plan: EffectPlan,
    log: &dyn LogStore,
    request: BeginRequest,
    ctx: &ExecCtx,
) -> Result<AppliedEffect> {
    crate::space::check(ctx, &plan.changes).map_err(|error| at_step(error, ExecStep::Apply))?;
    let mut tx = log.begin(request);
    let planned_changes = plan.changes.clone();
    let applied = {
        let mut guard = GuardTx::new(tx.as_mut(), ctx, &plan.changes);
        effect.apply(args, plan, &mut guard, ctx)
    };
    let outcome = match applied {
        Ok(outcome) => outcome,
        Err(error) if error.data().effect_applied => {
            let changes = planned_changes;
            return keep_applied(tx, error, changes);
        }
        Err(error) => return Err(roll_back(tx, error, ctx)),
    };
    let EffectOutcome {
        output,
        changes,
        notable,
        irreversible,
        detached,
    } = outcome;
    let mut records = match ResultData::collect(output.into(), ctx.limits().max_records) {
        Ok(records) => records,
        Err(error) => return Err(roll_back(tx, error, ctx)),
    };
    add_target_path(&mut records);
    let handle = tx
        .commit()
        .map_err(|error| at_step(error, ExecStep::Apply))?;
    Ok(AppliedEffect {
        records,
        handle: Some(handle),
        changes,
        notable,
        irreversible,
        detached,
        stopped: None,
    })
}

/// Gives every `effect` record that holds exactly one change the field `path`
/// of that change, so that a later stage can select the target of the effect;
/// a record that already has a `path` and a record of several changes stay as
/// they are.
fn add_target_path(records: &mut ResultData) {
    for record in &mut records.records {
        if record.kind != RecordKind::Effect || record.get("path").is_some() {
            continue;
        }
        let path = match record.get("changes") {
            Some(Value::List(changes)) => match changes.as_slice() {
                [Value::Record(change)] => change.get("path").cloned(),
                _ => None,
            },
            _ => None,
        };
        if let Some(path) = path {
            record.set("path", path);
        }
    }
}

/// Applies an effect in the transaction of a control construct. The
/// transaction is neither committed nor rolled back here: the construct does
/// both once, for all its effects.
pub(crate) fn apply_effect_in(
    effect: &Effect,
    args: &BoundArgs,
    plan: EffectPlan,
    tx: &mut dyn MutationTx,
    ctx: &ExecCtx,
) -> Result<AppliedEffect> {
    crate::space::check(ctx, &plan.changes).map_err(|error| at_step(error, ExecStep::Apply))?;
    let mut guard = GuardTx::new(tx, ctx, &plan.changes);
    let EffectOutcome {
        output,
        changes,
        notable,
        irreversible,
        detached,
    } = effect
        .apply(args, plan, &mut guard, ctx)
        .map_err(|error| at_step(error, ExecStep::Apply))?;
    let mut records = ResultData::collect(output.into(), ctx.limits().max_records)
        .map_err(|error| at_step(error, ExecStep::Apply))?;
    add_target_path(&mut records);
    Ok(AppliedEffect {
        records,
        handle: None,
        changes,
        notable,
        irreversible,
        detached,
        stopped: None,
    })
}

/// Commits the transaction of an effect whose error says that the effect is
/// applied (`effect_applied`), such as a merge or a rebase that stopped on
/// conflicts: the stopped state is the result of the command, so the log
/// keeps it and `undo` can still revert the whole operation. The committed
/// effect is returned with the error in `stopped`; the changes are the ones
/// planned. When the commit fails, its error replaces the error of the
/// effect and keeps it as the cause.
fn keep_applied(
    tx: Box<dyn MutationTx + '_>,
    error: Error,
    changes: Vec<Change>,
) -> Result<AppliedEffect> {
    let error = at_step(error, ExecStep::Apply);
    match tx.commit() {
        Ok(handle) => Ok(AppliedEffect {
            records: ResultData::default(),
            handle: Some(handle),
            changes,
            notable: Vec::new(),
            irreversible: Vec::new(),
            detached: false,
            stopped: Some(error),
        }),
        Err(failure) => Err(at_step(failure, ExecStep::Apply)
            .with_effect_applied(true)
            .with_cause(error)),
    }
}

/// Rolls the transaction back and returns the error enriched with the rollback result.
fn roll_back(tx: Box<dyn MutationTx + '_>, error: Error, ctx: &ExecCtx) -> Error {
    let reason = if ctx.cancel().is_cancelled() {
        RollbackReason::Cancelled
    } else {
        RollbackReason::TargetFailed
    };
    let error = at_step(error, ExecStep::Apply);
    match tx.rollback(reason) {
        Ok(report) if report.failed.is_empty() => error,
        Ok(_) if error.code() == ErrorCode::RollbackFailed => error,
        Ok(report) => rollback_failed(&report.failed).with_cause(error),
        Err(failure) if failure.code() == ErrorCode::RolledBack => error,
        Err(failure) => at_step(failure, ExecStep::Apply).with_cause(error),
    }
}

/// `E_ROLLBACK_FAILED` listing the targets that were not restored.
pub(crate) fn rollback_failed(failed: &[TargetPath]) -> Error {
    let paths: Vec<String> = failed.iter().map(target_text).collect();
    Error::new(
        ErrorCode::RollbackFailed,
        format!(
            "{} target(s) could not be restored; inspect them before retrying",
            failed.len()
        ),
    )
    .with_detail("failed", json!(paths))
    .with_stage(ExecStep::Apply)
}

/// Text form of a target: the path of a file system entry in the language
/// form (the form of the paths of changes), the JSON form of a provider key.
pub(crate) fn target_text(path: &TargetPath) -> String {
    match path {
        TargetPath::Fs(path) => path.to_language_string(),
        TargetPath::Provider(key) => serde_json::to_string(key).unwrap_or_default(),
    }
}

/// Kind of the entry that the log reported for a target: its kind before the
/// change, or after the change when the target did not exist.
fn logged_kind(target: &TargetOutcome) -> Option<FileKind> {
    if target.before.exists {
        target.before.kind
    } else {
        target.after.as_ref().and_then(|after| after.kind)
    }
}

/// Gives the changes whose kind of entry is not known the kind that the log
/// reported for their targets. The parts of a control construct change the
/// world inside its transaction, so their changes get no kind until the
/// transaction is committed; without the kind a directory counts as a file.
pub(crate) fn fill_entry_kinds(changes: &mut [ChangeFacts], handle: &OpHandle) {
    let mut by_text: std::collections::HashMap<String, &TargetOutcome> =
        std::collections::HashMap::with_capacity(handle.targets.len());
    for target in &handle.targets {
        by_text.entry(target_text(&target.path)).or_insert(target);
    }
    for facts in changes.iter_mut().filter(|facts| facts.entry.is_none()) {
        facts.entry = by_text
            .get(facts.change.path.as_str())
            .copied()
            .and_then(logged_kind);
    }
}

/// Changes of an effect with the facts the log reported for their
/// targets.
///
/// The targets are indexed by their text once, so that the cost grows with the
/// number of changes and not with its square; of several targets with one text
/// the first is used.
pub(crate) fn change_facts(changes: Vec<Change>, handle: Option<&OpHandle>) -> Vec<ChangeFacts> {
    let mut by_text: std::collections::HashMap<String, &TargetOutcome> =
        std::collections::HashMap::new();
    if let Some(handle) = handle {
        by_text.reserve(handle.targets.len());
        for target in &handle.targets {
            by_text.entry(target_text(&target.path)).or_insert(target);
        }
    }
    changes
        .into_iter()
        .map(|change| {
            let flagged = change
                .flags
                .as_ref()
                .is_some_and(|flags| flags.iter().any(|flag| flag == OVERWROTE_EXISTING));
            let target = by_text.get(change.path.as_str()).copied();
            let logged = target.and_then(logged_kind);
            let noted_directory = change
                .flags
                .as_ref()
                .is_some_and(|flags| flags.iter().any(|flag| flag == FLAG_DIRECTORY));
            let entry = logged.or_else(|| noted_directory.then_some(FileKind::Directory));
            let inside = change.flags.as_deref().and_then(tree_counts);
            let replaced = target.is_some_and(|target| {
                target.before.exists && matches!(target.action, TargetAction::Replace)
            });
            ChangeFacts {
                change,
                entry,
                replaced_existing: flagged || replaced,
                inside,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use nurt_contracts::bound::{BoundArg, Phase};
    use nurt_contracts::fs::{AbsPath, FileKind};
    use nurt_contracts::kinds::EffectKind;
    use nurt_contracts::log::{BeforeState, PreserveMode, TargetIndex, TargetOutcome};
    use nurt_contracts::record::ChangeAction;

    use super::*;

    /// Creates the outcome of a target for the tests.
    fn outcome(path: &str, action: TargetAction, kind: FileKind) -> TargetOutcome {
        TargetOutcome {
            index: TargetIndex(0),
            path: TargetPath::Fs(AbsPath::for_test(path)),
            action,
            mode: PreserveMode::Copy,
            bytes_held: 0,
            before: BeforeState {
                exists: true,
                kind: Some(kind),
                ..BeforeState::default()
            },
            after: None,
            irreversible: None,
            notable: Vec::new(),
        }
    }

    /// Creates the handle of an operation from the targets for the tests.
    fn handle(targets: Vec<TargetOutcome>) -> OpHandle {
        OpHandle {
            op: None,
            kind: OpKind::command("write"),
            bulk: false,
            targets,
            irreversible: Vec::new(),
            notable: Vec::new(),
            exempt: Vec::new(),
        }
    }

    /// Checks that facts come from the log targets.
    #[test]
    fn facts_come_from_the_log_targets() {
        let handle = handle(vec![
            outcome("/a", TargetAction::Replace, FileKind::Directory),
            outcome("/b", TargetAction::Modify, FileKind::File),
        ]);
        let mut flagged = Change::new(nurt_testkit::paths::abs("/c"), ChangeAction::Modify);
        flagged.flags = Some(vec![OVERWROTE_EXISTING.to_owned()]);
        let facts = change_facts(
            vec![
                Change::new(nurt_testkit::paths::abs("/a"), ChangeAction::Modify),
                Change::new(nurt_testkit::paths::abs("/b"), ChangeAction::Modify),
                flagged,
            ],
            Some(&handle),
        );
        assert_eq!(facts[0].entry, Some(FileKind::Directory));
        assert!(facts[0].replaced_existing);
        assert_eq!(facts[1].entry, Some(FileKind::File));
        assert!(!facts[1].replaced_existing);
        assert_eq!(facts[2].entry, None);
        assert!(facts[2].replaced_existing);
    }

    /// Checks that a change without a kind of entry takes it from the committed log entry.
    #[test]
    fn changes_without_a_kind_take_it_from_the_log_entry() {
        let handle = handle(vec![
            outcome("/d", TargetAction::Replace, FileKind::Directory),
            outcome("/d/f", TargetAction::Modify, FileKind::File),
        ]);
        let mut facts = change_facts(
            vec![
                Change::new(nurt_testkit::paths::abs("/d"), ChangeAction::Create),
                Change::new(nurt_testkit::paths::abs("/d/f"), ChangeAction::Create),
                Change::new(nurt_testkit::paths::abs("/other"), ChangeAction::Create),
            ],
            None,
        );
        assert!(facts.iter().all(|fact| fact.entry.is_none()));
        fill_entry_kinds(&mut facts, &handle);
        assert_eq!(facts[0].entry, Some(FileKind::Directory));
        assert_eq!(facts[1].entry, Some(FileKind::File));
        assert_eq!(facts[2].entry, None);
    }

    /// Checks that an effect of one change gets the path of that change and an effect of two changes gets none.
    #[test]
    fn an_effect_of_one_change_carries_the_path_of_its_target() {
        let effect = |paths: &[&str]| {
            let changes = paths
                .iter()
                .map(|path| {
                    let change = Change::new(nurt_testkit::paths::abs(path), ChangeAction::Modify);
                    Value::Record(nurt_contracts::value::Record::from(change))
                })
                .collect();
            nurt_contracts::value::Record::new(RecordKind::Effect)
                .with("changes", Value::List(changes))
        };
        let mut data = ResultData::from_records(vec![effect(&["/a"]), effect(&["/a", "/b"])]);
        add_target_path(&mut data);
        assert_eq!(
            data.records[0].get("path").and_then(Value::as_str),
            Some(nurt_testkit::paths::abs("/a").as_str())
        );
        assert!(data.records[1].get("path").is_none());
    }

    /// Checks that notes give the kind and the content of a directory without a trash target.
    #[test]
    fn notes_give_the_kind_and_the_content_of_a_directory_without_a_trash_target() {
        let mut tree = Change::new(nurt_testkit::paths::abs("/tree"), ChangeAction::Delete);
        tree.flags = Some(
            ["recursive".to_owned()]
                .into_iter()
                .chain(nurt_contracts::report::tree_flags(4, 2))
                .collect(),
        );
        let plain = Change::new(nurt_testkit::paths::abs("/plain"), ChangeAction::Delete);
        let facts = change_facts(vec![tree.clone(), plain], None);
        assert_eq!(facts[0].entry, Some(FileKind::Directory));
        assert_eq!(facts[0].inside, Some((4, 2)));
        assert_eq!(facts[1].entry, None);
        assert_eq!(facts[1].inside, None);
        let handle = handle(vec![outcome("/tree", TargetAction::Delete, FileKind::File)]);
        let facts = change_facts(vec![tree], Some(&handle));
        assert_eq!(facts[0].entry, Some(FileKind::File));
    }

    /// Covers the case: masks secret parameters in the stored program.
    #[test]
    fn masks_secret_parameters_in_the_stored_program() {
        let mut registry = Registry::load_embedded().unwrap();
        let mut spec = registry.command("list").cloned().unwrap();
        spec.name = "masked.list".to_owned();
        spec.group.clear();
        spec.params[0].secret = true;
        let secret = (spec.name.clone(), spec.params[0].name.clone());
        registry
            .register_extension("masked", "Commands with a secret parameter.", vec![spec])
            .unwrap();
        let stage = BoundStage {
            name: secret.0,
            effect: EffectKind::External,
            phase: Phase::Run,
            waits: false,
            args: vec![BoundArg::given(
                secret.1,
                BoundExpr::Text {
                    v: "token".to_owned(),
                },
            )],
            span: None,
        };
        let source = ProgramSource {
            registry: &registry,
            catalog_rev: "cat",
            corr_rev: "corr",
            corrections: &[],
        };
        let document = source.document(None, std::iter::once(&stage), None);
        let BoundStatement::Pipeline(pipeline) = &document.program.statements[0] else {
            panic!("pipeline expected");
        };
        let BoundHead::Stage(head) = &pipeline.head else {
            panic!("stage expected");
        };
        assert_eq!(
            head.args[0].value,
            BoundExpr::Text {
                v: MASKED.to_owned()
            }
        );
        assert_eq!(document.catalog_rev, "cat");
    }

    /// Covers the case: masks secret parameters of a pipeline inside an argument.
    #[test]
    fn masks_secret_parameters_of_a_pipeline_inside_an_argument() {
        let mut registry = Registry::load_embedded().unwrap();
        let mut spec = registry.command("list").cloned().unwrap();
        spec.name = "masked.list".to_owned();
        spec.group.clear();
        spec.params[0].secret = true;
        let secret = (spec.name.clone(), spec.params[0].name.clone());
        registry
            .register_extension("masked", "Commands with a secret parameter.", vec![spec])
            .unwrap();
        let inner = BoundStage {
            name: secret.0,
            effect: EffectKind::External,
            phase: Phase::Run,
            waits: false,
            args: vec![BoundArg::given(
                secret.1,
                BoundExpr::Text {
                    v: "token".to_owned(),
                },
            )],
            span: None,
        };
        let check = BoundExpr::Sub {
            p: BoundPipeline {
                head: BoundHead::Stage(inner),
                stages: Vec::new(),
                span: None,
            },
        };
        let outer = BoundStage {
            name: "verify".to_owned(),
            effect: EffectKind::Read,
            phase: Phase::Verify,
            waits: false,
            args: vec![BoundArg::given("check", check)],
            span: None,
        };
        let source = ProgramSource {
            registry: &registry,
            catalog_rev: "cat",
            corr_rev: "corr",
            corrections: &[],
        };
        let masked = source.masked(&outer);
        let BoundExpr::Sub { p } = &masked.args[0].value else {
            panic!("pipeline argument expected");
        };
        let BoundHead::Stage(head) = &p.head else {
            panic!("stage expected");
        };
        assert_eq!(
            head.args[0].value,
            BoundExpr::Text {
                v: MASKED.to_owned()
            }
        );
    }

    /// Covers the case: rollback error lists targets.
    #[test]
    fn rollback_error_lists_targets() {
        let error = rollback_failed(&[TargetPath::Fs(AbsPath::for_test("/x"))]);
        assert_eq!(error.code(), ErrorCode::RollbackFailed);
        assert_eq!(
            error.details["failed"],
            json!([nurt_testkit::paths::abs("/x")])
        );
        assert_eq!(error.stage(), Some(ExecStep::Apply));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
