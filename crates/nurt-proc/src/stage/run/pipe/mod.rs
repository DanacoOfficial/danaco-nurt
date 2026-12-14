// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::pipe
// Responsibility:   `run` with several programs: a byte pipe between external programs and input records written to standard input.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `run` with several programs: a byte pipe between external programs and
//! input records written to standard input.
//!
//! The standard output of each program is the standard input of the next one,
//! the programs run at the same time and the bytes are not kept in a file:
//! see [`engine`]. The result is one `exec` record whose `stages` list every
//! program with its exit code and whose `pipe_status` is the list of the
//! statuses as a shell reports them in `PIPESTATUS`. The exit code of the
//! record is the one of the last program, or with `pipefail` the one of the
//! last program that failed.
//!
//! Records that reach `run` with `input: stdin` are written to the standard
//! input of the first program, one line per record, instead of becoming
//! arguments.

mod engine;
mod record;
mod route;
mod stages;
#[cfg(test)]
mod tests;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::kinds::Implementation;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, ExecCtx, ExternalProgram, RecordStream, StageInput,
    StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};

use std::path::{Path, PathBuf};

use self::route::{ErrorTarget, FileMode, RedirectPlan};
use super::params::{self, Settings};
use super::{LaunchEnv, PlannedLaunch};
use crate::iface::{OutputView, ShowMode, SpawnRequest, StdinSource, TrackMode, TrackSpec};
use crate::jobs::external_effect;
use crate::spawn::ChildEnv;

pub(super) use self::stages::{Form, Programs, programs};

/// Whether the records that reach the stage are written to standard input
/// instead of becoming arguments.
pub(super) fn records_to_stdin(args: &BoundArgs) -> bool {
    matches!(
        args.value("input"),
        Some(Value::Enum(word) | Value::Text(word)) if word == "stdin"
    )
}

/// The input records as lines of text for standard input.
///
/// A line is the field `text` of a record, otherwise its `path`, otherwise
/// its only field.
///
/// # Errors
///
/// Fails with `E_TYPE` for a record without such a field and with `E_LIMIT`
/// when the stream holds more than `limits.max_records` records.
pub(super) fn input_text(input: StageInput<'_>, ctx: &ExecCtx) -> Result<Vec<u8>> {
    let records = input
        .into_records()?
        .checked(ctx)
        .collect_bounded(ctx.limits().max_records)?;
    let mut bytes = Vec::new();
    for record in &records {
        bytes.extend_from_slice(record_line(record)?.as_bytes());
        bytes.push(b'\n');
    }
    Ok(bytes)
}

/// Returns the text of the record as a line.
fn record_line(record: &Record) -> Result<String> {
    let value = ["text", "path"]
        .into_iter()
        .find_map(|name| record.get(name))
        .or_else(|| {
            let mut values = record.fields.values();
            values.next().filter(|_| values.next().is_none())
        });
    match value {
        Some(Value::Text(text) | Value::Path(text) | Value::Enum(text) | Value::Key(text)) => {
            Ok(text.clone())
        }
        Some(Value::Int(number)) => Ok(number.to_string()),
        Some(Value::Number(number)) => Ok(number.to_string()),
        Some(Value::Bool(flag)) => Ok(flag.to_string()),
        _ => Err(Error::new(
            ErrorCode::Type,
            format!(
                "a record of kind `{}` has no `text` or `path` and not one field only; select the field to write with `select`",
                record.kind
            ),
        )),
    }
}

/// Programs of a pipe, for the static check.
pub(super) fn static_programs(args: &BoundArgs, info: &mut StaticInfo) {
    let mut commands: Vec<&Value> = Vec::new();
    if let Some(Value::List(items)) = args.value("command") {
        commands.extend(items.iter().filter(|item| matches!(item, Value::List(_))));
    }
    if let Some(Value::List(maps)) = args.value("pipe") {
        for map in maps {
            if let Value::Map(fields) = map
                && let Some(command) = fields.get("command")
            {
                commands.push(command);
            }
        }
    }
    for command in commands {
        if let Value::List(words) = command
            && let Some(Value::Text(program)) = words.first()
        {
            info.programs.push(ExternalProgram {
                program: program.clone(),
                implementation: Implementation::UserProgram,
            });
        }
    }
    info.waits = true;
}

/// Private state passed from the plan step to the apply step.
pub(super) struct PipePlan {
    programs: Vec<PlannedLaunch>,
    /// The standard error of every program joins the standard output.
    merged: bool,
    pipefail: bool,
    redirect: RedirectPlan,
}

/// The redirections of the call: `stdout`, `stderr`, `tee` and `mode`, with
/// relative paths taken against the working directory.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value that is not a path, with `E_INVALID_VALUE`
/// for an unknown `mode`, and with `E_EXISTS` for `mode: create` when a
/// target exists.
fn redirect_plan(args: &BoundArgs, settings: &Settings) -> Result<RedirectPlan> {
    let base = Some(settings.cwd.as_path());
    let path_of = |name: &str| -> Result<Option<PathBuf>> {
        match args.value(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => params::path_value(name, value, base).map(Some),
        }
    };
    let stdout = path_of("stdout")?;
    let stderr = match args.value("stderr") {
        None | Some(Value::Null) => ErrorTarget::Capture,
        Some(Value::Enum(word)) if word == "stdout" => ErrorTarget::Output,
        Some(value) => ErrorTarget::File(params::path_value("stderr", value, base)?),
    };
    let tee = match args.value("tee") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(items)) => items
            .iter()
            .map(|item| params::path_value("tee", item, base))
            .collect::<Result<Vec<_>>>()?,
        Some(value) => vec![params::path_value("tee", value, base)?],
    };
    let mode = match args.value("mode") {
        None | Some(Value::Null) => None,
        Some(Value::Enum(word) | Value::Text(word)) => {
            Some(FileMode::from_word(word).ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    format!("`mode` does not accept `{word}`; use create, overwrite or append"),
                )
            })?)
        }
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`mode` takes create, overwrite or append, found {}",
                    other.type_name()
                ),
            ));
        }
    };
    let plan = RedirectPlan {
        stdout,
        stderr,
        tee,
        mode,
    };
    if plan.mode == Some(FileMode::Create)
        && let Some(path) = plan.paths().into_iter().find(|path| path.exists())
    {
        return Err(Error::new(
            ErrorCode::Exists,
            format!("{} exists and `mode` is create", path.display()),
        )
        .with_fix("mode: overwrite  or  mode: append"));
    }
    Ok(plan)
}

/// Whether the call asks for a redirection.
pub(super) fn redirects(args: &BoundArgs) -> bool {
    ["stdout", "stderr", "tee"]
        .into_iter()
        .any(|name| args.is_given(name))
}

/// Plans a pipe.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` for a parameter that applies to one program
/// only (`wait`, `background`, `retry`, `batch`, `shell`), with `E_ARG` for
/// `stdin` together with `input: stdin`, and with the errors of the
/// parameters of every program.
pub(super) fn plan(
    programs: &Programs,
    stdin_text: Option<Vec<u8>>,
    input: &StageInput<'_>,
    ctx: &ExecCtx,
) -> Result<EffectPlan> {
    if !input.is_none() {
        return Err(Error::new(
            ErrorCode::Type,
            "a pipe takes input records only as standard input of its first program",
        )
        .with_fix("add `input: stdin`"));
    }
    let Some(first) = programs.args.first() else {
        return Err(Error::new(
            ErrorCode::Internal,
            "a pipe has no program arguments",
        ));
    };
    for name in [
        "as_file",
        "as_sink",
        "wait",
        "background",
        "retry",
        "batch",
        "shell",
        "parallel",
        "bail",
    ] {
        if first.is_given(name) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`{name}` does not apply to a pipe of programs: a pipe runs in the foreground until its programs end or `timeout` ends them"
                ),
            )
            .with_fix(format!("remove `{name}`")));
        }
    }
    if stdin_text.is_some() && first.is_given("stdin") {
        return Err(Error::new(
            ErrorCode::Arg,
            "`stdin` and `input: stdin` both give the input of the first program",
        )
        .with_fix("remove `stdin`, or remove `input: stdin`"));
    }
    let pipefail = matches!(first.value("pipefail"), Some(Value::Bool(true)));
    let classifier = super::effect_classifier(ctx)?;
    let mut launches = Vec::with_capacity(programs.args.len());
    let mut settings_of: Vec<Settings> = Vec::with_capacity(programs.args.len());
    let mut merged = false;
    let redirect = redirect_plan(first, &params::read(first, ctx)?)?;
    let last = programs.args.len() - 1;
    for (index, args) in programs.args.iter().enumerate() {
        ctx.checkpoint()?;
        let mut settings = params::read(args, ctx)?;
        if index == 0 {
            if let Some(bytes) = &stdin_text {
                settings.stdin = StdinSource::Bytes(bytes.clone());
            }
            merged = programs.form == Form::Lists && settings.merge_stderr;
        } else {
            settings.stdin = StdinSource::Null;
        }
        if programs.form == Form::Lists {
            settings.merge_stderr = false;
        }
        if index == last && redirect.stderr == ErrorTarget::Output {
            settings.merge_stderr = true;
        }
        if index == 0 {
            let paths = redirect.paths();
            settings.track.preserve.extend(paths.iter().cloned());
            for path in paths {
                if !settings.track.watch.iter().any(|dir| path.starts_with(dir)) {
                    settings.track.watch.push(path);
                }
            }
        }
        let command = params::command(args, None, ctx)?;
        let env = ChildEnv::build(
            settings.platform,
            ctx.host().env_vars(),
            settings.inherit,
            super::env_defaults(ctx),
            &super::env_changes(ctx, &settings)?,
        )?;
        let env = LaunchEnv::new(env);
        launches.push(super::plan_launch(
            ctx,
            &settings,
            &env,
            &classifier,
            false,
            index,
            command,
            Vec::new(),
        )?);
        settings_of.push(settings);
    }
    let mut plan = EffectPlan::new();
    plan.preview = launches
        .iter()
        .zip(&settings_of)
        .map(|(launch, settings)| {
            super::preview(launch, settings, false)
                .with("stage", Value::from(launch.no))
                .with(
                    "pipe_stages",
                    Value::from(u64::try_from(launches.len()).unwrap_or(u64::MAX)),
                )
        })
        .collect();
    Ok(plan.with_state(PipePlan {
        programs: launches,
        merged,
        pipefail,
        redirect,
    }))
}

/// Runs one program with its standard output written to `path` and returns
/// its status; the program has no input and its changes are not detected.
///
/// # Errors
///
/// Fails with the errors of the engine, for example when the program cannot be
/// started or the file cannot be written.
pub(super) fn run_into_file(
    ctx: &ExecCtx,
    spawn: SpawnRequest,
    path: &Path,
    tx: &mut dyn MutationTx,
) -> Result<i64> {
    let components = crate::api::components();
    let redirect = RedirectPlan {
        stdout: Some(path.to_path_buf()),
        stderr: ErrorTarget::Capture,
        tee: Vec::new(),
        mode: Some(FileMode::Overwrite),
    };
    let view = OutputView {
        show: ShowMode::None,
        ..OutputView::default()
    };
    let track = TrackSpec {
        mode: TrackMode::None,
        ..TrackSpec::default()
    };
    let requests = [spawn];
    let job = engine::Job {
        requests: &requests,
        merged: false,
        view: &view,
        track: &track,
        pipefail: false,
        redirect: &redirect,
    };
    let finished = engine::run(ctx, &components, &job, tx)?;
    Ok(finished
        .stages
        .first()
        .map_or(0, |stage| engine::status(&stage.end)))
}

/// Runs a planned pipe.
///
/// # Errors
///
/// Fails with the errors of the engine and with the error of a program that a
/// limit or the cancellation ended; that error carries the `exec` record.
pub(super) fn apply<'a>(
    plan: &PipePlan,
    ctx: &ExecCtx,
    tx: &mut dyn MutationTx,
) -> Result<EffectOutcome<'a>> {
    let components = crate::api::components();
    let requests: Vec<_> = plan
        .programs
        .iter()
        .map(|launch| launch.request.spawn.clone())
        .collect();
    let Some(first_program) = plan.programs.first() else {
        return Err(Error::new(ErrorCode::Internal, "a pipe has no programs"));
    };
    let first = &first_program.request;
    let job = engine::Job {
        requests: &requests,
        merged: plan.merged,
        view: &first.view,
        track: &first.track,
        pipefail: plan.pipefail,
        redirect: &plan.redirect,
    };
    let finished = engine::run(ctx, &components, &job, tx)?;
    let built = record::build(plan, &finished)?;
    if let Some(error) = built.error {
        return Err(error);
    }
    crate::continuation::offer(ctx, &finished.output);
    let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(Record::from(
        built.exec,
    ))));
    outcome.changes = finished.track.changes.clone();
    outcome.notable = built.notes;
    outcome.irreversible = plan
        .programs
        .iter()
        .filter_map(|launch| external_effect(&launch.request))
        .collect();
    Ok(outcome)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
