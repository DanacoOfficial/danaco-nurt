// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::commands::sql
// Responsibility:   The `sql` stage.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `sql` stage.

use std::path::PathBuf;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::sql_text::changes_database;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::Value;

use crate::sql::{self, SqlParams, SqlRequest};

const COMMAND: &str = "sql";

/// Implementation of the `sql` command, which runs SQL statements on an
/// SQLite database file.
///
/// A call whose statements only read opens the database read-only. A call
/// with a statement that changes something, or with `write: true`, is an
/// effect: the operation log preserves the database file and its
/// `-wal`, `-shm` and `-journal` files first, the statements run in one
/// transaction, and `write` is only an explicit form. `write: false` keeps
/// the call read-only, and a statement that changes the database then fails
/// with `E_SQL`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_doc::commands::sql::SqlStage;
///
/// let descriptor = SqlStage.descriptor();
/// assert_eq!(descriptor.command, "sql");
/// assert!(descriptor.source);
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct SqlStage;

impl StageImpl for SqlStage {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the argument types and that the query holds a statement.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` for an argument of another type, with
    /// `E_MISSING_PARAM` without a path or a query, and with `E_SQL` when the
    /// query holds no statement.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let path = path_arg(args)?;
        let query = query_arg(args)?;
        params_arg(args)?;
        write_arg(args)?;
        if sql::statement_count(&query) == 0 {
            return Err(Error::new(
                ErrorCode::Sql,
                "`query` holds no SQL statement; pass at least one statement",
            )
            .with_problem("empty_query"));
        }
        Ok(StaticInfo {
            paths: vec![path],
            ..StaticInfo::default()
        })
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl ReadStage for SqlStage {
    /// Streams the rows of read-only statements.
    ///
    /// # Errors
    ///
    /// Fails with `E_STAGE_FAILED` when changes are allowed, because changes
    /// run in the effect step. Other failures are those of the command,
    /// such as `E_NOT_FOUND`, `E_DOC_PARSE`, `E_SQL`, `E_IN_USE`,
    /// `E_PERMISSION` and `E_IO`.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let request = request(args, ctx)?;
        if request.write {
            return Err(Error::new(
                ErrorCode::StageFailed,
                "`sql` with `write: true` changes the database and runs in the effect step",
            ));
        }
        Ok(StageOutput::records(sql::read_rows(request, ctx)?))
    }
}

impl EffectStage for SqlStage {
    /// Checks the database file and plans one change of it.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND`, `E_PERMISSION`, `E_IO` or `E_DOC_PARSE` for
    /// the database file, and with the argument errors of the static check.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let request = request(args, ctx)?;
        sql::check_file(&request)?;
        let mut plan = EffectPlan::new();
        if request.write {
            plan.changes.extend(sql::planned_changes(&request)?);
            plan.irreversible
                .extend(sql::planned_irreversible(&request));
        }
        Ok(plan.with_state(request))
    }

    /// Runs the statements, through the transaction when changes are
    /// allowed.
    ///
    /// # Errors
    ///
    /// Fails with `E_SQL` for a statement that fails or is refused, with
    /// `E_IN_USE` when the database stays locked longer than
    /// `sql.busy_timeout`, with `E_DOC_PARSE` for a damaged database, with
    /// `E_LIMIT` when the statements return more rows than the execution may
    /// hold, with `E_CANCELLED` or `E_TIMEOUT`, and with the errors of the
    /// transaction.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let request = match plan.take_state::<SqlRequest>() {
            Some(request) => request,
            None => request(args, ctx)?,
        };
        if !request.write {
            return Ok(EffectOutcome::new(StageOutput::records(sql::read_rows(
                request, ctx,
            )?)));
        }
        let outcome = sql::write(&request, tx, ctx)?;
        let mut effect = EffectOutcome::new(StageOutput::records(RecordStream::from_records(
            outcome.rows,
        )));
        effect.changes.push(outcome.change);
        effect.changes.extend(outcome.others);
        effect.irreversible = outcome.irreversible;
        Ok(effect)
    }
}

/// Builds the request from the arguments.
fn request(args: &BoundArgs, ctx: &ExecCtx) -> Result<SqlRequest> {
    let display = path_arg(args)?;
    let query = query_arg(args)?;
    let write = write_arg(args)?.unwrap_or_else(|| changes_database(&query));
    Ok(SqlRequest {
        path: PathBuf::from(&display),
        display,
        query,
        params: params_arg(args)?,
        write,
        base: base_dir(ctx),
        busy_timeout: ctx.config().sql.busy_timeout.as_std(),
    })
}

/// Directory against which relative files of `ATTACH` and `VACUUM INTO` are
/// resolved: the `base` option, else `scope.base`.
fn base_dir(ctx: &ExecCtx) -> Option<PathBuf> {
    ctx.options()
        .base
        .as_deref()
        .or(ctx.config().scope.base.as_deref())
        .map(PathBuf::from)
}

/// Returns the path given in the arguments.
fn path_arg(args: &BoundArgs) -> Result<String> {
    match args.require("path")? {
        Value::Path(path) | Value::Text(path) => Ok(path.clone()),
        other => Err(type_error("path", "path", other)),
    }
}

/// Returns the query given in the arguments.
fn query_arg(args: &BoundArgs) -> Result<String> {
    match args.require("query")? {
        Value::Text(query) => Ok(query.clone()),
        other => Err(type_error("query", "text", other)),
    }
}

/// Returns the parameters given in the arguments.
fn params_arg(args: &BoundArgs) -> Result<SqlParams> {
    match args.value("params") {
        None | Some(Value::Null) => Ok(SqlParams::List(Vec::new())),
        Some(Value::List(values)) => Ok(SqlParams::List(values.clone())),
        Some(Value::Map(fields)) => Ok(SqlParams::Map(fields.clone())),
        Some(other) => Err(type_error("params", "list or map", other)),
    }
}

/// The explicit `write`; without it the statements decide.
fn write_arg(args: &BoundArgs) -> Result<Option<bool>> {
    args.bool("write")
}

/// Builds the error of an argument of a wrong type.
fn type_error(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`sql` expects {expected} for `{name}`, not {}; pass a {expected}",
            found.type_name()
        ),
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
