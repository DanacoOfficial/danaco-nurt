// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::stages::join
// Responsibility:   The stage `join`.
// Dependencies:     nurt_contracts, nurt_types
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stage `join`.

use std::collections::BTreeMap;

use nurt_contracts::bound::{BoundExpr, BoundHead, BoundPipeline};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::stage::{
    ArgValue, BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, StageData, StageDescriptor,
    StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};
use nurt_types::OrderedValue;
use serde_json::json;

use super::common::{
    Description, Key, Parts, descriptor, fused, invalid_value, key_value, keys, len_u64,
    limit_error, missing_param, require_present, type_error,
};

const COMMAND: &str = "join";
const RIGHT: &str = "right";
const ON: &str = "on";
const RIGHT_ON: &str = "right_on";
const INTO: &str = "into";
const KIND: &str = "kind";
const DEFAULT_INTO: &str = "right";
const KIND_LEFT: &str = "left";
const KIND_INNER: &str = "inner";

/// Records of the right side grouped by the value of their key, in the order
/// of the right side.
type Table = BTreeMap<OrderedValue, Vec<Value>>;

/// `join right on right_on into kind`: attaches to each record the records of
/// another stream that have the same key.
///
/// The right side is a pipeline without effect or a named result. Every
/// record of the input stays one record, in the order of the input, with the
/// matching records of the right side in the list field `into`, so that a
/// relation of one to many produces no duplicates. With `kind: inner` an
/// input record without a match is dropped; with `kind: left` it stays with
/// an empty list. A key of `null` matches nothing. The right side is held in
/// memory within `limits.max_records` of the context.
#[derive(Debug, Clone, Copy, Default)]
pub struct Join;

impl StageImpl for Join {
    /// Describes `join` as a stage that reads records of any kind.
    fn descriptor(&self) -> StageDescriptor {
        descriptor(COMMAND, InputKinds::Any)
    }

    /// Checks the arguments before the run: the right side and the key are
    /// given, `kind` is known and a pipeline on the right side has no effect.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        require_present(args, RIGHT)?;
        left_key(args)?;
        kind_is_left(args)?;
        if let Some(pipeline) = right_pipeline(args) {
            ensure_read_only(pipeline)?;
        }
        Ok(StaticInfo::default())
    }

    /// Gives the read interface of the stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Join {
    /// Reads the right side, then streams the input records with their
    /// matches; fails with `E_UNKNOWN_FIELD`, `E_LIMIT` or `E_INVALID_VALUE`.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let left = left_key(args)?;
        let right = right_key(args, &left);
        let keep_unmatched = kind_is_left(args)?;
        let into = args.text(INTO)?.unwrap_or(DEFAULT_INTO).to_owned();
        let table = build_table(&right_records(args, ctx)?, &right, ctx)?;
        let parts = Parts::of(input, ctx)?;
        let joined = parts.records.filter_map(move |item| {
            let record = match item {
                Ok(record) => record,
                Err(error) => return Some(Err(error)),
            };
            attach(record, &left, &into, &table, keep_unmatched, ctx).transpose()
        });
        Ok(Description {
            header: parts.header,
            order: parts.order,
            render: None,
        }
        .stream(fused(joined)))
    }
}

/// Key of the input records: the parameter `on`.
fn left_key(args: &BoundArgs) -> Result<Vec<Key>> {
    let keys = keys(args, ON)?;
    if keys.is_empty() {
        return Err(missing_param(args, ON));
    }
    Ok(keys)
}

/// Key of the right side: the parameter `right_on`, or the key of the input.
fn right_key(args: &BoundArgs, left: &[Key]) -> Vec<Key> {
    match keys(args, RIGHT_ON) {
        Ok(found) if !found.is_empty() => found,
        _ => left.to_vec(),
    }
}

/// Whether unmatched input records stay in the output (`kind: left`).
fn kind_is_left(args: &BoundArgs) -> Result<bool> {
    match args.text(KIND)?.unwrap_or(KIND_INNER) {
        KIND_INNER => Ok(false),
        KIND_LEFT => Ok(true),
        other => Err(invalid_value(
            format!(
                "`{COMMAND}` needs `{KIND_INNER}` or `{KIND_LEFT}` for `{KIND}`, found {other}"
            ),
            other,
        )),
    }
}

/// Pipeline given for the right side, when it is not a named result.
fn right_pipeline(args: &BoundArgs) -> Option<&BoundPipeline> {
    match args.get(RIGHT) {
        Some(ArgValue::Pipeline(pipeline) | ArgValue::Expr(BoundExpr::Sub { p: pipeline })) => {
            Some(pipeline)
        }
        _ => None,
    }
}

/// Fails with `E_ARG` when a stage of the pipeline has an effect.
fn ensure_read_only(pipeline: &BoundPipeline) -> Result<()> {
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    for stage in head.into_iter().chain(&pipeline.stages) {
        if stage.effect != EffectKind::Read {
            return Err(Error::new(
                ErrorCode::Arg,
                format!(
                    "`{COMMAND}` reads the right side only; `{}` changes state",
                    stage.name
                ),
            )
            .with_found(stage.name.clone()));
        }
    }
    Ok(())
}

/// Records of the right side: the output of the pipeline or the named result.
fn right_records(args: &BoundArgs, ctx: &ExecCtx) -> Result<Vec<Record>> {
    let max = ctx.limits().max_records;
    if let Some(pipeline) = right_pipeline(args) {
        let output = ctx.pipelines()?.run(pipeline, StageInput::none(), ctx)?;
        let StageData::Records(stream) = output.data else {
            return Err(type_error(args, RIGHT, &["records"], "other data"));
        };
        let mut records = Vec::new();
        for item in stream.checked(ctx) {
            if len_u64(records.len()) >= max {
                return Err(limit_error(COMMAND, max));
            }
            records.push(item?);
        }
        return Ok(records);
    }
    match args.value(RIGHT) {
        Some(Value::List(items)) => items.iter().map(record_of).collect(),
        Some(Value::Record(record)) => Ok(vec![record.clone()]),
        Some(other) => Err(type_error(
            args,
            RIGHT,
            &["pipeline", "records"],
            other.type_name(),
        )),
        None => Err(missing_param(args, RIGHT)),
    }
}

/// Record held in an item of a named result; `E_TYPE` for another value.
fn record_of(value: &Value) -> Result<Record> {
    match value {
        Value::Record(record) => Ok(record.clone()),
        other => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{COMMAND}` joins records, found {} in the right side",
                other.type_name()
            ),
        )),
    }
}

/// Groups the records of the right side by key; a `null` key is skipped.
fn build_table(records: &[Record], right: &[Key], ctx: &ExecCtx) -> Result<Table> {
    let mut table = Table::new();
    for record in records {
        let key = key_value(right, record, ctx)?;
        if !key.is_null() {
            table
                .entry(OrderedValue(key))
                .or_default()
                .push(Value::Record(record.clone()));
        }
    }
    Ok(table)
}

/// Adds the matches to a record; `None` drops an unmatched record of an
/// inner join.
fn attach(
    mut record: Record,
    left: &[Key],
    into: &str,
    table: &Table,
    keep_unmatched: bool,
    ctx: &ExecCtx,
) -> Result<Option<Record>> {
    let key = key_value(left, &record, ctx)?;
    let matches = if key.is_null() {
        None
    } else {
        table.get(&OrderedValue(key))
    };
    if matches.is_none() && !keep_unmatched {
        return Ok(None);
    }
    if record.get(into).is_some() {
        return Err(invalid_value(
            format!("`{COMMAND}` cannot store the matches in `{into}`: the record has that field"),
            into,
        )
        .with_detail("problem", json!("field_exists")));
    }
    record.set(into, Value::List(matches.cloned().unwrap_or_default()));
    Ok(Some(record))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
