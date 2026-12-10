// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::params
// Responsibility:   Parameters of `run`: bound arguments with the configured defaults.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parameters of `run`: bound arguments with the configured defaults.
//!
//! A parameter the program did not give takes its default from the
//! configuration (`run.timeout`, `run.wait`, `run.idle_timeout`,
//! `run.track_changes`, `run.parallel`, `output.head`, `output.tail`, `output.max_bytes`), so the
//! defaults of the catalog apply only when the configuration keeps them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use nurt_contracts::config::{Config, PreimageMode, TrackChanges};
use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::kinds::Implementation;
use nurt_contracts::record::Launcher;
use nurt_contracts::services::EnvVar;
use nurt_contracts::stage::{ArgValue, BoundArgs, CheckCtx, ExecCtx, ExternalProgram, StaticInfo};
use nurt_contracts::value::{Fields, Record, Value};

use crate::iface::{
    Answer, DedupeMode, DescriptorAccess, ExtraDescriptor, IoPriority, OutputView, Priority,
    ProcessLimits, ResourceLimits, ShowMode, StdinSource, TrackMode, TrackSpec, UNLIMITED_LINES,
};
use crate::jobs::START_CONFIRMATION;
use crate::spawn::{InheritEnv, Platform, metacharacter_arguments};

use super::retry::{self, Policy};

/// Settings of one `run` stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Settings {
    pub(super) platform: Platform,
    pub(super) cwd: PathBuf,
    pub(super) env: Vec<EnvVar>,
    pub(super) inherit: InheritEnv,
    pub(super) stdin: StdinSource,
    pub(super) merge_stderr: bool,
    /// Files the program receives as descriptors above 2 (`3>file`).
    pub(super) descriptors: Vec<ExtraDescriptor>,
    pub(super) limits: ProcessLimits,
    /// Waiting time before the run moves to the background; `None` waits
    /// until the end.
    pub(super) wait: Option<Duration>,
    pub(super) view: OutputView,
    pub(super) track: TrackSpec,
    pub(super) label: Option<String>,
    pub(super) description: Option<String>,
    pub(super) batch: Option<usize>,
    pub(super) parallel: usize,
    pub(super) bail: bool,
    /// Policy of repeating a run after a transient failure.
    pub(super) retry: Policy,
    /// Shell that runs the text of `command`.
    pub(super) shell: Shell,
    /// The parameter `terminal`; `None` when the call did not give it.
    pub(super) terminal: Option<bool>,
    /// Answers to the questions of a program on a captured terminal.
    pub(super) answers: Vec<Answer>,
}

impl Settings {
    /// Names of the variables given in `env`, in order.
    pub(super) fn env_keys(&self) -> Vec<String> {
        self.env.iter().map(|var| var.name.clone()).collect()
    }
}

/// Reads the settings of a `run` stage.
///
/// # Errors
///
/// Fails with `E_MISSING_PARAM` when neither `cwd` nor `base` is given and
/// the process has no usable current directory, `E_PATH_RELATIVE` for a
/// relative `cwd` without `base`, `E_TYPE` and `E_INVALID_VALUE` for values
/// the stage cannot use, and `E_NOT_FOUND` for a missing `stdin` file.
pub(super) fn read(args: &BoundArgs, ctx: &ExecCtx) -> Result<Settings> {
    let config = ctx.config();
    let platform = Platform::of(ctx.host().info().os);
    let cwd = working_directory(args, ctx)?;
    let timeout = duration_or(args, ctx, "timeout", config.run.timeout.as_std())?;
    let idle = duration_or(args, ctx, "idle_timeout", config.run.idle_timeout.as_std())?;
    let limits = ProcessLimits {
        timeout: non_zero(timeout),
        idle_timeout: non_zero(idle),
        kill_grace: config.run.kill_grace.as_std(),
        max_cpu: optional_duration(args, ctx, "max_cpu")?.or(session_cpu(ctx)),
        max_memory: match given(args, ctx, "max_memory")? {
            Some(Value::Size(size)) => Some(size.bytes()),
            Some(other) => return Err(type_error("max_memory", "size", &other)),
            None => session_limits(ctx).max_memory,
        },
        priority: priority(args, ctx)?,
        rlimits: rlimits(args, ctx, platform)?,
    };
    let descriptors = descriptors(args, ctx, &cwd)?;
    let mut track = TrackSpec {
        mode: match given(args, ctx, "track_changes")? {
            Some(Value::Enum(mode) | Value::Text(mode)) => track_mode_named(&mode)?,
            None | Some(Value::Null) => track_mode(config.run.track_changes),
            Some(other) => return Err(type_error("track_changes", "text", &other)),
        },
        watch: watch_paths(args, ctx, &cwd)?,
        ignore: config.run.track_ignore.clone(),
        preserve: Vec::new(),
        exact: None,
        preimage: config.run.preimage == PreimageMode::Auto,
        scan_hash: false,
        timeout: limits.timeout,
    };
    // A file the program writes through a descriptor is a target of the
    // change detection, so that `undo` restores it.
    for descriptor in &descriptors {
        if descriptor.access == DescriptorAccess::Read {
            continue;
        }
        track.preserve.push(descriptor.path.clone());
        if !track
            .watch
            .iter()
            .any(|dir| descriptor.path.starts_with(dir))
        {
            track.watch.push(descriptor.path.clone());
        }
    }
    Ok(Settings {
        platform,
        env: environment(args, ctx)?,
        inherit: match text(args, ctx, "inherit_env")?.as_deref() {
            Some("none") => InheritEnv::None,
            _ => InheritEnv::All,
        },
        stdin: stdin(args, ctx, &cwd)?,
        merge_stderr: flag(args, ctx, "merge_stderr")?.unwrap_or(false),
        descriptors,
        limits,
        wait: wait(args, ctx, config)?,
        view: output_view(args, ctx, config)?,
        track,
        label: text(args, ctx, "label")?,
        description: text(args, ctx, "description")?,
        batch: count(args, ctx, "batch")?,
        parallel: count(args, ctx, "parallel")?
            .unwrap_or_else(|| usize::try_from(config.run.parallel.max(1)).unwrap_or(1)),
        bail: flag(args, ctx, "bail")?.unwrap_or(false),
        retry: retry_policy(args, ctx)?,
        shell: shell(args, ctx)?,
        terminal: terminal(args, ctx)?,
        answers: answers(args, ctx)?,
        cwd,
    })
}

/// The parameter `terminal`: `None` when it is absent, so that the console
/// decides.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value that is not a boolean.
fn terminal(args: &BoundArgs, ctx: &ExecCtx) -> Result<Option<bool>> {
    match given(args, ctx, "terminal")? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(flag)),
        Some(other) => Err(type_error("terminal", "bool", &other)),
    }
}

/// The parameter `answers`: a list of maps with a `prompt` (an expression or
/// a text taken as an expression) and a `text`.
///
/// # Errors
///
/// Fails with `E_TYPE` for an item that is not a map or has a field of
/// another type, `E_MISSING_PARAM` for an item without `prompt` or `text`,
/// and `E_INVALID_VALUE` for an unknown field or an invalid expression.
fn answers(args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<Answer>> {
    let items = match given(args, ctx, "answers")? {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::List(items)) => items,
        Some(other) => return Err(type_error("answers", "list of maps", &other)),
    };
    let answers = items.iter().map(answer).collect::<Result<Vec<_>>>()?;
    crate::terminal::compile_answers(&answers)?;
    Ok(answers)
}

/// One item of `answers`.
fn answer(item: &Value) -> Result<Answer> {
    let Value::Map(fields) = item else {
        return Err(type_error("answers", "map with `prompt` and `text`", item));
    };
    let mut prompt = None;
    let mut text = None;
    for (name, value) in fields {
        match (name.as_str(), value) {
            ("prompt", Value::Regex(regex)) => {
                let flags = regex.flags.to_string();
                prompt = Some(if flags.is_empty() {
                    regex.pattern.clone()
                } else {
                    format!("(?{flags}){}", regex.pattern)
                });
            }
            ("prompt", Value::Text(source)) => prompt = Some(source.clone()),
            ("text", Value::Text(answer)) => text = Some(answer.clone()),
            ("prompt" | "text", other) => {
                return Err(type_error(
                    "answers",
                    if name == "prompt" {
                        "regex or text"
                    } else {
                        "text"
                    },
                    other,
                ));
            }
            (other, _) => {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    format!("an answer has the fields `prompt` and `text`, not `{other}`"),
                )
                .with_found(other.to_owned()));
            }
        }
    }
    match (prompt, text) {
        (Some(prompt), Some(text)) => Ok(Answer { prompt, text }),
        _ => Err(Error::new(
            ErrorCode::MissingParam,
            "an answer needs a `prompt` and a `text`: `{prompt: /Password:/, text: \"secret\"}`",
        )),
    }
}

/// Settings of an `exec` stage: where and how the replacing program starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReplaceSettings {
    pub(super) platform: Platform,
    pub(super) cwd: PathBuf,
    pub(super) env: Vec<EnvVar>,
    pub(super) inherit: InheritEnv,
    pub(super) limits: ProcessLimits,
}

/// Reads the settings of an `exec` stage; it has the working directory, the
/// environment, the priority and the limits of `run`, and no time limit or
/// supervision, because the console does not wait for the program.
///
/// # Errors
///
/// As [`read`]. On Windows the limits of processor time, memory and processes
/// are enforced by a job object, as for `run`.
pub(super) fn read_replacement(args: &BoundArgs, ctx: &ExecCtx) -> Result<ReplaceSettings> {
    let platform = Platform::of(ctx.host().info().os);
    let limits = ProcessLimits {
        timeout: None,
        idle_timeout: None,
        kill_grace: ctx.config().run.kill_grace.as_std(),
        max_cpu: optional_duration(args, ctx, "max_cpu")?.or(session_cpu(ctx)),
        max_memory: size_limit(args, ctx, "max_memory")?.or(session_limits(ctx).max_memory),
        priority: priority(args, ctx)?,
        rlimits: rlimits(args, ctx, platform)?,
    };
    Ok(ReplaceSettings {
        platform,
        cwd: working_directory(args, ctx)?,
        env: environment(args, ctx)?,
        inherit: match text(args, ctx, "inherit_env")?.as_deref() {
            Some("none") => InheritEnv::None,
            _ => InheritEnv::All,
        },
        limits,
    })
}

/// Scheduling priority of the parameter `priority`: `low`, `normal`, `high`
/// or a niceness from -20 to 19.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value of another type and `E_INVALID_VALUE` for
/// an unknown name or a niceness outside the range.
fn priority(args: &BoundArgs, ctx: &ExecCtx) -> Result<Priority> {
    match given(args, ctx, "priority")? {
        None | Some(Value::Null) => Ok(session_limits(ctx)
            .niceness
            .and_then(|niceness| Priority::from_niceness(i64::from(niceness)))
            .unwrap_or(Priority::Normal)),
        Some(Value::Enum(name) | Value::Text(name)) => {
            Priority::from_name(&name).ok_or_else(|| {
                invalid(
                    "priority",
                    &format!(
                        "must be low, normal, high or a niceness from -20 to 19, not `{name}`"
                    ),
                )
            })
        }
        Some(Value::Int(number)) => Priority::from_niceness(number)
            .ok_or_else(|| invalid("priority", "a niceness is from -20 to 19")),
        Some(other) => Err(type_error("priority", "text or int", &other)),
    }
}

/// Limits of the parameters `umask`, `max_open_files`, `max_processes`,
/// `max_file_size`, `max_stack` and `core_dump`.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value of another type, `E_INVALID_VALUE` for a
/// value out of range and `E_OS_ONLY` on Windows for the limits that the job
/// object does not have.
fn rlimits(args: &BoundArgs, ctx: &ExecCtx, platform: Platform) -> Result<ResourceLimits> {
    let windows = platform == Platform::Windows;
    let session = session_limits(ctx);
    let umask = match given(args, ctx, "umask")? {
        None | Some(Value::Null) => None,
        Some(Value::Int(number)) => Some(octal_mask(&number.to_string())?),
        Some(Value::Text(text) | Value::Enum(text)) => Some(octal_mask(&text)?),
        Some(other) => return Err(type_error("umask", "text or int", &other)),
    };
    let core_dump = flag(args, ctx, "core_dump")?.or(session.core_dump);
    let limits = ResourceLimits {
        umask: umask.or(session.umask),
        max_open_files: count_limit(args, ctx, "max_open_files")?.or(session.max_open_files),
        max_processes: count_limit(args, ctx, "max_processes")?.or(session.max_processes),
        max_file_size: size_limit(args, ctx, "max_file_size")?.or(session.max_file_size),
        max_stack: size_limit(args, ctx, "max_stack")?.or(session.max_stack),
        no_core_dump: core_dump == Some(false),
        io_priority: io_priority(args, ctx)?,
    };
    if windows {
        for (name, set) in [
            ("umask", limits.umask.is_some()),
            ("max_open_files", limits.max_open_files.is_some()),
            ("max_file_size", limits.max_file_size.is_some()),
            ("max_stack", limits.max_stack.is_some()),
        ] {
            if set {
                return Err(Error::new(
                    ErrorCode::OsOnly,
                    format!("`{name}` has no equivalent on Windows"),
                )
                .with_problem(windows_equivalent(name))
                .with_found(name));
            }
        }
    }
    Ok(limits)
}

/// Priority of the parameter `io_priority`: `idle`, `low`, `normal` or `high`.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value of another type, `E_INVALID_VALUE` for an
/// unknown name and `E_OS_ONLY` outside Linux.
fn io_priority(args: &BoundArgs, ctx: &ExecCtx) -> Result<Option<IoPriority>> {
    let Some(name) = text(args, ctx, "io_priority")? else {
        return Ok(None);
    };
    if ctx.host().info().os != Os::Linux {
        return Err(Error::new(
            ErrorCode::OsOnly,
            "`io_priority` is available on Linux only",
        )
        .with_found("io_priority"));
    }
    IoPriority::from_name(&name).map(Some).ok_or_else(|| {
        invalid(
            "io_priority",
            &format!("must be idle, low, normal or high, not `{name}`"),
        )
    })
}

/// Windows counterpart of a limit that exists only on Unix systems.
fn windows_equivalent(name: &str) -> &'static str {
    match name {
        "umask" => {
            "Windows creates files with the default ACL of the directory; set it with `attributes acl:`"
        }
        "max_open_files" => "Windows has no limit on handles per process",
        "max_file_size" => "Windows has no limit on the size of a written file",
        _ => "the stack size of a Windows program is fixed in its image",
    }
}

/// File mode creation mask written as octal digits, `022` or `0o022`.
fn octal_mask(text: &str) -> Result<u32> {
    crate::session_state::parse_umask(text).ok_or_else(|| {
        invalid(
            "umask",
            &format!("`{text}` is not a mask of octal digits from 000 to 777"),
        )
    })
}

/// Processor time limit the session of the call sets for every program.
fn session_cpu(ctx: &ExecCtx) -> Option<Duration> {
    session_limits(ctx).max_cpu_seconds.map(Duration::from_secs)
}

/// Limits and priority the session of the call sets for every program.
fn session_limits(ctx: &ExecCtx) -> crate::session_state::SessionLimits {
    ctx.state_dir()
        .zip(ctx.options().session.as_deref())
        .map(|(dir, id)| crate::session_state::load(dir, id).limits)
        .unwrap_or_default()
}

/// Positive count limit.
fn count_limit(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<u64>> {
    match given(args, ctx, name)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Int(number)) => u64::try_from(number)
            .ok()
            .filter(|count| *count > 0)
            .map(Some)
            .ok_or_else(|| invalid(name, "must be 1 or more")),
        Some(other) => Err(type_error(name, "int", &other)),
    }
}

/// Limit given as a size.
fn size_limit(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<u64>> {
    match given(args, ctx, name)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Size(size)) => Ok(Some(size.bytes())),
        Some(other) => Err(type_error(name, "size", &other)),
    }
}

/// Policy of the parameters `retry`, `retry_on`, `retry_codes` and
/// `retry_delay`.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value of another type and `E_INVALID_VALUE` for
/// `retry` outside 0 to 3, an unknown `retry_on`, `retry_on: codes` without
/// `retry_codes`, `retry_codes` with `retry_on: transient`, and a negative
/// `retry_delay`.
fn retry_policy(args: &BoundArgs, ctx: &ExecCtx) -> Result<Policy> {
    let retries = match given(args, ctx, "retry")? {
        None | Some(Value::Null) => 0,
        Some(Value::Int(number)) => u32::try_from(number)
            .ok()
            .filter(|retries| *retries <= retry::MAX_RETRIES)
            .ok_or_else(|| invalid("retry", "must be from 0 to 3"))?,
        Some(other) => return Err(type_error("retry", "int", &other)),
    };
    let on = match text(args, ctx, "retry_on")?.as_deref() {
        None | Some("transient") => retry::On::Transient,
        Some("codes") => retry::On::Codes,
        Some(other) => {
            return Err(invalid(
                "retry_on",
                &format!("does not accept `{other}`; use transient or codes"),
            ));
        }
    };
    let codes = match given(args, ctx, "retry_codes")? {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(items)) => items
            .iter()
            .map(|item| match item {
                Value::Int(code) => Ok(*code),
                other => Err(type_error("retry_codes", "list<int>", other)),
            })
            .collect::<Result<Vec<_>>>()?,
        Some(other) => return Err(type_error("retry_codes", "list<int>", &other)),
    };
    match (on, codes.is_empty()) {
        (retry::On::Codes, true) => {
            return Err(invalid(
                "retry_codes",
                "needs at least one exit code with `retry_on: codes`",
            ));
        }
        (retry::On::Transient, false) => {
            return Err(invalid(
                "retry_codes",
                "is used only with `retry_on: codes`; add it or remove `retry_codes`",
            ));
        }
        _ => {}
    }
    let delay =
        duration_or(args, ctx, "retry_delay", retry::DEFAULT_DELAY)?.min(retry::DELAY_LIMIT);
    Ok(Policy {
        retries,
        on,
        codes,
        delay,
    })
}

/// Facts of the static check: waiting, the program, named paths and the
/// environment the program receives besides the inherited one.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` for `batch` or `parallel` below 1 and for
/// `batch` together with a `command` computed per input record.
pub(super) fn static_info(args: &BoundArgs, ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
    let config = ctx.config();
    for name in ["batch", "parallel"] {
        if let Some(Value::Int(number)) = args.value(name)
            && *number < 1
        {
            return Err(invalid(name, "must be 1 or more"));
        }
    }
    if args.expr("command").is_some() && args.is_given("batch") {
        return Err(invalid(
            "batch",
            "takes its arguments from the `path` of the input records; remove `batch` or write `command` without record fields",
        ));
    }
    let mut info = StaticInfo {
        waits: waits(args, config)
            || matches!(args.value("retry"), Some(Value::Int(retries)) if *retries > 0),
        ..StaticInfo::default()
    };
    // With a shell the command is a line of the shell, not a program.
    let with_shell = matches!(
        args.value("shell"),
        Some(Value::Enum(word) | Value::Text(word)) if word != "none"
    );
    if !with_shell
        && let Some(command) = constant_command(args)
        && let Some(program) = command.first()
    {
        info.programs.push(ExternalProgram {
            program: program.clone(),
            implementation: Implementation::UserProgram,
        });
        let lower = program.to_ascii_lowercase();
        if lower.ends_with(".bat") || lower.ends_with(".cmd") {
            let positions = metacharacter_arguments(&command)
                .into_iter()
                .map(|index| Value::from(u64::try_from(index).unwrap_or(u64::MAX)))
                .collect::<Vec<_>>();
            info.details.insert(
                "launcher".to_owned(),
                Value::Enum(Launcher::Cmd.as_str().to_owned()),
            );
            info.details
                .insert("metacharacter_arguments".to_owned(), Value::List(positions));
        }
    }
    for name in ["cwd", "stdin"] {
        if let Some(Value::Path(path)) = args.value(name) {
            info.paths.push(path.clone());
        }
    }
    if let Some(Value::List(paths)) = args.value("watch") {
        info.paths
            .extend(paths.iter().filter_map(|path| match path {
                Value::Path(path) | Value::Text(path) => Some(path.clone()),
                _ => None,
            }));
    }
    let defaults: Fields = config
        .run
        .env_defaults
        .iter()
        .map(|(name, value)| (name.clone(), Value::Text(value.clone())))
        .collect();
    info.details
        .insert("env_defaults".to_owned(), Value::Map(defaults));
    if let Some(Value::Map(env)) = args.value("env") {
        info.details.insert(
            "env_keys".to_owned(),
            Value::List(env.keys().map(|name| Value::Text(name.clone())).collect()),
        );
    }
    let inherit = match args.value("inherit_env") {
        Some(Value::Enum(mode) | Value::Text(mode)) => mode.clone(),
        _ => "all".to_owned(),
    };
    info.details
        .insert("inherit_env".to_owned(), Value::Enum(inherit));
    Ok(info)
}

/// The command when it is known before the stage runs.
fn constant_command(args: &BoundArgs) -> Option<Vec<String>> {
    match args.value("command")? {
        Value::List(items) => items.iter().map(|item| element_text(item).ok()).collect(),
        _ => None,
    }
}

/// Returns whether the run waits for the end of the process.
fn waits(args: &BoundArgs, config: &Config) -> bool {
    if matches!(args.value("background"), Some(Value::Bool(true))) {
        return false;
    }
    match args.value("wait") {
        Some(Value::Enum(word) | Value::Text(word)) => word == "forever",
        Some(Value::Duration(wait)) if !args.is_defaulted("wait") => wait
            .to_std()
            .is_some_and(|wait| wait > config.run.waits_threshold.as_std()),
        _ => config.run.wait.as_std() > config.run.waits_threshold.as_std(),
    }
}

/// Command of one process: the `command` argument, evaluated for `record`
/// when it depends on the record.
///
/// # Errors
///
/// Fails with `E_MISSING_PARAM` without a command and `E_TYPE` for an
/// element that is not text.
pub(super) fn command(
    args: &BoundArgs,
    record: Option<&Record>,
    ctx: &ExecCtx,
) -> Result<Vec<String>> {
    match args.eval("command", record, ctx)? {
        Some(Value::List(items)) => items.iter().map(element_text).collect(),
        Some(other) => Err(type_error("command", "list<text>", &other)),
        None => Err(Error::new(
            ErrorCode::MissingParam,
            "`run` needs a command; give the program and its arguments as a list, or a text with `line`",
        )),
    }
}

/// Command of a run with a shell: one text, or a list with one text, the
/// line of the shell.
///
/// # Errors
///
/// Fails with `E_MISSING_PARAM` without a command and `E_TYPE` for another
/// type.
pub(super) fn shell_line(args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<String>> {
    match args.eval("command", None, ctx)? {
        Some(Value::Text(line)) => Ok(vec![line]),
        _ => command(args, None, ctx),
    }
}

/// Text of one element of a command; numbers, truth values and paths are
/// written as text.
pub(super) fn element_text(value: &Value) -> Result<String> {
    match value {
        Value::Text(text)
        | Value::Path(text)
        | Value::Glob(text)
        | Value::Key(text)
        | Value::Enum(text)
        | Value::Decimal(text)
        | Value::BigInt(text) => Ok(text.clone()),
        Value::Int(number) => Ok(number.to_string()),
        Value::Number(number) => Ok(number.to_string()),
        Value::Bool(flag) => Ok(flag.to_string()),
        other => Err(type_error("command", "text elements", other)),
    }
}

/// Path given by a record of the input stream.
///
/// # Errors
///
/// Fails with `E_TYPE` when the record has no `path`.
pub(super) fn record_argument(record: &Record) -> Result<String> {
    match record.get("path") {
        Some(Value::Path(path) | Value::Text(path)) => Ok(path.clone()),
        _ => Err(Error::new(
            ErrorCode::Type,
            format!(
                "an input record of kind `{}` has no `path`; pass records of files or matches to `run`",
                record.kind
            ),
        )),
    }
}

/// Change detection mode of the configuration.
pub(super) fn track_mode(mode: TrackChanges) -> TrackMode {
    match mode {
        TrackChanges::Scan => TrackMode::Scan,
        TrackChanges::Events => TrackMode::Events,
        TrackChanges::Disabled => TrackMode::None,
        _ => TrackMode::Auto,
    }
}

/// Returns the track mode with the name.
fn track_mode_named(mode: &str) -> Result<TrackMode> {
    match mode {
        "auto" => Ok(TrackMode::Auto),
        "scan" => Ok(TrackMode::Scan),
        "events" => Ok(TrackMode::Events),
        "none" => Ok(TrackMode::None),
        other => Err(invalid(
            "track_changes",
            &format!("does not accept `{other}`; use auto, scan, events or none"),
        )),
    }
}

/// `None` for a zero duration, which disables a limit.
pub(super) fn non_zero(duration: Duration) -> Option<Duration> {
    (!duration.is_zero()).then_some(duration)
}

/// Value of a parameter the program gave; a default inserted by the binder
/// counts as not given, so the configuration applies.
fn given(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<Value>> {
    if args.is_defaulted(name) {
        return Ok(None);
    }
    match args.get(name) {
        None | Some(ArgValue::Absent) => Ok(None),
        Some(_) => args.eval(name, None, ctx),
    }
}

/// Returns the optional text argument.
fn text(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<String>> {
    let value = match args.get(name) {
        Some(ArgValue::Absent) | None => None,
        Some(_) => args.eval(name, None, ctx)?,
    };
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text) | Value::Enum(text)) => Ok(Some(text)),
        Some(other) => Err(type_error(name, "text", &other)),
    }
}

/// Returns the optional flag argument.
fn flag(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<bool>> {
    match args.eval(name, None, ctx)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(flag)),
        Some(other) => Err(type_error(name, "bool", &other)),
    }
}

/// Positive count; values below 1 are rejected.
fn count(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<usize>> {
    let value = if name == "parallel" {
        given(args, ctx, name)?
    } else {
        args.eval(name, None, ctx)?
    };
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Int(number)) if number >= 1 => {
            Ok(Some(usize::try_from(number).unwrap_or(usize::MAX)))
        }
        Some(Value::Int(_)) => Err(invalid(name, "must be 1 or more")),
        Some(other) => Err(type_error(name, "int", &other)),
    }
}

/// Returns the number of lines from the argument or the configured value.
fn lines(args: &BoundArgs, ctx: &ExecCtx, name: &str, configured: u32) -> Result<u32> {
    match given(args, ctx, name)? {
        None => Ok(configured),
        Some(Value::Int(number)) => {
            u32::try_from(number).map_err(|_| invalid(name, "must be 0 or more"))
        }
        Some(other) => Err(type_error(name, "int", &other)),
    }
}

/// Converts the value to a duration.
fn std_duration(name: &str, value: &Value) -> Result<Duration> {
    match value {
        Value::Duration(duration) => duration
            .to_std()
            .ok_or_else(|| invalid(name, "must not be negative")),
        other => Err(type_error(name, "duration", other)),
    }
}

/// Returns the duration from the argument or the default value.
fn duration_or(
    args: &BoundArgs,
    ctx: &ExecCtx,
    name: &str,
    configured: Duration,
) -> Result<Duration> {
    match given(args, ctx, name)? {
        Some(value) => std_duration(name, &value),
        None => Ok(configured),
    }
}

/// Returns the optional duration argument.
fn optional_duration(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<Duration>> {
    match args.eval(name, None, ctx)? {
        None | Some(Value::Null) => Ok(None),
        Some(value) => std_duration(name, &value).map(Some),
    }
}

/// Returns the time that the run waits for the process.
fn wait(args: &BoundArgs, ctx: &ExecCtx, config: &Config) -> Result<Option<Duration>> {
    if flag(args, ctx, "background")? == Some(true) {
        return Ok(Some(START_CONFIRMATION));
    }
    match given(args, ctx, "wait")? {
        Some(Value::Enum(word) | Value::Text(word)) if word == "forever" => Ok(None),
        Some(value) => std_duration("wait", &value).map(Some),
        None if ctx.foreground() => Ok(None),
        None => Ok(Some(config.run.wait.as_std())),
    }
}

/// Absolute path of a value; a relative path is taken against `base`.
pub(super) fn path_value(name: &str, value: &Value, base: Option<&Path>) -> Result<PathBuf> {
    let text = match value {
        Value::Path(text) | Value::Text(text) => text,
        other => return Err(type_error(name, "path", other)),
    };
    let path = PathBuf::from(text);
    if path.is_absolute() {
        return Ok(path);
    }
    match base {
        Some(base) => Ok(base.join(path)),
        None => Err(Error::new(
            ErrorCode::PathRelative,
            format!(
                "`{name}` is the relative path {text}; give an absolute path or the call parameter `base`"
            ),
        )),
    }
}

/// Returns the working directory of the run.
fn working_directory(args: &BoundArgs, ctx: &ExecCtx) -> Result<PathBuf> {
    let base = ctx.options().base.as_deref().map(PathBuf::from);
    match args.eval("cwd", None, ctx)? {
        Some(Value::Null) | None => match base {
            Some(base) => Ok(base),
            None => process_directory(),
        },
        Some(value) => path_value("cwd", &value, base.as_deref()),
    }
}

/// Current directory of the process, the working directory of a `run` that
/// has neither `cwd` nor `base`.
fn process_directory() -> Result<PathBuf> {
    std::env::current_dir()
        .ok()
        .filter(|dir| dir.is_absolute())
        .ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                "`run` has no working directory of the program (`cwd`): the console has no current directory; give `cwd` or the call parameter `base`",
            )
        })
}

/// Returns the environment variables of the run.
fn environment(args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<EnvVar>> {
    match args.eval("env", None, ctx)? {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Map(fields)) => fields
            .into_iter()
            .map(|(name, value)| {
                let value = match value {
                    Value::Null => None,
                    other => Some(
                        element_text(&other)
                            .map_err(|_| type_error("env", "text values or null", &other))?,
                    ),
                };
                Ok(EnvVar { name, value })
            })
            .collect(),
        Some(other) => Err(type_error("env", "map<text>", &other)),
    }
}

/// Returns the source of the standard input.
fn stdin(args: &BoundArgs, ctx: &ExecCtx, cwd: &Path) -> Result<StdinSource> {
    let file = match args.value("stdin_file") {
        None | Some(Value::Null) => None,
        Some(value) => Some(path_value("stdin_file", value, Some(cwd))?),
    };
    if let Some(path) = file {
        if args.is_given("stdin") {
            return Err(Error::new(
                ErrorCode::Arg,
                "`stdin` and `stdin_file` both give the standard input",
            )
            .with_fix("remove `stdin`, or remove `stdin_file`"));
        }
        return if path.is_file() {
            Ok(StdinSource::File(path))
        } else {
            Err(Error::new(
                ErrorCode::NotFound,
                format!("the `stdin_file` {} does not exist", path.display()),
            )
            .with_fix("give an existing file"))
        };
    }
    match args.eval("stdin", None, ctx)? {
        None | Some(Value::Null) => Ok(StdinSource::Null),
        Some(Value::Text(text)) => Ok(StdinSource::Bytes(text.into_bytes())),
        Some(Value::Bytes(bytes)) => Ok(StdinSource::Bytes(bytes.into_vec())),
        Some(value @ Value::Path(_)) => {
            let path = path_value("stdin", &value, Some(cwd))?;
            if path.exists() && !path.is_dir() {
                Ok(StdinSource::File(path))
            } else {
                Err(Error::new(
                    ErrorCode::NotFound,
                    format!(
                        "the `stdin` file {} does not exist; give an existing file or text",
                        path.display()
                    ),
                ))
            }
        }
        Some(other) => Err(type_error("stdin", "text or path", &other)),
    }
}

/// Highest number of a descriptor given with `fds`.
pub(super) const MAX_DESCRIPTOR: u32 = 255;

/// The files of `fds`: the key is the number of the descriptor in the
/// program, the value is the redirection written without that number:
/// `">file"` (`3>file`), `">>file"`, `"<file"` and `"<>file"`.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value that is not a map of texts, with
/// `E_INVALID_VALUE` for a key that is not a number from 3 to 255 and for a
/// value without one of the four operators or without a file, and with
/// `E_NOT_FOUND` for a file of `<` that does not exist.
fn descriptors(args: &BoundArgs, ctx: &ExecCtx, cwd: &Path) -> Result<Vec<ExtraDescriptor>> {
    match args.eval("fds", None, ctx)? {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Map(fields)) => {
            let mut list = fields
                .iter()
                .map(|(key, value)| descriptor(key, value, cwd))
                .collect::<Result<Vec<_>>>()?;
            list.sort_by_key(|descriptor| descriptor.number);
            Ok(list)
        }
        Some(other) => Err(type_error("fds", "map<text>", &other)),
    }
}

/// One entry of `fds`.
pub(super) fn descriptor(key: &str, value: &Value, cwd: &Path) -> Result<ExtraDescriptor> {
    let number = key
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|number| (3..=MAX_DESCRIPTOR).contains(number))
        .ok_or_else(|| {
            invalid(
                "fds",
                &format!(
                    "has the key `{key}`; a key is the number of a descriptor from 3 to {MAX_DESCRIPTOR}, because 0, 1 and 2 are given by `stdin`, `stdout` and `stderr`"
                ),
            )
        })?;
    let text = element_text(value).map_err(|_| type_error("fds", "text values", value))?;
    let (access, rest) = if let Some(rest) = text.strip_prefix("<>") {
        (DescriptorAccess::ReadWrite, rest)
    } else if let Some(rest) = text.strip_prefix(">>") {
        (DescriptorAccess::Append, rest)
    } else if let Some(rest) = text.strip_prefix('>') {
        (DescriptorAccess::Write, rest)
    } else if let Some(rest) = text.strip_prefix('<') {
        (DescriptorAccess::Read, rest)
    } else {
        return Err(invalid(
            "fds",
            &format!(
                "has the value `{text}` for {number}; a value starts with `>` (write), `>>` (append), `<` (read) or `<>` (read and write), then the file"
            ),
        ));
    };
    let file = rest.trim_start();
    if file.is_empty() {
        return Err(invalid(
            "fds",
            &format!("has no file for the descriptor {number}; write the file after the operator"),
        ));
    }
    let path = path_value("fds", &Value::Text(file.to_owned()), Some(cwd))?;
    if access == DescriptorAccess::Read && !path.is_file() {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!(
                "the file {} of the descriptor {number} does not exist",
                path.display()
            ),
        )
        .with_fix("give an existing file, or open it for writing with `>` or `<>`"));
    }
    Ok(ExtraDescriptor {
        number,
        path,
        access,
    })
}

/// Returns the paths that are watched for changes.
fn watch_paths(args: &BoundArgs, ctx: &ExecCtx, cwd: &Path) -> Result<Vec<PathBuf>> {
    match args.eval("watch", None, ctx)? {
        None | Some(Value::Null) => Ok(vec![cwd.to_path_buf()]),
        Some(Value::List(paths)) => paths
            .iter()
            .map(|path| path_value("watch", path, Some(cwd)))
            .collect(),
        Some(other) => Err(type_error("watch", "list<path>", &other)),
    }
}

/// Returns the text of the regular expression value.
fn regex_text(name: &str, value: &Value) -> Result<String> {
    match value {
        Value::Regex(regex) if regex.flags.is_empty() => Ok(regex.pattern.clone()),
        Value::Regex(regex) => Ok(format!("(?{}){}", regex.flags, regex.pattern)),
        Value::Text(text) => Ok(text.clone()),
        other => Err(type_error(name, "regex", other)),
    }
}

/// Returns the optional regular expression argument.
fn optional_regex(args: &BoundArgs, ctx: &ExecCtx, name: &str) -> Result<Option<String>> {
    match args.eval(name, None, ctx)? {
        None | Some(Value::Null) => Ok(None),
        Some(value) => regex_text(name, &value).map(Some),
    }
}

/// Returns the output view of the run.
fn output_view(args: &BoundArgs, ctx: &ExecCtx, config: &Config) -> Result<OutputView> {
    let show = match text(args, ctx, "show")?.as_deref() {
        None | Some("auto") => ShowMode::Auto,
        Some("both") => ShowMode::Both,
        Some("stdout") => ShowMode::Stdout,
        Some("stderr") => ShowMode::Stderr,
        Some("errors") => ShowMode::Errors,
        Some("summary") => ShowMode::Summary,
        Some("none") => ShowMode::None,
        Some(other) => {
            return Err(invalid(
                "show",
                &format!(
                    "does not accept `{other}`; use auto, both, stdout, stderr, errors, summary or none"
                ),
            ));
        }
    };
    let summary = match args.eval("summary", None, ctx)? {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(patterns)) => patterns
            .iter()
            .map(|pattern| regex_text("summary", pattern))
            .collect::<Result<_>>()?,
        Some(other) => vec![regex_text("summary", &other)?],
    };
    let context = match args.eval("context", None, ctx)? {
        None | Some(Value::Null) => 0,
        Some(Value::Int(number)) => {
            u32::try_from(number).map_err(|_| invalid("context", "must be 0 or more"))?
        }
        Some(other) => return Err(type_error("context", "int", &other)),
    };
    let (head, tail) = line_limits(args, ctx, config)?;
    Ok(OutputView {
        show,
        // The text of a response is limited by the budget of the response
        // (`output.budget_chars`), not by a last-lines summary.
        compact: false,
        max_bytes: lines(args, ctx, "max_bytes", config.output.max_bytes)?,
        head: Some(head),
        tail: Some(tail),
        filter: optional_regex(args, ctx, "filter")?,
        context,
        dedupe: dedupe_mode(args, ctx)?,
        quiet_on_success: flag(args, ctx, "quiet_on_success")?.unwrap_or(false),
        summary,
        progress: optional_regex(args, ctx, "progress")?,
        encoding: text(args, ctx, "output_encoding")?.filter(|encoding| encoding != "auto"),
    })
}

/// First and last lines of a stream that a run keeps in its record. A call
/// that gives neither `head` nor `tail`, with the keys `output.head` and
/// `output.tail` left at `0`, keeps every line: the budget of the response
/// is the only limit. A call that gives one of them keeps exactly that many
/// of those lines, and of the other the number that its key gives.
fn line_limits(args: &BoundArgs, ctx: &ExecCtx, config: &Config) -> Result<(u32, u32)> {
    let head = given(args, ctx, "head")?.is_some();
    let tail = given(args, ctx, "tail")?.is_some();
    let unlimited = config.output.head == 0 && config.output.tail == 0 && !head && !tail;
    if unlimited {
        return Ok((UNLIMITED_LINES, UNLIMITED_LINES));
    }
    Ok((
        lines(args, ctx, "head", config.output.head)?,
        lines(args, ctx, "tail", config.output.tail)?,
    ))
}

/// Parameter `dedupe`: `off`, `identical` (default) or `numbers`; the
/// booleans `false` and `true` stand for `off` and `identical`.
fn dedupe_mode(args: &BoundArgs, ctx: &ExecCtx) -> Result<DedupeMode> {
    match args.eval("dedupe", None, ctx)? {
        None | Some(Value::Null) => Ok(DedupeMode::Identical),
        Some(Value::Bool(flag)) => Ok(DedupeMode::from_flag(flag)),
        Some(Value::Enum(word) | Value::Text(word)) => {
            DedupeMode::from_word(&word).ok_or_else(|| {
                invalid(
                    "dedupe",
                    &format!("does not accept `{word}`; use off, identical or numbers"),
                )
            })
        }
        Some(other) => Err(type_error("dedupe", "bool or text", &other)),
    }
}

/// Shell that runs the text of `command` when `shell` is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Shell {
    /// No shell: `command` is the program and its arguments.
    #[default]
    None,
    /// POSIX shell `sh`.
    Sh,
    /// `bash`.
    Bash,
    /// PowerShell: `pwsh`, or `powershell` where `pwsh` is not installed.
    Powershell,
    /// Windows command interpreter `cmd`.
    Cmd,
}

impl Shell {
    /// Every shell, in the order the fix of a missing shell lists them.
    pub(super) const ALL: [Self; 4] = [Self::Sh, Self::Bash, Self::Powershell, Self::Cmd];

    /// Name of the value of `shell`.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Sh => "sh",
            Self::Bash => "bash",
            Self::Powershell => "powershell",
            Self::Cmd => "cmd",
        }
    }

    /// Programs that provide the shell, the first that exists is used.
    pub(super) fn programs(self) -> &'static [&'static str] {
        match self {
            Self::None => &[],
            Self::Sh => &["sh"],
            Self::Bash => &["bash"],
            Self::Powershell => &["pwsh", "powershell"],
            Self::Cmd => &["cmd"],
        }
    }

    /// Command line that runs `line` with `program`.
    pub(super) fn argv(self, program: &str, line: &str) -> Vec<String> {
        let mut argv = vec![program.to_owned()];
        match self {
            Self::None | Self::Sh | Self::Bash => argv.push("-c".to_owned()),
            Self::Powershell => argv.extend(
                ["-NoProfile", "-NonInteractive", "-Command"]
                    .iter()
                    .map(|flag| (*flag).to_owned()),
            ),
            Self::Cmd => argv.push("/C".to_owned()),
        }
        argv.push(line.to_owned());
        argv
    }
}

/// The shell named by `shell`; `none` without the parameter.
fn shell(args: &BoundArgs, ctx: &ExecCtx) -> Result<Shell> {
    match text(args, ctx, "shell")?.as_deref() {
        None | Some("none") => Ok(Shell::None),
        Some("sh") => Ok(Shell::Sh),
        Some("bash") => Ok(Shell::Bash),
        Some("powershell") => Ok(Shell::Powershell),
        Some("cmd") => Ok(Shell::Cmd),
        Some(other) => Err(invalid(
            "shell",
            &format!("does not accept `{other}`; use none, sh, bash, powershell or cmd"),
        )),
    }
}

/// Builds the error for the argument of the wrong type.
fn type_error(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`run` expects {expected} for `{name}`, not {}; change the value",
            found.type_name()
        ),
    )
}

/// Builds the error for the invalid value of the argument.
fn invalid(name: &str, reason: &str) -> Error {
    Error::new(ErrorCode::InvalidValue, format!("`{name}` {reason}"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
