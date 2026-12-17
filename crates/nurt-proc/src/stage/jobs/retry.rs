// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::retry
// Responsibility:   The `retry` command: runs the command of a finished job again.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `retry` command: runs the command of a finished job again.

use nurt_contracts::error::Result;
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::Change;
use nurt_contracts::report::{IrreversibleEntry, Notable, NotableEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind};

use super::args::{Wait, duration, input_jobs, wait};
use crate::iface::{Components, RunWait};
use crate::jobs::{
    Action, JobStore, START_CONFIRMATION, check_action, end_notes, exec_record, external_effect,
    run_host,
};
use crate::spawn::Platform;
use crate::stage::run::limit_error;

/// The `retry` command on job records.
pub(crate) struct Retry {
    components: Components,
}

impl Retry {
    /// Creates the retry stage.
    pub(crate) fn new(components: Components) -> Self {
        Self { components }
    }
}

impl StageImpl for Retry {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "retry".to_owned(),
            source: false,
            input: InputKinds::Only(vec![RecordKind::Job]),
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        duration(args, "timeout")?;
        let waits = match wait(args)? {
            Wait::Default => false,
            Wait::For(limit) => !limit.is_zero(),
            Wait::Forever => true,
        };
        Ok(StaticInfo {
            waits,
            ..StaticInfo::default()
        })
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Retry {
    /// Plans the retry of the job for the input.
    fn plan<'a>(
        &'a self,
        _args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let store = JobStore::open(ctx, &self.components)?;
        let mut plan = EffectPlan::new();
        let mut ids = Vec::new();
        for job in input_jobs(input)? {
            let file = store.get(&job.id)?;
            check_action(file.id(), file.record.state, Action::Retry)?;
            plan.preview.push(Record::from(store.record(&file)));
            ids.push(job.id);
        }
        plan.bulk = ids.len() > 1;
        Ok(plan.with_state(ids))
    }

    /// Applies the planned retry of the job.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let ids: Vec<String> = plan.take_state().unwrap_or_default();
        let store = JobStore::open(ctx, &self.components)?;
        let timeout = duration(args, "timeout")?;
        // A job is started again as a job: without `wait` the call returns
        // once the start is confirmed, as `run background: true` does, so a
        // long program does not hold the call.
        let wait = match wait(args)? {
            Wait::Default => Some(START_CONFIRMATION),
            Wait::For(limit) => Some(limit),
            Wait::Forever => None,
        };
        let host = run_host(ctx, self.components.clone());
        let mut records = Vec::with_capacity(ids.len());
        let mut notable = Vec::new();
        let mut detached = false;
        let mut irreversible = Vec::new();
        let platform = Platform::of(ctx.host().info().os);
        for id in &ids {
            let request = store.retry_request(id, timeout).map_err(|error| {
                let applied = error.data().effect_applied || !records.is_empty();
                error.with_effect_applied(applied)
            })?;
            irreversible.extend(external_effect(&request));
            let waited = host.run(ctx, request.clone(), wait).map_err(|error| {
                let applied = error.data().effect_applied || !records.is_empty();
                error.with_effect_applied(applied)
            })?;
            match waited {
                RunWait::Finished(result) => {
                    let exec = exec_record(&request, &result, platform);
                    if let Some(error) = limit_error(
                        request.spawn.limits.timeout,
                        request.spawn.limits.idle_timeout,
                        &result.end,
                        &exec,
                    ) {
                        return Err(error);
                    }
                    if let Some(code) = result.end.exit_code.filter(|code| *code != 0) {
                        notable.push(NotableEntry {
                            count: u64::try_from(code).ok(),
                            detail: Some(format!("retry of job {id}")),
                            ..NotableEntry::new(Notable::ExitNonzero)
                        });
                    }
                    notable.extend(end_notes(&result));
                    notable.extend(result.track.notes.iter().cloned());
                    irreversible.extend(lost_content(&result.track.changes));
                    records.push(Record::from(exec));
                }
                RunWait::Background(job) => {
                    detached = true;
                    records.push(Record::from(*job));
                }
            }
        }
        if detached {
            notable.push(NotableEntry::new(Notable::PostStagesDeferred));
        }
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.notable = notable;
        outcome.detached = detached;
        outcome.irreversible = irreversible;
        Ok(outcome)
    }
}

/// Markers of the changes of the retried program whose previous state was
/// not kept, as the entry of the job records them: the report of `retry`
/// states them like the report of `run`.
fn lost_content(changes: &[Change]) -> Vec<IrreversibleEntry> {
    changes
        .iter()
        .filter_map(|change| {
            change.irreversible.map(|reason| IrreversibleEntry {
                path: Some(change.path.as_str().to_owned()),
                ..IrreversibleEntry::new(reason)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a change without a kept previous state gives a marker
    /// with its path, a kept one none.
    #[test]
    fn lost_content_marks_the_changes_without_a_kept_state() {
        use nurt_contracts::record::ChangeAction;
        use nurt_contracts::report::Irreversible;
        let mut lost = Change::new("/w/log.txt", ChangeAction::Modify);
        lost.irreversible = Some(Irreversible::PreviousContentNotKept);
        let kept = Change::new("/w/kept.txt", ChangeAction::Modify);
        let markers = lost_content(&[lost, kept]);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].reason, Irreversible::PreviousContentNotKept);
        assert_eq!(markers[0].path.as_deref(), Some("/w/log.txt"));
    }

    /// Covers the case: the descriptor accepts only job records and the stage changes state.
    #[test]
    fn the_descriptor_accepts_only_job_records_and_the_stage_changes_state() {
        let stage = Retry::new(crate::api::components());
        let descriptor = stage.descriptor();
        assert_eq!(descriptor.command, "retry");
        assert!(!descriptor.source);
        assert_eq!(descriptor.input, InputKinds::Only(vec![RecordKind::Job]));
        assert!(stage.as_effect().is_some());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
