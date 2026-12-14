// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::builtins::process
// Responsibility:   Functions that read facts of the running program: process identifiers, host name, elapsed time and environment variables.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Functions that read facts of the running program: process identifiers,
//! host name, elapsed time and environment variables.
//!
//! The facts come from the environment of the evaluation
//! ([`EvalEnv::facts`](crate::EvalEnv::facts)), so an evaluation stays
//! reproducible for a given environment. In an environment without facts the
//! functions end with `E_UNSUPPORTED`.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::value::{Duration, Value};

use super::{Args, CallCtx, text_of};
use crate::env::RunFacts;

/// Calls the process function `name`; `None` when `name` is not one of them.
pub(super) fn call(name: &str, args: &Args, ctx: &CallCtx<'_>) -> Option<Result<Value>> {
    let result = match name {
        "pid" => fact(name, args, ctx, |facts| Ok(Value::Int(facts.process_id()))),
        "parent_pid" => fact(name, args, ctx, |facts| {
            facts.parent_process_id().map(Value::Int).ok_or_else(|| {
                Error::new(
                    ErrorCode::Unsupported,
                    "`parent_pid` is not known on this host; read the parent with the command `processes`",
                )
            })
        }),
        "hostname" => fact(name, args, ctx, |facts| Ok(Value::Text(facts.hostname()))),
        "elapsed" => fact(name, args, ctx, |facts| {
            let millis = i64::try_from(facts.elapsed().as_millis()).unwrap_or(i64::MAX);
            Ok(Value::Duration(Duration::from_millis(millis)))
        }),
        "env" => variable(args, ctx),
        _ => return None,
    };
    Some(result)
}

/// Calls `read` with the facts of the evaluation, after the check that the
/// function takes no argument.
fn fact(
    function: &str,
    args: &Args,
    ctx: &CallCtx<'_>,
    read: impl FnOnce(&dyn RunFacts) -> Result<Value>,
) -> Result<Value> {
    args.exactly(function, 0)?;
    read(facts_of(function, ctx)?)
}

/// Returns the facts of the process, or an unsupported error when the environment has none.
fn facts_of<'c>(function: &str, ctx: &'c CallCtx<'_>) -> Result<&'c dyn RunFacts> {
    ctx.env.facts().ok_or_else(|| {
        Error::new(
            ErrorCode::Unsupported,
            format!("`{function}` needs a running program; this evaluation has no facts about one"),
        )
    })
}

/// `env(name)`: the value of the environment variable of the engine process,
/// `null` when it is not set. A variable set with `session` is given to the
/// programs of `run` and is not part of this environment.
fn variable(args: &Args, ctx: &CallCtx<'_>) -> Result<Value> {
    args.exactly("env", 1)?;
    let name = match args.get(0) {
        Value::Null => return Ok(Value::Null),
        other => text_of("env", other)?,
    };
    let facts = facts_of("env", ctx)?;
    Ok(facts.variable(name).map_or(Value::Null, Value::Text))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
