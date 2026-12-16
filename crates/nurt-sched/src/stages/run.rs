// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sched::stages::run
// Responsibility:   The stage schedule.run: runs the action of a schedule at once, outside its run times and its run limit.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `schedule.run`.

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::log::MutationTx;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageData, StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Instant, Record};

use super::{now, run_record, running_link, schedule_record, store, text_arg};
use crate::action::{PIPELINE_KIND, definition_hash};
use crate::errors::{busy_elsewhere, conflict, failed, not_found};
use crate::module::ModuleRequest;
use crate::settings::ScheduleSettings;
use crate::store::{Definition, RunRecord, RunState, RunTrigger, Store, check_id};
use crate::trigger::time::value_duration;

/// `schedule.run`: runs the action of a schedule now, outside its run times
/// and its run limit. The schedule is named by its identifier or by its label,
/// when exactly one schedule has that label.
///
/// With a running service the service executes the run, records it in the
/// history with `trigger: manual` and returns the output of the action.
/// Without the service the calling process runs a pipeline action itself and
/// records the run in the history with `trigger: manual` as well.
#[derive(Debug, Clone, Copy, Default)]
pub struct Run;

impl StageImpl for Run {
    /// Describes the stage `schedule.run`.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "schedule.run".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Run {
    /// Plans the run of the schedule.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan, Error> {
        let definition = definition(args, ctx)?;
        let store = store(ctx)?;
        let state = store.read_state()?;
        let mut plan = EffectPlan::new();
        plan.preview.push(schedule_record(
            &definition,
            state.schedules.get(&definition.id),
            running_link(ctx).is_some(),
            now(ctx),
        ));
        Ok(plan.with_state(definition))
    }

    /// Applies the planned run.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>, Error> {
        let definition: Definition = plan
            .take_state()
            .ok_or_else(|| failed("the plan of `schedule.run` has no schedule"))?;
        let records = match running_link(ctx) {
            Some(link) => {
                let reply = link.request(ModuleRequest::new(
                    "schedule.run",
                    serde_json::json!({ "id": definition.id }),
                ))?;
                let output = output_records(&reply);
                let run = reply
                    .get("run")
                    .and_then(|run| serde_json::from_value::<RunRecord>(run.clone()).ok());
                or_the_run(output, run.as_ref())
            }
            None => run_here(&definition, ctx)?,
        };
        Ok(EffectOutcome::new(StageOutput::records(
            RecordStream::from_records(records),
        )))
    }
}

/// Builds the definition to run from the arguments.
fn definition(args: &BoundArgs, ctx: &ExecCtx) -> Result<Definition, Error> {
    let id = text_arg(args, "id")?.ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            "`schedule.run` needs a value for `id`",
        )
    })?;
    named(&store(ctx)?, &id)
}

/// The definition of the schedule that `id` names: by its identifier, or by
/// the label of exactly one schedule.
pub(super) fn named(store: &Store, id: &str) -> Result<Definition, Error> {
    let id = id.to_owned();
    let named_by_id = check_id(&id);
    if named_by_id.is_ok()
        && let Some(definition) = store.load_definition(&id)?
    {
        return Ok(definition);
    }
    let mut labelled: Vec<Definition> = store
        .load_definitions()?
        .items
        .into_iter()
        .filter(|definition| definition.label == id)
        .collect();
    match labelled.len() {
        0 => {
            named_by_id?;
            Err(not_found(std::slice::from_ref(&id)))
        }
        1 => Ok(labelled.remove(0)),
        _ => {
            let ids: Vec<&str> = labelled
                .iter()
                .map(|definition| definition.id.as_str())
                .collect();
            Err(conflict(format!(
                "the label `{id}` names {} schedules ({}); give the identifier",
                labelled.len(),
                ids.join(", ")
            )))
        }
    }
}

/// The records of the output of the run, or the record of the run itself when
/// the pipeline gave none, as a `write` does: the run happened, and the result
/// says so instead of `nothing matched`.
fn or_the_run(output: Vec<Record>, run: Option<&RunRecord>) -> Vec<Record> {
    match run {
        Some(run) if output.is_empty() => vec![run_record(run)],
        _ => output,
    }
}

/// Reads the output records from the reply.
fn output_records(reply: &serde_json::Value) -> Vec<Record> {
    reply
        .get("output")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value::<Record>(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Runs the pipeline of the definition in this process.
fn run_here(definition: &Definition, ctx: &ExecCtx) -> Result<Vec<Record>, Error> {
    let pipeline = match (&definition.pipeline, definition.action_kind.as_str()) {
        (Some(pipeline), PIPELINE_KIND) => pipeline,
        _ => {
            return Err(failed(format!(
                "the action kind `{}` of schedule `{}` runs only in the service; start it with \
                 `nurt service run`",
                definition.action_kind, definition.id
            )));
        }
    };
    if definition_hash(definition)? != definition.ast_hash {
        return Err(failed(format!(
            "the definition of schedule `{}` was changed outside the schedule commands; remove \
             it and create it again",
            definition.id
        )));
    }
    let store = store(ctx)?;
    let Some(_lock) = store.try_run_lock(&definition.id)? else {
        return Err(busy_elsewhere(&definition.id));
    };
    let started = now(ctx);
    let timer = std::time::Instant::now();
    let result = ctx
        .pipelines()
        .and_then(|runner| runner.run(pipeline, StageInput::none(), ctx))
        .and_then(|output| match output.data {
            StageData::Records(stream) => stream.collect_bounded(ctx.limits().max_records),
            _ => Ok(Vec::new()),
        });
    let (state, message) = match &result {
        Ok(_) => (
            RunState::Ok,
            "run by the console, without the service".to_owned(),
        ),
        Err(error) => (
            RunState::Failed,
            format!("run by the console, without the service: {}", error.message),
        ),
    };
    // The run happened; a history that cannot be written does not hide its
    // result.
    let keep = ScheduleSettings::from_extensions(ctx.extensions()).history_keep;
    let recorded = record_run(
        &store,
        definition,
        (started, timer.elapsed()),
        (state, message),
        keep,
    )
    .ok();
    result.map(|output| or_the_run(output, recorded.as_ref()))
}

/// Appends a manual run of `definition` to the history of the schedule.
fn record_run(
    store: &Store,
    definition: &Definition,
    (started, elapsed): (Instant, std::time::Duration),
    (state, message): (RunState, String),
    keep: u32,
) -> Result<RunRecord, Error> {
    let mut file = store.read_state()?;
    let last = file
        .history
        .get(&definition.id)
        .and_then(|runs| runs.last())
        .map_or(0, |run| run.run);
    let known = file
        .schedules
        .get(&definition.id)
        .map_or(0, |entry| entry.runs);
    let number = last.max(known).saturating_add(1);
    if let Some(entry) = file.schedules.get_mut(&definition.id) {
        entry.runs = number;
        entry.last_run = Some(started);
        entry.last_state = Some(state);
        entry.last_exit_code = None;
    }
    let keep = usize::try_from(keep).unwrap_or(usize::MAX);
    let history = file.history.entry(definition.id.clone()).or_default();
    let run = RunRecord {
        schedule: definition.id.clone(),
        run: number,
        trigger: RunTrigger::Manual,
        scheduled_for: None,
        started,
        elapsed: value_duration(elapsed),
        state,
        exit_code: None,
        reason: None,
        operation: None,
        job: None,
        output_file: None,
        output_sha256: None,
        changed: None,
        message: Some(message),
    };
    history.push(run.clone());
    if history.len() > keep {
        let excess = history.len() - keep;
        history.drain(..excess);
    }
    store.write_state(&file)?;
    Ok(run)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
