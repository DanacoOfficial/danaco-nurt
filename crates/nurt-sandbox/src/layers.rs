// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::layers
// Responsibility:   The commands `sandbox.list`, `sandbox.show` and `sandbox.discard` on the store of the layers.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands of the layers in the store: `sandbox.list`, `sandbox.show`
//! and `sandbox.discard`.
//!
//! | Command | What it does |
//! |---|---|
//! | `sandbox.list` | one `sandbox` record per layer of the session, the newest last; removes first the layers the retention no longer keeps |
//! | `sandbox.show` | the `sandbox` record of one layer, or the steps of its plan of mounts as `map` records |
//! | `sandbox.discard` | removes one layer, or every layer older than a duration, from the store |
//!
//! The layers are kept in the state directory of the account; the commands
//! need it and fail with `E_CONFIG` without it. Discarding changes no file of
//! the system, but the content of a layer is lost, so the effect is marked
//! irreversible.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Effect, EffectStatus, Sandbox};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Instant, Path as PathValue, Record, RecordKind, Size, Value};

use crate::mounts::MountPlan;
use crate::store::retention::{Retention, prune};
use crate::store::{LayerManifest, LayerState, Store};

/// Name of the command that lists the layers.
pub const LIST: &str = "sandbox.list";
/// Name of the command that shows one layer.
pub const SHOW: &str = "sandbox.show";
/// Name of the command that discards layers.
pub const DISCARD: &str = "sandbox.discard";

/// Name of the file of the plan of the mounts of a layer.
const PLAN: &str = "plan.json";

/// The store of the account of the call.
///
/// Fails with `E_CONFIG` when the engine has no state directory.
fn open_store(ctx: &ExecCtx) -> Result<Store> {
    let state = ctx.state_dir().ok_or_else(|| {
        Error::new(
            ErrorCode::Config,
            "the layers are kept in the state directory; configure the state directory of the engine",
        )
    })?;
    Ok(Store::new(state))
}

/// Nanoseconds since the Unix epoch of the clock of the call.
fn now_ns(ctx: &ExecCtx) -> i64 {
    i64::try_from(ctx.clock().now().unix_nanos()).unwrap_or(i64::MAX)
}

/// Ready program lines for the next steps of a layer in the state `state`.
#[must_use]
pub fn next_steps(id: &str, state: LayerState) -> Vec<String> {
    match state {
        LayerState::Pending | LayerState::Partial => {
            vec![format!("{SHOW} {id}"), format!("{DISCARD} {id}")]
        }
        LayerState::Failed | LayerState::Lost => {
            vec![format!("{SHOW} {id} part: mounts"), format!("{DISCARD} {id}")]
        }
        LayerState::Creating
        | LayerState::Running
        | LayerState::Exporting
        | LayerState::Committed
        | LayerState::Discarded => Vec::new(),
    }
}

/// The `sandbox` record of the layer of `manifest` in the state `state`
/// whose store holds `used` bytes.
#[must_use]
pub fn layer_record(manifest: &LayerManifest, state: LayerState, used: u64) -> Sandbox {
    let counts = manifest.counts;
    Sandbox {
        id: manifest.id.clone(),
        state: state.as_str().to_owned(),
        session: manifest.session.clone(),
        created: Instant::from_unix_nanos(manifest.created_ns),
        finished: manifest.finished_ns.map(Instant::from_unix_nanos),
        mode: manifest.mode.clone(),
        identity: manifest.identity.clone(),
        net: manifest.net.clone(),
        store: manifest.store.clone(),
        elevated: manifest.elevated,
        backend: manifest.backend.clone(),
        command: manifest.command.clone(),
        cwd: PathValue::new(manifest.cwd.clone()),
        exit_code: manifest
            .runs
            .last()
            .and_then(|run| run.exit_code)
            .map(i64::from),
        limit: Size::from_bytes(manifest.limit),
        used: Size::from_bytes(manifest.used.max(used)),
        mounts_overlaid: manifest.mounts_overlaid,
        mounts_readonly: manifest.mounts_readonly,
        mounts_hidden: manifest.mounts_hidden,
        entries: counts.entries,
        created_files: counts.created,
        modified: counts.modified,
        deleted: counts.deleted,
        attributes: counts.attributes,
        links: counts.links,
        conflicts: counts.conflicts,
        processes: counts.processes,
        net_attempts: counts.net_attempts,
        applied: state == LayerState::Committed,
        committed_op: manifest.committed_op,
        notes: manifest.notes.clone(),
        next: next_steps(&manifest.id, state),
    }
}

/// What `sandbox.list` shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListQuery {
    /// Only layers in this state; `None` for every state.
    pub state: Option<LayerState>,
    /// The session of the call; layers of other sessions are left out when
    /// it is given.
    pub session: Option<String>,
    /// The number of the last layers to show; `None` shows every layer.
    pub limit: Option<usize>,
}

/// The records of the layers of `store` that `query` selects, in the order of
/// their numbers. A damaged layer is left out; `sandbox.show` names its
/// damage.
///
/// Fails with `E_IO` or `E_PERMISSION` when the store cannot be read.
pub fn list(store: &Store, query: &ListQuery) -> Result<Vec<Sandbox>> {
    let mut records = Vec::new();
    for id in store.ids()? {
        let Ok(manifest) = store.read(&id) else {
            continue;
        };
        if let Some(session) = &query.session
            && manifest.session.as_ref() != Some(session)
        {
            continue;
        }
        let state = store.effective_state(&manifest);
        if query.state.is_some_and(|wanted| wanted != state) {
            continue;
        }
        records.push(layer_record(&manifest, state, store.size(&id)));
    }
    if let Some(limit) = query.limit {
        let skip = records.len().saturating_sub(limit);
        records.drain(..skip);
    }
    Ok(records)
}

/// The steps of the plan of the mounts of the layer `id`, one `map` record per
/// step; a layer that never ran has none.
///
/// Fails with `E_SANDBOX_CORRUPT` when the plan is damaged.
pub fn mount_records(store: &Store, id: &str) -> Result<Vec<Record>> {
    let path = store.layer_dir(id).join(PLAN);
    let Ok(bytes) = std::fs::read(&path) else {
        return Ok(Vec::new());
    };
    let plan: MountPlan = serde_json::from_slice(&bytes).map_err(|error| {
        crate::store::corrupt(id, format!("plan.json is not valid: {error}"))
    })?;
    let mut records = Vec::with_capacity(plan.steps.len());
    for (number, step) in plan.steps.iter().enumerate() {
        let value = serde_json::to_value(step).map_err(|error| {
            crate::store::corrupt(id, format!("plan.json is not valid: {error}"))
        })?;
        let mut record = Record::new(RecordKind::Map);
        record.set("layer", Value::Text(id.to_owned()));
        record.set(
            "no",
            Value::Int(i64::try_from(number).unwrap_or(i64::MAX).saturating_add(1)),
        );
        if let serde_json::Value::Object(fields) = value {
            for (name, field) in fields {
                record.set(&name, json_value(field));
            }
        }
        records.push(record);
    }
    Ok(records)
}

/// The language value of a JSON value of a plan.
fn json_value(value: serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(flag) => Value::Bool(flag),
        serde_json::Value::Number(number) => number.as_i64().map_or_else(
            || Value::Text(number.to_string()),
            Value::Int,
        ),
        serde_json::Value::String(text) => Value::Text(text),
        serde_json::Value::Array(items) => Value::List(items.into_iter().map(json_value).collect()),
        serde_json::Value::Object(fields) => Value::Text(serde_json::Value::Object(fields).to_string()),
    }
}

/// Which layers `sandbox.discard` removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// The one layer of this identifier.
    One(String),
    /// Every layer that no process holds and whose last run ended, or that
    /// was created, longer than this many nanoseconds ago.
    OlderThan(i64),
}

/// The identifiers of the layers of `store` that `selection` removes at the
/// time `now_ns`.
///
/// Fails with `E_INVALID_VALUE` for an identifier that is no `sb<N>`, with
/// `E_NOT_FOUND` for a layer that is not in the store and with `E_IN_USE` for
/// a layer whose program runs or whose changes are being exported.
pub fn select(store: &Store, selection: &Selection, now_ns: i64) -> Result<Vec<String>> {
    match selection {
        Selection::One(id) => {
            match store.read(id) {
                Ok(_) => {}
                Err(error) if error.code() == ErrorCode::SandboxCorrupt => {}
                Err(error) => return Err(error),
            }
            if store.is_held(id) {
                return Err(Error::new(
                    ErrorCode::InUse,
                    format!("another process holds the layer {id}; wait until its program ends"),
                )
                .with_detail("id", serde_json::json!(id)));
            }
            Ok(vec![id.clone()])
        }
        Selection::OlderThan(age) => {
            let mut ids = Vec::new();
            for id in store.ids()? {
                if store.is_held(&id) {
                    continue;
                }
                let since = store.read(&id).map_or(0, |manifest| {
                    manifest.finished_ns.unwrap_or(manifest.created_ns)
                });
                if now_ns.saturating_sub(since) > *age {
                    ids.push(id);
                }
            }
            Ok(ids)
        }
    }
}

/// Removes the layers `ids` from `store` and returns the bytes each held.
///
/// Fails with `E_IN_USE` when a process took a layer after the plan, and with
/// `E_IO` or `E_PERMISSION` when a layer cannot be removed.
pub fn discard(store: &Store, ids: &[String]) -> Result<Vec<(String, u64)>> {
    let mut removed = Vec::with_capacity(ids.len());
    for id in ids {
        let lock = store.hold(id)?;
        let bytes = store.remove(id)?;
        drop(lock);
        removed.push((id.clone(), bytes));
    }
    Ok(removed)
}

/// The state a parameter `state` names; `any` is every state.
///
/// Fails with `E_INVALID_VALUE` for an unknown state.
fn state_param(args: &BoundArgs) -> Result<Option<LayerState>> {
    match args.text("state")? {
        None | Some("any") => Ok(None),
        Some(name) => LayerState::parse(name).map(Some).ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`{name}` is no state of a layer"),
            )
            .with_found(name)
        }),
    }
}

/// `sandbox.list`: the layers of the session.
#[derive(Debug, Clone, Copy, Default)]
pub struct List;

impl StageImpl for List {
    /// Describes the command as a source of records that takes no input.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: LIST.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the command as a stage that only reads.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for List {
    /// Removes the layers that the retention no longer keeps and returns the
    /// records of the layers that the parameters select.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let store = open_store(ctx)?;
        let limits = Retention::from_config(&ctx.config().sandbox);
        // The retention is a cleanup of the store: a failure leaves the layers
        // for the next call and does not hide the list.
        let _ = prune(&store, &limits, now_ns(ctx));
        let all_sessions = args.bool("all_sessions")?.unwrap_or(false);
        let query = ListQuery {
            state: state_param(args)?,
            session: if all_sessions {
                None
            } else {
                ctx.options().session.clone()
            },
            limit: args
                .int("limit")?
                .map(|limit| usize::try_from(limit.max(0)).unwrap_or(usize::MAX)),
        };
        let records: Vec<Record> = list(&store, &query)?
            .into_iter()
            .map(Record::from)
            .collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// `sandbox.show`: one layer.
#[derive(Debug, Clone, Copy, Default)]
pub struct Show;

impl StageImpl for Show {
    /// Describes the command as a source of records that takes no input.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: SHOW.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the command as a stage that only reads.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Show {
    /// Returns the record of the layer, the steps of its plan of mounts, or
    /// both.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let store = open_store(ctx)?;
        let id = args.text("id")?.unwrap_or_default();
        let part = args.text("part")?.unwrap_or("summary");
        let mut records = Vec::new();
        if matches!(part, "summary" | "all") {
            let manifest = store.read(id)?;
            let state = store.effective_state(&manifest);
            records.push(Record::from(layer_record(&manifest, state, store.size(id))));
        } else {
            store.read(id)?;
        }
        if matches!(part, "mounts" | "all") {
            records.extend(mount_records(&store, id)?);
        }
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// `sandbox.discard`: removes layers from the store.
#[derive(Debug, Clone, Copy, Default)]
pub struct Discard;

impl StageImpl for Discard {
    /// Describes the command as a source that takes no input.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: DISCARD.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the command as a stage with an effect.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// The selection of a call of `sandbox.discard`.
///
/// Fails with `E_MISSING_PARAM` when the call names neither a layer nor an
/// age, and with `E_PARAM_CONFLICT` when it names both.
fn selection(args: &BoundArgs) -> Result<Selection> {
    let id = args.text("id")?;
    let older_than = match args.value("older_than") {
        Some(Value::Duration(duration)) => Some(duration.as_millis().saturating_mul(1_000_000)),
        _ => None,
    };
    match (id, older_than) {
        (Some(id), None) => Ok(Selection::One(id.to_owned())),
        (None, Some(age)) => Ok(Selection::OlderThan(age)),
        (Some(_), Some(_)) => Err(Error::new(
            ErrorCode::ParamConflict,
            format!("{DISCARD} takes a layer or `older_than`, not both"),
        )),
        (None, None) => Err(Error::new(
            ErrorCode::MissingParam,
            format!("{DISCARD} needs the layer to discard, or `older_than`; {LIST} shows the layers"),
        )),
    }
}

/// The effect record of the removal of the layer `id` that held `bytes`.
fn discarded(id: &str, bytes: u64) -> Effect {
    Effect {
        status: EffectStatus::Ok,
        kind: DISCARD.to_owned(),
        targets: Some(1),
        target: Some(format!("sandbox:{id}")),
        action: Some("discard".to_owned()),
        summary: Some([("bytes".to_owned(), bytes)].into_iter().collect()),
        ..Effect::default()
    }
}

impl EffectStage for Discard {
    /// Selects the layers to remove and marks the loss of their content.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let store = open_store(ctx)?;
        let ids = select(&store, &selection(args)?, now_ns(ctx))?;
        let mut plan = EffectPlan::new();
        for id in &ids {
            let mut record = Record::new(RecordKind::Map);
            record.set("layer", Value::Text(id.clone()));
            record.set(
                "path",
                Value::Path(store.layer_dir(id).display().to_string()),
            );
            plan.preview.push(record);
        }
        if !ids.is_empty() {
            plan.irreversible.push(IrreversibleEntry {
                count: Some(u64::try_from(ids.len()).unwrap_or(u64::MAX)),
                detail: Some(format!(
                    "the content of the layers is lost: {}",
                    ids.join(", ")
                )),
                ..IrreversibleEntry::new(Irreversible::Purged)
            });
        }
        plan.bulk = ids.len() > 1;
        Ok(plan.with_state(ids))
    }

    /// Removes the planned layers.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let ids: Vec<String> = plan.take_state().unwrap_or_default();
        let store = open_store(ctx)?;
        let records: Vec<Record> = discard(&store, &ids)?
            .into_iter()
            .map(|(id, bytes)| Record::from(discarded(&id, bytes)))
            .collect();
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::from_records(
            records,
        )));
        outcome.irreversible = plan.irreversible;
        Ok(outcome)
    }
}

#[cfg(test)]
#[path = "tests/layers.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
