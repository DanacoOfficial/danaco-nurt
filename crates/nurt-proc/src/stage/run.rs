// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run
// Responsibility:   The `run` command and tool runs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `run` command and tool runs.
//!
//! The plan step resolves the program, builds the environment and the start
//! request of every process without starting anything; a preview ends there
//! and shows the program, the arguments as the program receives them, the
//! working directory and the names of the variables set. The apply step hands
//! each request to the run host, which detects file changes, starts the
//! program, keeps its output and records the changes in the log. A
//! single run that outlives its `wait` continues in the background and
//! yields a `job` record; a run over input records waits for every batch and
//! yields one `exec` record with the batches.

mod coproc;
mod line;
mod named;
mod params;
mod pipe;
mod record;
mod replace;
mod retry;
mod substitution;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::Job;
use nurt_contracts::report::{Irreversible, IrreversibleEntry, Notable, NotableEntry};
use nurt_contracts::services::EnvVar;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::api::{ToolKind, ToolOutcome, ToolResult, ToolRun};
use crate::classify::EffectClassifier;
use crate::continuation;
use crate::iface::{
    OutputView, PreparedScan, Priority, ProcessLimits, RunHost, RunKind, RunRequest, RunResult,
    RunWait, ShowMode, StdinSource, TerminalUse, TrackMode, TrackSpec,
};
use crate::jobs::{exec_record, external_effect};
use crate::spawn::{self, ChildEnv, InheritEnv, Platform, batch};
use crate::terminal;

use self::params::{Settings, Shell};
pub(crate) use self::record::limit_error;
use self::record::{BatchRun, LaunchInfo};

/// Stages of the run group implemented here.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    let mut stages: Vec<Arc<dyn StageImpl>> = vec![Arc::new(RunStage::default())];
    stages.extend(replace::stages());
    stages
}

/// The `run` command.
#[derive(Default)]
pub(crate) struct RunStage {
    host: Option<Arc<dyn RunHost>>,
}

impl RunStage {
    /// Stage that hands its runs to `host` instead of the run host of the
    /// context.
    #[cfg(test)]
    pub(crate) fn with_host(host: Arc<dyn RunHost>) -> Self {
        Self { host: Some(host) }
    }

    /// Returns the run host of the stage or the default host of the context.
    fn host(&self, ctx: &ExecCtx) -> Arc<dyn RunHost> {
        self.host
            .clone()
            .unwrap_or_else(|| crate::api::run_host(ctx))
    }
}

/// One process of a planned run.
struct PlannedLaunch {
    /// Batch number, from 1.
    no: u64,
    /// Arguments taken from the input records.
    args: Vec<String>,
    /// Arguments as the program receives them.
    argv: Vec<String>,
    info: LaunchInfo,
    request: RunRequest,
    /// Paths named in the command line that a program which removes or
    /// overwrites them may change and that no watch records.
    unrecorded: Vec<std::path::PathBuf>,
}

/// Private state passed from the plan step to the apply step.
struct RunPlan {
    /// Command of the `exec` record of a run over input records.
    command: Vec<String>,
    launches: Vec<PlannedLaunch>,
    /// The stage received input records.
    batched: bool,
    wait: Option<Duration>,
    parallel: usize,
    bail: bool,
    retry: retry::Policy,
    /// Programs whose output files become arguments of the program.
    files: Vec<substitution::Substitution>,
    /// Programs that read the files the program writes, after it ended.
    sinks: Vec<substitution::Sink>,
}

impl StageImpl for RunStage {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "run".to_owned(),
            source: true,
            input: InputKinds::Any,
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let expanded = line::expand(args)?;
        let args = expanded.as_ref().unwrap_or(args);
        let mut info = params::static_info(args, ctx)?;
        if pipe::programs(args)?.is_some() {
            pipe::static_programs(args, &mut info);
        }
        Ok(info)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for RunStage {
    /// Plans the run of the program for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let expanded = line::expand(args)?;
        let args = expanded.as_ref().unwrap_or(args);
        let mut settings = params::read(args, ctx)?;
        spawn::check_cwd(&settings.cwd)?;
        if coproc::requested(args) {
            return coproc::plan(args, &input, ctx, &settings);
        }
        let (input, stdin_text) = if pipe::records_to_stdin(args) && !input.is_none() {
            (StageInput::none(), Some(pipe::input_text(input, ctx)?))
        } else {
            (input, None)
        };
        if let Some(programs) = pipe::programs(args)? {
            return pipe::plan(&programs, stdin_text, &input, ctx);
        }
        if let Some(bytes) = stdin_text {
            if args.is_given("stdin") {
                return Err(Error::new(
                    ErrorCode::Arg,
                    "`stdin` and `input: stdin` both give the input of the program",
                )
                .with_fix("remove `stdin`, or remove `input: stdin`"));
            }
            settings.stdin = StdinSource::Bytes(bytes);
        }
        let batched = !input.is_none();
        if batched && settings.retry.retries > 0 {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`retry` applies to a single run; a run over input records cannot repeat its batches",
            )
            .with_fix("remove `retry`, or give the command without input records"));
        }
        if batched && settings.terminal == Some(true) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`terminal: true` gives one program a terminal; a run over input records cannot have one",
            )
            .with_fix("remove `terminal`, or give the command without input records"));
        }
        if batched && settings.shell != params::Shell::None {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`shell` runs one line of the shell; a run over input records cannot use it",
            )
            .with_fix("remove `shell`, or give the line without input records"));
        }
        let (mut command, mut processes) = processes(args, input, ctx, &settings)?;
        if settings.shell != params::Shell::None {
            let argv = resolve_shell(ctx, &settings, &command)?;
            command = argv.clone();
            processes = vec![(argv, Vec::new())];
        }
        let env = ChildEnv::build(
            settings.platform,
            ctx.host().env_vars(),
            settings.inherit,
            env_defaults(ctx),
            &env_changes(ctx, &settings)?,
        )?;
        let env = LaunchEnv::new(env);
        let classifier = effect_classifier(ctx)?;
        let mut launches = Vec::with_capacity(processes.len());
        for (index, (command, batch_args)) in processes.into_iter().enumerate() {
            ctx.checkpoint()?;
            launches.push(plan_launch(
                ctx,
                &settings,
                &env,
                &classifier,
                batched,
                index,
                command,
                batch_args,
            )?);
        }
        let files = substitution::plan(args, ctx, &settings, &env, &classifier, launches.len())?;
        let sinks = substitution::plan_sinks(
            args,
            ctx,
            &settings,
            &env,
            &classifier,
            launches.len() + files.len(),
        )?;
        if batched && !(files.is_empty() && sinks.is_empty()) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`as_file` and `as_sink` give one set of files to one program; a run over input records cannot use them",
            )
            .with_fix("remove `as_file` and `as_sink`, or give the command without input records"));
        }
        if !sinks.is_empty() && matches!(args.value("background"), Some(Value::Bool(true))) {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`as_sink` starts its programs after the main program ended, so the main program cannot run in the background",
            )
            .with_fix("remove `background`"));
        }
        // A file that a sink reads is complete only when the program ended, so
        // the program is waited for, and the files the sinks write are changes
        // of the run.
        let wait = if sinks.is_empty() {
            settings.wait
        } else {
            None
        };
        for path in sinks.iter().filter_map(|sink| sink.stdout.clone()) {
            if let Some(first) = launches.first_mut() {
                first.request.track.preserve.push(path.clone());
                if !first
                    .request
                    .track
                    .watch
                    .iter()
                    .any(|dir| path.starts_with(dir))
                {
                    first.request.track.watch.push(path);
                }
            }
        }
        let attached = launches
            .iter()
            .any(|launch| launch.request.spawn.terminal == TerminalUse::Attach);
        let mut plan = EffectPlan::new();
        plan.preview = launches
            .iter()
            .map(|launch| preview(launch, &settings, batched))
            .collect();
        plan.bulk = launches.len() > 1;
        // A program that the catalog marks as an external, irreversible effect
        // is announced in the plan, so that the zones of risk judge it before
        // it starts and not only report it afterwards.
        for entry in launches
            .iter()
            .filter_map(|launch| external_effect(&launch.request))
        {
            if !plan.irreversible.contains(&entry) {
                plan.irreversible.push(entry);
            }
        }
        let platform = settings.platform;
        for launch in &launches {
            if launch.unrecorded.is_empty() {
                continue;
            }
            plan.irreversible
                .push(unrecorded_entry(&launch.unrecorded, platform));
        }
        Ok(plan.with_state(RunPlan {
            command,
            launches,
            batched,
            wait: if attached { None } else { wait },
            parallel: settings.parallel,
            bail: settings.bail,
            retry: settings.retry.clone(),
            files,
            sinks,
        }))
    }

    /// Applies the planned run and returns the results.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        if let Some(coproc) = plan.take_state::<coproc::Plan>() {
            return coproc::apply(&coproc, ctx, tx);
        }
        if let Some(pipe) = plan.take_state::<pipe::PipePlan>() {
            return pipe::apply(&pipe, ctx, tx);
        }
        let mut state = plan.take_state::<RunPlan>().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                "the plan of `run` holds no processes; plan the stage again",
            )
        })?;
        let host = self.host(ctx);
        if state.batched {
            run_batches(host.as_ref(), ctx, &state)
        } else {
            let mut files = match state.launches.first_mut() {
                Some(launch) => substitution::apply(ctx, &state.files, launch, tx)?,
                None => substitution::Files::default(),
            };
            let sink_paths = match state.launches.first_mut() {
                Some(launch) => substitution::prepare_sinks(ctx, &state.sinks, launch, &mut files)?,
                None => Vec::new(),
            };
            let sinks = std::mem::take(&mut state.sinks);
            let outcome = run_single(host.as_ref(), ctx, state, tx)?;
            substitution::run_sinks(ctx, &sinks, &sink_paths, &mut files, tx)?;
            Ok(outcome)
        }
    }
}

/// Entry of the plan for a program that removes or overwrites paths outside the
/// watched directories that are too large or protected to be recorded: the
/// report marks the call irreversible, because `undo` cannot bring the change
/// back. The paths are listed in the form of the language, with `/`.
fn unrecorded_entry(paths: &[std::path::PathBuf], platform: Platform) -> IrreversibleEntry {
    let listed: Vec<String> = paths
        .iter()
        .take(UNRECORDED_LISTED)
        .map(|path| spawn::record_path(path, platform).into_string())
        .collect();
    IrreversibleEntry {
        count: u64::try_from(paths.len()).ok(),
        detail: Some(format!(
            "the program changes {} outside the watched directories, which are too large or protected to be recorded: the change is not saved and `undo` cannot bring it back",
            listed.join(", ")
        )),
        ..IrreversibleEntry::new(Irreversible::PreviousContentNotKept)
    }
}

/// Number of paths that the entry of an unrecorded change lists.
const UNRECORDED_LISTED: usize = 5;

/// What the preview of a run says about the files outside `watch`.
const OUTSIDE_WATCH: &str =
    "changes made by the program outside `watch` are not recorded and cannot be undone";

/// Classifier of external effects with the patterns of
/// `run.irreversible_patterns`.
fn effect_classifier(ctx: &ExecCtx) -> Result<EffectClassifier> {
    EffectClassifier::with_patterns(&ctx.config().run.irreversible_patterns)
}

/// Rules of the external effect table matched by `command`.
fn effects_of(classifier: &EffectClassifier, command: &[String]) -> Vec<String> {
    classifier
        .classify(command)
        .into_iter()
        .map(|found| found.rule)
        .collect()
}

/// Changes of the environment of a program of this call: the state of the
/// session, then the variables of the call.
fn env_changes(ctx: &ExecCtx, settings: &Settings) -> Result<Vec<EnvVar>> {
    session_changes(
        ctx,
        settings.platform,
        matches!(settings.inherit, InheritEnv::All),
        &settings.env,
    )
}

/// The variables and the virtual environment of the state of the session of
/// `ctx`, then `given`, which has precedence. A call without a session or
/// without state gives `given` alone.
fn session_changes(
    ctx: &ExecCtx,
    platform: Platform,
    inherit: bool,
    given: &[EnvVar],
) -> Result<Vec<EnvVar>> {
    let Some((dir, id)) = ctx.state_dir().zip(ctx.options().session.as_deref()) else {
        return Ok(given.to_vec());
    };
    let state = crate::session_state::load(dir, id);
    if state.is_empty() {
        return Ok(given.to_vec());
    }
    let inherited = if inherit {
        ctx.host()
            .env_vars()
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
            .map(|(_, value)| value)
    } else {
        None
    };
    let mut changes = state.env_changes(platform, inherited.as_deref());
    changes.extend_from_slice(given);
    Ok(changes)
}

/// Variables of `run.env_defaults`, in order.
fn env_defaults(ctx: &ExecCtx) -> impl Iterator<Item = (&str, &str)> {
    ctx.config()
        .run
        .env_defaults
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
}

/// Command of the result and the processes of a stage: one without input,
/// otherwise one per batch of input records, or one per record when the
/// command depends on the record.
#[allow(
    clippy::type_complexity,
    reason = "pairs of a command and its batch arguments are used only here"
)]
/// Returns the processes that the run starts for the input.
fn processes(
    args: &BoundArgs,
    input: StageInput<'_>,
    ctx: &ExecCtx,
    settings: &Settings,
) -> Result<(Vec<String>, Vec<(Vec<String>, Vec<String>)>)> {
    if input.is_none() {
        let command = if settings.shell == Shell::None {
            params::command(args, None, ctx)?
        } else {
            params::shell_line(args, ctx)?
        };
        return Ok((command.clone(), vec![(command, Vec::new())]));
    }
    let records = input
        .into_records()?
        .checked(ctx)
        .collect_bounded(ctx.limits().max_records)?;
    if args.expr("command").is_some() {
        let processes = records
            .iter()
            .map(|record| {
                let command = params::command(args, Some(record), ctx)?;
                let rest = command.get(1..).unwrap_or_default().to_vec();
                Ok((command, rest))
            })
            .collect::<Result<Vec<_>>>()?;
        let command = processes
            .first()
            .map(|(command, _)| command.clone())
            .unwrap_or_default();
        return Ok((command, processes));
    }
    let base = params::command(args, None, ctx)?;
    let arguments = records
        .iter()
        .map(params::record_argument)
        .collect::<Result<Vec<_>>>()?;
    let processes = batch::split(&arguments, settings.batch.unwrap_or(1))
        .into_iter()
        .map(|chunk| {
            let mut command = base.clone();
            command.extend(chunk.iter().cloned());
            (command, chunk)
        })
        .collect();
    Ok((base, processes))
}

/// Environment of a run: the one the programs are resolved with and the one
/// every request carries, which all batches share instead of copying.
struct LaunchEnv {
    child: ChildEnv,
    shared: Arc<[(OsString, OsString)]>,
}

impl LaunchEnv {
    /// Creates the launch environment from the environment of the child.
    fn new(child: ChildEnv) -> Self {
        let shared = child.shared_vars();
        Self { child, shared }
    }
}

/// Whether the environment of the program names an editor, so that a program
/// that starts one needs no terminal.
fn names_an_editor(env: &[(OsString, OsString)]) -> bool {
    const EDITORS: [&str; 4] = ["GIT_EDITOR", "GIT_SEQUENCE_EDITOR", "EDITOR", "VISUAL"];
    env.iter().any(|(name, value)| {
        !value.is_empty()
            && name.to_str().is_some_and(|name| {
                EDITORS
                    .iter()
                    .any(|editor| name.eq_ignore_ascii_case(editor))
            })
    })
}

#[allow(
    clippy::too_many_arguments,
    reason = "the plan of one process takes the whole context of the stage"
)]
/// Plans the launch of the program from the settings and the environment.
fn plan_launch(
    ctx: &ExecCtx,
    settings: &Settings,
    env: &LaunchEnv,
    classifier: &EffectClassifier,
    batched: bool,
    index: usize,
    command: Vec<String>,
    batch_args: Vec<String>,
) -> Result<PlannedLaunch> {
    let launch = spawn::prepare_launch(&command, &settings.cwd, &env.child)?;
    let terminal = terminal::decide(
        &command,
        terminal::Offer {
            requested: settings.terminal,
            has_answers: !settings.answers.is_empty(),
            interactive_session: !batched && terminal::session_is_interactive(),
            editor_in_environment: names_an_editor(&env.shared),
            stdin: &settings.stdin,
        },
    )?;
    let mut limits = settings.limits.clone();
    if terminal == TerminalUse::Attach {
        // The user sees the program; silence is not a stall.
        limits.idle_timeout = None;
    }
    let info = LaunchInfo {
        command: command.clone(),
        program: launch.program.clone(),
        cwd: settings.cwd.clone(),
        launcher: launch.launcher,
        env_keys: settings.env_keys(),
        platform: settings.platform,
        timeout: settings.limits.timeout,
        idle_timeout: settings.limits.idle_timeout,
    };
    let external_effect = effects_of(classifier, &command);
    let mut spawn = launch.request(
        &settings.cwd,
        Arc::clone(&env.shared),
        settings.stdin.clone(),
        settings.merge_stderr || terminal != TerminalUse::None,
        limits,
        terminal,
        settings.answers.clone(),
    );
    spawn.descriptors.clone_from(&settings.descriptors);
    let outside = named::outside(&command, &settings.cwd, &settings.track.watch);
    let unrecorded = if outside.unrecorded_destruction(&command) {
        outside.skipped.clone()
    } else {
        Vec::new()
    };
    let mut track = settings.track.clone();
    track.preserve.extend(outside.tracked.iter().cloned());
    track.watch.extend(outside.tracked);
    let request = RunRequest {
        command,
        program: launch.program.clone(),
        env_keys: settings.env_keys(),
        spawn,
        track,
        view: settings.view.clone(),
        kind: RunKind::Run,
        label: settings.label.clone(),
        description: settings.description.clone(),
        session: ctx.options().session.clone(),
        retry_of: None,
        external_effect,
        finish_data: None,
    };
    Ok(PlannedLaunch {
        no: u64::try_from(index).map_or(u64::MAX, |index| index + 1),
        args: batch_args,
        argv: launch.argv(),
        info,
        request,
        unrecorded,
    })
}

/// Command line that runs the shell line `given` with the shell of the
/// settings.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when `command` is not one text and with
/// `E_PROGRAM_NOT_FOUND` when no program of the shell exists; the fix names
/// a shell that exists.
fn resolve_shell(ctx: &ExecCtx, settings: &Settings, given: &[String]) -> Result<Vec<String>> {
    let [line] = given else {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "with `shell` the `command` is one text, the line of the shell",
        )
        .with_fix(format!(
            "run [\"line of the shell\"] shell: {}",
            settings.shell.name()
        )));
    };
    let env = ChildEnv::build(
        settings.platform,
        ctx.host().env_vars(),
        settings.inherit,
        env_defaults(ctx),
        &env_changes(ctx, settings)?,
    )?;
    let find = |shell: Shell| {
        shell.programs().iter().copied().find(|program| {
            spawn::prepare_launch(&[(*program).to_owned()], &settings.cwd, &env).is_ok()
        })
    };
    if let Some(program) = find(settings.shell) {
        return Ok(settings.shell.argv(program, line));
    }
    let available: Vec<&str> = Shell::ALL
        .into_iter()
        .filter(|shell| find(*shell).is_some())
        .map(Shell::name)
        .collect();
    let wanted = settings.shell.name();
    let error = Error::new(
        ErrorCode::ProgramNotFound,
        format!(
            "the shell `{wanted}` is not installed; shells found: {}",
            if available.is_empty() {
                "none".to_owned()
            } else {
                available.join(", ")
            }
        ),
    )
    .with_found(wanted);
    Err(match available.first() {
        Some(first) => error.with_fix(format!(
            "run [{}] cwd: {} shell: {first}",
            spawn::text_literal(line),
            spawn::text_literal(&settings.cwd.to_string_lossy()),
        )),
        None => error,
    })
}

/// Builds a list value from the texts.
fn texts(items: &[String]) -> Value {
    Value::List(items.iter().map(|item| Value::Text(item.clone())).collect())
}

/// Returns the name of the track mode.
fn track_mode_name(mode: TrackMode) -> &'static str {
    match mode {
        TrackMode::Auto => "auto",
        TrackMode::Scan => "scan",
        TrackMode::Events => "events",
        TrackMode::None => "none",
    }
}

/// Record shown by a preview for one process.
fn preview(launch: &PlannedLaunch, settings: &Settings, batched: bool) -> Record {
    let platform = settings.platform;
    let info = &launch.info;
    let stdin = match &settings.stdin {
        StdinSource::Null => "none",
        StdinSource::Bytes(_) => "text",
        StdinSource::File(_) => "file",
        StdinSource::Feed(_) => "pipe",
    };
    let wait = match settings.wait {
        Some(wait) => Value::Duration(record::duration(wait)),
        None => Value::Enum("forever".to_owned()),
    };
    let timeout = settings.limits.timeout.map_or(Value::Null, |timeout| {
        Value::Duration(record::duration(timeout))
    });
    let inherit = match settings.inherit {
        InheritEnv::All => "all",
        InheritEnv::None => "none",
    };
    let mut preview = Record::new(RecordKind::Map)
        .with("command", texts(&info.command))
        .with("program", record::preview_path(&info.program, platform))
        .with("argv", texts(&launch.argv))
        .with("cwd", record::preview_path(&info.cwd, platform))
        .with("launcher", Value::Enum(info.launcher.as_str().to_owned()))
        .with("inherit_env", Value::Enum(inherit.to_owned()))
        .with("env_keys", texts(&info.env_keys))
        .with("stdin", Value::Enum(stdin.to_owned()))
        .with("timeout", timeout)
        .with("wait", wait)
        .with(
            "watch",
            Value::List(
                launch
                    .request
                    .track
                    .watch
                    .iter()
                    .map(|path| record::preview_path(path, platform))
                    .collect(),
            ),
        )
        .with(
            "track_changes",
            Value::Enum(track_mode_name(settings.track.mode).to_owned()),
        )
        .with("outside_watch", Value::Text(OUTSIDE_WATCH.to_owned()));
    if batched {
        preview = preview
            .with("batch", Value::from(launch.no))
            .with("batch_args", texts(&launch.args));
    }
    preview
}

/// Wraps the record as the single record outcome of the effect.
fn one_record<'a>(record: Record) -> EffectOutcome<'a> {
    EffectOutcome::new(StageOutput::records(RecordStream::once(record)))
}

/// Runs one process.
///
/// A run that the call waits for until its end and that other stages depend
/// on (`wait` is `None` in a foreground context) joins the transaction it is
/// applied in: the previous content of the files it may change is kept in it
/// before the start and the changes the run made are recorded in it after the
/// end. The entry of `steps` then holds them, and its rollback restores them.
/// The run itself keeps no entry of its own.
fn run_single<'a>(
    host: &dyn RunHost,
    ctx: &ExecCtx,
    state: RunPlan,
    tx: &mut dyn MutationTx,
) -> Result<EffectOutcome<'a>> {
    let Some(launch) = state.launches.into_iter().next() else {
        return Ok(EffectOutcome::new(StageOutput::records(
            RecordStream::empty(),
        )));
    };
    let irreversible: Vec<_> = external_effect(&launch.request).into_iter().collect();
    let policy = &state.retry;
    let mut causes: Vec<String> = Vec::new();
    let mut changes = Vec::new();
    let mut request = launch.request.clone();
    let mut scan = None;
    let mut run_ctx = ctx.clone();
    // Held to the return of the run: the marker file tells an interpreter of
    // Nurt that the program started that this run still records its changes.
    let mut watch_marker = None;
    if ctx.foreground() && state.wait.is_none() {
        let (prepared, without_log, marker) =
            join_transaction(ctx, tx, &mut request, &irreversible)?;
        scan = Some(prepared);
        run_ctx = without_log;
        watch_marker = marker;
    }
    loop {
        match host.run(&run_ctx, request.clone(), state.wait)? {
            RunWait::Finished(mut result) => {
                let cause = retry_cause(policy, &launch.request.command, &causes, &result);
                if cause.is_none()
                    && let Some(prepared) = scan.take()
                {
                    record_changes(prepared, watch_marker.as_mut(), ctx, tx, &mut result)?;
                }
                let mut exec = exec_record(&launch.request, &result, launch.info.platform);
                if let Some(error) = record::deadline_error(ctx, &result.end, &exec)
                    .or_else(|| record::termination_error(&launch.info, &result.end, &exec))
                {
                    return Err(error);
                }
                changes.extend(result.track.changes.iter().cloned());
                if let Some(cause) = cause {
                    ctx.sleep(policy.pause(causes.len()))?;
                    causes.push(cause);
                    continue;
                }
                if policy.retries > 0 {
                    exec.attempts = Some(attempts(&causes));
                    exec.retried = (!causes.is_empty()).then(|| causes.clone());
                }
                continuation::offer(ctx, &result.output);
                let mut outcome = one_record(Record::from(exec));
                outcome.changes = changes;
                outcome.notable = record::notes(&result, &launch.request.view);
                outcome.irreversible = irreversible;
                return Ok(outcome);
            }
            RunWait::Background(job) => {
                return Ok(background_outcome(*job, policy, &causes, irreversible));
            }
        }
    }
}

/// The cause that makes the run repeat, when the policy has retries left after the attempts
/// that `causes` lists and the `result` of the attempt calls for one.
fn retry_cause(
    policy: &retry::Policy,
    command: &[String],
    causes: &[String],
    result: &RunResult,
) -> Option<String> {
    if causes.len() < usize::try_from(policy.retries).unwrap_or(usize::MAX) {
        retry::cause(policy, command, result)
    } else {
        None
    }
}

/// Joins the run to the transaction: the previous content of the files that it may change is
/// kept before the start, the effect that it has outside the files is marked as irreversible,
/// and the request is changed so that the run itself tracks and logs nothing. Returns the scan
/// to finish after the run, the context to run in and the marker file that exists while the
/// run records the changes of its watched directories.
///
/// # Errors
///
/// Returns the error of keeping the previous content.
fn join_transaction(
    ctx: &ExecCtx,
    tx: &mut dyn MutationTx,
    request: &mut RunRequest,
    irreversible: &[IrreversibleEntry],
) -> Result<(Box<dyn PreparedScan>, ExecCtx, Option<spawn::WatchMarker>)> {
    let scan = crate::api::components()
        .tracker
        .prepare(ctx, &request.track, tx)?;
    for entry in irreversible {
        tx.mark_irreversible(entry.clone());
    }
    // An interpreter of Nurt started by the program (the npm of Nurt) leaves
    // the changes in these directories to the entry of this run, only when
    // the run keeps their previous content and while its marker file exists.
    let (env, marker) = spawn::mark_watch(
        Arc::clone(&request.spawn.env),
        &scan.kept_watch(),
        ctx.state_dir(),
    );
    request.spawn.env = env;
    request.track.mode = TrackMode::None;
    request.track.exact = None;
    Ok((scan, ctx.without_log(), marker))
}

/// Compares the watched files with their state before the run and records the changes in the
/// transaction. A program that a limit ended may have changed files as well: they are recorded,
/// so that the rollback of the entry that holds this run restores them. The end of the program
/// is reported by the caller, so a scan that the end itself cut short is not an error of its own.
/// An interpreter of Nurt that left its changes to the run of `marker`, also one that the program
/// left running, ends before the scan; a cancelled wait scans at once. The marker keeps the lock
/// of its users until it is dropped, so an interpreter that starts after the scan records itself.
///
/// # Errors
///
/// Returns the error of the scan when the program was not ended by a limit or a signal.
fn record_changes(
    prepared: Box<dyn PreparedScan>,
    marker: Option<&mut spawn::WatchMarker>,
    ctx: &ExecCtx,
    tx: &mut dyn MutationTx,
    result: &mut RunResult,
) -> Result<()> {
    if let Some(marker) = marker {
        marker.wait_for_users(ctx, true).ok();
    }
    match prepared.finish(ctx, tx) {
        Ok(track) => result.track = track,
        Err(error) if result.end.killed_by.is_none() => return Err(error),
        Err(_) => {}
    }
    Ok(())
}

/// The outcome of a run that continues in the background as `job`: the attempts so far are
/// noted when the policy retries, and the stages after it are deferred.
fn background_outcome<'a>(
    mut job: Job,
    policy: &retry::Policy,
    causes: &[String],
    irreversible: Vec<IrreversibleEntry>,
) -> EffectOutcome<'a> {
    if policy.retries > 0 {
        job.attempts = Some(attempts(causes));
        job.retried = (!causes.is_empty()).then(|| causes.to_vec());
    }
    let mut outcome = one_record(Record::from(job));
    outcome.detached = true;
    outcome
        .notable
        .push(NotableEntry::new(Notable::PostStagesDeferred));
    outcome.irreversible = irreversible;
    outcome
}

/// Number of attempts after `causes.len()` repetitions.
fn attempts(causes: &[String]) -> u64 {
    u64::try_from(causes.len()).map_or(u64::MAX, |repeated| repeated.saturating_add(1))
}

/// The result of a run that has to end before the call returns.
fn finished(wait: RunWait) -> Result<Box<RunResult>> {
    match wait {
        RunWait::Finished(result) => Ok(result),
        RunWait::Background(job) => Err(Error::new(
            ErrorCode::StageFailed,
            format!(
                "batch job {} moved to the background although the run waits for every batch",
                job.id
            ),
        )),
    }
}

/// Runs the batches of the plan with the host.
fn run_batches<'a>(
    host: &dyn RunHost,
    ctx: &ExecCtx,
    state: &RunPlan,
) -> Result<EffectOutcome<'a>> {
    let results = batch::run_ordered(&state.launches, state.parallel, state.bail, |launch| {
        let result = host
            .run(ctx, launch.request.clone(), None)
            .and_then(finished);
        let failed = result
            .as_ref()
            .map_or(true, |result| record::exit_code(&result.end) != 0);
        (result, failed)
    });
    let mut runs = Vec::new();
    let mut first_error = None;
    for (launch, result) in state.launches.iter().zip(&results) {
        match result {
            Some(Ok(result)) => runs.push(BatchRun {
                no: launch.no,
                args: launch.args.clone(),
                info: &launch.info,
                request: &launch.request,
                result,
            }),
            Some(Err(error)) => {
                first_error.get_or_insert_with(|| error.clone());
            }
            None => {}
        }
    }
    if let Some(error) = first_error {
        return Err(error.with_effect_applied(!runs.is_empty()));
    }
    let Some(exec) = record::combine(&state.command, &runs) else {
        return Ok(EffectOutcome::new(StageOutput::records(
            RecordStream::empty(),
        )));
    };
    if let Some(error) = runs
        .iter()
        .find_map(|run| record::termination_error(run.info, &run.result.end, &exec))
    {
        return Err(error);
    }
    let changes = exec.changes.clone();
    let mut notable: Vec<NotableEntry> = record::exit_note(exec.exit_code).into_iter().collect();
    let mut irreversible = Vec::new();
    for run in &runs {
        notable.extend(crate::jobs::end_notes(run.result));
        notable.extend(run.result.output.notes.iter().cloned());
        notable.extend(run.result.track.notes.iter().cloned());
        irreversible.extend(external_effect(run.request));
    }
    if let Some(first) = runs.first() {
        record::quiet_on_success(&mut notable, &first.request.view, exec.exit_code);
    }
    let mut outcome = one_record(Record::from(exec));
    outcome.changes = changes;
    outcome.notable = notable;
    outcome.irreversible = irreversible;
    Ok(outcome)
}

/// Runs a tool for the test and analysis commands under the rules of `run`.
///
/// # Errors
///
/// Fails with `E_SPAWN`, `E_PROGRAM_NOT_FOUND` or `E_ARG` when the tool cannot
/// be started, and with the error of the run host.
pub(crate) fn run_tool(
    ctx: &ExecCtx,
    host: &Arc<dyn RunHost>,
    run: ToolRun,
    wait: Option<Duration>,
) -> Result<ToolOutcome> {
    let config = ctx.config();
    let platform = Platform::of(ctx.host().info().os);
    spawn::check_cwd(&run.cwd)?;
    let env = ChildEnv::build(
        platform,
        ctx.host().env_vars(),
        InheritEnv::All,
        env_defaults(ctx),
        &session_changes(ctx, platform, true, &run.env)?,
    )?;
    let launch = spawn::prepare_launch(&run.command, &run.cwd, &env)?;
    let shared = env.shared_vars();
    let limits = ProcessLimits {
        timeout: Some(run.timeout),
        idle_timeout: params::non_zero(config.run.idle_timeout.as_std()),
        kill_grace: config.run.kill_grace.as_std(),
        max_cpu: None,
        max_memory: None,
        priority: Priority::Normal,
        rlimits: Default::default(),
    };
    let external_effect = effects_of(&effect_classifier(ctx)?, &run.command);
    let request = RunRequest {
        program: launch.program.clone(),
        env_keys: run.env.iter().map(|var| var.name.clone()).collect(),
        command: run.command,
        spawn: launch.request(
            &run.cwd,
            shared,
            StdinSource::Null,
            false,
            limits,
            TerminalUse::None,
            Vec::new(),
        ),
        track: TrackSpec {
            mode: params::track_mode(config.run.track_changes),
            watch: run.watch,
            ignore: config.run.track_ignore.clone(),
            preserve: Vec::new(),
            exact: run.exact,
            preimage: config.run.preimage == nurt_contracts::config::PreimageMode::Auto,
            scan_hash: false,
            timeout: Some(run.timeout),
        },
        view: OutputView {
            show: ShowMode::Both,
            head: Some(crate::iface::line_limit(config.output.head)),
            tail: Some(crate::iface::line_limit(config.output.tail)),
            ..OutputView::default()
        },
        kind: match run.kind {
            ToolKind::Test => RunKind::Test,
            ToolKind::Analyze => RunKind::Analyze,
        },
        label: run.label,
        description: None,
        session: ctx.options().session.clone(),
        retry_of: None,
        external_effect,
        finish_data: run.finish_data,
    };
    Ok(match host.run(ctx, request.clone(), wait)? {
        RunWait::Finished(result) => ToolOutcome::Finished(Box::new(ToolResult {
            exec: exec_record(&request, &result, platform),
            stdout_file: result
                .output
                .stdout_file
                .clone()
                .or_else(|| result.output.output_file.clone()),
            stderr_file: result.output.stderr_file.clone(),
            op: result.op,
        })),
        RunWait::Background(job) => ToolOutcome::Background(job),
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
