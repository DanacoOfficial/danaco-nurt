// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::substitution
// Responsibility:   Programs whose output is a file the main program receives as an argument.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programs whose output is a file the main program receives as an argument.
//!
//! `run ["diff", "<a>", "<b>"] as_file: {a: ["sort", "x.txt"], b: ["sort",
//! "y.txt"]}` runs the programs of `as_file` first, writes the standard output
//! of each to a temporary file and replaces `<a>` and `<b>` in the arguments of
//! the main program with the paths of the files, as `diff <(sort x.txt) <(sort
//! y.txt)` does in a shell. The files are removed when the run ends, also after
//! a failure. The same form works on every system because the argument is the
//! path of a plain file in the temporary directory of the host.
//!
//! `as_sink` is the other direction, `>(...)` of a shell: `run ["tool",
//! "--log", "<log>"] as_sink: {log: ["gzip", "-c"]}` gives the program the path
//! of a temporary file, and after the program ended the program of the sink
//! reads that file as its standard input. A shell starts the reader at once and
//! streams the data to it; here the reader starts after the writer ended, which
//! gives the same result for every program that does not need the reader to run
//! while it writes.

use std::ffi::OsString;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::stage::{BoundArgs, ExecCtx};
use nurt_contracts::value::Value;

use super::params::{self, Settings};
use super::pipe;
use super::{LaunchEnv, PlannedLaunch};
use crate::classify::EffectClassifier;
use crate::iface::StdinSource;

/// Counter that makes the names of the temporary files of one process
/// distinct.
static FILES: AtomicU64 = AtomicU64::new(0);

/// One program of `as_file`.
pub(super) struct Substitution {
    name: String,
    launch: PlannedLaunch,
}

/// One program of `as_sink`: it reads the file that the main program wrote.
pub(super) struct Sink {
    name: String,
    launch: PlannedLaunch,
    /// File that receives the standard output of the program; without it the
    /// output is dropped.
    pub(super) stdout: Option<PathBuf>,
}

/// Temporary files of a run; they are removed when the value is dropped.
#[derive(Default)]
pub(super) struct Files {
    paths: Vec<PathBuf>,
}

impl Drop for Files {
    /// Removes the temporary files when the value is dropped.
    fn drop(&mut self) {
        for path in &self.paths {
            std::fs::remove_file(path).ok();
        }
    }
}

/// The programs of `as_file`, planned with the working directory and the
/// environment of the run and without input.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value that is not a command, with `E_ARG` for a
/// name that is not made of letters, digits and `_`, and with the errors of
/// planning a program.
pub(super) fn plan(
    args: &BoundArgs,
    ctx: &ExecCtx,
    settings: &Settings,
    env: &LaunchEnv,
    classifier: &EffectClassifier,
    first_index: usize,
) -> Result<Vec<Substitution>> {
    let fields = match args.value("as_file") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Map(fields)) => fields,
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`as_file` takes a map from names to commands, found {}",
                    other.type_name()
                ),
            ));
        }
    };
    let mut quiet = settings.clone();
    quiet.stdin = StdinSource::Null;
    quiet.merge_stderr = false;
    quiet.descriptors = Vec::new();
    let mut substitutions = Vec::with_capacity(fields.len());
    for (index, (name, value)) in fields.iter().enumerate() {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(Error::new(
                ErrorCode::Arg,
                format!("the name `{name}` of `as_file` has other characters than letters, digits and `_`"),
            )
            .with_found(name.clone()));
        }
        let Value::List(items) = value else {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`as_file` gives `{name}` a {}, not a command",
                    value.type_name()
                ),
            ));
        };
        let command = items
            .iter()
            .map(params::element_text)
            .collect::<Result<Vec<_>>>()?;
        let launch = super::plan_launch(
            ctx,
            &quiet,
            env,
            classifier,
            false,
            first_index + index,
            command,
            Vec::new(),
        )?;
        substitutions.push(Substitution {
            name: name.clone(),
            launch,
        });
    }
    Ok(substitutions)
}

/// Runs the programs of `as_file` and puts the paths of their files into the
/// arguments of `main`.
///
/// # Errors
///
/// Fails with `E_UNSUPPORTED` for a batch file, with `E_ARG` for a name that
/// no argument uses, and with the errors of running a program.
pub(super) fn apply(
    ctx: &ExecCtx,
    substitutions: &[Substitution],
    main: &mut PlannedLaunch,
    tx: &mut dyn MutationTx,
) -> Result<Files> {
    let mut files = Files::default();
    if substitutions.is_empty() {
        return Ok(files);
    }
    if main.request.spawn.raw_command_line.is_some() {
        return Err(Error::new(
            ErrorCode::Unsupported,
            "`as_file` does not apply to a batch file, whose command line is built for the command interpreter",
        )
        .with_fix("run the batch file with the paths written out"));
    }
    for substitution in substitutions {
        let path = temporary_path(ctx, &substitution.name);
        files.paths.push(path.clone());
        pipe::run_into_file(ctx, substitution.launch.request.spawn.clone(), &path, tx)?;
        put_path(main, "as_file", &substitution.name, &path)?;
    }
    Ok(files)
}

/// Replaces `<name>` in the arguments of `main` with `path`.
///
/// # Errors
///
/// Fails with `E_ARG` when no argument contains the marker.
fn put_path(
    main: &mut PlannedLaunch,
    parameter: &str,
    name: &str,
    path: &std::path::Path,
) -> Result<()> {
    let marker = format!("<{name}>");
    let text = path.to_string_lossy().into_owned();
    let mut used = false;
    for arg in &mut main.request.spawn.args {
        let current = arg.to_string_lossy().into_owned();
        if current.contains(&marker) {
            *arg = OsString::from(current.replace(&marker, &text));
            used = true;
        }
    }
    if used {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::Arg,
        format!(
            "no argument of the command contains `{marker}`, the place of the file of `{parameter}` `{name}`"
        ),
    )
    .with_fix(format!("write `{marker}` where the program takes the file")))
}

/// The programs of `as_sink`, planned with the working directory and the
/// environment of the run. A value is a command, or a map with the `command`
/// and the file `stdout` that receives its output.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value that is not a command or a map, with
/// `E_ARG` for a name that is not made of letters, digits and `_` and for a
/// parameter of the map other than `command` and `stdout`, and with the errors
/// of planning a program.
pub(super) fn plan_sinks(
    args: &BoundArgs,
    ctx: &ExecCtx,
    settings: &Settings,
    env: &LaunchEnv,
    classifier: &EffectClassifier,
    first_index: usize,
) -> Result<Vec<Sink>> {
    let fields = match args.value("as_sink") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Map(fields)) => fields,
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`as_sink` takes a map from names to commands, found {}",
                    other.type_name()
                ),
            ));
        }
    };
    let mut quiet = settings.clone();
    quiet.stdin = StdinSource::Null;
    quiet.merge_stderr = false;
    quiet.descriptors = Vec::new();
    let mut sinks = Vec::with_capacity(fields.len());
    for (index, (name, value)) in fields.iter().enumerate() {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(Error::new(
                ErrorCode::Arg,
                format!("the name `{name}` of `as_sink` has other characters than letters, digits and `_`"),
            )
            .with_found(name.clone()));
        }
        let (items, stdout) = sink_parts(name, value)?;
        let command = items
            .iter()
            .map(params::element_text)
            .collect::<Result<Vec<_>>>()?;
        let stdout = stdout
            .map(|file| params::path_value("as_sink", file, Some(settings.cwd.as_path())))
            .transpose()?;
        let launch = super::plan_launch(
            ctx,
            &quiet,
            env,
            classifier,
            false,
            first_index + index,
            command,
            Vec::new(),
        )?;
        sinks.push(Sink {
            name: name.clone(),
            launch,
            stdout,
        });
    }
    Ok(sinks)
}

/// The command and the output file of one value of `as_sink`.
fn sink_parts<'v>(name: &str, value: &'v Value) -> Result<(&'v [Value], Option<&'v Value>)> {
    match value {
        Value::List(items) => Ok((items.as_slice(), None)),
        Value::Map(fields) => {
            if let Some(other) = fields
                .keys()
                .find(|key| !matches!(key.as_str(), "command" | "stdout"))
            {
                return Err(Error::new(
                    ErrorCode::Arg,
                    format!(
                        "`as_sink` `{name}` has the parameter `{other}`; a sink takes `command` and `stdout`"
                    ),
                )
                .with_found(other.clone()));
            }
            match fields.get("command") {
                Some(Value::List(items)) => Ok((items.as_slice(), fields.get("stdout"))),
                _ => Err(Error::new(
                    ErrorCode::Type,
                    format!("`as_sink` `{name}` needs a `command` that is a list of texts"),
                )),
            }
        }
        other => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`as_sink` gives `{name}` a {}, not a command",
                other.type_name()
            ),
        )),
    }
}

/// Creates the empty file of every sink and puts its path into the arguments
/// of `main`. The files are removed with `files`.
///
/// # Errors
///
/// Fails with `E_UNSUPPORTED` for a batch file, with `E_ARG` for a name that
/// no argument uses, and with `E_IO` when a file cannot be created.
pub(super) fn prepare_sinks(
    ctx: &ExecCtx,
    sinks: &[Sink],
    main: &mut PlannedLaunch,
    files: &mut Files,
) -> Result<Vec<PathBuf>> {
    if sinks.is_empty() {
        return Ok(Vec::new());
    }
    if main.request.spawn.raw_command_line.is_some() {
        return Err(Error::new(
            ErrorCode::Unsupported,
            "`as_sink` does not apply to a batch file, whose command line is built for the command interpreter",
        )
        .with_fix("run the batch file with the paths written out"));
    }
    let mut paths = Vec::with_capacity(sinks.len());
    for sink in sinks {
        let path = temporary_path(ctx, &sink.name);
        // The program may write nothing; the reader then reads an empty file.
        File::create(&path).map_err(|error| {
            Error::new(
                ErrorCode::Io,
                format!(
                    "cannot create the file {} of `as_sink`: {error}",
                    path.display()
                ),
            )
        })?;
        files.paths.push(path.clone());
        put_path(main, "as_sink", &sink.name, &path)?;
        paths.push(path);
    }
    Ok(paths)
}

/// Runs the programs of `as_sink` after the main program ended, each with the
/// content of its file as standard input.
///
/// # Errors
///
/// Fails with `E_STAGE_FAILED` for a program that ends with a code other than
/// 0, and with the errors of running a program.
pub(super) fn run_sinks(
    ctx: &ExecCtx,
    sinks: &[Sink],
    paths: &[PathBuf],
    files: &mut Files,
    tx: &mut dyn MutationTx,
) -> Result<()> {
    for (sink, input) in sinks.iter().zip(paths) {
        let mut spawn = sink.launch.request.spawn.clone();
        spawn.stdin = StdinSource::File(input.clone());
        let output = match &sink.stdout {
            Some(path) => path.clone(),
            None => {
                let dropped = temporary_path(ctx, "dropped");
                files.paths.push(dropped.clone());
                dropped
            }
        };
        let status = pipe::run_into_file(ctx, spawn, &output, tx)?;
        if status != 0 {
            return Err(Error::new(
                ErrorCode::StageFailed,
                format!(
                    "the program of `as_sink` `{}` ended with {status}; the main program had ended before it",
                    sink.name
                ),
            ));
        }
    }
    Ok(())
}

/// Returns the path of the temporary file with the name.
fn temporary_path(ctx: &ExecCtx, name: &str) -> PathBuf {
    ctx.host().info().temp.join(format!(
        "nurt-subst-{}-{}-{name}",
        std::process::id(),
        FILES.fetch_add(1, Ordering::Relaxed)
    ))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
