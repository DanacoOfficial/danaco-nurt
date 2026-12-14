// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::pipe::stages
// Responsibility:   The programs of a byte pipe: the arguments of each program from the arguments of the call.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The programs of a byte pipe: the arguments of each program from the
//! arguments of the call.
//!
//! A byte pipe is written in two forms. A list of commands, `run [["a"],
//! ["b"]]`, gives every program the parameters of the call. A chain,
//! `run ["a"] |> run ["b"] input: stdin`, is bound by `nurt-bind` as the first
//! `run` with the parameter `pipe`, which holds the parameters of every later
//! `run` as a map. A later program takes the limits, the environment and the
//! working directory of the first one unless its map gives its own; the
//! parameters that describe the result of the whole pipe (the view of the
//! output, the change detection) are the ones of the first `run`.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::{ArgValue, BoundArgs};
use nurt_contracts::value::{Fields, Value};

/// Parameters a later program of a chain may give: they describe one program.
const STAGE_PARAMS: [&str; 11] = [
    "command",
    "cwd",
    "env",
    "inherit_env",
    "timeout",
    "idle_timeout",
    "max_cpu",
    "max_memory",
    "priority",
    "merge_stderr",
    "fds",
];

/// Parameters of the first program that a later program does not inherit.
const PER_PROGRAM: [&str; 5] = ["stdin", "merge_stderr", "input", "pipe", "fds"];

/// Parameters that describe the result of the whole pipe.
const PIPE_WIDE: [&str; 20] = [
    "stdout",
    "stderr",
    "tee",
    "mode",
    "show",
    "head",
    "tail",
    "max_bytes",
    "filter",
    "context",
    "dedupe",
    "quiet_on_success",
    "output_encoding",
    "watch",
    "track_changes",
    "label",
    "description",
    "progress",
    "summary",
    "pipefail",
];

/// Form in which the pipe was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::stage::run) enum Form {
    /// A list of commands: every program has the parameters of the call and
    /// `merge_stderr` joins the standard error of every program to the output.
    Lists,
    /// A chain of `run` stages: every program has its own parameters.
    Chain,
    /// One program with redirections.
    Single,
}

/// The programs of a pipe.
pub(in crate::stage::run) struct Programs {
    /// Form in which the pipe was written.
    pub(super) form: Form,
    /// Arguments of every program, in order; at least two.
    pub(super) args: Vec<BoundArgs>,
}

/// The programs of the pipe the call describes; `None` for a call that runs
/// one program.
///
/// # Errors
///
/// Fails with `E_TYPE` for a command that mixes texts and lists, with
/// `E_ARG` for a list of commands together with `pipe` and for a parameter in
/// `pipe` that the stage does not know or that describes the whole pipe.
pub(in crate::stage::run) fn programs(args: &BoundArgs) -> Result<Option<Programs>> {
    let lists = command_lists(args)?;
    let chain = chain_maps(args)?;
    match (lists, chain) {
        (None, None) if super::redirects(args) => Ok(Some(Programs {
            form: Form::Single,
            args: vec![args.clone()],
        })),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err(Error::new(
            ErrorCode::Arg,
            "`command` holds a list of commands and `pipe` holds more programs; give the pipe in one form",
        )
        .with_fix("run [[\"a\"], [\"b\"]]  or  run [\"a\"] |> run [\"b\"] input: stdin")),
        (Some(lists), None) => {
            if lists.len() < 2 {
                return Err(Error::new(
                    ErrorCode::Arg,
                    "a list of commands holds one command; give the command as a list of texts, or add the programs of the pipe",
                )
                .with_fix("run [\"a\", \"argument\"]"));
            }
            let programs = lists
                .into_iter()
                .enumerate()
                .map(|(position, command)| {
                    let mut stage = args.clone();
                    stage.insert("command", ArgValue::Value(command), false);
                    if position > 0 {
                        for name in ["stdin", "input", "fds"] {
                            stage.insert(name, ArgValue::Absent, true);
                        }
                    }
                    stage
                })
                .collect();
            Ok(Some(Programs {
                form: Form::Lists,
                args: programs,
            }))
        }
        (None, Some(maps)) => {
            let mut first = args.clone();
            first.insert("pipe", ArgValue::Absent, true);
            let mut programs = vec![first];
            for (position, map) in maps.iter().enumerate() {
                programs.push(chained(args, map, position + 2)?);
            }
            Ok(Some(Programs {
                form: Form::Chain,
                args: programs,
            }))
        }
    }
}

/// Commands of a `command` that is a list of lists.
fn command_lists(args: &BoundArgs) -> Result<Option<Vec<Value>>> {
    let Some(Value::List(items)) = args.value("command") else {
        return Ok(None);
    };
    let lists = items
        .iter()
        .filter(|item| matches!(item, Value::List(_)))
        .count();
    if lists == 0 {
        return Ok(None);
    }
    if lists != items.len() {
        return Err(Error::new(
            ErrorCode::Type,
            "`command` mixes texts and lists; give a list of texts for one program or a list of lists for a pipe",
        )
        .with_fix("run [\"a\", \"argument\"]  or  run [[\"a\"], [\"b\"]]"));
    }
    Ok(Some(items.clone()))
}

/// The maps of the parameter `pipe`.
fn chain_maps(args: &BoundArgs) -> Result<Option<Vec<Fields>>> {
    match args.value("pipe") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::List(items)) if items.is_empty() => Ok(None),
        Some(Value::List(items)) => items
            .iter()
            .map(|item| match item {
                Value::Map(fields) => Ok(fields.clone()),
                other => Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`pipe` takes a list of maps of the parameters of `run`, found {}",
                        other.type_name()
                    ),
                )),
            })
            .collect::<Result<Vec<_>>>()
            .map(Some),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`pipe` takes a list of maps of the parameters of `run`, found {}",
                other.type_name()
            ),
        )),
    }
}

/// Arguments of the program at `number` (from 2) of a chain.
fn chained(first: &BoundArgs, map: &Fields, number: usize) -> Result<BoundArgs> {
    let mut stage = first.clone();
    for name in PER_PROGRAM {
        stage.insert(name, ArgValue::Absent, true);
    }
    for (name, value) in map {
        if PIPE_WIDE.contains(&name.as_str()) {
            return Err(Error::new(
                ErrorCode::Arg,
                format!(
                    "`{name}` describes the result of the whole pipe; give it on the first `run`, not on program {number}"
                ),
            )
            .with_found(name.clone()));
        }
        if !STAGE_PARAMS.contains(&name.as_str()) {
            return Err(Error::new(
                ErrorCode::Arg,
                format!(
                    "program {number} of the pipe has no parameter `{name}`; a later program takes {}",
                    STAGE_PARAMS.join(", ")
                ),
            )
            .with_found(name.clone()));
        }
        stage.insert(name.as_str(), ArgValue::Value(value.clone()), false);
    }
    if !map.contains_key("command") {
        return Err(Error::new(
            ErrorCode::MissingParam,
            format!("program {number} of the pipe needs a `command`"),
        ));
    }
    Ok(stage)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
