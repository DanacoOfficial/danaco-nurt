// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::substitute
// Responsibility:   Values of pipelines written in parentheses in the arguments of a stage: the output of a program or the only field of a record.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Values of pipelines written in parentheses in the arguments of a stage.
//!
//! The binder writes `run ["git", "checkout", (run ["git", "rev-parse",
//! "HEAD"])]` as a stage whose argument holds the call
//! `output_of(<pipeline>)` ([`OUTPUT_OF`]). Before the arguments of the stage
//! are bound, [`ExprBinding::bind_stage`] runs every such pipeline and
//! replaces the call by its value, as `$(…)` does in a shell:
//!
//! * the output of a `run` is its standard output as text, without the line
//!   breaks at its end; a program that exits with a code other than 0 fails the
//!   substitution, because a value taken from a failed program is not the
//!   value the program meant;
//! * the output of a reading pipeline is the only field of its only record,
//!   the only record, or the list of its records.
//!
//! A preview runs no program: the value of a pipeline that has an effect is an
//! empty text.

use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};

use nurt_contracts::bound::{
    BoundArg, BoundExpr, BoundHead, BoundMapEntry, BoundPipeline, BoundRef,
};
use nurt_contracts::bound::{BoundStage, OUTPUT_OF};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::{BoundArgs, ExecCtx, ExecStep, StageInput};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::eval::ExprBinding;
use crate::flow::at_step;
use crate::outcome::ResultData;

/// Largest output of a program that becomes a value, in bytes.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Prefix of the names that hold the values of the pipelines of one stage
/// while its arguments are bound.
const NAME_PREFIX: &str = "__output_of_";

/// Counter that makes the names of the values of concurrent stages differ.
static NEXT_NAME: AtomicU64 = AtomicU64::new(0);

impl ExprBinding {
    /// Bound arguments of a stage whose arguments may hold pipelines written
    /// in parentheses.
    ///
    /// Every such pipeline runs first and its value takes the place of the
    /// pipeline; then the arguments are bound as [`ExprBinding::bind`] does.
    /// The names that hold the values are dropped afterwards.
    ///
    /// # Errors
    ///
    /// Fails with the error of a pipeline, with `E_STAGE_FAILED` for a program
    /// that exits with a code other than 0, with `E_LIMIT` for an output that
    /// is larger than 16 MiB, and with `E_IO` when the file of the output
    /// cannot be read.
    pub(crate) fn bind_stage(&self, stage: &BoundStage, ctx: &ExecCtx) -> Result<BoundArgs> {
        if !stage.args.iter().any(|arg| holds_output(&arg.value)) {
            return self.bind(stage, ctx.clock());
        }
        let outer = self.names();
        let resolved = self.resolve_stage(stage, ctx);
        let bound = resolved.and_then(|resolved| self.bind(&resolved, ctx.clock()));
        self.restore_names(outer);
        bound
    }

    fn resolve_stage(&self, stage: &BoundStage, ctx: &ExecCtx) -> Result<BoundStage> {
        let mut resolved = stage.clone();
        resolved.args = stage
            .args
            .iter()
            .map(|arg| {
                Ok(BoundArg {
                    value: self.replace(&arg.value, ctx)?,
                    ..arg.clone()
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(resolved)
    }

    fn replace(&self, expr: &BoundExpr, ctx: &ExecCtx) -> Result<BoundExpr> {
        if !holds_output(expr) {
            return Ok(expr.clone());
        }
        Ok(match expr {
            BoundExpr::Call { function, args } => match args.as_slice() {
                [BoundExpr::Sub { p }] if function == OUTPUT_OF => {
                    let value = value_of(p, ctx)?;
                    let name =
                        format!("{NAME_PREFIX}{}", NEXT_NAME.fetch_add(1, Ordering::Relaxed));
                    self.define(name.clone(), value);
                    BoundExpr::Ref(BoundRef {
                        name,
                        fields: Vec::new(),
                    })
                }
                _ => BoundExpr::Call {
                    function: function.clone(),
                    args: args
                        .iter()
                        .map(|arg| self.replace(arg, ctx))
                        .collect::<Result<Vec<_>>>()?,
                },
            },
            BoundExpr::List { items } => BoundExpr::List {
                items: items
                    .iter()
                    .map(|item| self.replace(item, ctx))
                    .collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::Map { entries } => BoundExpr::Map {
                entries: entries
                    .iter()
                    .map(|entry| {
                        Ok(BoundMapEntry {
                            k: entry.k.clone(),
                            v: self.replace(&entry.v, ctx)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            },
            BoundExpr::Un { op, x } => BoundExpr::Un {
                op: *op,
                x: Box::new(self.replace(x, ctx)?),
            },
            BoundExpr::Spread { x } => BoundExpr::Spread {
                x: Box::new(self.replace(x, ctx)?),
            },
            BoundExpr::Bin { op, l, r } => BoundExpr::Bin {
                op: *op,
                l: Box::new(self.replace(l, ctx)?),
                r: Box::new(self.replace(r, ctx)?),
            },
            BoundExpr::Field { name, of: Some(of) } => BoundExpr::Field {
                name: name.clone(),
                of: Some(Box::new(self.replace(of, ctx)?)),
            },
            other => other.clone(),
        })
    }
}

/// Whether the expression holds a call of [`OUTPUT_OF`].
fn holds_output(expr: &BoundExpr) -> bool {
    match expr {
        BoundExpr::Call { function, args } => {
            function == OUTPUT_OF || args.iter().any(holds_output)
        }
        BoundExpr::List { items } => items.iter().any(holds_output),
        BoundExpr::Map { entries } => entries.iter().any(|entry| holds_output(&entry.v)),
        BoundExpr::Un { x, .. } | BoundExpr::Spread { x } => holds_output(x),
        BoundExpr::Bin { l, r, .. } => holds_output(l) || holds_output(r),
        BoundExpr::Field { of: Some(of), .. } => holds_output(of),
        _ => false,
    }
}

/// Runs the pipeline and takes its value.
fn value_of(pipeline: &BoundPipeline, ctx: &ExecCtx) -> Result<Value> {
    if has_effect(pipeline) && ctx.options().preview == Some(true) {
        return Ok(Value::Text(String::new()));
    }
    let max = ctx.limits().max_records;
    let output = ctx
        .pipelines()?
        .run(pipeline, StageInput::none(), ctx)
        .map_err(|error| at_step(error, ExecStep::Read))?;
    let data =
        ResultData::collect(output.into(), max).map_err(|error| at_step(error, ExecStep::Read))?;
    if let [record] = data.records.as_slice()
        && record.kind == RecordKind::Exec
    {
        return output_text(record).map_err(|error| at_step(error, ExecStep::Read));
    }
    Ok(scalar_of(&data))
}

/// Whether a stage of the pipeline runs a program or changes the world.
fn has_effect(pipeline: &BoundPipeline) -> bool {
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    head.into_iter()
        .chain(&pipeline.stages)
        .any(|stage| stage.phase.is_effect())
}

/// The standard output of a finished program as text, without the line
/// breaks at its end.
fn output_text(record: &Record) -> Result<Value> {
    if let Some(Value::Int(code)) = record.get("exit_code")
        && *code != 0
    {
        let command = match record.get("command") {
            Some(Value::List(words)) => words
                .iter()
                .filter_map(|word| match word {
                    Value::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" "),
            _ => String::new(),
        };
        return Err(Error::new(
            ErrorCode::StageFailed,
            format!(
                "the program `{command}` exited with {code}; the output of a failed program is not used as a value"
            ),
        )
        .with_problem("substitution_failed"));
    }
    let file = ["stdout_file", "output_file"]
        .into_iter()
        .find_map(|name| match record.get(name) {
            Some(Value::Path(path) | Value::Text(path)) => Some(path.clone()),
            _ => None,
        });
    let text = match file {
        Some(path) => String::from_utf8_lossy(&read_limited(&path)?).into_owned(),
        None => match record.get("stdout") {
            Some(Value::Text(text)) => text.clone(),
            _ => String::new(),
        },
    };
    Ok(Value::Text(text.trim_end_matches(['\n', '\r']).to_owned()))
}

fn read_limited(path: &str) -> Result<Vec<u8>> {
    let failed = |error: std::io::Error| {
        Error::new(
            ErrorCode::Io,
            format!("cannot read the output of the program in {path}: {error}"),
        )
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(failed)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > MAX_BYTES) {
        return Err(Error::new(
            ErrorCode::Limit,
            format!(
                "the output of the program is larger than {MAX_BYTES} bytes, the largest value"
            ),
        ));
    }
    Ok(bytes)
}

/// Value of a reading pipeline inside an expression: the only field of the
/// only record, the only record, or the list of records.
pub(crate) fn scalar_of(data: &ResultData) -> Value {
    if let Some(value) = &data.value {
        return value.clone();
    }
    match data.records.as_slice() {
        [record] => single_field(record),
        _ => data.to_value(),
    }
}

fn single_field(record: &Record) -> Value {
    if record.kind == RecordKind::Value
        && let Some(value) = record.get("value")
    {
        return value.clone();
    }
    let mut fields = record
        .fields
        .iter()
        .filter(|(_, value)| !matches!(value, Value::Null));
    match (fields.next(), fields.next()) {
        (Some((_, value)), None) => value.clone(),
        _ => Value::Record(record.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> BoundExpr {
        BoundExpr::Text {
            v: value.to_owned(),
        }
    }

    fn output_call() -> BoundExpr {
        BoundExpr::Call {
            function: OUTPUT_OF.to_owned(),
            args: vec![BoundExpr::Sub {
                p: BoundPipeline {
                    head: BoundHead::Ref(BoundRef {
                        name: "x".to_owned(),
                        fields: Vec::new(),
                    }),
                    stages: Vec::new(),
                    span: None,
                },
            }],
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("nurt-substitute-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_call_of_output_of_is_found_inside_lists_and_operations() {
        assert!(holds_output(&BoundExpr::List {
            items: vec![text("a"), output_call()],
        }));
        assert!(holds_output(&BoundExpr::Bin {
            op: nurt_contracts::ast::BinOp::Eq,
            l: Box::new(text("a")),
            r: Box::new(output_call()),
        }));
        assert!(!holds_output(&BoundExpr::List {
            items: vec![text("a")],
        }));
    }

    #[test]
    fn a_stage_without_a_pipeline_in_parentheses_binds_as_before() {
        assert!(!holds_output(&text("plain")));
        assert!(!holds_output(&BoundExpr::Null));
    }

    #[test]
    fn the_line_breaks_at_the_end_of_an_output_are_removed() {
        let record = Record::new(RecordKind::Exec)
            .with("exit_code", Value::Int(0))
            .with("stdout", Value::Text("abc\r\n\n".to_owned()));
        assert_eq!(output_text(&record).unwrap(), Value::Text("abc".to_owned()));
    }

    #[test]
    fn the_output_of_a_failed_program_is_not_a_value() {
        let record = Record::new(RecordKind::Exec)
            .with("exit_code", Value::Int(2))
            .with(
                "command",
                Value::List(vec![Value::Text("false".to_owned())]),
            )
            .with("stdout", Value::Text("x".to_owned()));
        let error = output_text(&record).unwrap_err();
        assert_eq!(error.code(), ErrorCode::StageFailed);
    }

    #[test]
    fn the_output_is_read_from_the_file_of_the_run() {
        let path = scratch("whole.txt");
        std::fs::write(&path, "line one\nline two\n").unwrap();
        let record = Record::new(RecordKind::Exec)
            .with("exit_code", Value::Int(0))
            .with("stdout", Value::Text("line one\n".to_owned()))
            .with(
                "stdout_file",
                Value::Path(path.to_string_lossy().into_owned()),
            );
        let value = output_text(&record).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(value, Value::Text("line one\nline two".to_owned()));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_io_error() {
        let record = Record::new(RecordKind::Exec)
            .with("exit_code", Value::Int(0))
            .with(
                "stdout_file",
                Value::Path(scratch("missing.txt").to_string_lossy().into_owned()),
            );
        assert_eq!(output_text(&record).unwrap_err().code(), ErrorCode::Io);
    }

    #[test]
    fn the_only_field_of_the_only_record_is_the_value() {
        let record = Record::new(RecordKind::Value).with("value", Value::Int(7));
        assert_eq!(single_field(&record), Value::Int(7));
        let many = Record::new(RecordKind::Exec)
            .with("a", Value::Int(1))
            .with("b", Value::Int(2));
        assert_eq!(single_field(&many), Value::Record(many.clone()));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
