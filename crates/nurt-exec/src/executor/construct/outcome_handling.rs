// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::executor::construct::outcome_handling
// Responsibility:   Handling of the outcomes of constructs: announcements, exit codes, error records, rollbacks and trace text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Whether a block holds `break` or `continue` at any depth: the order of the
/// iterations then matters.
pub(super) fn contains_jump(body: &[PlanStatement]) -> bool {
    body.iter().any(|statement| match statement {
        PlanStatement::Construct(construct) => {
            matches!(
                construct.shape,
                ConstructShape::Break
                    | ConstructShape::Continue
                    | ConstructShape::Return { .. }
                    | ConstructShape::Exit { .. }
            ) || construct.blocks().into_iter().any(contains_jump)
        }
        _ => false,
    })
}

/// Components of a path for the comparison of targets: both separators
/// split, and case is folded, so that a case-insensitive volume is treated as
/// overlapping, which is the cautious answer.
pub(super) fn components(path: &str) -> Vec<String> {
    path.split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether two different iterations claim the same target, or one claims a
/// target inside another: every path is compared with all its ancestors and
/// all its descendants among the claims of other iterations.
pub(super) fn overlapping(claimed: &[(String, usize)]) -> bool {
    use std::collections::{HashMap, HashSet};
    let mut exact: HashMap<Vec<String>, HashSet<usize>> = HashMap::new();
    let mut below: HashMap<Vec<String>, HashSet<usize>> = HashMap::new();
    let parsed: Vec<(Vec<String>, usize)> = claimed
        .iter()
        .map(|(path, iteration)| (components(path), *iteration))
        .collect();
    for (path, iteration) in &parsed {
        exact.entry(path.clone()).or_default().insert(*iteration);
        for length in 0..path.len() {
            below
                .entry(path.get(..length).unwrap_or_default().to_vec())
                .or_default()
                .insert(*iteration);
        }
    }
    let others = |set: Option<&HashSet<usize>>, iteration: usize| {
        set.is_some_and(|set| set.iter().any(|other| *other != iteration))
    };
    parsed.iter().any(|(path, iteration)| {
        others(exact.get(path), *iteration)
            || others(below.get(path), *iteration)
            || (0..path.len()).any(|length| {
                others(
                    exact.get(path.get(..length).unwrap_or_default()),
                    *iteration,
                )
            })
    })
}

/// Whether `listed` has an entry of the same reason and detail as `entry`.
pub(super) fn listed_has(listed: &[IrreversibleEntry], entry: &IrreversibleEntry) -> bool {
    listed
        .iter()
        .any(|known| known.reason == entry.reason && known.detail == entry.detail)
}

/// The irreversible stages of a pipeline, from its plan.
pub(super) fn announce_pipeline(pipeline: &PipelinePlan) -> Vec<IrreversibleEntry> {
    let mut found: Vec<IrreversibleEntry> = pipeline
        .all_stages()
        .into_iter()
        .filter(|stage| {
            stage.reversibility == Reversibility::Irreversible
                || matches!(
                    stage.stage.effect,
                    EffectKind::Process | EffectKind::External
                )
        })
        .map(|stage| irreversible_part(stage.command()))
        .collect();
    if let Some(call) = &pipeline.call
        && pipeline.reversibility == Reversibility::Irreversible
    {
        found.push(irreversible_part(&call.name));
    }
    found
}

/// The irreversible stages of the pipelines of a construct, from its plan.
pub(super) fn announce_construct(plan: &ConstructPlan) -> Vec<IrreversibleEntry> {
    let mut found: Vec<IrreversibleEntry> = Vec::new();
    for pipeline in plan.pipelines() {
        for entry in announce_pipeline(pipeline) {
            if !listed_has(&found, &entry) {
                found.push(entry);
            }
        }
    }
    found
}

/// Returns the part of the command that cannot be undone.
pub(super) fn irreversible_part(command: &str) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.detail = Some(format!("`{command}` cannot be rolled back"));
    entry
}

/// Whether the effect of an operation holds a committed log entry.
pub(super) fn handle_op(effect: &Option<EffectReport>) -> bool {
    effect
        .as_ref()
        .and_then(|effect| effect.handle.as_ref())
        .and_then(|handle| handle.op)
        .is_some()
}

/// The integers of a range that `each` visits, from its lower to its upper
/// bound.
pub(super) fn range_items(range: nurt_contracts::value::Range) -> Result<Vec<Value>> {
    let (Some(start), Some(end)) = (range.start(), range.end()) else {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "`each` visits a range with both bounds, for example 1..10",
        )
        .with_stage(ExecStep::Plan));
    };
    let count = i128::from(end) - i128::from(start) + 1;
    if count > MAX_RANGE_ITEMS {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`each` visits a range of at most {MAX_RANGE_ITEMS} items, found {count}"),
        )
        .with_stage(ExecStep::Plan));
    }
    Ok((start..=end).map(Value::Int).collect())
}

/// The exit code of the program that a result describes, when it describes
/// one.
pub(crate) fn exit_code(result: &ResultData) -> Option<i64> {
    result
        .records
        .iter()
        .filter(|record| record.kind == RecordKind::Exec)
        .find_map(|record| match record.get(EXIT_CODE) {
            Some(Value::Int(code)) => Some(*code),
            _ => None,
        })
}

/// Returns the default value of the parameter.
pub(super) fn default_of(
    param: &BoundParam,
    binding: &crate::eval::ExprBinding,
    clock: &dyn nurt_contracts::env::Clock,
) -> Result<Value> {
    match &param.default {
        Some(default) => binding
            .evaluate(default, None, clock)
            .map_err(|error| at_step(error, ExecStep::Plan)),
        None => Err(Error::new(
            ErrorCode::MissingParam,
            format!("the parameter `{}` has no value", param.name),
        )
        .with_stage(ExecStep::Plan)),
    }
}

/// Whether an error ends the program whatever handles errors: cancellation
/// and the time limit.
pub(super) fn is_fatal(error: &Error) -> bool {
    matches!(error.code(), ErrorCode::Cancelled | ErrorCode::Timeout)
}

/// Whether a handler for `wanted` runs when the program was ended by
/// `raised`: a handler of `hangup` also runs when the program is asked to
/// `terminate`, which a console treats alike.
pub(super) fn signal_matches(wanted: &str, raised: &str) -> bool {
    wanted == raised || (wanted == "hangup" && raised == "terminate")
}

/// The record that a handler of `try` reads: the code and the message of the
/// error, and the step of the processing that raised it.
pub(super) fn error_record(error: &Error) -> Value {
    let mut fields = Fields::new();
    fields.insert(
        "code".to_owned(),
        Value::Text(error.code().as_str().to_owned()),
    );
    fields.insert("message".to_owned(), Value::Text(error.message.clone()));
    fields.insert(
        "step".to_owned(),
        Value::Text(
            error
                .stage()
                .map_or_else(String::new, |stage| stage.as_str().to_owned()),
        ),
    );
    Value::Map(fields)
}

/// Checks the value of a function against the type it declares with
/// `returns`; a type that is not checked here is accepted.
pub(super) fn check_returned(name: &str, returns: Option<&str>, value: &Value) -> Result<()> {
    let Some(text) = returns else {
        return Ok(());
    };
    let expected = match ParamType::parse(text) {
        Ok(ParamType::Scalar(scalar)) => format!("{scalar:?}").to_lowercase(),
        Ok(ParamType::List(_)) => "list".to_owned(),
        Ok(ParamType::Map(_)) => "map".to_owned(),
        _ => return Ok(()),
    };
    let found = value.type_name();
    if found == expected || (expected == "number" && found == "int") {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::Type,
        format!("the function `{name}` gives `{expected}`, found {found}"),
    )
    .with_stage(ExecStep::Plan))
}

/// Builds the error reported when a loop reaches its limit.
pub(super) fn limit_error(construct: &str, iterations: u64, reason: &str) -> Error {
    Error::new(
        ErrorCode::Limit,
        format!("`{construct}` reached its limit after {iterations} iteration(s): {reason}"),
    )
    .with_stage(ExecStep::Plan)
    .with_detail("iterations", json!(iterations))
}

/// The error of a construct that was rolled back: what was restored, and
/// what could not be.
pub(super) fn construct_rolled_back(
    cause: Error,
    restored: &[String],
    not_restored: &[String],
    irreversible: &[IrreversibleEntry],
) -> Error {
    let (code, message) = if not_restored.is_empty() {
        (
            ErrorCode::RolledBack,
            "a part of the construct failed and its changes were rolled back",
        )
    } else {
        (
            ErrorCode::RollbackFailed,
            "a part of the construct failed and some changes could not be restored",
        )
    };
    let mut error = Error::new(code, message)
        .with_stage(ExecStep::Apply)
        .with_detail("restored", json!(restored));
    if !not_restored.is_empty() {
        error = error.with_detail("not_restored", json!(not_restored));
    }
    if !irreversible.is_empty() {
        error = error.with_detail("not_rolled_back", json!(irreversible));
    }
    error.with_cause(cause)
}

/// The bound pipeline of a planned one, as the log records it.
pub(super) fn bound_pipeline(pipeline: &PipelinePlan) -> BoundStatement {
    use nurt_contracts::bound::{BoundHead, BoundPipeline, BoundRef};
    let mut stages: Vec<_> = pipeline
        .stages
        .iter()
        .map(|planned| planned.stage.clone())
        .collect();
    let head = match (&pipeline.call, &pipeline.head) {
        (Some(call), _) => BoundHead::Call(call.clone()),
        (None, Some(reference)) => BoundHead::Ref(reference.clone()),
        (None, None) if !stages.is_empty() => BoundHead::Stage(stages.remove(0)),
        (None, None) => BoundHead::Ref(BoundRef {
            name: String::new(),
            fields: Vec::new(),
        }),
    };
    BoundStatement::Pipeline(BoundPipeline {
        head,
        stages,
        span: pipeline.span,
    })
}

/// Whether a planned statement changes the world.
pub(super) fn statement_changes(statement: &PlanStatement) -> bool {
    match statement {
        PlanStatement::Let(binding) => binding.pipeline.effect != EffectKind::Read,
        PlanStatement::Operation(operation) => operation.pipeline.effect != EffectKind::Read,
        PlanStatement::Construct(construct) => construct.effect != EffectKind::Read,
        _ => false,
    }
}

/// Longest text of a value in a line of the trace.
pub(super) const TRACE_VALUE_CHARS: usize = 80;

/// Short text of a value for the trace: scalars as they are, a list as its
/// length, any other value as its type; cut to [`TRACE_VALUE_CHARS`].
pub(super) fn trace_text(value: &Value) -> String {
    let text = match value {
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Int(number) => number.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Text(text) | Value::Path(text) => text.clone(),
        Value::List(items) => format!("list of {}", items.len()),
        other => other.type_name().to_owned(),
    };
    if text.chars().count() > TRACE_VALUE_CHARS {
        let kept: String = text.chars().take(TRACE_VALUE_CHARS).collect();
        format!("{kept}\u{2026}")
    } else {
        text
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
