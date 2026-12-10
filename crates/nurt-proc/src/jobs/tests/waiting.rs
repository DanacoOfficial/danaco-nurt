// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::jobs::tests::waiting
// Responsibility:   Waiting of `jobs` for several jobs, the verdict of a finished job and the session of repeated jobs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Waiting of `jobs` for several jobs, the verdict of a finished job and the
//! session of repeated jobs.

use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::record::{ExecDiagnostic, ExecDiagnostics};
use nurt_contracts::stage::JobFinished;

use super::*;
use crate::iface::{RunResult, TrackOutcome};
use crate::jobs::record::{finish_job, verdict};

fn session_context(dir: &Path, session: &str) -> ExecCtx {
    let (plain, recorder) = context(dir);
    let options = RequestOptions {
        session: Some(session.to_owned()),
        ..RequestOptions::default()
    };
    ExecCtx::builder(
        Arc::new(SystemClock {
            origin: Instant::now(),
        }),
        Arc::new(TestHost {
            info: plain.host().info().clone(),
        }),
    )
    .state_dir(dir.to_path_buf())
    .config(Arc::new(Config::default()))
    .events(recorder)
    .options(Arc::new(options))
    .build()
}

fn limited_context(dir: &Path, max_wait: Duration) -> ExecCtx {
    let mut config = Config::default();
    config.run.max_wait =
        DurationSetting::from_millis(u64::try_from(max_wait.as_millis()).unwrap_or(u64::MAX));
    context_with(dir, config, None).0
}

fn waiting_args(until: &str, wait: Option<i64>) -> BoundArgs {
    let args = BoundArgs::new("jobs").with("until", word(until), false);
    match wait {
        Some(wait) => args.with("wait", millis(wait), false),
        None => args,
    }
}

/// Request of the test program that writes a line and ends with `code` once
/// the file `gate` of `dir` exists. A job that has its own gate is running
/// until the test lets it end, however long the start of the others takes.
fn gated_by(dir: &Path, gate: &str, code: i32) -> RunRequest {
    let mut request = request(dir, 0, code, 1);
    let path = dir.join(gate);
    request.command.push(path.to_string_lossy().into_owned());
    request.spawn.args.push(path.into_os_string());
    request
}

/// Creates the file `gate` of `dir` after `delay` on a thread of its own, so
/// that the job it gates ends while the test waits for it.
fn release_later(dir: &Path, gate: &str, delay: Duration) -> std::thread::JoinHandle<()> {
    let path = dir.join(gate);
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        fs::write(path, b"").unwrap();
    })
}

fn header_value(header: &Option<Record>, name: &str) -> Option<Value> {
    header.as_ref().and_then(|header| header.get(name)).cloned()
}

fn count(value: Option<Value>) -> Option<u64> {
    match value {
        Some(Value::Int(number)) => u64::try_from(number).ok(),
        _ => None,
    }
}

fn diagnostics(tool: &str, errors: u64, warnings: u64) -> ExecDiagnostics {
    ExecDiagnostics {
        tool: tool.to_owned(),
        errors,
        failed: None,
        passed: None,
        skipped: None,
        warnings,
        distinct_errors: None,
        first: vec![ExecDiagnostic {
            message: "mismatched types".to_owned(),
            ..ExecDiagnostic::default()
        }],
    }
}

fn finished_result(
    request: &RunRequest,
    code: i32,
    diagnostics: Option<ExecDiagnostics>,
) -> RunResult {
    RunResult {
        pid: 1,
        started: wall_now(),
        end: ProcessEnd {
            exit_code: Some(code),
            signal: None,
            signal_number: None,
            killed_by: None,
            limit_hit: None,
            finished: wall_now(),
            usage: ResourceUsage::default(),
            suspended_total: Duration::ZERO,
            stdin_closed_early: false,
            prompt: None,
        },
        output: RenderedOutput {
            stdout_lines: 3,
            stdout_bytes: 21,
            diagnostics,
            ..RenderedOutput::default()
        },
        track: TrackOutcome::default(),
        op: None,
        job: Some(request.command[0].clone()),
    }
}

mod verdict_of_a_job {
    use super::*;

    #[test]
    fn a_finished_run_gives_its_diagnostics_and_digest_to_the_job() {
        let dir = tempfile::tempdir().unwrap();
        let mut compact = request(dir.path(), 0, 0, 0);
        compact.view = OutputView {
            show: ShowMode::Auto,
            compact: true,
            ..OutputView::default()
        };
        let mut job = Job::default();
        let found = diagnostics("cargo", 0, 3);
        finish_job(
            &mut job,
            &compact,
            &finished_result(&compact, 0, Some(found.clone())),
        );
        assert_eq!(job.diagnostics, Some(found));
        let digest = job.digest.unwrap();
        assert!(digest.starts_with("exit 0 in "), "{digest}");
        assert!(digest.contains("3 lines, 21 bytes"), "{digest}");
        assert!(digest.ends_with("cargo: 0 errors, 3 warnings"), "{digest}");
    }

    #[test]
    fn a_failed_run_has_diagnostics_but_no_digest() {
        let dir = tempfile::tempdir().unwrap();
        let mut compact = request(dir.path(), 0, 0, 0);
        compact.view.compact = true;
        compact.view.show = ShowMode::Auto;
        let mut job = Job::default();
        finish_job(
            &mut job,
            &compact,
            &finished_result(&compact, 101, Some(diagnostics("cargo", 2, 0))),
        );
        assert_eq!(job.state, JobState::Failed);
        assert_eq!(job.diagnostics.map(|found| found.errors), Some(2));
        assert_eq!(job.digest, None);
    }

    #[test]
    fn diagnostics_without_an_error_line_are_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let plain = request(dir.path(), 0, 0, 0);
        let mut found = diagnostics("cargo", 0, 5);
        found.first.clear();
        let mut job = Job::default();
        finish_job(&mut job, &plain, &finished_result(&plain, 0, Some(found)));
        assert_eq!(job.diagnostics, None);
    }

    #[test]
    fn the_verdict_line_names_state_exit_code_tool_and_counts() {
        let mut job = Job {
            id: "j7".to_owned(),
            state: JobState::Failed,
            exit_code: Some(101),
            diagnostics: Some(diagnostics("cargo", 3, 1)),
            ..Job::default()
        };
        assert_eq!(
            verdict(&job),
            "j7 failed · exit 101 · cargo 3 errors, 1 warnings"
        );
        job.diagnostics = None;
        assert_eq!(verdict(&job), "j7 failed · exit 101");
        job.exit_code = None;
        job.signal = Some(Signal::Kill);
        job.state = JobState::Stopped;
        assert_eq!(verdict(&job), "j7 stopped · signal kill");
    }

    #[test]
    fn the_finished_event_carries_the_verdict() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, recorder) = context(dir.path());
        run(&ctx, &components(), request(dir.path(), 0, 2, 1), None).unwrap();
        let events = recorder.events();
        let Some(Event::JobFinished(JobFinished { summary, .. })) = events.last() else {
            panic!("the last event is not job.finished");
        };
        assert_eq!(summary.as_deref(), Some("j1 failed · exit 2"));
    }

    #[test]
    fn a_job_that_ended_ok_has_a_verdict_without_diagnostics() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, recorder) = context(dir.path());
        run(&ctx, &components(), request(dir.path(), 0, 0, 1), None).unwrap();
        let events = recorder.events();
        let Some(Event::JobFinished(finished)) = events.last() else {
            panic!("the last event is not job.finished");
        };
        assert_eq!(finished.summary.as_deref(), Some("j1 exited · exit 0"));
    }
}

mod waiting_for_jobs {
    use super::*;

    #[test]
    fn any_finished_returns_the_job_that_ended_and_counts_the_running_one() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        // The quick job runs until its own gate is opened, so it is still
        // running when the wait begins, however long the starts take.
        let quick = background(&ctx, &components, gated_by(dir.path(), "quick", 0));
        let begun = Instant::now();
        let opener = release_later(dir.path(), "quick", Duration::from_millis(200));
        let (jobs, header) = read_jobs(
            &components,
            &ctx,
            &waiting_args("any_finished", Some(10_000)),
        )
        .unwrap();
        opener.join().unwrap();
        assert!(begun.elapsed() >= Duration::from_millis(150));
        let ids: Vec<&str> = jobs.iter().map(|job| job.id.as_str()).collect();
        assert_eq!(ids, [quick.id.as_str()]);
        assert_eq!(jobs[0].state, JobState::Exited);
        assert_eq!(jobs[0].exit_code, Some(0));
        assert_eq!(count(header_value(&header, "finished")), Some(1));
        assert_eq!(count(header_value(&header, "running")), Some(1));
        assert_eq!(header_value(&header, "timed_out_wait"), None);
        assert_eq!(
            header_value(&header, "until"),
            Some(Value::Enum("any_finished".to_owned()))
        );
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn a_wait_without_until_waits_for_any_finished() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let quick = background(&ctx, &components, gated_by(dir.path(), "quick", 3));
        let args = BoundArgs::new("jobs").with("wait", millis(10_000), false);
        let opener = release_later(dir.path(), "quick", Duration::from_millis(200));
        let (jobs, header) = read_jobs(&components, &ctx, &args).unwrap();
        opener.join().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, quick.id);
        assert_eq!(jobs[0].state, JobState::Failed);
        assert_eq!(jobs[0].exit_code, Some(3));
        assert_eq!(count(header_value(&header, "running")), Some(1));
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn all_finished_waits_for_every_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        background(&ctx, &components, gated(dir.path(), 1));
        // Both jobs run until the gate is opened, so neither has ended before
        // the wait begins.
        background(&ctx, &components, gated(dir.path(), 1));
        let gate = dir.path().to_path_buf();
        let opener = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            release(&gate);
        });
        let begun = Instant::now();
        let (jobs, header) = read_jobs(
            &components,
            &ctx,
            &waiting_args("all_finished", Some(10_000)),
        )
        .unwrap();
        opener.join().unwrap();
        assert!(begun.elapsed() >= Duration::from_millis(250));
        assert_eq!(jobs.len(), 2);
        assert!(jobs.iter().all(|job| job.state == JobState::Exited));
        assert_eq!(count(header_value(&header, "finished")), Some(2));
        assert_eq!(count(header_value(&header, "running")), Some(0));
        assert_eq!(header_value(&header, "timed_out_wait"), None);
    }

    #[test]
    fn the_end_of_the_wait_without_the_condition_lists_the_running_jobs_with_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let begun = Instant::now();
        let (jobs, header) =
            read_jobs(&components, &ctx, &waiting_args("any_finished", Some(150))).unwrap();
        assert!(begun.elapsed() >= Duration::from_millis(150));
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, slow.id);
        assert_eq!(jobs[0].state, JobState::Running);
        assert_eq!(
            header_value(&header, "timed_out_wait"),
            Some(Value::Bool(true))
        );
        let Some(Value::Text(note)) = header_value(&header, "note") else {
            panic!("the header has no note");
        };
        assert!(note.contains("still running"), "{note}");
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn a_wait_is_limited_by_run_max_wait_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = limited_context(dir.path(), Duration::from_millis(150));
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let begun = Instant::now();
        let (jobs, header) = read_jobs(
            &components,
            &ctx,
            &waiting_args("all_finished", Some(600_000)),
        )
        .unwrap();
        assert!(begun.elapsed() < Duration::from_secs(10));
        assert_eq!(jobs[0].state, JobState::Running);
        assert_eq!(
            header_value(&header, "timed_out_wait"),
            Some(Value::Bool(true))
        );
        let Some(Value::Text(note)) = header_value(&header, "note") else {
            panic!("the header has no note");
        };
        assert!(note.contains("run.max_wait"), "{note}");
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn until_without_wait_waits_up_to_run_max_wait() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = limited_context(dir.path(), Duration::from_millis(200));
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let begun = Instant::now();
        let (jobs, header) =
            read_jobs(&components, &ctx, &waiting_args("any_finished", None)).unwrap();
        assert!(begun.elapsed() >= Duration::from_millis(200));
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            header_value(&header, "timed_out_wait"),
            Some(Value::Bool(true))
        );
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn an_explicit_zero_wait_does_not_wait() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let begun = Instant::now();
        let (jobs, header) =
            read_jobs(&components, &ctx, &waiting_args("any_finished", Some(0))).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(5));
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, slow.id);
        assert_eq!(header, None);
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn nothing_to_wait_for_returns_at_once_with_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let done = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        wait_finished(dir.path(), &done.id);
        let begun = Instant::now();
        let (jobs, header) = read_jobs(
            &components,
            &ctx,
            &waiting_args("any_finished", Some(60_000)),
        )
        .unwrap();
        assert!(begun.elapsed() < Duration::from_secs(5));
        assert!(jobs.is_empty());
        let Some(Value::Text(note)) = header_value(&header, "note") else {
            panic!("the header has no note");
        };
        assert!(note.contains("nothing to wait for"), "{note}");
        assert_eq!(header_value(&header, "timed_out_wait"), None);
    }

    #[test]
    fn the_state_filter_narrows_the_jobs_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let args = waiting_args("any_finished", Some(10_000)).with("state", word("failed"), false);
        let (jobs, header) = read_jobs(&components, &ctx, &args).unwrap();
        assert!(jobs.is_empty());
        assert_eq!(count(header_value(&header, "running")), Some(0));
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    fn id_list(ids: &[&str]) -> ArgValue {
        ArgValue::Value(Value::List(
            ids.iter().map(|id| Value::Text((*id).to_owned())).collect(),
        ))
    }

    #[test]
    fn any_failed_ends_the_wait_at_the_first_job_that_does_not_exit_with_zero() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let failing = background(&ctx, &components, gated_by(dir.path(), "failing", 3));
        let begun = Instant::now();
        let opener = release_later(dir.path(), "failing", Duration::from_millis(200));
        let (jobs, header) =
            read_jobs(&components, &ctx, &waiting_args("any_failed", Some(10_000))).unwrap();
        opener.join().unwrap();
        assert!(begun.elapsed() < Duration::from_secs(9));
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, failing.id);
        assert_eq!(jobs[0].state, JobState::Failed);
        assert_eq!(count(header_value(&header, "running")), Some(1));
        assert_eq!(
            header_value(&header, "until"),
            Some(Value::Enum("any_failed".to_owned()))
        );
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn any_failed_does_not_end_the_wait_for_a_job_that_exits_with_zero() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        background(&ctx, &components, request(dir.path(), 50, 0, 1));
        let (jobs, header) =
            read_jobs(&components, &ctx, &waiting_args("any_failed", Some(300))).unwrap();
        assert_eq!(
            header_value(&header, "timed_out_wait"),
            Some(Value::Bool(true))
        );
        assert!(jobs.iter().any(|job| job.id == slow.id));
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn a_list_of_identifiers_selects_and_waits_for_those_jobs_only() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let quick = background(&ctx, &components, request(dir.path(), 50, 0, 1));
        let other = background(&ctx, &components, request(dir.path(), 50, 0, 1));
        // The limit is generous: the wait ends as soon as the two quick jobs
        // have ended, and a start of a program on a busy Windows runner takes
        // longer than 300 ms, which left one of them running at the limit.
        let args = waiting_args("all_finished", Some(10_000)).with(
            "id",
            id_list(&[quick.id.as_str(), other.id.as_str()]),
            false,
        );
        let (jobs, header) = read_jobs(&components, &ctx, &args).unwrap();
        let mut ids: Vec<&str> = jobs.iter().map(|job| job.id.as_str()).collect();
        ids.sort_unstable();
        let mut expected = vec![quick.id.as_str(), other.id.as_str()];
        expected.sort_unstable();
        assert_eq!(ids, expected);
        assert_eq!(count(header_value(&header, "running")), Some(0));
        assert_eq!(header_value(&header, "timed_out_wait"), None);
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn a_list_of_identifiers_returns_the_jobs_that_ended_before_the_call() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let quick = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        let other = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        wait_finished(dir.path(), &quick.id);
        wait_finished(dir.path(), &other.id);
        let args = waiting_args("all_finished", Some(10_000)).with(
            "id",
            id_list(&[other.id.as_str(), quick.id.as_str()]),
            false,
        );
        let begun = Instant::now();
        let (jobs, header) = read_jobs(&components, &ctx, &args).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(5));
        let ids: Vec<&str> = jobs.iter().map(|job| job.id.as_str()).collect();
        assert_eq!(ids, vec![quick.id.as_str(), other.id.as_str()]);
        assert!(jobs.iter().all(|job| job.state == JobState::Exited));
        assert_eq!(count(header_value(&header, "finished")), Some(2));
        assert_eq!(count(header_value(&header, "running")), Some(0));
        assert_eq!(header_value(&header, "timed_out_wait"), None);
    }

    #[test]
    fn a_list_of_identifiers_shows_an_ended_job_and_a_running_one_at_the_end_of_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let slow = background(&ctx, &components, gated(dir.path(), 1));
        let quick = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        wait_finished(dir.path(), &quick.id);
        let args = waiting_args("all_finished", Some(200)).with(
            "id",
            id_list(&[slow.id.as_str(), quick.id.as_str()]),
            false,
        );
        let (jobs, header) = read_jobs(&components, &ctx, &args).unwrap();
        let ids: Vec<&str> = jobs.iter().map(|job| job.id.as_str()).collect();
        assert_eq!(ids, vec![slow.id.as_str(), quick.id.as_str()]);
        assert_eq!(jobs[0].state, JobState::Running);
        assert_eq!(jobs[1].state, JobState::Exited);
        assert_eq!(count(header_value(&header, "finished")), Some(1));
        assert_eq!(count(header_value(&header, "running")), Some(1));
        assert_eq!(
            header_value(&header, "timed_out_wait"),
            Some(Value::Bool(true))
        );
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }

    #[test]
    fn an_unknown_identifier_in_the_list_fails_before_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let known = background(&ctx, &components, request(dir.path(), 10, 0, 1));
        let args = waiting_args("all_finished", Some(10_000)).with(
            "id",
            id_list(&[known.id.as_str(), "j999999"]),
            false,
        );
        let begun = Instant::now();
        let error = read_jobs(&components, &ctx, &args).unwrap_err();
        assert_eq!(error.code(), ErrorCode::UnknownJob);
        assert!(begun.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_plain_list_has_no_header() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let (_, header) = read_jobs(&components, &ctx, &BoundArgs::new("jobs")).unwrap();
        assert_eq!(header, None);
    }

    #[test]
    fn jobs_of_other_sessions_are_not_waited_for_without_all_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let (plain, _) = context(dir.path());
        let components = components();
        let slow = background(&plain, &components, gated(dir.path(), 1));
        let other = session_context(dir.path(), "s2");
        let (jobs, header) = read_jobs(
            &components,
            &other,
            &waiting_args("any_finished", Some(10_000)),
        )
        .unwrap();
        assert!(jobs.is_empty());
        assert_eq!(count(header_value(&header, "running")), Some(0));
        let all = waiting_args("any_finished", Some(100)).with(
            "all_sessions",
            ArgValue::Value(Value::Bool(true)),
            false,
        );
        let (jobs, _) = read_jobs(&components, &other, &all).unwrap();
        assert_eq!(jobs.len(), 1);
        release(dir.path());
        wait_finished(dir.path(), &slow.id);
    }
}

mod waiting_for_output {
    use super::*;

    fn matching(pattern: &str, wait: i64) -> BoundArgs {
        waiting_args("output", Some(wait)).with(
            "match",
            ArgValue::Value(Value::Text(pattern.to_owned())),
            false,
        )
    }

    #[test]
    fn a_line_already_written_ends_the_wait_with_the_matching_lines() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let server = background(&ctx, &components, gated(dir.path(), 3));
        let begun = Instant::now();
        let (jobs, header) = read_jobs(&components, &ctx, &matching("line 2", 10_000)).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(5));
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, server.id);
        assert_eq!(jobs[0].state, JobState::Running);
        assert_eq!(jobs[0].stdout.as_deref(), Some("line 2\n"));
        assert_eq!(count(header_value(&header, "running")), Some(1));
        assert_eq!(header_value(&header, "timed_out_wait"), None);
        release(dir.path());
        wait_finished(dir.path(), &server.id);
    }

    #[test]
    fn a_line_written_during_the_wait_ends_it() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let server = background(&ctx, &components, gated(dir.path(), 1));
        let stdout = spool_dir(&ctx).join(format!("{}.stdout", server.id));
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            let mut file = OpenOptions::new().append(true).open(stdout).unwrap();
            file.write_all(b"server ready on port 8080\n").unwrap();
        });
        let begun = Instant::now();
        let (jobs, _) = read_jobs(&components, &ctx, &matching("ready", 10_000)).unwrap();
        writer.join().unwrap();
        assert!(begun.elapsed() >= Duration::from_millis(250));
        assert_eq!(
            jobs[0].stdout.as_deref(),
            Some("server ready on port 8080\n")
        );
        release(dir.path());
        wait_finished(dir.path(), &server.id);
    }

    #[test]
    fn no_matching_line_ends_with_the_note_after_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let server = background(&ctx, &components, gated(dir.path(), 2));
        let (jobs, header) = read_jobs(&components, &ctx, &matching("never printed", 200)).unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].stdout, None);
        assert_eq!(
            header_value(&header, "timed_out_wait"),
            Some(Value::Bool(true))
        );
        release(dir.path());
        wait_finished(dir.path(), &server.id);
    }

    #[test]
    fn jobs_that_end_without_the_line_end_the_wait_before_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        background(&ctx, &components, request(dir.path(), 100, 0, 2));
        let begun = Instant::now();
        let (jobs, header) =
            read_jobs(&components, &ctx, &matching("never printed", 60_000)).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(10));
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].state, JobState::Exited);
        assert_eq!(header_value(&header, "timed_out_wait"), None);
    }

    #[test]
    fn match_needs_until_output_and_until_output_needs_match() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let pattern = ArgValue::Value(Value::Text("x".to_owned()));
        let without_until = BoundArgs::new("jobs").with("match", pattern.clone(), false);
        assert_eq!(
            read_jobs(&components, &ctx, &without_until)
                .unwrap_err()
                .code,
            ErrorCode::InvalidValue
        );
        let other_until = waiting_args("any_finished", Some(10)).with("match", pattern, false);
        assert_eq!(
            read_jobs(&components, &ctx, &other_until).unwrap_err().code,
            ErrorCode::InvalidValue
        );
        let without_match = waiting_args("output", Some(10));
        assert_eq!(
            read_jobs(&components, &ctx, &without_match)
                .unwrap_err()
                .code,
            ErrorCode::MissingParam
        );
    }

    #[test]
    fn until_is_refused_together_with_an_identifier() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let job = background(&ctx, &components, request(dir.path(), 0, 0, 1));
        wait_finished(dir.path(), &job.id);
        let args = waiting_args("any_finished", Some(10)).with("id", text(&job.id), false);
        let error = read_jobs(&components, &ctx, &args).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
        assert_eq!(error.fix, [format!("jobs \"{}\" wait: 60s", job.id)]);
    }

    #[test]
    fn an_unknown_until_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let error =
            read_jobs(&components(), &ctx, &waiting_args("sometime", Some(10))).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
    }
}

mod sessions {
    use super::*;

    fn foreign_request(dir: &Path) -> RunRequest {
        let mut foreign = request(dir, 0, 0, 2);
        foreign.session = Some("s2".to_owned());
        foreign
    }

    fn with_all_sessions(args: BoundArgs) -> BoundArgs {
        args.with("all_sessions", ArgValue::Value(Value::Bool(true)), false)
    }

    #[test]
    fn the_output_files_of_jobs_of_other_sessions_are_not_named() {
        let dir = tempfile::tempdir().unwrap();
        let (plain, _) = context(dir.path());
        let components = components();
        let own = background(&plain, &components, request(dir.path(), 0, 0, 2));
        let foreign = background(&plain, &components, foreign_request(dir.path()));
        wait_finished(dir.path(), &own.id);
        wait_finished(dir.path(), &foreign.id);
        let session = session_context(dir.path(), "s1");
        let (jobs, _) = read_jobs(
            &components,
            &session,
            &with_all_sessions(BoundArgs::new("jobs")),
        )
        .unwrap();
        let by_id = |id: &str| jobs.iter().find(|job| job.id == id).unwrap();
        assert!(by_id(&own.id).stdout_file.is_some());
        assert_eq!(by_id(&foreign.id).stdout_file, None);
        assert_eq!(by_id(&foreign.id).stderr_file, None);
        assert_eq!(by_id(&foreign.id).output_file, None);
        let one = with_all_sessions(BoundArgs::new("jobs").with("id", text(&foreign.id), false));
        let (jobs, _) = read_jobs(&components, &session, &one).unwrap();
        assert_eq!(jobs[0].stdout_file, None);
        assert_eq!(jobs[0].stdout.as_deref(), Some("line 1\nline 2\n"));
    }

    #[test]
    fn a_request_without_a_session_sees_the_files_of_every_job() {
        let dir = tempfile::tempdir().unwrap();
        let (plain, _) = context(dir.path());
        let components = components();
        let foreign = background(&plain, &components, foreign_request(dir.path()));
        wait_finished(dir.path(), &foreign.id);
        let (jobs, _) = read_jobs(&components, &plain, &BoundArgs::new("jobs")).unwrap();
        assert!(jobs[0].stdout_file.is_some());
    }

    #[test]
    fn a_retry_belongs_to_the_session_that_asked_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let (plain, _) = context(dir.path());
        let components = components();
        let first = background(&plain, &components, request(dir.path(), 0, 4, 1));
        wait_finished(dir.path(), &first.id);
        let session = session_context(dir.path(), "s2");
        let args = BoundArgs::new("retry").with("wait", word("forever"), false);
        let (records, _, _) =
            effect_on(&components, &session, "retry", &args, vec![first.clone()]).unwrap();
        let exec = Exec::try_from(records[0].clone()).unwrap();
        assert_eq!(exec.retry_of.as_deref(), Some(first.id.as_str()));
        let table = JobTable::at(dir.path().join("jobs")).unwrap();
        let newest = table.ids().unwrap().last().cloned().unwrap();
        let file = job_file(dir.path(), &newest);
        assert_eq!(file.record.session.as_deref(), Some("s2"));
        assert_eq!(file.record.retry_of.as_deref(), Some(first.id.as_str()));
        let (listed, _) = read_jobs(&components, &session, &BoundArgs::new("jobs")).unwrap();
        assert!(listed.iter().any(|job| job.id == newest));
    }

    #[test]
    fn a_retry_keeps_the_label_the_view_and_the_limits_of_the_job() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let control = Arc::new(FakeControl::default());
        let components = components_with(control.clone());
        let first = background(&ctx, &components, request(dir.path(), 0, 4, 1));
        wait_finished(dir.path(), &first.id);
        let args = BoundArgs::new("retry")
            .with("wait", word("forever"), false)
            .with("timeout", millis(3_000), false);
        effect_on(&components, &ctx, "retry", &args, vec![first.clone()]).unwrap();
        let table = JobTable::at(dir.path().join("jobs")).unwrap();
        let newest = table.ids().unwrap().last().cloned().unwrap();
        let file = job_file(dir.path(), &newest);
        assert_eq!(file.record.label.as_deref(), Some("build"));
        assert_eq!(file.request.0.view.tail, Some(40));
        let spawned = control.spawned.lock().unwrap();
        let timeout = spawned.last().unwrap().limits.timeout.unwrap();
        assert!(timeout <= Duration::from_secs(3) && timeout > Duration::from_secs(2));
    }
}

mod background_result {
    use super::*;

    /// Time the run waits before it moves to the background. The program is
    /// gated, so the wait always ends at this limit; it must be long enough
    /// for a slow runner to start the program and read its first lines.
    const BACKGROUND_AFTER: Duration = Duration::from_secs(2);

    #[test]
    fn the_move_to_the_background_returns_the_id_the_output_so_far_and_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let outcome = run(
            &ctx,
            &components,
            gated(dir.path(), 3),
            Some(BACKGROUND_AFTER),
        )
        .unwrap();
        let RunWait::Background(job) = outcome else {
            panic!("the run ended");
        };
        assert_eq!(job.state, JobState::Running);
        assert!(job.id.starts_with('j'));
        assert_eq!(job.stdout.as_deref(), Some("line 1\nline 2\nline 3\n"));
        assert_eq!(job.stdout_lines, Some(3));
        let file = job.stdout_file.as_ref().unwrap();
        assert!(
            file.as_str().ends_with(&format!("{}.stdout", job.id)),
            "{file}"
        );
        release(dir.path());
        wait_finished(dir.path(), &job.id);
    }

    #[test]
    fn the_output_of_the_move_keeps_the_budget_of_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let mut request = gated(dir.path(), 10);
        request.view.tail = Some(2);
        let outcome = run(&ctx, &components, request, Some(BACKGROUND_AFTER)).unwrap();
        let RunWait::Background(job) = outcome else {
            panic!("the run ended");
        };
        assert_eq!(job.stdout.as_deref(), Some("line 9\nline 10\n"));
        assert_eq!(job.stdout_lines, Some(10));
        release(dir.path());
        wait_finished(dir.path(), &job.id);
    }

    #[test]
    fn a_run_without_output_shown_returns_no_output_at_the_move() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _) = context(dir.path());
        let components = components();
        let mut request = gated(dir.path(), 3);
        request.view.show = ShowMode::None;
        let outcome = run(&ctx, &components, request, Some(BACKGROUND_AFTER)).unwrap();
        let RunWait::Background(job) = outcome else {
            panic!("the run ended");
        };
        assert_eq!(job.stdout.as_deref().unwrap_or(""), "");
        release(dir.path());
        wait_finished(dir.path(), &job.id);
    }
}

mod operation_of_a_run {
    use super::*;
    use crate::jobs::exec_record;
    use crate::spawn::Platform;

    #[test]
    fn the_exec_record_names_the_entry_the_run_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let request = request(dir.path(), 0, 0, 0);
        let mut result = finished_result(&request, 0, None);
        result.op = Some(42);
        let exec = exec_record(&request, &result, Platform::current());
        assert_eq!(exec.op, Some(42));
    }

    #[test]
    fn the_exec_record_of_a_run_without_an_entry_names_none() {
        let dir = tempfile::tempdir().unwrap();
        let request = request(dir.path(), 0, 0, 0);
        let result = finished_result(&request, 0, None);
        let exec = exec_record(&request, &result, Platform::current());
        assert_eq!(exec.op, None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
