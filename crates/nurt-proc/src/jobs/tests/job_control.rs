// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::jobs::tests::mod::job_control
// Responsibility:   Tests of stopping, retrying, signalling, detaching and removing jobs, of job events and of the supervisor.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

pub(super) fn stop_all(ctx: &ExecCtx, components: &Components) {
    let (running, _) = read_jobs(
        components,
        ctx,
        &BoundArgs::new("jobs").with("state", word("running"), false),
    )
    .unwrap();
    if running.is_empty() {
        return;
    }
    let args = BoundArgs::new("stop").with("grace", millis(0), false);
    effect_on(components, ctx, "stop", &args, running).unwrap();
}

mod jobs_stop_job {
    use super::super::*;

    #[test]
    fn stops_a_running_job_irreversibly() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 10_000, 0, 1));
        let args = BoundArgs::new("stop").with("signal", word("interrupt"), false);
        let (records, outcome, marked) =
            effect_on(&components, &ctx, "stop", &args, vec![job.clone()]).unwrap();
        let effect = Effect::try_from(records[0].clone()).unwrap();
        let stopped = effect.job.unwrap();
        assert_eq!(stopped.state, JobState::Stopped);
        assert_eq!(stopped.killed_by, Some(KilledBy::Stop));
        assert_eq!(stopped.signal, Some(Signal::Interrupt));
        assert_eq!(
            effect.target.as_deref(),
            Some(format!("job:{}", job.id).as_str())
        );
        assert_eq!(outcome.irreversible[0].reason, Irreversible::ProcessStopped);
        assert_eq!(marked, [Irreversible::ProcessStopped]);
    }

    #[test]
    fn refuses_to_stop_a_finished_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 0, 0, 0));
        wait_finished(dir.path(), &job.id);
        let error = effect_on(
            &components,
            &ctx,
            "stop",
            &BoundArgs::new("stop"),
            vec![job],
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::JobState);
    }

    #[test]
    fn answers_a_stop_whose_job_ended_before_the_reply() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let table = JobTable::at(dir.path().join("jobs")).unwrap();
        let _lock = table.lock_job("j1").unwrap();
        let mut file = sample_file(dir.path(), "j1", JobState::Running);
        table.write(&file).unwrap();
        let requester = {
            let (ctx, table) = (ctx.clone(), table.clone());
            std::thread::spawn(move || {
                let stop = ControlAction::Stop {
                    signal: Signal::Terminate,
                    grace: Duration::ZERO,
                };
                control::send(&ctx, &table, "j1", stop)
            })
        };
        let mut taken = Vec::new();
        wait_until(|| {
            taken.extend(control::pending(&table, "j1"));
            !taken.is_empty()
        });
        file.record.state = JobState::Stopped;
        table.write(&file).unwrap();
        // The requester polls the job file several times while the final
        // state is written and the reply is not.
        std::thread::sleep(control::CONTROL_POLL * 10);
        control::reply(&table, "j1", &taken[0].0, Ok(file.record.clone()));
        let stopped = requester.join().unwrap().unwrap();
        assert_eq!(stopped.state, JobState::Stopped);
    }

    #[test]
    fn rejects_an_unknown_signal() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 10_000, 0, 0));
        let args = BoundArgs::new("stop").with("signal", word("bogus"), false);
        let error = effect_on(&components, &ctx, "stop", &args, vec![job]).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
        stop_all(&ctx, &components);
    }
}

mod jobs_stop_dispatch {
    use super::super::*;

    fn select<'a>(
        stages: &'a [Arc<dyn StageImpl>],
        command: &str,
        kind: RecordKind,
    ) -> Option<&'a Arc<dyn StageImpl>> {
        stages.iter().find(|stage| {
            let descriptor = stage.descriptor();
            descriptor.command == command && descriptor.input.accepts(kind)
        })
    }

    #[test]
    fn job_commands_accept_job_records_only() {
        let stages = crate::stage::jobs::with_components(&components());
        for command in ["stop", "suspend", "resume", "retry", "remove"] {
            let selected = select(&stages, command, RecordKind::Job).unwrap();
            assert!(selected.as_effect().is_some(), "{command}");
        }
        for command in ["stop", "suspend", "resume"] {
            let selected = select(&stages, command, RecordKind::Process).unwrap();
            assert!(selected.as_effect().is_some(), "{command}");
        }
        assert!(select(&stages, "retry", RecordKind::Process).is_none());
        assert!(select(&stages, "remove", RecordKind::Process).is_none());
        assert!(select(&stages, "remove", RecordKind::Entry).is_none());
        let jobs = select(&stages, "jobs", RecordKind::Job);
        assert!(jobs.is_none());
        assert!(
            stages
                .iter()
                .any(|stage| stage.descriptor().command == "jobs" && stage.descriptor().source)
        );
    }
}

mod jobs_retry {
    use super::super::*;

    #[test]
    fn repeats_the_command_with_the_same_directory_and_environment() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let control = Arc::new(FakeControl::default());
        let components = components_with(control.clone());
        let job = background(&ctx, &components, request(dir.path(), 0, 4, 1));
        wait_finished(dir.path(), &job.id);
        let args = BoundArgs::new("retry")
            .with("wait", word("forever"), false)
            .with("timeout", millis(30_000), false);
        let (records, outcome, _) =
            effect_on(&components, &ctx, "retry", &args, vec![job.clone()]).unwrap();
        let exec = Exec::try_from(records[0].clone()).unwrap();
        assert_eq!(exec.exit_code, 4);
        assert_eq!(exec.cwd.as_str(), dir.path().to_string_lossy());
        assert!(
            outcome
                .notable
                .iter()
                .any(|entry| entry.code == Notable::ExitNonzero)
        );
        assert!(!outcome.detached);
        let spawned = control.spawned.lock().unwrap();
        let repeated = spawned.last().unwrap();
        assert_eq!(
            repeated.env.to_vec(),
            vec![(SECRET_NAME.into(), SECRET_VALUE.into())]
        );
        assert_eq!(repeated.stdin, StdinSource::Bytes(b"input".to_vec()));
        let timeout = repeated.limits.timeout.unwrap();
        assert!(
            timeout <= Duration::from_secs(30) && timeout > Duration::ZERO,
            "{timeout:?}"
        );
        assert_eq!(repeated.cwd, dir.path());
        let table = JobTable::at(dir.path().join("jobs")).unwrap();
        let newest = table.ids().unwrap().last().cloned().unwrap();
        let file = job_file(dir.path(), &newest);
        assert_eq!(file.record.retry_of.as_deref(), Some(job.id.as_str()));
        assert_eq!(file.request.0.kind, RunKind::Retry);
    }

    #[test]
    fn continues_a_long_retry_in_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let mut slow = request(dir.path(), 10_000, 0, 0);
        slow.spawn.limits.timeout = Some(Duration::from_millis(20));
        let job = background(&ctx, &components, slow);
        wait_finished(dir.path(), &job.id);
        let args = BoundArgs::new("retry").with("wait", millis(0), false).with(
            "timeout",
            millis(60_000),
            false,
        );
        let (records, outcome, _) =
            effect_on(&components, &ctx, "retry", &args, vec![job]).unwrap();
        assert_eq!(records[0].kind, RecordKind::Job);
        assert!(outcome.detached);
        assert!(
            outcome
                .notable
                .iter()
                .any(|entry| entry.code == Notable::PostStagesDeferred)
        );
        stop_all(&ctx, &components);
    }

    #[test]
    fn a_retry_ended_by_its_time_limit_fails_like_a_run() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let mut slow = request(dir.path(), 10_000, 0, 0);
        slow.spawn.limits.timeout = Some(Duration::from_millis(20));
        let job = background(&ctx, &components, slow);
        wait_finished(dir.path(), &job.id);
        let args = BoundArgs::new("retry").with("wait", word("forever"), false);
        let error = effect_on(&components, &ctx, "retry", &args, vec![job]).unwrap_err();
        assert_eq!(error.code, ErrorCode::Timeout);
        assert!(error.effect_applied);
    }

    #[test]
    fn refuses_to_repeat_a_running_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 10_000, 0, 0));
        let error = effect_on(
            &components,
            &ctx,
            "retry",
            &BoundArgs::new("retry"),
            vec![job.clone()],
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::JobState);
        assert_eq!(error.fix, [format!("jobs \"{}\" |> stop", job.id)]);
        stop_all(&ctx, &components);
    }
}

mod jobs_suspend_resume {
    use super::super::*;

    #[test]
    fn suspends_and_resumes_a_running_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, gated(dir.path(), 0));
        let (records, _, marked) = effect_on(
            &components,
            &ctx,
            "suspend",
            &BoundArgs::new("suspend"),
            vec![job.clone()],
        )
        .unwrap();
        let suspended = Effect::try_from(records[0].clone()).unwrap().job.unwrap();
        assert_eq!(suspended.state, JobState::Suspended);
        assert_eq!(marked, [Irreversible::ProcessStateChanged]);
        let again = effect_on(
            &components,
            &ctx,
            "suspend",
            &BoundArgs::new("suspend"),
            vec![job.clone()],
        )
        .unwrap_err();
        assert_eq!(again.code, ErrorCode::JobState);
        assert_eq!(again.fix, [format!("jobs \"{}\" |> resume", job.id)]);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            job_file(dir.path(), &job.id).record.state,
            JobState::Suspended
        );
        let (records, _, _) = effect_on(
            &components,
            &ctx,
            "resume",
            &BoundArgs::new("resume"),
            vec![job.clone()],
        )
        .unwrap();
        assert_eq!(
            Effect::try_from(records[0].clone())
                .unwrap()
                .job
                .unwrap()
                .state,
            JobState::Running
        );
        release(dir.path());
        let file = wait_finished(dir.path(), &job.id);
        assert_eq!(file.record.state, JobState::Exited);
        let suspended_total = file.record.suspended_total.unwrap().as_millis();
        assert!(suspended_total >= 400, "{suspended_total}");
    }

    #[test]
    fn refuses_to_resume_a_running_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 10_000, 0, 0));
        let error = effect_on(
            &components,
            &ctx,
            "resume",
            &BoundArgs::new("resume"),
            vec![job.clone()],
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::JobState);
        assert_eq!(error.fix, [format!("jobs \"{}\" |> suspend", job.id)]);
        stop_all(&ctx, &components);
    }
}

mod jobs_signal_and_disown {
    use super::super::*;

    fn signal_args(name: &str) -> BoundArgs {
        BoundArgs::new("signal").with("signal", word(name), false)
    }

    #[test]
    fn the_signals_stop_and_cont_suspend_and_resume_a_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, gated(dir.path(), 0));
        let (records, _, marked) = effect_on(
            &components,
            &ctx,
            "signal",
            &signal_args("stop"),
            vec![job.clone()],
        )
        .unwrap();
        let suspended = Effect::try_from(records[0].clone()).unwrap().job.unwrap();
        assert_eq!(suspended.state, JobState::Suspended);
        assert_eq!(marked, [Irreversible::ProcessStateChanged]);
        let (records, _, _) = effect_on(
            &components,
            &ctx,
            "signal",
            &signal_args("cont"),
            vec![job.clone()],
        )
        .unwrap();
        let resumed = Effect::try_from(records[0].clone()).unwrap().job.unwrap();
        assert_eq!(resumed.state, JobState::Running);
        release(dir.path());
        let file = wait_finished(dir.path(), &job.id);
        assert_eq!(file.record.state, JobState::Exited);
    }

    #[test]
    fn a_signal_the_process_does_not_take_fails_with_its_error() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, gated(dir.path(), 0));
        let error = effect_on(
            &components,
            &ctx,
            "signal",
            &signal_args("usr1"),
            vec![job.clone()],
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::Unsupported);
        assert_eq!(
            job_file(dir.path(), &job.id).record.state,
            JobState::Running
        );
        release(dir.path());
        wait_finished(dir.path(), &job.id);
    }

    #[test]
    fn a_signal_of_a_finished_job_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, gated(dir.path(), 0));
        release(dir.path());
        wait_finished(dir.path(), &job.id);
        let error =
            effect_on(&components, &ctx, "signal", &signal_args("usr1"), vec![job]).unwrap_err();
        assert_eq!(error.code, ErrorCode::JobState);
    }

    #[test]
    fn disown_detaches_a_running_job_and_a_finished_one_from_their_session() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, gated(dir.path(), 0));
        let (records, _, marked) = effect_on(
            &components,
            &ctx,
            "disown",
            &BoundArgs::new("disown"),
            vec![job.clone()],
        )
        .unwrap();
        let detached = Effect::try_from(records[0].clone()).unwrap().job.unwrap();
        assert_eq!(detached.session.as_deref(), Some("*"));
        assert_eq!(marked, [Irreversible::ProcessStateChanged]);
        assert_eq!(
            job_file(dir.path(), &job.id).record.session.as_deref(),
            Some("*")
        );
        release(dir.path());
        wait_finished(dir.path(), &job.id);
        effect_on(
            &components,
            &ctx,
            "disown",
            &BoundArgs::new("disown"),
            vec![job.clone()],
        )
        .unwrap();
        assert_eq!(
            job_file(dir.path(), &job.id).record.session.as_deref(),
            Some("*")
        );
    }
}

mod jobs_remove {
    use nurt_contracts::fs::WriteHandle;
    use nurt_contracts::log::{
        Applied, ExemptWrite, ExternalChange, Mutation, OpHandle, OpId, Preserved, RollbackReason,
        RollbackReport, TargetIndex, TargetSpec,
    };
    use nurt_contracts::report::IrreversibleEntry;

    use super::super::*;

    /// Transaction that records the name of every call a stage makes on it.
    #[derive(Default)]
    struct WatchedTx {
        calls: Vec<&'static str>,
    }

    fn log_refused() -> Error {
        Error::new(ErrorCode::Unsupported, "the log is not available")
    }

    impl MutationTx for WatchedTx {
        fn op(&self) -> Option<OpId> {
            None
        }

        fn preserve(&mut self, _targets: &[TargetSpec]) -> Result<Vec<Preserved>> {
            self.calls.push("preserve");
            Err(log_refused())
        }

        fn stage(&mut self, _target: TargetIndex) -> Result<Box<dyn WriteHandle>> {
            self.calls.push("stage");
            Err(log_refused())
        }

        fn apply(&mut self, _target: TargetIndex, _mutation: Mutation) -> Result<Applied> {
            self.calls.push("apply");
            Err(log_refused())
        }

        fn observe_external(&mut self, _changes: &[ExternalChange]) -> Result<Vec<Applied>> {
            self.calls.push("observe_external");
            Err(log_refused())
        }

        fn mark_irreversible(&mut self, _marker: IrreversibleEntry) {
            self.calls.push("mark_irreversible");
        }

        fn record_exempt(&mut self, _write: ExemptWrite) {
            self.calls.push("record_exempt");
        }

        fn commit(self: Box<Self>) -> Result<OpHandle> {
            Err(log_refused())
        }

        fn rollback(self: Box<Self>, _reason: RollbackReason) -> Result<RollbackReport> {
            Err(log_refused())
        }
    }

    /// What one `remove` call planned, produced and asked of the log.
    struct Removal {
        records: Vec<Effect>,
        bulk: bool,
        planned_irreversible: usize,
        planned_changes: usize,
        irreversible: usize,
        changes: usize,
        log_calls: Vec<&'static str>,
    }

    fn remove(components: &Components, ctx: &ExecCtx, jobs: Vec<Job>) -> Result<Removal> {
        let stage = stage(components, "remove");
        let effect = stage.as_effect().unwrap();
        let args = BoundArgs::new("remove");
        let input = StageInput::records(RecordStream::from_records(
            jobs.into_iter().map(Record::from).collect(),
        ));
        let plan = effect.plan(&args, input, ctx)?;
        let bulk = plan.bulk;
        let planned_irreversible = plan.irreversible.len();
        let planned_changes = plan.changes.len();
        let mut tx = WatchedTx::default();
        let outcome = effect.apply(&args, plan, &mut tx, ctx)?;
        let irreversible = outcome.irreversible.len();
        let changes = outcome.changes.len();
        let records = StageInput::from(outcome.output)
            .into_records()?
            .map(|record| Effect::try_from(record.unwrap()).unwrap())
            .collect();
        Ok(Removal {
            records,
            bulk,
            planned_irreversible,
            planned_changes,
            irreversible,
            changes,
            log_calls: tx.calls,
        })
    }

    fn finished(ctx: &ExecCtx, components: &Components, dir: &Path) -> Job {
        let job = background(ctx, components, request(dir, 0, 0, 2));
        wait_finished(dir, &job.id);
        job
    }

    fn assert_outside_the_log(removal: &Removal) {
        assert!(
            removal.log_calls.is_empty(),
            "{:?}",
            removal.log_calls
        );
        assert_eq!(removal.planned_irreversible, 0);
        assert_eq!(removal.planned_changes, 0);
        assert_eq!(removal.irreversible, 0);
        assert_eq!(removal.changes, 0);
    }

    fn assert_removed_effect(effect: &Effect, job: &Job) {
        assert_eq!(effect.kind, "remove");
        assert_eq!(effect.action.as_deref(), Some("remove"));
        assert_eq!(
            effect.target.as_deref(),
            Some(format!("job:{}", job.id).as_str())
        );
        assert!(effect.irreversible.is_none());
        assert_eq!(effect.job.as_ref().unwrap().state, JobState::Exited);
    }

    #[test]
    fn removes_a_finished_job_with_its_output_outside_the_log() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = finished(&ctx, &components, dir.path());
        let jobs = dir.path().join("jobs");
        let stdout = dir.path().join("spool").join(format!("{}.stdout", job.id));
        assert!(jobs.join(format!("{}.json", job.id)).exists());
        assert!(stdout.exists());
        let removal = remove(&components, &ctx, vec![job.clone()]).unwrap();
        assert_outside_the_log(&removal);
        assert!(!removal.bulk);
        let [effect] = removal.records.as_slice() else {
            panic!("expected one effect record");
        };
        assert_removed_effect(effect, &job);
        assert!(!jobs.join(format!("{}.json", job.id)).exists());
        assert!(!jobs.join(format!("{}.input.json", job.id)).exists());
        assert!(!stdout.exists());
        assert_eq!(
            JobTable::at(jobs).unwrap().get(&job.id).unwrap_err().code,
            ErrorCode::UnknownJob
        );
    }

    #[test]
    fn removes_several_finished_jobs_as_one_bulk_operation() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let first = finished(&ctx, &components, dir.path());
        let second = finished(&ctx, &components, dir.path());
        let removal = remove(&components, &ctx, vec![first.clone(), second.clone()]).unwrap();
        assert!(removal.bulk);
        assert!(
            removal.log_calls.is_empty(),
            "{:?}",
            removal.log_calls
        );
        let targets: Vec<Option<&str>> = removal
            .records
            .iter()
            .map(|effect| effect.target.as_deref())
            .collect();
        assert_eq!(
            targets,
            [
                Some(format!("job:{}", first.id).as_str()),
                Some(format!("job:{}", second.id).as_str())
            ]
        );
        let (jobs, _) = read_jobs(&components, &ctx, &BoundArgs::new("jobs")).unwrap();
        assert!(jobs.is_empty());
    }

    #[test]
    fn refuses_to_remove_a_running_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 10_000, 0, 0));
        let error = remove(&components, &ctx, vec![job.clone()]).err().unwrap();
        assert_eq!(error.code, ErrorCode::JobState);
        assert_eq!(error.found.as_deref(), Some("running"));
        assert_eq!(error.fix, [format!("jobs \"{}\" |> stop", job.id)]);
        assert!(
            dir.path()
                .join("jobs")
                .join(format!("{}.json", job.id))
                .exists()
        );
        stop_all(&ctx, &components);
    }

    #[test]
    fn refuses_to_remove_a_suspended_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, gated(dir.path(), 0));
        effect_on(
            &components,
            &ctx,
            "suspend",
            &BoundArgs::new("suspend"),
            vec![job.clone()],
        )
        .unwrap();
        let error = remove(&components, &ctx, vec![job.clone()]).err().unwrap();
        assert_eq!(error.code, ErrorCode::JobState);
        assert_eq!(error.found.as_deref(), Some("suspended"));
        assert_eq!(error.fix, [format!("jobs \"{}\" |> stop", job.id)]);
        effect_on(
            &components,
            &ctx,
            "resume",
            &BoundArgs::new("resume"),
            vec![job.clone()],
        )
        .unwrap();
        release(dir.path());
        wait_finished(dir.path(), &job.id);
        let removal = remove(&components, &ctx, vec![job]).unwrap();
        assert_eq!(removal.records.len(), 1);
    }

    #[test]
    fn a_second_removal_reports_an_unknown_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = finished(&ctx, &components, dir.path());
        remove(&components, &ctx, vec![job.clone()]).unwrap();
        let error = remove(&components, &ctx, vec![job]).err().unwrap();
        assert_eq!(error.code, ErrorCode::UnknownJob);
    }

    #[test]
    fn removes_finished_jobs_older_than_the_output_lifetime() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.output.spool_ttl = DurationSetting::from_millis(1);
        let (ctx, _) = context_with(dir.path(), config, None);
        let components = components();
        let finished = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        wait_finished(dir.path(), &finished.id);
        let running = background(&ctx, &components, request(dir.path(), 10_000, 0, 0));
        std::thread::sleep(Duration::from_millis(20));
        let (jobs, _) = read_jobs(&components, &ctx, &BoundArgs::new("jobs")).unwrap();
        let ids: Vec<&str> = jobs.iter().map(|job| job.id.as_str()).collect();
        assert_eq!(ids, [running.id.as_str()]);
        stop_all(&ctx, &components);
    }

    #[test]
    fn a_job_that_cannot_be_removed_does_not_stop_the_sweep() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.output.spool_ttl = DurationSetting::from_millis(1);
        let (ctx, _) = context_with(dir.path(), config, None);
        let components = components();
        let stuck = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        wait_finished(dir.path(), &stuck.id);
        let removable = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        wait_finished(dir.path(), &removable.id);
        let input = dir
            .path()
            .join("jobs")
            .join(format!("{}.input.json", stuck.id));
        fs::remove_file(&input).unwrap();
        fs::create_dir_all(input.join("blocker")).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let (jobs, _) = read_jobs(&components, &ctx, &BoundArgs::new("jobs")).unwrap();
        let ids: Vec<&str> = jobs.iter().map(|job| job.id.as_str()).collect();
        assert_eq!(ids, [stuck.id.as_str()]);
    }

    #[test]
    fn retry_without_the_stored_input_fails_instead_of_running_with_an_empty_one() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = finished(&ctx, &components, dir.path());
        let store = JobStore::open(&ctx, &components).unwrap();
        assert!(store.retry_request(&job.id, None).is_ok());
        fs::remove_file(
            dir.path()
                .join("jobs")
                .join(format!("{}.input.json", job.id)),
        )
        .unwrap();
        let error = store.retry_request(&job.id, None).unwrap_err();
        assert_eq!(error.code, ErrorCode::Io);
    }
}

mod jobs_events {
    use super::super::*;

    #[test]
    fn emits_start_output_progress_and_end_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, recorder) = context(dir.path());
        let mut with_progress = request(dir.path(), 300, 2, 3);
        with_progress.view.progress = Some("line 2".to_owned());
        let RunWait::Finished(result) = run(&ctx, &components(), with_progress, None).unwrap()
        else {
            panic!("the run moved to the background");
        };
        let events = recorder.events();
        let Event::JobStarted(started) = &events[0] else {
            panic!("the first event is not job.started");
        };
        assert_eq!(started.id, "j1");
        assert_eq!(started.label.as_deref(), Some("build"));
        let Some(Event::JobFinished(finished)) = events.last() else {
            panic!("the last event is not job.finished");
        };
        assert_eq!(finished.exit_code, Some(2));
        assert_eq!(finished.changes, 1);
        assert_eq!(
            finished.stdout_tail.last().map(String::as_str),
            Some("line 3")
        );
        assert_eq!(finished.op, result.op);
        let mut lines = Vec::new();
        let mut cursors = Vec::new();
        for event in &events {
            if let Event::JobOutput(output) = event {
                if output.stream == OutputStream::Stdout {
                    lines.extend(output.lines.clone());
                }
                cursors.push(output.cursor.clone());
            }
        }
        assert_eq!(lines, ["line 1", "line 2", "line 3"]);
        assert_eq!(cursors.last().cloned(), result.output.output_cursor);
        assert!(events.iter().any(|event| matches!(event, Event::JobProgress(progress) if progress.line.as_deref() == Some("line 2"))));
    }

    #[test]
    fn never_puts_the_environment_into_events() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, recorder) = context(dir.path());
        run(&ctx, &components(), request(dir.path(), 0, 0, 1), None).unwrap();
        let text = serde_json::to_string(&recorder.events()).unwrap();
        assert!(!text.contains(SECRET_VALUE));
    }

    /// Checks that `events` hold no execution event and that the events of
    /// every job run from one `job.started` to one `job.finished`; returns
    /// the jobs in the order of their start.
    fn job_lifecycles(events: &[Event]) -> Vec<String> {
        let mut started: Vec<String> = Vec::new();
        let mut finished: HashSet<String> = HashSet::new();
        for event in events {
            let (id, starts, ends) = match event {
                Event::ExecStarted(_) | Event::ExecFinished(_) => {
                    panic!("a job emitted an execution event: {event:?}")
                }
                Event::JobStarted(job) => (&job.id, true, false),
                Event::JobOutput(output) => (&output.id, false, false),
                Event::JobProgress(progress) => (&progress.id, false, false),
                Event::JobFinished(job) => (&job.id, false, true),
                _ => continue,
            };
            if starts {
                assert!(!started.contains(id), "job {id} started twice");
                started.push(id.clone());
            } else {
                assert!(started.contains(id), "event of job {id} before job.started");
            }
            assert!(
                !finished.contains(id),
                "event of job {id} after job.finished"
            );
            if ends {
                finished.insert(id.clone());
            }
        }
        for id in &started {
            assert!(finished.contains(id), "job {id} has no job.finished");
        }
        started
    }

    fn has_finished(recorder: &Recorder, id: &str) -> bool {
        recorder
            .events()
            .iter()
            .any(|event| matches!(event, Event::JobFinished(job) if job.id == id))
    }

    #[test]
    fn a_foreground_run_emits_one_job_lifecycle_and_no_execution_events() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, recorder) = context(dir.path());
        run(&ctx, &components(), request(dir.path(), 0, 0, 2), None).unwrap();
        assert_eq!(job_lifecycles(&recorder.events()), ["j1"]);
    }

    #[test]
    fn a_background_run_and_its_retry_emit_separate_job_lifecycles() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, recorder) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 0, 4, 1));
        wait_finished(dir.path(), &job.id);
        wait_until(|| has_finished(&recorder, &job.id));
        let args = BoundArgs::new("retry")
            .with("wait", word("forever"), false)
            .with("timeout", millis(30_000), false);
        let (records, _, _) =
            effect_on(&components, &ctx, "retry", &args, vec![job.clone()]).unwrap();
        assert_eq!(records[0].kind, RecordKind::Exec);
        let lifecycles = job_lifecycles(&recorder.events());
        assert_eq!(lifecycles.len(), 2);
        assert_eq!(lifecycles[0], job.id);
        assert_ne!(lifecycles[1], job.id);
    }
}

mod stage_registration {
    use super::super::*;
    use nurt_contracts::stage::StageRegistrar;

    /// Registrar that refuses the stages of one command.
    struct Refusing {
        command: &'static str,
        accepted: Vec<String>,
    }

    impl StageRegistrar for Refusing {
        fn register(&mut self, stage: Arc<dyn StageImpl>) -> Result<()> {
            let command = stage.descriptor().command;
            if command == self.command {
                return Err(Error::new(ErrorCode::UnknownCommand, "unknown command"));
            }
            self.accepted.push(command);
            Ok(())
        }
    }

    fn commands(stages: &[Arc<dyn StageImpl>]) -> Vec<String> {
        stages
            .iter()
            .map(|stage| stage.descriptor().command)
            .collect()
    }

    #[test]
    fn registers_every_stage_in_the_order_of_the_list() {
        let mut registered: Vec<Arc<dyn StageImpl>> = Vec::new();
        crate::register(&mut registered).unwrap();
        assert_eq!(commands(&registered), commands(&crate::stages()));
        for command in [
            "run", "jobs", "stop", "retry", "suspend", "resume", "remove",
        ] {
            assert!(
                commands(&registered).iter().any(|found| found == command),
                "{command}"
            );
        }
    }

    #[test]
    fn stops_at_the_first_refused_stage() {
        let mut registrar = Refusing {
            command: "stop",
            accepted: Vec::new(),
        };
        let error = crate::register(&mut registrar).unwrap_err();
        assert_eq!(error.code, ErrorCode::UnknownCommand);
        let expected: Vec<String> = commands(&crate::stages())
            .into_iter()
            .take_while(|command| command != "stop")
            .collect();
        assert_eq!(registrar.accepted, expected);
    }
}

/// Entry points of the processes started by the supervisor tests. Run
/// directly they return at once.
mod process_entries {
    use super::super::*;

    pub(crate) fn supervisor_command() -> SupervisorCommand {
        SupervisorCommand {
            program: std::env::current_exe().unwrap(),
            args: [
                "--exact",
                "jobs::tests::process_entries::supervisor_process",
                "--ignored",
                "--test-threads=1",
            ]
            .iter()
            .map(Into::into)
            .collect(),
        }
    }

    #[test]
    #[ignore = "started as the supervisor process by the supervisor tests"]
    fn supervisor_process() {
        let Some(dir) = std::env::var_os(STATE_ENV) else {
            return;
        };
        assert!(
            !dir.is_empty(),
            "the supervisor tests give the state directory"
        );
        let (ctx, _) = context(Path::new(&dir));
        supervisor::serve(&ctx, &components()).ok();
    }

    #[test]
    #[ignore = "started as the command line process by the supervisor tests"]
    fn command_line_process() {
        let Some(dir) = std::env::var_os(STATE_ENV) else {
            return;
        };
        let dir = PathBuf::from(dir);
        let (ctx, _) = context_with(
            &dir,
            Config::default(),
            Some(Supervision::Detached(supervisor_command())),
        );
        let host = run_host(&ctx, components());
        let RunWait::Background(job) = host
            .run(&ctx, gated(&dir, 2), Some(Duration::ZERO))
            .unwrap()
        else {
            panic!("the run did not move to the background");
        };
        fs::write(dir.join("started-job"), job.id).unwrap();
    }
}

mod jobs_supervisor_survives_cli {
    use std::process::{Command, Stdio};

    use super::process_entries::supervisor_command;
    use super::super::*;

    #[test]
    fn job_finishes_after_the_command_line_process_exits() {
        let dir = tempfile::tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "jobs::tests::process_entries::command_line_process",
                "--ignored",
                "--test-threads=1",
            ])
            .env(STATE_ENV, dir.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        let id = fs::read_to_string(dir.path().join("started-job")).unwrap();
        assert_eq!(job_file(dir.path(), &id).record.state, JobState::Running);
        release(dir.path());
        let file = wait_finished(dir.path(), &id);
        assert_eq!(file.record.state, JobState::Exited);
        assert_eq!(file.record.exit_code, Some(0));
        assert!(file.detached);
        assert_ne!(file.supervisor_pid, std::process::id());
        assert_eq!(file.record.stdout_lines, Some(2));
    }

    #[test]
    fn job_is_lost_when_its_supervisor_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let command = supervisor_command();
        let mut supervisor = Command::new(&command.program)
            .args(&command.args)
            .env(STATE_ENV, dir.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let table = JobTable::at(dir.path().join("jobs")).unwrap();
        wait_until(|| table.host_running().unwrap());
        let (ctx, _) = context_with(
            dir.path(),
            Config::default(),
            Some(Supervision::Detached(command)),
        );
        let components = components();
        let host = run_host(&ctx, components.clone());
        let RunWait::Background(job) = host
            .run(
                &ctx,
                request(dir.path(), 30_000, 0, 1),
                Some(Duration::ZERO),
            )
            .unwrap()
        else {
            panic!("the run did not move to the background");
        };
        assert_eq!(
            job_file(dir.path(), &job.id).supervisor_pid,
            supervisor.id()
        );
        supervisor.kill().unwrap();
        supervisor.wait().unwrap();
        let (jobs, _) = read_jobs(&components, &ctx, &BoundArgs::new("jobs")).unwrap();
        assert_eq!(jobs[0].state, JobState::Lost);
        let error = effect_on(
            &components,
            &ctx,
            "stop",
            &BoundArgs::new("stop"),
            vec![*job],
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::JobState);
    }

    #[test]
    fn detached_run_that_ends_in_time_returns_its_result() {
        let dir = tempfile::tempdir().unwrap();
        let command = supervisor_command();
        let mut supervisor = Command::new(&command.program)
            .args(&command.args)
            .env(STATE_ENV, dir.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let table = JobTable::at(dir.path().join("jobs")).unwrap();
        wait_until(|| table.host_running().unwrap());
        let (ctx, recorder) = context_with(
            dir.path(),
            Config::default(),
            Some(Supervision::Detached(command)),
        );
        let host = run_host(&ctx, components());
        let outcome = host
            .run(
                &ctx,
                request(dir.path(), 50, 5, 2),
                Some(Duration::from_secs(10)),
            )
            .unwrap();
        let RunWait::Finished(result) = outcome else {
            panic!("the run moved to the background");
        };
        assert_eq!(result.end.exit_code, Some(5));
        assert_eq!(result.output.stdout, "line 1\nline 2\n");
        let events = recorder.events();
        assert!(matches!(events.first(), Some(Event::JobStarted(_))));
        assert!(matches!(events.last(), Some(Event::JobFinished(_))));
        let mut missing = request(dir.path(), 0, 0, 0);
        missing.spawn.program = dir.path().join("missing");
        let error = host
            .run(&ctx, missing, Some(Duration::from_secs(1)))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::ProgramNotFound);
        supervisor.kill().unwrap();
        supervisor.wait().unwrap();
    }
}

mod jobs_matches_reference_behaviour {
    use super::super::*;

    #[test]
    fn stops_every_running_job_of_a_listing() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        for _ in 0..3 {
            background(&ctx, &components, request(dir.path(), 10_000, 0, 0));
        }
        stop_all(&ctx, &components);
        let (jobs, _) = read_jobs(&components, &ctx, &BoundArgs::new("jobs")).unwrap();
        assert!(jobs.iter().all(|job| job.state == JobState::Stopped));
        assert_eq!(jobs.len(), 3);
    }

    #[test]
    fn reports_exit_code_and_signal_of_finished_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let failed = background(&ctx, &components, request(dir.path(), 0, 2, 0));
        let killed = background(&ctx, &components, request(dir.path(), 10_000, 0, 0));
        let args = BoundArgs::new("stop").with("signal", word("kill"), false);
        effect_on(&components, &ctx, "stop", &args, vec![killed.clone()]).unwrap();
        let failed = wait_finished(dir.path(), &failed.id).record;
        assert_eq!((failed.exit_code, failed.signal), (Some(2), None));
        let killed = job_file(dir.path(), &killed.id).record;
        assert_eq!(
            (killed.exit_code, killed.signal),
            (None, Some(Signal::Kill))
        );
    }

    #[test]
    fn result_reads_kept_output_with_another_filter_without_running_again() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let control = Arc::new(FakeControl::default());
        let components = components_with(control.clone());
        let job = background(&ctx, &components, request(dir.path(), 0, 0, 12));
        wait_finished(dir.path(), &job.id);
        let args = BoundArgs::new("jobs")
            .with("id", text(&job.id), false)
            .with("view", word("result"), false)
            .with("filter", text("line 1"), false);
        let (jobs, _) = read_jobs(&components, &ctx, &args).unwrap();
        assert_eq!(
            jobs[0].stdout.as_deref(),
            Some("line 1\nline 10\nline 11\nline 12\n")
        );
        assert_eq!(control.spawned.lock().unwrap().len(), 1);
    }

    #[test]
    fn keeps_the_request_of_every_run_for_a_retry() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let launch = Launch::new(&ctx, request(dir.path(), 0, 0, 0), None);
        assert_eq!(launch.command_name, "run");
        let job = background(&ctx, &components(), request(dir.path(), 0, 0, 0));
        let file = wait_finished(dir.path(), &job.id);
        assert!(file.request.0.spawn.env.is_empty());
        assert_eq!(file.request.0.command, request(dir.path(), 0, 0, 0).command);
        assert_eq!(file.command_name, "run");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
