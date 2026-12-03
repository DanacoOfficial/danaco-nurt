// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::substitution
// Responsibility:   Programs whose output is a file the main program receives as an argument.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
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

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::journal::MutationTx;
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

/// Temporary files of a run; they are removed when the value is dropped.
#[derive(Default)]
pub(super) struct Files {
    paths: Vec<PathBuf>,
}

impl Drop for Files {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = std::fs::remove_file(path);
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
        let marker = format!("<{}>", substitution.name);
        let text = path.to_string_lossy().into_owned();
        let mut used = false;
        for arg in &mut main.request.spawn.args {
            let current = arg.to_string_lossy().into_owned();
            if current.contains(&marker) {
                *arg = OsString::from(current.replace(&marker, &text));
                used = true;
            }
        }
        if !used {
            return Err(Error::new(
                ErrorCode::Arg,
                format!(
                    "no argument of the command contains `{marker}`, the place of the file of `as_file` `{}`",
                    substitution.name
                ),
            )
            .with_fix(format!("write `{marker}` where the program takes the file")));
        }
    }
    Ok(files)
}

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
