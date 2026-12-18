// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::project_check
// Responsibility:   The `project.check` command: format, build, lint and test of a project with one verdict.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `project.check` command.
//!
//! The command plans the steps of the project from the rule table, runs them
//! in order through the mechanisms of `analyze.format`, `analyze.check` and
//! `test.run` and through a build program, and returns one verdict. When the
//! waiting time ends before the steps do, the rest of the check continues as
//! one background job whose final record is the same verdict.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::iface::{EntryKind, verify_store};
use crate::project::plan::{CustomStep, Plan, PlanRequest, build};
use crate::project::rules::StepName;
use crate::project::run::{Progress, finalize, latest_check, run_from};
use crate::project::spec::{CheckSpec, Options};
use crate::stage::analyze::{base_dir, bool_arg, count_arg, list_arg, text_arg};

/// Default time limit of one step.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// Default time to wait before the check continues as a job.
const DEFAULT_WAIT: Duration = Duration::from_secs(120);

/// Default number of diagnostics listed in the verdict.
const DEFAULT_FAILURES: usize = 10;

/// Default number of message lines per failed test.
const DEFAULT_MESSAGE_LINES: usize = 5;

/// Value of `wait` that waits until the steps end.
const FOREVER: &str = "forever";

/// Stage of `project.check`.
pub(crate) struct ProjectCheck;

/// What the plan hands to the application.
struct Prepared {
    dir: PathBuf,
    plan: Plan,
    options: Options,
    wait: Option<Duration>,
    since_last: bool,
}

impl StageImpl for ProjectCheck {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "project.check".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// Stages of the project commands.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(ProjectCheck)]
}

/// Creates the error of an argument of the wrong type.
fn type_error(name: &str, expected: &str) -> Error {
    Error::new(
        ErrorCode::Type,
        format!("`project.check` expects {expected} for `{name}`"),
    )
}

/// Returns the directory of the project.
fn directory(ctx: &ExecCtx, args: &BoundArgs) -> Result<PathBuf> {
    match args.value("path") {
        None | Some(Value::Null) => base_dir(ctx),
        Some(Value::Path(path) | Value::Text(path)) => Ok(PathBuf::from(path)),
        Some(_) => Err(type_error("path", "a path")),
    }
}

/// Returns the duration argument or its default.
fn duration(args: &BoundArgs, name: &str, default: Duration) -> Result<Duration> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Duration(value)) => value
            .to_std()
            .ok_or_else(|| type_error(name, "a duration that is not negative")),
        Some(_) => Err(type_error(name, "a duration")),
    }
}

/// Waiting time: a duration, or `forever`, which is `None`.
fn wait(args: &BoundArgs) -> Result<Option<Duration>> {
    match args.value("wait") {
        Some(Value::Enum(word) | Value::Text(word)) if word == FOREVER => Ok(None),
        _ => duration(args, "wait", DEFAULT_WAIT).map(Some),
    }
}

/// Returns the step with the name.
fn step_named(word: &str) -> Result<StepName> {
    StepName::from_name(word).ok_or_else(|| {
        Error::new(ErrorCode::UnknownValue, format!("unknown step `{word}`"))
            .with_fix("steps: [format, build, lint, test]")
    })
}

/// Returns the steps requested by the arguments.
fn steps(args: &BoundArgs) -> Result<Vec<StepName>> {
    list_arg(args, "steps")
        .iter()
        .map(|word| step_named(word))
        .collect()
}

/// Command of the step named `name` from the list of words in `value`.
fn command_of(name: &str, value: &Value) -> Result<Vec<String>> {
    let Value::List(items) = value else {
        return Err(type_error("commands", "a map of lists of text"));
    };
    let argv: Vec<String> = items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| type_error("commands", "a map of lists of text"))
        })
        .collect::<Result<_>>()?;
    if argv.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!("the command of the step `{name}` is empty"),
        )
        .with_fix(format!(
            "commands: {{{name}: [\"<program>\", \"<argument>\"]}}"
        )));
    }
    Ok(argv)
}

/// Commands of a call: those of the steps of the table by step, and the steps
/// of the call.
type CallCommands = (BTreeMap<StepName, Vec<String>>, Vec<CustomStep>);

/// Commands of the call: those of the steps of the table (`format`, `build`,
/// `lint`, `test`) by step, and the others, the steps of the call, in the order
/// in which the call writes them.
fn commands(args: &BoundArgs) -> Result<CallCommands> {
    let mut table = BTreeMap::new();
    let mut custom = Vec::new();
    match args.value("commands") {
        None | Some(Value::Null) => {}
        Some(Value::Map(fields)) => {
            for (name, value) in fields.iter() {
                let argv = command_of(name, value)?;
                match StepName::from_name(name) {
                    Some(step) => {
                        table.insert(step, argv);
                    }
                    None => custom.push((name.to_owned(), argv)),
                }
            }
        }
        Some(_) => return Err(type_error("commands", "a map of lists of text")),
    }
    Ok((table, custom))
}

/// Returns whether the check stops on the first failure.
fn stop_on(args: &BoundArgs) -> Result<bool> {
    match text_arg(args, "stop_on").as_deref() {
        None | Some("first_failure") => Ok(false),
        Some("never") => Ok(true),
        Some(other) => Err(Error::new(
            ErrorCode::UnknownValue,
            format!("unknown value `{other}` of `stop_on`"),
        )
        .with_fix("stop_on: first_failure")),
    }
}

/// Returns whether the check runs only after the last run.
fn since_last(args: &BoundArgs) -> Result<bool> {
    match text_arg(args, "since").as_deref() {
        None | Some("last") => Ok(true),
        Some("none") => Ok(false),
        Some(other) => Err(Error::new(
            ErrorCode::UnknownValue,
            format!("unknown value `{other}` of `since`"),
        )
        .with_fix("since: last")),
    }
}

/// Plans the check of the call: the directory, the steps of the table and of
/// the call, the options, the waiting time and the comparison with the last check.
fn prepare(ctx: &ExecCtx, args: &BoundArgs) -> Result<Prepared> {
    let dir = directory(ctx, args)?;
    let (table, custom) = commands(args)?;
    let plan = build(&PlanRequest {
        dir: &dir,
        steps: &steps(args)?,
        commands: &table,
        custom: &custom,
    })?;
    let timeout = duration(args, "timeout", DEFAULT_TIMEOUT)?;
    let options = Options {
        never_stop: stop_on(args)?,
        changed_only: bool_arg(args, "changed_only", false),
        timeout_ms: u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX),
        failures: count_arg(args, "failures", DEFAULT_FAILURES),
        message_lines: count_arg(args, "message_lines", DEFAULT_MESSAGE_LINES),
    };
    Ok(Prepared {
        dir,
        plan,
        options,
        wait: wait(args)?,
        since_last: since_last(args)?,
    })
}

/// Returns the record that previews the plan.
fn preview(prepared: &Prepared) -> Record {
    let lines = prepared.plan.steps.iter().map(|step| {
        let how = match (&step.skip, step.command()) {
            (Some(reason), _) => format!("skipped: {reason}"),
            (None, Some(command)) => command.join(" "),
            (None, None) => "built in".to_owned(),
        };
        Value::Text(format!("{}: {how}", step.name))
    });
    Record::new(RecordKind::Map)
        .with("project", Value::Text(prepared.plan.project.clone()))
        .with(
            "cwd",
            Value::Path(prepared.dir.to_string_lossy().into_owned()),
        )
        .with("steps", Value::List(lines.collect()))
}

impl EffectStage for ProjectCheck {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let prepared = prepare(ctx, args)?;
        let mut plan = EffectPlan::new();
        plan.preview.push(preview(&prepared));
        Ok(plan.with_state(prepared))
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let prepared = plan.take_state::<Prepared>().ok_or_else(|| {
            Error::new(
                ErrorCode::Internal,
                "the project check has no prepared state",
            )
        })?;
        let dir = prepared.dir.to_string_lossy().into_owned();
        let mut spec = CheckSpec {
            id: verify_store().next_id(ctx, EntryKind::Check)?,
            baseline: if prepared.since_last {
                latest_check(ctx, &dir)
            } else {
                None
            },
            dir,
            plan: prepared.plan,
            options: prepared.options,
            started_ns: i64::try_from(ctx.clock().now().0).unwrap_or(0),
            done: Vec::new(),
        };
        match run_from(ctx, &mut spec, 0, prepared.wait)? {
            Progress::Done => {
                let verdict = finalize(ctx, &spec)?;
                let steps = verdict.steps.into_iter().map(Record::from).collect();
                let output = StageOutput::records(RecordStream::from_records(steps))
                    .with_header(Record::from(verdict.header));
                Ok(EffectOutcome::new(output))
            }
            Progress::Pending(job) => {
                let output = StageOutput::records(RecordStream::once(Record::from(*job)));
                let mut outcome = EffectOutcome::new(output);
                outcome.detached = true;
                Ok(outcome)
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
