// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::status
// Responsibility:   Stage of the `log.status` command: one `log_state` record per log volume with the effective limits and their sources.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `log.status` command: one `log_state` record per
//! log volume with the effective limits and their sources.

use nurt_contracts::config::{AgeLimit, ConfigLevel, LogFloor, SizeLimit, StepLimit};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{
    EffectiveRetention, LogScope, LogState, LogStore, Sourced, StatusRequest,
};
use nurt_contracts::record::{LogLimit, LogState as StateRecord};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, ReadStage, RecordStream, StageDescriptor, StageImpl, StageInput,
    StageOutput, StaticInfo,
};
use nurt_contracts::value::{self, Instant, Path, Record, Size, Value};

use super::Params;

const NAME: &str = "log.status";

/// Arguments of `log.status`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct StatusArgs {
    /// Path on the volume; `None` selects every log volume.
    volume: Option<String>,
    /// Whose entries the counts include.
    scope: LogScope,
}

/// Reads the arguments of `log.status`.
pub(super) fn parse(args: &BoundArgs) -> Result<StatusArgs> {
    let params = Params::new(args);
    let scope = match params.value("scope")? {
        None => LogScope::Account,
        Some(Value::Enum(word) | Value::Text(word)) => LogScope::from_word(word)
            .ok_or_else(|| params.invalid("`scope` is `session`, `account` or `all_accounts`"))?,
        Some(_) => return Err(params.type_error("scope", "session, account or all_accounts")),
    };
    Ok(StatusArgs {
        volume: params.path("volume")?,
        scope,
    })
}

/// The request of a status for the call. The scope `all_accounts` counts the
/// entries that other accounts made on the shared volume, so it needs the
/// privilege `elevated`, as the same scope of `trash.purge` does.
fn request(parsed: &StatusArgs, ctx: &ExecCtx) -> Result<StatusRequest> {
    if parsed.scope == LogScope::AllAccounts && !super::is_elevated(ctx) {
        return Err(Error::new(
            ErrorCode::Privilege,
            "`scope: all_accounts` counts the log entries of other accounts and needs the \
             privilege `elevated`; give `privilege: elevated` in the call, or use `scope: account` \
             for the entries of your account",
        )
        .with_detail("required", serde_json::json!("elevated"))
        .with_detail("scope", serde_json::json!(parsed.scope.word())));
    }
    Ok(StatusRequest {
        volume: super::resolve_opt(ctx, parsed.volume.as_deref())?,
        scope: parsed.scope,
        session: super::session(ctx),
    })
}

/// `log_state` records of the log volumes, or of the volume that
/// contains `volume`, over the entries of the account of the call.
pub(super) fn state_records(
    store: &dyn LogStore,
    volume: Option<&AbsPath>,
) -> Result<Vec<Record>> {
    state_records_for(store, &StatusRequest::account(volume.cloned()))
}

/// `log_state` records of the volumes that `request` selects.
pub(super) fn state_records_for(
    store: &dyn LogStore,
    request: &StatusRequest,
) -> Result<Vec<Record>> {
    Ok(store
        .status_for(request)?
        .iter()
        .map(|state| Record::from(state_record(state)))
        .collect())
}

/// Converts the state of a log volume into the record of the status command.
fn state_record(state: &LogState) -> StateRecord {
    StateRecord {
        active: state.inactive.is_none(),
        entries: state.entries_available,
        bytes: Size::from_bytes(state.bytes_held),
        bytes_physical: Some(Size::from_bytes(state.bytes_physical)),
        bytes_expiring: Some(Size::from_bytes(state.bytes_expiring)),
        bytes_reclaimable: Some(Size::from_bytes(state.bytes_reclaimable)),
        entries_in_active_sessions: Some(state.entries_in_active_sessions),
        session_idle: i64::try_from(state.session_idle_secs)
            .ok()
            .and_then(|secs| secs.checked_mul(1000))
            .map(value::Duration::from_millis),
        limits: log_limits(
            &state.limits,
            state.floor.as_ref().map(|floor| &floor.value),
        ),
        volume: Some(Path::from(state.volume.to_language_string())),
        oldest: state
            .oldest
            .as_ref()
            .map(|oldest| Instant::saturating_from_wall(oldest.time)),
        oldest_id: state.oldest.as_ref().map(|oldest| oldest.op.0),
        reason: state.inactive.map(|reason| reason.as_str().to_owned()),
        ..StateRecord::default()
    }
}

/// The step, age and size limits with the level that set each of them.
pub(super) fn log_limits(
    limits: &EffectiveRetention,
    floor: Option<&LogFloor>,
) -> Vec<LogLimit> {
    vec![
        log_limit(
            "steps",
            step_value(limits.max_ops.value),
            &limits.max_ops,
            floor.and_then(|floor| floor.max_ops).map(step_value),
        ),
        log_limit(
            "age",
            age_value(limits.max_age.value),
            &limits.max_age,
            floor.and_then(|floor| floor.max_age).map(age_value),
        ),
        log_limit(
            "size",
            size_value(limits.max_size.value),
            &limits.max_size,
            None,
        ),
    ]
}

/// Builds one limit record of `name` with its value, the level that set it and, when given, its floor.
fn log_limit<T>(
    name: &str,
    value: Value,
    sourced: &Sourced<T>,
    floor: Option<Value>,
) -> LogLimit {
    let source = if sourced.raised_to_floor {
        "floor"
    } else {
        match sourced.source {
            ConfigLevel::Builtin => "default",
            ConfigLevel::Runtime => "session",
            level => level.as_str(),
        }
    };
    LogLimit {
        name: name.to_owned(),
        value,
        source: source.to_owned(),
        scope: (sourced.source == ConfigLevel::Runtime).then(|| "session".to_owned()),
        floor,
        expires: None,
    }
}

/// Converts the step limit into a value.
fn step_value(limit: StepLimit) -> Value {
    match limit {
        StepLimit::Limited(steps) => Value::Int(i64::from(steps)),
        unlimited @ StepLimit::Unlimited => Value::Enum(unlimited.to_string()),
    }
}

/// Converts the age limit into a value.
fn age_value(limit: AgeLimit) -> Value {
    match limit {
        AgeLimit::Limited(age) => Value::Duration(value::Duration::from_millis(
            i64::try_from(age.as_millis()).unwrap_or(i64::MAX),
        )),
        unlimited @ AgeLimit::Unlimited => Value::Enum(unlimited.to_string()),
    }
}

/// Converts the size limit into a value.
fn size_value(limit: SizeLimit) -> Value {
    match limit {
        SizeLimit::Bytes(size) => Value::Size(Size::from_bytes(size.bytes())),
        SizeLimit::Unlimited => Value::Enum(limit.to_string()),
        share => Value::Text(share.to_string()),
    }
}

/// The `log.status` command.
pub(super) struct Status;

impl StageImpl for Status {
    /// Returns the descriptor of the status stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(super::static_info(
            parse(args)?.volume.into_iter().collect(),
        ))
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Status {
    /// Executes the read operation of the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let parsed = parse(args)?;
        let request = request(&parsed, ctx)?;
        let records = state_records_for(super::store(ctx)?, &request)?;
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
