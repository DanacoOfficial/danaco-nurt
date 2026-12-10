// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::limits
// Responsibility:   Stage of the `trash.limits` command: reports the effective expiry limits, or sets them and reports the entries that expire.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `trash.limits` command: reports the effective expiry
//! limits, or sets them and reports the entries that expire.

use nurt_contracts::config::{AgeLimit, SettingParseError, SizeLimit, SizeSetting, StepLimit};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::{LimitsOutcome, LimitsRequest, LimitsScope, MutationTx};
use nurt_contracts::record::{Effect, EffectStatus, FieldValue};
use nurt_contracts::report::Irreversible;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Fields, Record, RecordKind, Size, Value};

use super::{Params, records, status};

const NAME: &str = "trash.limits";

/// Scope of new limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// Until the session of the request ends.
    Session,
    /// In the user configuration file.
    User,
}

const SCOPES: [(&str, Scope); 2] = [("session", Scope::Session), ("user", Scope::User)];

/// Arguments of `trash.limits`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LimitsArgs {
    steps: Option<StepLimit>,
    age: Option<AgeLimit>,
    size: Option<SizeLimit>,
    scope: Scope,
    /// Path on the volume; `None` selects every log volume.
    volume: Option<String>,
}

impl LimitsArgs {
    /// The call sets at least one limit; otherwise it only reads.
    fn sets_limits(&self) -> bool {
        self.steps.is_some() || self.age.is_some() || self.size.is_some()
    }
}

/// Reads the arguments of `trash.limits`.
pub(super) fn parse(args: &BoundArgs) -> Result<LimitsArgs> {
    let params = Params::new(args);
    Ok(LimitsArgs {
        steps: steps(&params)?,
        age: age(&params)?,
        size: size(&params)?,
        scope: params.choice("scope", &SCOPES)?.unwrap_or(Scope::Session),
        volume: params.path("volume")?,
    })
}

/// Converts the parsed setting into the result, reporting a parse error as an argument error.
fn setting<T>(params: &Params<'_>, parsed: std::result::Result<T, SettingParseError>) -> Result<T> {
    parsed.map_err(|error| params.invalid(error))
}

/// Returns the step limit given in the parameters.
fn steps(params: &Params<'_>) -> Result<Option<StepLimit>> {
    match params.value("steps")? {
        None => Ok(None),
        Some(Value::Int(steps)) => setting(params, steps.to_string().parse()).map(Some),
        Some(Value::Enum(word) | Value::Text(word)) => setting(params, word.parse()).map(Some),
        Some(_) => Err(params.type_error("steps", "int or `unlimited`")),
    }
}

/// Returns the age limit given in the parameters.
fn age(params: &Params<'_>) -> Result<Option<AgeLimit>> {
    match params.value("age")? {
        None => Ok(None),
        Some(Value::Duration(age)) => {
            let millis = u64::try_from(age.as_millis())
                .map_err(|_| params.invalid("`age` must be a positive duration"))?;
            setting(params, format!("{millis}ms").parse()).map(Some)
        }
        Some(Value::Enum(word) | Value::Text(word)) => setting(params, word.parse()).map(Some),
        Some(_) => Err(params.type_error("age", "duration or `unlimited`")),
    }
}

/// Returns the size limit given in the parameters.
fn size(params: &Params<'_>) -> Result<Option<SizeLimit>> {
    match params.value("size")? {
        None => Ok(None),
        Some(Value::Size(size)) if size.bytes() < SizeLimit::MIN_BYTES => {
            Err(params.invalid(format!(
                "size budget {} is below the minimum {}",
                SizeSetting::from_bytes(size.bytes()),
                SizeSetting::from_bytes(SizeLimit::MIN_BYTES)
            )))
        }
        Some(Value::Size(size)) => Ok(Some(SizeLimit::Bytes(SizeSetting::from_bytes(
            size.bytes(),
        )))),
        Some(Value::Enum(word) | Value::Text(word)) => setting(params, word.parse()).map(Some),
        Some(_) => Err(params.type_error("size", "size, percent or `unlimited`")),
    }
}

/// Builds the limits request from the parsed arguments.
fn request(parsed: &LimitsArgs, ctx: &ExecCtx, preview: bool) -> Result<LimitsRequest> {
    let scope = match parsed.scope {
        Scope::User => LimitsScope::User,
        Scope::Session => LimitsScope::Session(super::session(ctx).ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                "`scope: session` needs the session of the request; set the request option `session` or use `scope: user`",
            )
        })?),
    };
    Ok(LimitsRequest {
        steps: parsed.steps,
        age: parsed.age,
        size: parsed.size,
        scope,
        volume: super::resolve_opt(ctx, parsed.volume.as_deref())?,
        preview,
    })
}

/// `effect` record of new limits: the entries that expire, their size and
/// the effective limits per volume.
fn effect(result: &LimitsOutcome) -> Effect {
    let volumes = result
        .effective
        .iter()
        .map(|volume| {
            let mut fields = Fields::new();
            fields.insert(
                "volume".to_owned(),
                Value::Path(volume.volume.to_language_string()),
            );
            let limits = status::log_limits(&volume.limits, None)
                .into_iter()
                .filter_map(FieldValue::to_field)
                .collect();
            fields.insert("limits".to_owned(), Value::List(limits));
            Value::Map(fields)
        })
        .collect();
    let mut after = Fields::new();
    after.insert("applied".to_owned(), Value::Bool(result.applied));
    after.insert("expiring".to_owned(), records::op_list(&result.expiring));
    after.insert(
        "expiring_bytes".to_owned(),
        Value::Size(Size::from_bytes(result.expiring_bytes)),
    );
    after.insert("volumes".to_owned(), Value::List(volumes));
    let summary = [(
        "entries_expiring".to_owned(),
        records::count(result.expiring.len()),
    )]
    .into_iter()
    .collect();
    let status = if result.applied {
        EffectStatus::Ok
    } else {
        EffectStatus::Planned
    };
    Effect {
        summary: Some(summary),
        after: Some(Value::Map(after)),
        ..records::effect(NAME, status)
    }
}

/// Row that tells what a call did: the limits it gave, as the configuration
/// writes them, the scope and the number of the entries that expire. The first
/// line of the text is made from it, so that a call that sets limits says
/// which limits and not that nothing matched.
fn limits_row(request: &LimitsRequest, result: &LimitsOutcome) -> Record {
    let mut row = Record::new(RecordKind::Row);
    if let Some(steps) = &request.steps {
        row = row.with("steps", Value::Text(steps.to_string()));
    }
    if let Some(age) = &request.age {
        row = row.with("age", Value::Text(age.to_string()));
    }
    if let Some(size) = &request.size {
        row = row.with("size", Value::Text(size.to_string()));
    }
    let scope = match request.scope {
        LimitsScope::Session(_) => "session",
        LimitsScope::User => "user",
    };
    row.with("scope", Value::Enum(scope.to_owned()))
        .with(
            "expiring",
            records::number(records::count(result.expiring.len())),
        )
        .with("applied", Value::Bool(result.applied))
}

/// The `trash.limits` command.
pub(super) struct Limits;

impl StageImpl for Limits {
    /// Returns the descriptor of the limits stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(super::static_info(
            parse(args)?.volume.into_iter().collect(),
        ))
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Limits {
    /// Without limits the plan shows the `log_state` records; with limits
    /// it reports the entries that would expire, without setting anything.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let parsed = parse(args)?;
        let store = super::store(ctx)?;
        let mut plan = EffectPlan::new();
        if parsed.sets_limits() {
            let request = request(&parsed, ctx, true)?;
            let result = store.limits(&request)?;
            plan.irreversible.extend(records::marker(
                Irreversible::TrashEntriesExpired,
                &result.expiring,
            ));
            plan.preview.push(Record::from(effect(&result)));
            plan.preview.push(limits_row(&request, &result));
        } else {
            let volume = super::resolve_opt(ctx, parsed.volume.as_deref())?;
            plan.preview = status::state_records(store, volume.as_ref())?;
        }
        Ok(plan)
    }

    /// Without limits the output is one `log_state` record per volume;
    /// with limits it is the `effect` record, and entries that expired carry
    /// `trash_entries_expired`.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        ctx.checkpoint()?;
        let parsed = parse(args)?;
        let store = super::store(ctx)?;
        if !parsed.sets_limits() {
            let volume = super::resolve_opt(ctx, parsed.volume.as_deref())?;
            let states = status::state_records(store, volume.as_ref())?;
            return Ok(EffectOutcome::new(StageOutput::records(
                RecordStream::from_records(states),
            )));
        }
        let request = request(&parsed, ctx, ctx.options().preview())?;
        let result = store.limits(&request)?;
        let irreversible = if result.applied {
            records::marker(Irreversible::TrashEntriesExpired, &result.expiring)
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        Ok(records::outcome_with_rows(
            effect(&result),
            irreversible,
            vec![limits_row(&request, &result)],
        ))
    }
}

#[cfg(test)]
#[path = "tests/limits.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
