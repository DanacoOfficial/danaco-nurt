// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::list
// Responsibility:   The `jobs` command: state, output and result of background jobs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `jobs` command: state, output and result of background jobs.

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{Job, JobState};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::args::{count, duration, flag, pattern, word};
use crate::iface::{Components, DedupeMode, OutputView, ShowMode};
use crate::jobs::{DISOWNED_SESSION, JobStore, Until, duration_value};

/// The `jobs` command.
pub(crate) struct Jobs {
    components: Components,
}

impl Jobs {
    /// Creates the list stage.
    pub(crate) fn new(components: Components) -> Self {
        Self { components }
    }
}

/// Part of a job returned by `jobs` with an identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Status,
    Output,
    Result,
}

impl StageImpl for Jobs {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "jobs".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        view(args)?;
        let selection = selection(args)?;
        reject_list_with_view(args, &selection)?;
        state_filter(args)?;
        flag(args, "all_sessions")?;
        let until = until(args)?;
        pattern(args, "match")?;
        check_wait_condition(args, until)?;
        Ok(StaticInfo {
            waits: until.is_some() || duration(args, "wait")?.is_some_and(|wait| !wait.is_zero()),
            ..StaticInfo::default()
        })
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Jobs {
    /// Executes the stage and returns the records.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let store = JobStore::open(ctx, &self.components)?;
        let session = session_scope(args, ctx)?;
        let own = ctx.options().session.as_deref();
        let selection = selection(args)?;
        reject_list_with_view(args, &selection)?;
        let single = match &selection {
            Selection::One(id) => Some(id.as_str()),
            Selection::All | Selection::Many(_) => None,
        };
        let Some(id) = single else {
            let wanted = state_filter(args)?;
            let until = until(args)?;
            check_wait_condition(args, until)?;
            let jobs: Vec<Job> = store
                .list()?
                .into_iter()
                .filter(|job| in_scope(session.as_deref(), job.session.as_deref()))
                .collect();
            let jobs = restrict(jobs, &selection)?;
            let max_wait = ctx.config().run.max_wait.as_std();
            let Some((until, requested)) = condition(args, until, max_wait)? else {
                let records: Vec<Record> = jobs
                    .into_iter()
                    .filter(|job| wanted.is_none_or(|state| job.state == state))
                    .map(|job| job_record(job, own))
                    .collect();
                return Ok(StageOutput::records(RecordStream::from_records(records)));
            };
            let watched: Vec<String> = jobs
                .iter()
                .filter(|job| crate::jobs::is_live(job.state))
                .filter(|job| wanted.is_none_or(|state| job.state == state))
                .map(|job| job.id.clone())
                .collect();
            // A job that a list of identifiers names and that ended before the
            // call is not waited for, but it belongs to the result.
            let ended: Vec<Job> = match (&selection, until) {
                (Selection::Many(_), Until::Output) | (Selection::All | Selection::One(_), _) => {
                    Vec::new()
                }
                (Selection::Many(_), _) => jobs
                    .iter()
                    .filter(|job| !crate::jobs::is_live(job.state))
                    .filter(|job| wanted.is_none_or(|state| job.state == state))
                    .cloned()
                    .collect(),
            };
            let limit = requested.min(max_wait);
            let waited =
                store.wait_for(&watched, until, pattern(args, "match")?.as_deref(), limit)?;
            let header = wait_header(
                &waited,
                until,
                requested,
                max_wait,
                (watched.is_empty(), ended.len()),
            );
            let mut all: Vec<Job> = ended;
            all.extend(waited.jobs);
            if waited.timed_out {
                all.extend(waited.running);
            }
            let position = |job: &Job| jobs.iter().position(|other| other.id == job.id);
            if matches!(selection, Selection::Many(_)) {
                all.sort_by_key(position);
            }
            let records: Vec<Record> = all.into_iter().map(|job| job_record(job, own)).collect();
            return Ok(
                StageOutput::records(RecordStream::from_records(records)).with_header(header)
            );
        };
        if until(args)?.is_some() || pattern(args, "match")?.is_some() {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`until` and `match` wait for several jobs; remove `id`, or use `wait` to wait for one job",
            )
            .with_fix(format!("jobs \"{id}\" wait: 60s")));
        }
        let file = match duration(args, "wait")? {
            Some(limit) if !limit.is_zero() => store.wait(id, limit)?,
            _ => store.get(id)?,
        };
        if !in_scope(session.as_deref(), file.record.session.as_deref()) {
            return Err(other_session(id));
        }
        let output_view = output_view(args)?;
        let (job, header): (Job, Option<Record>) = match view(args)? {
            View::Status => (
                store.status(&file, count(args, "head")?, count(args, "tail")?)?,
                None,
            ),
            View::Output => (
                store.output(&file, word(args, "since")?, &output_view)?,
                None,
            ),
            View::Result => store.result(&file, &output_view)?,
        };
        let output = StageOutput::records(RecordStream::once(job_record(job, own)));
        Ok(match header {
            Some(header) => output.with_header(header),
            None => output,
        })
    }
}

/// Jobs named by the parameter `id`: none, one identifier or a list of them.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Selection {
    /// `id` is not given: every job of the scope.
    All,
    /// `id` names one job.
    One(String),
    /// `id` is a list: only these jobs, all of which must exist.
    Many(Vec<String>),
}

/// Reads the parameter `id`, which is a text or a list of text.
fn selection(args: &BoundArgs) -> Result<Selection> {
    match args.value("id") {
        None | Some(Value::Null) => Ok(Selection::All),
        Some(Value::Enum(text) | Value::Text(text)) => Ok(Selection::One(text.clone())),
        Some(Value::List(items)) => {
            let mut ids = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Value::Enum(text) | Value::Text(text) => ids.push(text.clone()),
                    other => {
                        return Err(Error::new(
                            ErrorCode::Type,
                            format!(
                                "`jobs` expects text for each identifier of `id`, not {}",
                                other.type_name()
                            ),
                        ));
                    }
                }
            }
            if ids.is_empty() {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    "`jobs` needs at least one identifier in the list `id`",
                ));
            }
            Ok(Selection::Many(ids))
        }
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`jobs` expects text or a list of text for `id`, not {}",
                other.type_name()
            ),
        )),
    }
}

/// A list of identifiers returns the records of those jobs, so the views of
/// one job do not apply to it.
fn reject_list_with_view(args: &BoundArgs, selection: &Selection) -> Result<()> {
    if matches!(selection, Selection::Many(_)) && view(args)? != View::Status {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "`view` of output or result reads one job; give one identifier in `id`, or remove `view`",
        )
        .with_fix("jobs \"j1\" view: result"));
    }
    Ok(())
}

/// Keeps the jobs named by a list in `id`; a name that is not among `jobs`
/// fails the call.
fn restrict(jobs: Vec<Job>, selection: &Selection) -> Result<Vec<Job>> {
    let Selection::Many(ids) = selection else {
        return Ok(jobs);
    };
    if let Some(unknown) = ids.iter().find(|id| !jobs.iter().any(|job| &job.id == *id)) {
        return Err(Error::new(
            ErrorCode::UnknownJob,
            format!(
                "job `{unknown}` is unknown or belongs to another session; pass `all_sessions: true` to include the jobs of other sessions"
            ),
        )
        .with_found(unknown.as_str()));
    }
    Ok(jobs
        .into_iter()
        .filter(|job| ids.contains(&job.id))
        .collect())
}

/// Waiting condition of a call without `id`: `None` for a plain list.
///
/// A positive `wait` without `until` waits for one job to end; `until`
/// without `wait` waits up to `run.max_wait`.
fn condition(
    args: &BoundArgs,
    until: Option<Until>,
    max_wait: Duration,
) -> Result<Option<(Until, Duration)>> {
    let wait = duration(args, "wait")?.filter(|wait| !wait.is_zero());
    Ok(match (until, wait) {
        (Some(until), None) if args.is_defaulted("wait") || args.value("wait").is_none() => {
            Some((until, max_wait))
        }
        (Some(until), wait) => wait.map(|wait| (until, wait)),
        (None, Some(wait)) => Some((Until::AnyFinished, wait)),
        (None, None) => None,
    })
}

/// Header of the result of a wait for several jobs.
fn wait_header(
    waited: &crate::jobs::Waited,
    until: Until,
    requested: Duration,
    max_wait: Duration,
    (nothing, ended_before): (bool, usize),
) -> Record {
    let word = match until {
        Until::AnyFinished => "any_finished",
        Until::AllFinished => "all_finished",
        Until::AnyFailed => "any_failed",
        Until::Output => "output",
    };
    // A job whose output matched can still run, so the jobs of the result are
    // counted by their state.
    let live = waited
        .jobs
        .iter()
        .filter(|job| crate::jobs::is_live(job.state))
        .count();
    let ended = waited.jobs.len() - live + ended_before;
    let running = live + waited.running.len();
    let count = |number: usize| Value::from(u64::try_from(number).unwrap_or(u64::MAX));
    let mut header = Record::new(RecordKind::Map)
        .with("until", Value::Enum(word.to_owned()))
        .with("waited", Value::Duration(duration_value(waited.waited)))
        .with("finished", count(ended))
        .with("running", count(running));
    let mut notes: Vec<String> = Vec::new();
    if requested > max_wait {
        notes.push(format!(
            "`wait` was shortened to `run.max_wait` ({} s)",
            max_wait.as_secs()
        ));
    }
    if nothing {
        notes.push("no running job in the scope; nothing to wait for".to_owned());
    }
    if waited.timed_out {
        header = header.with("timed_out_wait", Value::Bool(true));
        notes.push(
            "still running after the wait; repeat the call to wait again or read one job with `jobs \"jN\"`"
                .to_owned(),
        );
    }
    if !notes.is_empty() {
        header = header.with("note", Value::Text(notes.join("; ")));
    }
    header
}

/// Value of `until`, `None` when not given.
fn until(args: &BoundArgs) -> Result<Option<Until>> {
    match word(args, "until")? {
        None => Ok(None),
        Some("any_finished") => Ok(Some(Until::AnyFinished)),
        Some("all_finished") => Ok(Some(Until::AllFinished)),
        Some("any_failed") => Ok(Some(Until::AnyFailed)),
        Some("output") => Ok(Some(Until::Output)),
        Some(other) => Err(Error::new(
            ErrorCode::InvalidValue,
            "`jobs` accepts `any_finished`, `all_finished`, `any_failed` or `output` for `until`",
        )
        .with_found(other)),
    }
}

/// `match` needs `until: output`, and `until: output` needs `match`.
fn check_wait_condition(args: &BoundArgs, until: Option<Until>) -> Result<()> {
    let given = pattern(args, "match")?.is_some();
    match (until, given) {
        (Some(Until::Output), false) => Err(Error::new(
            ErrorCode::MissingParam,
            "`until: output` needs `match`, the pattern of the output line to wait for",
        )),
        (other, true) if other != Some(Until::Output) => Err(Error::new(
            ErrorCode::InvalidValue,
            "`match` is used only with `until: output`; add it or remove `match`",
        )
        .with_fix("add `until: output`")),
        _ => Ok(()),
    }
}

/// Record of a job; the field `label` is left out for a job without a label,
/// as every optional field of a record is.
///
/// The output files of a job that another session started are not named:
/// a report of the session `own` points only to the files of its own jobs.
fn job_record(mut job: Job, own: Option<&str>) -> Record {
    if own.is_some_and(|session| {
        job.session.as_deref() != Some(session) && job.session.as_deref() != Some(DISOWNED_SESSION)
    }) {
        job.output_file = None;
        job.stdout_file = None;
        job.stderr_file = None;
    }
    Record::from(job)
}

/// Session whose jobs are shown: the session of the request, or every
/// session with `all_sessions`.
///
/// A request without a session has no session to select by and sees every
/// job, as `history` does.
fn session_scope(args: &BoundArgs, ctx: &ExecCtx) -> Result<Option<String>> {
    if flag(args, "all_sessions")? {
        return Ok(None);
    }
    Ok(ctx.options().session.clone())
}

/// Whether a job started by `owner` is shown in the session `scope`. A job
/// detached with `disown` belongs to every session.
fn in_scope(scope: Option<&str>, owner: Option<&str>) -> bool {
    scope.is_none_or(|session| owner == Some(session) || owner == Some(DISOWNED_SESSION))
}

/// Error for a job of another session: it is not shown without
/// `all_sessions`, and its command line stays hidden.
fn other_session(id: &str) -> Error {
    Error::new(
        ErrorCode::UnknownJob,
        format!("job `{id}` belongs to another session; pass `all_sessions: true` to show it"),
    )
    .with_found(id)
}

/// Returns the requested view of the jobs.
fn view(args: &BoundArgs) -> Result<View> {
    match word(args, "view")?.unwrap_or("status") {
        "status" => Ok(View::Status),
        "output" => Ok(View::Output),
        "result" => Ok(View::Result),
        other => Err(Error::new(
            ErrorCode::InvalidValue,
            "`jobs` accepts `status`, `output` or `result` for `view`",
        )
        .with_found(other)),
    }
}

/// Returns the state filter from the arguments.
fn state_filter(args: &BoundArgs) -> Result<Option<JobState>> {
    match word(args, "state")?.unwrap_or("any") {
        "any" => Ok(None),
        other => other.parse::<JobState>().map(Some).map_err(|_| {
            Error::new(
                ErrorCode::InvalidValue,
                "`jobs` accepts `any` or a job state for `state`",
            )
            .with_found(other)
        }),
    }
}

/// Returns the output view from the arguments.
fn output_view(args: &BoundArgs) -> Result<OutputView> {
    let show = match word(args, "stream")?.unwrap_or("both") {
        "stdout" => ShowMode::Stdout,
        "stderr" => ShowMode::Stderr,
        _ => ShowMode::Both,
    };
    Ok(OutputView {
        show,
        head: count(args, "head")?,
        tail: count(args, "tail")?,
        filter: pattern(args, "filter")?,
        context: count(args, "context")?.unwrap_or(0),
        dedupe: dedupe_mode(args)?,
        ..OutputView::default()
    })
}

/// Argument `dedupe` of type `bool | enum(off|identical|numbers)`; absent is
/// `off`, `true` is `identical`.
fn dedupe_mode(args: &BoundArgs) -> Result<DedupeMode> {
    match args.value("dedupe") {
        None | Some(Value::Null) => Ok(DedupeMode::Off),
        Some(Value::Bool(flag)) => Ok(DedupeMode::from_flag(*flag)),
        Some(Value::Enum(word) | Value::Text(word)) => {
            DedupeMode::from_word(word).ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    "`jobs` accepts `off`, `identical` or `numbers` for `dedupe`",
                )
                .with_found(word.as_str())
            })
        }
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`jobs` expects bool or text for `dedupe`, not {}",
                other.type_name()
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::ArgValue;
    use nurt_contracts::value::Value;

    use super::*;

    /// Builds the bound arguments of the jobs command from the items.
    fn bound(items: Vec<(&str, Value)>) -> BoundArgs {
        let mut args = BoundArgs::new("jobs");
        for (name, value) in items {
            args.insert(name, ArgValue::Value(value), false);
        }
        args
    }

    /// Builds an enumeration value from the word.
    fn word(value: &str) -> Value {
        Value::Enum(value.to_owned())
    }

    /// Covers the case: the view defaults to the status and rejects unknown names.
    #[test]
    fn the_view_defaults_to_the_status_and_rejects_unknown_names() {
        assert_eq!(view(&bound(Vec::new())).unwrap(), View::Status);
        for (name, expected) in [
            ("status", View::Status),
            ("output", View::Output),
            ("result", View::Result),
        ] {
            assert_eq!(view(&bound(vec![("view", word(name))])).unwrap(), expected);
        }
        let error = view(&bound(vec![("view", word("bogus"))])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: the state filter accepts any or a job state.
    #[test]
    fn the_state_filter_accepts_any_or_a_job_state() {
        assert_eq!(state_filter(&bound(Vec::new())).unwrap(), None);
        assert_eq!(
            state_filter(&bound(vec![("state", word("any"))])).unwrap(),
            None
        );
        assert_eq!(
            state_filter(&bound(vec![("state", word("running"))])).unwrap(),
            Some(JobState::Running)
        );
        assert_eq!(
            state_filter(&bound(vec![("state", word("failed"))])).unwrap(),
            Some(JobState::Failed)
        );
        let error = state_filter(&bound(vec![("state", word("bogus"))])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: the output view follows stream head tail filter and dedupe.
    #[test]
    fn the_output_view_follows_stream_head_tail_filter_and_dedupe() {
        let default = output_view(&bound(Vec::new())).unwrap();
        assert_eq!(default.show, ShowMode::Both);
        assert_eq!(
            (default.head, default.tail, default.context),
            (None, None, 0)
        );
        assert_eq!(default.dedupe, DedupeMode::Off);
        assert_eq!(default.filter, None);
        let args = bound(vec![
            ("stream", word("stderr")),
            ("head", Value::Int(3)),
            ("tail", Value::Int(0)),
            ("filter", Value::Text("warn".to_owned())),
            ("context", Value::Int(2)),
            ("dedupe", Value::Bool(true)),
        ]);
        let view = output_view(&args).unwrap();
        assert_eq!(view.show, ShowMode::Stderr);
        assert_eq!((view.head, view.tail, view.context), (Some(3), Some(0), 2));
        assert_eq!(view.filter.as_deref(), Some("warn"));
        assert_eq!(view.dedupe, DedupeMode::Identical);
        let numbers = output_view(&bound(vec![("dedupe", word("numbers"))])).unwrap();
        assert_eq!(numbers.dedupe, DedupeMode::Numbers);
        let bad = output_view(&bound(vec![("dedupe", word("all"))]));
        assert_eq!(bad.unwrap_err().code(), ErrorCode::InvalidValue);
        let stdout = output_view(&bound(vec![("stream", word("stdout"))])).unwrap();
        assert_eq!(stdout.show, ShowMode::Stdout);
    }

    /// Covers the case: the descriptor makes jobs a source without input.
    #[test]
    fn the_descriptor_makes_jobs_a_source_without_input() {
        let descriptor = StageImpl::descriptor(&Jobs::new(crate::api::components()));
        assert_eq!(descriptor.command, "jobs");
        assert!(descriptor.source);
        assert_eq!(descriptor.input, InputKinds::None);
    }

    /// Builds a list value from the texts.
    fn texts(items: &[&str]) -> Value {
        Value::List(
            items
                .iter()
                .map(|item| Value::Text((*item).to_owned()))
                .collect(),
        )
    }

    /// Covers the case: the selection is all one job or a list of jobs.
    #[test]
    fn the_selection_is_all_one_job_or_a_list_of_jobs() {
        assert_eq!(selection(&bound(Vec::new())).unwrap(), Selection::All);
        assert_eq!(
            selection(&bound(vec![("id", Value::Text("j3".to_owned()))])).unwrap(),
            Selection::One("j3".to_owned())
        );
        assert_eq!(
            selection(&bound(vec![("id", texts(&["j1", "j2"]))])).unwrap(),
            Selection::Many(vec!["j1".to_owned(), "j2".to_owned()])
        );
    }

    /// Covers the case: a bad selection is refused.
    #[test]
    fn a_bad_selection_is_refused() {
        let empty = selection(&bound(vec![("id", texts(&[]))])).unwrap_err();
        assert_eq!(empty.code(), ErrorCode::InvalidValue);
        let number = selection(&bound(vec![("id", Value::Int(3))])).unwrap_err();
        assert_eq!(number.code(), ErrorCode::Type);
        let element =
            selection(&bound(vec![("id", Value::List(vec![Value::Int(1)]))])).unwrap_err();
        assert_eq!(element.code(), ErrorCode::Type);
    }

    /// Covers the case: a list of jobs has no output or result view.
    #[test]
    fn a_list_of_jobs_has_no_output_or_result_view() {
        let many = Selection::Many(vec!["j1".to_owned()]);
        let output = bound(vec![("view", word("output"))]);
        let error = reject_list_with_view(&output, &many).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert!(reject_list_with_view(&bound(Vec::new()), &many).is_ok());
        assert!(reject_list_with_view(&output, &Selection::One("j1".to_owned())).is_ok());
    }

    /// Covers the case: the until condition accepts any failed.
    #[test]
    fn the_until_condition_accepts_any_failed() {
        let args = bound(vec![("until", word("any_failed"))]);
        assert_eq!(until(&args).unwrap(), Some(Until::AnyFailed));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
