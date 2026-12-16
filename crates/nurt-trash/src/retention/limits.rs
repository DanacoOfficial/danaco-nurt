// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::limits
// Responsibility:   Run-time limit changes and retention status.
// Dependencies:     nurt_contracts, nurt_testkit, serde, serde_json, sha2, toml_edit
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Run-time limit changes and retention status.
//!
//! `trash.limits` with `scope: session` keeps the limits of a session in a
//! file of the state directory (`journal-limits/<hash>.json`), never in the
//! memory of a process; the file is removed after `session.ttl` without
//! calls of the session or when the session ends. The limits of all live
//! sessions form the run-time level; when sessions set the same limit, the
//! most recent change wins. `scope: user` writes the `[nurt-log]` and `[nurt-trash]` sections of
//! the user configuration file through a transaction that does not count as
//! a step.
//!
//! Lowering a limit expires entries at once; raising it never restores
//! expired entries. `log.status` is the only report of retention state.

use std::collections::BTreeSet;

use nurt_contracts::config::{
    AgeLimit, ConfigLayer, ConfigLevel, Resolved, SizeLimit, StepLimit, resolve,
};
use nurt_contracts::env::{ClockStamp, WallTime};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{
    EffectiveRetention, EntryState, LimitsOutcome, LimitsRequest, LimitsScope, LogScope, LogState,
    OldestEntry, OpId, SessionId, StatusRequest, VolumeRetention,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, Item, TableLike};

use super::ctx::CtxStore;
use super::expiry::{Snapshot, expirable, grouped, in_log_scope, select_volumes};
use super::port::{Area, EntryFacts, RetentionStore, VolumeFacts};
use super::resolve::{LimitValues, RuntimeLimits, validate};
use super::tomb;
use crate::store::LogCtx;

/// Directory of session limit files in the state directory.
pub(crate) const SESSION_DIR: &str = "journal-limits";

/// Suffix of session limit files.
const SESSION_SUFFIX: &str = ".json";

/// Limits of one session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SessionFile {
    session: SessionId,
    /// Time of the last change of the limits.
    changed: WallTime,
    /// Time of the last call of the session.
    touched: WallTime,
    limits: RuntimeLimits,
}

/// Relative name of the limit file of a session: the identifier is hashed,
/// so any identifier gives a valid file name.
fn session_file(session: &SessionId) -> String {
    let digest = Sha256::digest(session.0.as_bytes());
    format!("{SESSION_DIR}/{}{SESSION_SUFFIX}", hex::encode(digest))
}

/// Reads the session file with the name when it exists.
fn read_session(store: &dyn RetentionStore, name: &str) -> Result<Option<SessionFile>> {
    let Some(content) = store.read_file(Area::State, name)? else {
        return Ok(None);
    };
    Ok(serde_json::from_slice(&content).ok())
}

/// Writes the session file.
fn write_session(store: &dyn RetentionStore, file: &SessionFile) -> Result<()> {
    let content = serde_json::to_vec(file).map_err(|error| {
        Error::new(
            ErrorCode::Internal,
            format!(
                "cannot serialize the limits of session {}: {error}",
                file.session.0
            ),
        )
    })?;
    store.write_file(Area::State, &session_file(&file.session), &content)
}

/// Limits of the run-time level: the limits of every live session, the most
/// recent change last. Files of sessions without calls for `session.ttl`
/// and unreadable files are removed.
///
/// # Errors
///
/// Returns `E_IO` when the state directory cannot be read or a stale file
/// cannot be removed.
pub(crate) fn runtime_limits(
    store: &dyn RetentionStore,
    resolved: &Resolved,
    now: &ClockStamp,
) -> Result<Option<RuntimeLimits>> {
    let ttl = resolved.config.session.ttl.as_std();
    let mut live = Vec::new();
    for name in store.list_dir(Area::State, SESSION_DIR)? {
        if !name.ends_with(SESSION_SUFFIX) {
            continue;
        }
        let path = format!("{SESSION_DIR}/{name}");
        match read_session(store, &path)? {
            Some(file) if file.touched.saturating_add(ttl) > now.wall => live.push(file),
            _ => store.remove_file(Area::State, &path)?,
        }
    }
    Ok(merge_sessions(live))
}

/// Limits of the run-time level read from the contents of session files,
/// without evaluating their lifetime; unreadable contents are skipped.
pub(crate) fn sessions_from_contents(contents: &[Vec<u8>]) -> Option<RuntimeLimits> {
    merge_sessions(
        contents
            .iter()
            .filter_map(|content| serde_json::from_slice(content).ok())
            .collect(),
    )
}

/// Merges the limits of sessions; the most recent change wins.
fn merge_sessions(mut live: Vec<SessionFile>) -> Option<RuntimeLimits> {
    live.sort_by(|a, b| (a.changed, &a.session).cmp(&(b.changed, &b.session)));
    let mut merged = RuntimeLimits::default();
    for file in &live {
        merged.set(None, &file.limits.all);
        for (mount, values) in &file.limits.volumes {
            merged.set(Some(mount), values);
        }
    }
    (!merged.is_empty()).then_some(merged)
}

/// Records a call of `session`, which keeps its limits alive.
///
/// # Errors
///
/// Returns `E_IO` when the session file cannot be read or written.
pub(crate) fn touch_session(
    store: &dyn RetentionStore,
    session: &SessionId,
    now: &ClockStamp,
) -> Result<()> {
    if let Some(mut file) = read_session(store, &session_file(session))? {
        file.touched = now.wall;
        write_session(store, &file)?;
    }
    Ok(())
}

/// Removes the limits of a session that ended.
///
/// # Errors
///
/// Returns `E_IO` when the session file cannot be removed.
pub(crate) fn end_session_store(store: &dyn RetentionStore, session: &SessionId) -> Result<()> {
    store.remove_file(Area::State, &session_file(session))
}

/// Shows or changes limits (`trash.limits`).
///
/// Without values the effective limits of the selected volumes are
/// reported and nothing changes. With values the limits are validated,
/// stored at the requested scope and the expiry pass runs at once; with
/// `preview` the entries that would expire are reported and nothing
/// changes.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no volume contains the requested path,
/// `E_INVALID_VALUE` for a value out of range, `E_CONFIG` for an invalid
/// user configuration file and `E_IO` when a file cannot be written or an
/// entry cannot be reclaimed.
pub(crate) fn limits_store(
    store: &dyn RetentionStore,
    request: &LimitsRequest,
) -> Result<LimitsOutcome> {
    let values = LimitValues {
        steps: request.steps,
        age: request.age,
        size: request.size,
    };
    let mut snapshot = Snapshot::load(store)?;
    let selected: Vec<VolumeFacts> = select_volumes(&snapshot.volumes, request.volume.as_ref())?
        .into_iter()
        .cloned()
        .collect();
    if values.is_empty() {
        if let LimitsScope::Session(session) = &request.scope {
            touch_session(store, session, &snapshot.now)?;
        }
        let limits = snapshot.limits();
        return Ok(LimitsOutcome {
            effective: effective_of(&selected, &limits),
            expiring: Vec::new(),
            expiring_bytes: 0,
            applied: false,
        });
    }
    for volume in &selected {
        validate(&values, volume.capacity)?;
    }
    let mount = match (&request.volume, selected.first()) {
        (Some(_), Some(volume)) => Some(volume.mount.to_language_string()),
        _ => None,
    };
    apply_scope(store, &mut snapshot, request, mount.as_deref(), &values)?;
    let limits = snapshot.limits();
    let plan = snapshot.plan(&limits);
    let expiring: Vec<OpId> = plan.iter().map(|expired| expired.op).collect();
    let expiring_bytes = bytes_of(&snapshot.entries, &expiring);
    if !request.preview {
        snapshot.execute(store, &plan)?;
    }
    Ok(LimitsOutcome {
        effective: effective_of(&selected, &limits),
        expiring,
        expiring_bytes,
        applied: !request.preview,
    })
}

/// Applies the limits to the scope of the request: the limits of the session or the limits of the user.
///
/// # Errors
///
/// Returns an error when the limits cannot be written.
fn apply_scope(
    store: &dyn RetentionStore,
    snapshot: &mut Snapshot,
    request: &LimitsRequest,
    mount: Option<&str>,
    values: &LimitValues,
) -> Result<()> {
    match &request.scope {
        LimitsScope::Session(session) => {
            apply_session(store, snapshot, session, mount, values, request.preview)
        }
        LimitsScope::User => apply_user(store, snapshot, mount, values, request.preview),
    }
}

/// Applies the limits of the session to the snapshot.
fn apply_session(
    store: &dyn RetentionStore,
    snapshot: &mut Snapshot,
    session: &SessionId,
    mount: Option<&str>,
    values: &LimitValues,
    preview: bool,
) -> Result<()> {
    let mut runtime = snapshot.runtime.take().unwrap_or_default();
    runtime.set(mount, values);
    snapshot.runtime = Some(runtime);
    if preview {
        return Ok(());
    }
    let now = snapshot.now.wall;
    let mut file = read_session(store, &session_file(session))?.unwrap_or_else(|| SessionFile {
        session: session.clone(),
        changed: now,
        touched: now,
        limits: RuntimeLimits::default(),
    });
    file.limits.set(mount, values);
    file.changed = now;
    file.touched = now;
    write_session(store, &file)
}

/// Applies the limits of the user to the snapshot.
fn apply_user(
    store: &dyn RetentionStore,
    snapshot: &mut Snapshot,
    mount: Option<&str>,
    values: &LimitValues,
    preview: bool,
) -> Result<()> {
    let edited = edit_user_config(store.read_user_config()?.as_deref(), mount, values)?;
    let layers = with_user_values(store.config_layers(), mount, values)?;
    snapshot.resolved = resolve(&layers, store.project_trusted())
        .map_err(|error| Error::new(ErrorCode::Config, error.to_string()))?;
    if !preview {
        store.write_user_config(&edited)?;
    }
    Ok(())
}

/// Sets limits in the sections `[nurt-log]` (step limit) and `[nurt-trash]`
/// (age limit and size budget) of the user configuration file, or in
/// `[nurt-trash.volume."<mount>"]`, keeping comments and layout.
///
/// # Errors
///
/// Returns `E_CONFIG` when the file is not valid TOML or a section is not a
/// table.
fn edit_user_config(
    current: Option<&str>,
    mount: Option<&str>,
    values: &LimitValues,
) -> Result<String> {
    let mut document: DocumentMut = current.unwrap_or_default().parse().map_err(|error| {
        Error::new(
            ErrorCode::Config,
            format!("the user configuration file is not valid TOML; correct it first: {error}"),
        )
    })?;
    for (section, key, value) in setting_texts(values) {
        let item = match value {
            Value::Number(number) => number.as_i64().map(toml_edit::value),
            Value::String(text) => Some(toml_edit::value(text)),
            _ => None,
        };
        let Some(item) = item else {
            continue;
        };
        let target = match mount {
            Some(mount) => child_table(
                child_table(
                    child_table(document.as_table_mut(), TRASH_SECTION)?,
                    "volume",
                )?,
                mount,
            )?,
            None => child_table(document.as_table_mut(), section)?,
        };
        target.insert(key, item);
    }
    Ok(document.to_string())
}

/// Returns the child table with the key of the parent table.
fn child_table<'t>(parent: &'t mut dyn TableLike, key: &str) -> Result<&'t mut dyn TableLike> {
    parent
        .entry(key)
        .or_insert_with(|| Item::Table(toml_edit::Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| {
            Error::new(
                ErrorCode::Config,
                format!("{key} in the user configuration file is not a table; correct it first"),
            )
        })
}

/// Section of the step limit in the configuration file.
const LOG_SECTION: &str = "nurt-log";

/// Section of the age limit, the size budget and the volume settings.
const TRASH_SECTION: &str = "nurt-trash";

/// Sections, keys and configuration values of the set limits.
fn setting_texts(values: &LimitValues) -> Vec<(&'static str, &'static str, Value)> {
    let mut settings = Vec::new();
    if let Some(steps) = values.steps {
        settings.push((
            LOG_SECTION,
            "max_ops",
            match steps {
                StepLimit::Limited(count) => Value::from(count),
                StepLimit::Unlimited => Value::from(steps.to_string()),
            },
        ));
    }
    if let Some(age) = values.age {
        settings.push((
            TRASH_SECTION,
            "max_age",
            Value::from(AgeLimit::to_string(&age)),
        ));
    }
    if let Some(size) = values.size {
        settings.push((
            TRASH_SECTION,
            "max_size",
            Value::from(SizeLimit::to_string(&size)),
        ));
    }
    settings
}

/// Configuration layers with the limits added to the user layer.
fn with_user_values(
    mut layers: Vec<ConfigLayer>,
    mount: Option<&str>,
    values: &LimitValues,
) -> Result<Vec<ConfigLayer>> {
    let index = match layers
        .iter()
        .rposition(|layer| layer.level == ConfigLevel::User)
    {
        Some(index) => index,
        None => {
            layers.push(ConfigLayer::new(ConfigLevel::User, "user", Map::new()));
            layers.len() - 1
        }
    };
    let Some(layer) = layers.get_mut(index) else {
        return Err(Error::new(
            ErrorCode::Config,
            "the user configuration layer is missing",
        ));
    };
    for (section, key, value) in setting_texts(values) {
        let path: Vec<&str> = match mount {
            Some(mount) => vec![TRASH_SECTION, "volume", mount],
            None => vec![section],
        };
        let mut table = &mut layer.values;
        for name in path {
            let slot = table
                .entry(name.to_owned())
                .or_insert_with(|| Value::Object(Map::new()));
            table = slot.as_object_mut().ok_or_else(|| {
                Error::new(
                    ErrorCode::Config,
                    format!("{name} in the user configuration is not a table; correct it first"),
                )
            })?;
        }
        table.insert(key.to_owned(), value);
    }
    Ok(layers)
}

/// Returns the effective limits of the selected volumes.
fn effective_of(
    selected: &[VolumeFacts],
    limits: &std::collections::BTreeMap<AbsPath, EffectiveRetention>,
) -> Vec<VolumeRetention> {
    selected
        .iter()
        .filter_map(|volume| {
            limits.get(&volume.mount).map(|limits| VolumeRetention {
                volume: volume.mount.clone(),
                limits: limits.clone(),
            })
        })
        .collect()
}

/// Returns the bytes that the entries of the operations hold.
fn bytes_of(entries: &[EntryFacts], ops: &[OpId]) -> u64 {
    entries
        .iter()
        .filter(|part| ops.contains(&part.op))
        .map(|part| part.bytes_held)
        .sum()
}

/// Tombstones of a volume that the scope counts. A tombstone of another
/// account is not counted; one that cannot be read is counted as before.
fn counted_tombstones(
    store: &dyn RetentionStore,
    mount: &AbsPath,
    scope: LogScope,
    account: Option<&str>,
) -> Result<u64> {
    let mut kept = 0_usize;
    for op in &tomb::list(store, mount)? {
        let own = scope == LogScope::AllAccounts
            || match (account, tomb::read(store, mount, *op)) {
                (Some(account), Ok(Some(tombstone))) => tombstone
                    .account
                    .as_deref()
                    .is_none_or(|owner| owner == account),
                _ => true,
            };
        kept += usize::from(own);
    }
    Ok(u64::try_from(kept).unwrap_or(u64::MAX))
}

/// Retention state of the selected volumes (`log.status`).
///
/// A volume that contains the requested path but has no log yet reports
/// an empty log.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no volume contains the requested path,
/// `E_CONFIG` for an invalid configuration and `E_IO` when the store
/// cannot be read.
pub(crate) fn status_store(
    store: &dyn RetentionStore,
    request: &StatusRequest,
) -> Result<Vec<LogState>> {
    let volume = request.volume.as_ref();
    let mut snapshot = Snapshot::load(store)?;
    let mut unused = None;
    if let Some(path) = volume
        && select_volumes(&snapshot.volumes, Some(path)).is_err()
        && let Some(facts) = store.volume_at(path)?
    {
        unused = Some(facts.mount.clone());
        snapshot.volumes.push(facts);
    }
    let selected = select_volumes(&snapshot.volumes, volume)?;
    let limits = snapshot.limits();
    let over: BTreeSet<OpId> = snapshot
        .plan(&limits)
        .iter()
        .map(|expired| expired.op)
        .collect();
    let resolver = snapshot.resolver();
    let in_active_sessions = snapshot.in_active_sessions(&limits);
    let session_idle_secs = snapshot.session_idle_secs();
    // The scope is decided for the whole entry, on every volume it spans, as
    // `trash.purge` does: the counts of an account never include the entries
    // that another account made on the shared volume.
    let groups = grouped(snapshot.entries.iter().filter(|part| !part.rolled_back));
    let account = snapshot.account.as_deref();
    let in_scope = |op: OpId| {
        groups.get(&op).is_some_and(|parts| {
            in_log_scope(request.scope, request.session.as_ref(), parts, account)
        })
    };
    let mut states = Vec::new();
    for volume in selected {
        let Some(effective) = limits.get(&volume.mount).cloned() else {
            continue;
        };
        let parts: Vec<&EntryFacts> = snapshot
            .entries
            .iter()
            .filter(|part| part.volume == volume.mount && !part.rolled_back && in_scope(part.op))
            .collect();
        let expired = if unused.as_ref() == Some(&volume.mount) {
            0
        } else {
            counted_tombstones(store, &volume.mount, request.scope, account)?
        };
        let available =
            |part: &&&EntryFacts| matches!(part.state, EntryState::Committed | EntryState::Partial);
        let floor = resolver.floor().map(|mut floor| {
            floor.raised_to_floor = (effective.max_ops.raised_to_floor
                && effective.max_ops.source == floor.source)
                || (effective.max_age.raised_to_floor && effective.max_age.source == floor.source);
            floor
        });
        states.push(LogState {
            volume: volume.mount.clone(),
            entries_total: count(parts.len()).saturating_add(expired),
            entries_available: count(parts.iter().filter(available).count()),
            entries_expired: expired,
            bytes_held: held(&parts, |part| part.bytes_held),
            bytes_physical: held(&parts, |part| part.bytes_physical),
            bytes_expiring: bytes_where(&parts, |part| part.state == EntryState::Expiring),
            bytes_reclaimable: bytes_where(&parts, |part| {
                matches!(
                    part.state,
                    EntryState::Committed | EntryState::Partial | EntryState::Undone
                )
            }),
            entries_in_active_sessions: count(
                parts
                    .iter()
                    .filter(|part| in_active_sessions.contains(&part.op))
                    .count(),
            ),
            session_idle_secs,
            oldest: parts
                .iter()
                .filter(available)
                .min_by_key(|part| part.op)
                .map(|part| OldestEntry {
                    op: part.op,
                    time: part.time,
                }),
            notes: resolver.notes(&effective),
            limits: effective,
            floor,
            inactive: volume.inactive,
            over_limit: count(
                parts
                    .iter()
                    .filter(|part| {
                        part.state == EntryState::Expiring
                            || (expirable(part.state) && over.contains(&part.op))
                    })
                    .count(),
            ),
        });
    }
    Ok(states)
}

/// Retention state of the log store per volume (`log.status`).
///
/// A volume that contains `volume` but has no log yet reports an empty
/// log.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no volume contains `volume`,
/// `E_CONFIG` for an invalid configuration and `E_IO` when a log
/// directory cannot be read.
pub(crate) fn status(ctx: &LogCtx, request: &StatusRequest) -> Result<Vec<LogState>> {
    status_store(&CtxStore(ctx), request)
}

/// Removes the session limits of `session` from the log store; the host
/// calls it when the session ends, instead of waiting for the session time
/// to live to pass.
///
/// # Errors
///
/// Returns `E_IO` when the session file cannot be removed.
pub(crate) fn end_session(ctx: &LogCtx, session: &SessionId) -> Result<()> {
    end_session_store(&CtxStore(ctx), session)
}

/// Shows or changes the limits of the log store (`trash.limits`).
///
/// `scope: user` writes the user configuration file set by
/// [`LogBuilder::user_config`](crate::LogBuilder::user_config)
/// through a transaction of kind `trash.limits` that does not count as a
/// step and can be undone.
///
/// # Errors
///
/// As [`limits_store`]; `scope: user` with values fails with
/// `E_UNSUPPORTED` when the log has no user configuration file.
pub(crate) fn limits(ctx: &LogCtx, request: &LimitsRequest) -> Result<LimitsOutcome> {
    limits_store(&CtxStore(ctx), request)
}

/// Converts the number into a 64-bit number, saturating at the maximum.
fn count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// Logical bytes of the parts for which `select` holds: the one definition
/// of the sizes that `log.status`, `trash.limits` and `trash.space` report.
fn bytes_where(parts: &[&EntryFacts], select: impl Fn(&EntryFacts) -> bool) -> u64 {
    parts
        .iter()
        .filter(|part| select(part))
        .map(|part| part.bytes_held)
        .sum()
}

/// Returns the bytes that the parts hold.
fn held(parts: &[&EntryFacts], bytes: impl Fn(&EntryFacts) -> u64) -> u64 {
    parts
        .iter()
        .filter(|part| part.state != EntryState::Expiring)
        .map(|part| bytes(part))
        .sum()
}

#[cfg(test)]
mod tests {
    use nurt_contracts::config::DurationSetting;
    use nurt_contracts::log::{
        ExpiryReason, LogNotable, PurgeOutcome, PurgeRequest, PurgeSelector,
    };
    use serde_json::json;

    use super::super::expiry::purge_store;
    use super::super::port::StepKind;
    use super::super::testing::{GIB, MIB, MemStore, entry, mount, stamp_at};
    use super::*;

    const HOUR: u64 = 3600;

    /// Store with the volume `/home` of 500 GiB, 200 GiB free.
    fn store() -> MemStore {
        let store = MemStore::new();
        store.volume("/home", 500 * GIB, 200 * GIB);
        store
    }

    /// Returns the limits scope of the session with the name.
    fn session(name: &str) -> LimitsScope {
        LimitsScope::Session(SessionId(name.to_owned()))
    }

    /// Builds the limits request that sets the step limit.
    fn steps(count: u32, scope: LimitsScope, preview: bool) -> LimitsRequest {
        LimitsRequest {
            steps: Some(StepLimit::Limited(count)),
            age: None,
            size: None,
            scope,
            volume: None,
            preview,
        }
    }

    /// Builds the limits request that only reports the limits.
    fn report_only(volume: Option<AbsPath>) -> LimitsRequest {
        LimitsRequest {
            steps: None,
            age: None,
            size: None,
            scope: session("s1"),
            volume,
            preview: false,
        }
    }

    /// Returns the numbers of the operations.
    fn ops(list: &[OpId]) -> Vec<u64> {
        list.iter().map(|op| op.0).collect()
    }

    /// Returns the effective step limit of the store.
    fn effective_steps(store: &MemStore) -> StepLimit {
        limits_store(store, &report_only(None)).unwrap().effective[0]
            .limits
            .max_ops
            .value
    }

    /// Store with the entries 1 and 3 of the account under test, 2 and 4 of
    /// another account and 5 of the account of the call made in session `s2`.
    fn shared_store() -> MemStore {
        shared_store_with(true)
    }

    /// As [`shared_store`]; without `sessions` no entry records a session, so
    /// no session is active and limits may expire any entry.
    fn shared_store_with(sessions: bool) -> MemStore {
        let store = store();
        store.set_account("me");
        for (op, account, session) in [
            (1, Some("me"), Some("s1")),
            (2, Some("other"), Some("s1")),
            (3, None, None),
            (4, Some("other"), None),
            (5, Some("me"), Some("s2")),
        ] {
            store.add(
                EntryFacts {
                    account: account.map(str::to_owned),
                    session: session.filter(|_| sessions).map(str::to_owned),
                    ..entry(op, "/home")
                },
                StepKind::Operation,
            );
        }
        store
    }

    /// Returns the counts of the entries that the status request lists.
    fn counted(store: &MemStore, request: &StatusRequest) -> (u64, u64) {
        let state = status_store(store, request).unwrap().remove(0);
        (state.entries_available, state.bytes_held)
    }

    /// Covers the case: the status counts the entries of the account by default.
    #[test]
    fn the_status_counts_the_entries_of_the_account_by_default() {
        let store = shared_store();
        // Entries 1, 3 (made before accounts were recorded) and 5.
        assert_eq!(counted(&store, &StatusRequest::account(None)), (3, 3 * MIB));
        let state = status_store(&store, &StatusRequest::account(None))
            .unwrap()
            .remove(0);
        assert_eq!(state.oldest.map(|oldest| oldest.op), Some(OpId(1)));
        assert_eq!(state.entries_total, 3);
    }

    /// Covers the case: the status of all accounts counts every entry.
    #[test]
    fn the_status_of_all_accounts_counts_every_entry() {
        let store = shared_store();
        assert_eq!(
            counted(&store, &StatusRequest::all_accounts(None)),
            (5, 5 * MIB)
        );
    }

    /// Checks that the status of a session counts only its entries.
    #[test]
    fn the_status_of_a_session_counts_only_its_entries() {
        let store = shared_store();
        let request = StatusRequest {
            volume: None,
            scope: LogScope::Session,
            session: Some(SessionId("s2".to_owned())),
        };
        assert_eq!(counted(&store, &request), (1, MIB));
    }

    /// Covers the case: the report of limits names only the entries of the account.
    #[test]
    fn the_report_of_limits_names_only_the_entries_of_the_account() {
        let store = shared_store_with(false);
        let outcome = limits_store(&store, &steps(2, session("s1"), true)).unwrap();
        assert!(
            outcome
                .expiring
                .iter()
                .all(|op| ![OpId(2), OpId(4)].contains(op)),
            "{:?}",
            outcome.expiring
        );
        assert_eq!(ops(&outcome.expiring), vec![1, 3]);
    }

    /// Covers the case: lowering the step limit expires entries at once.
    #[test]
    fn lowering_the_step_limit_expires_entries_at_once() {
        let store = store();
        store.commit("/home", 1..=25);
        let outcome = limits_store(&store, &steps(10, session("s1"), false)).unwrap();
        assert!(outcome.applied);
        assert_eq!(ops(&outcome.expiring), (1..=15).collect::<Vec<_>>());
        assert_eq!(outcome.expiring_bytes, 15 * MIB);
        assert_eq!(
            outcome.effective[0].limits.max_ops.value,
            StepLimit::Limited(10)
        );
        assert_eq!(
            outcome.effective[0].limits.max_ops.source,
            ConfigLevel::Runtime
        );
        assert_eq!(store.live("/home"), (16..=25).collect::<Vec<_>>());
        let tombstone = tomb::read(&store, &mount("/home"), OpId(15))
            .unwrap()
            .unwrap();
        assert_eq!(tombstone.reason, ExpiryReason::Ops);
    }

    /// Covers the case: raising a limit does not restore expired entries.
    #[test]
    fn raising_a_limit_does_not_restore_expired_entries() {
        let store = store();
        store.commit("/home", 1..=25);
        limits_store(&store, &steps(10, session("s1"), false)).unwrap();
        let outcome = limits_store(&store, &steps(30, session("s1"), false)).unwrap();
        assert!(outcome.expiring.is_empty());
        assert_eq!(store.live("/home"), (16..=25).collect::<Vec<_>>());
        assert_eq!(effective_steps(&store), StepLimit::Limited(30));
    }

    /// Covers the case: preview reports the effect without changing anything.
    #[test]
    fn preview_reports_the_effect_without_changing_anything() {
        let store = store();
        store.commit("/home", 1..=25);
        let outcome = limits_store(&store, &steps(10, session("s1"), true)).unwrap();
        assert!(!outcome.applied);
        assert_eq!(outcome.expiring.len(), 15);
        assert_eq!(outcome.expiring_bytes, 15 * MIB);
        assert_eq!(store.live("/home").len(), 25);
        assert!(store.list_dir(Area::State, SESSION_DIR).unwrap().is_empty());
        assert_eq!(effective_steps(&store), StepLimit::Limited(30));
    }

    /// Covers the case: report without values shows the volume of a path.
    #[test]
    fn report_without_values_shows_the_volume_of_a_path() {
        let store = store();
        store.volume("/mnt/data", 100 * GIB, 50 * GIB);
        let outcome = limits_store(&store, &report_only(Some(mount("/mnt/data/project")))).unwrap();
        assert!(!outcome.applied);
        assert_eq!(outcome.effective.len(), 1);
        assert_eq!(outcome.effective[0].volume, mount("/mnt/data"));
        assert_eq!(
            outcome.effective[0].limits.max_ops.source,
            ConfigLevel::Builtin
        );
        let all = limits_store(&store, &report_only(None)).unwrap();
        assert_eq!(all.effective.len(), 2);
        let error = limits_store(&store, &report_only(Some(mount("/srv")))).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Covers the case: values out of range change nothing.
    #[test]
    fn values_out_of_range_change_nothing() {
        let store = store();
        store.commit("/home", 1..=5);
        let error = limits_store(&store, &steps(0, session("s1"), false)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        let mut too_large = report_only(None);
        too_large.size = Some(SizeLimit::Bytes(
            nurt_contracts::config::SizeSetting::from_gib(600),
        ));
        let error = limits_store(&store, &too_large).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert_eq!(store.live("/home").len(), 5);
    }

    /// Covers the case: volume limit applies to that volume only.
    #[test]
    fn volume_limit_applies_to_that_volume_only() {
        let store = store();
        store.volume("/mnt/data", 100 * GIB, 50 * GIB);
        store.commit("/home", 1..=3);
        store.commit("/mnt/data", 4..=6);
        let mut request = steps(1, session("s1"), false);
        request.volume = Some(mount("/mnt/data"));
        let outcome = limits_store(&store, &request).unwrap();
        assert_eq!(ops(&outcome.expiring), [4, 5]);
        assert_eq!(store.live("/home"), [1, 2, 3]);
        assert_eq!(effective_steps(&store), StepLimit::Limited(30));
    }

    /// Covers the case: session limits expire without calls.
    #[test]
    fn session_limits_expire_without_calls() {
        let store = store();
        limits_store(&store, &steps(20, session("s1"), false)).unwrap();
        assert_eq!(store.list_dir(Area::State, SESSION_DIR).unwrap().len(), 1);

        store.set_clock(23 * HOUR);
        limits_store(&store, &report_only(None)).unwrap();
        store.set_clock(30 * HOUR);
        assert_eq!(effective_steps(&store), StepLimit::Limited(20));

        store.set_clock(60 * HOUR);
        let resolved = expiry_config(&store);
        assert_eq!(
            runtime_limits(&store, &resolved, &stamp_at(60 * HOUR)).unwrap(),
            None
        );
        assert!(store.list_dir(Area::State, SESSION_DIR).unwrap().is_empty());
    }

    /// Covers the case: ended session removes its limits.
    #[test]
    fn ended_session_removes_its_limits() {
        let store = store();
        limits_store(&store, &steps(20, session("s1"), false)).unwrap();
        end_session_store(&store, &SessionId("s1".to_owned())).unwrap();
        assert_eq!(effective_steps(&store), StepLimit::Limited(30));
        touch_session(&store, &SessionId("s1".to_owned()), &stamp_at(1)).unwrap();
        assert!(store.list_dir(Area::State, SESSION_DIR).unwrap().is_empty());
    }

    /// Covers the case: most recent session change wins.
    #[test]
    fn most_recent_session_change_wins() {
        let store = store();
        store.set_clock(10);
        limits_store(&store, &steps(20, session("s1"), false)).unwrap();
        store.set_clock(20);
        limits_store(&store, &steps(40, session("s2"), false)).unwrap();
        assert_eq!(effective_steps(&store), StepLimit::Limited(40));
        store.set_clock(30);
        limits_store(&store, &steps(25, session("s1"), false)).unwrap();
        assert_eq!(effective_steps(&store), StepLimit::Limited(25));
    }

    /// Covers the case: unreadable session file is removed.
    #[test]
    fn unreadable_session_file_is_removed() {
        let store = store();
        store
            .write_file(Area::State, &format!("{SESSION_DIR}/broken.json"), b"{")
            .unwrap();
        store
            .write_file(Area::State, &format!("{SESSION_DIR}/notes.txt"), b"x")
            .unwrap();
        let resolved = expiry_config(&store);
        assert_eq!(
            runtime_limits(&store, &resolved, &stamp_at(0)).unwrap(),
            None
        );
        assert_eq!(
            store.list_dir(Area::State, SESSION_DIR).unwrap(),
            ["notes.txt"]
        );
    }

    /// Checks that user scope writes the configuration file without a step.
    #[test]
    fn user_scope_writes_the_configuration_file_without_a_step() {
        let store = store();
        store.set_user_config("# limits of the account\n[nurt-trash]\nmax_age = \"1h\"\n");
        store.commit("/home", 1..=12);
        let outcome = limits_store(&store, &steps(10, LimitsScope::User, false)).unwrap();
        assert_eq!(ops(&outcome.expiring), [1, 2]);
        assert_eq!(
            outcome.effective[0].limits.max_ops.source,
            ConfigLevel::User
        );
        let written = store.user_config().unwrap();
        assert!(written.starts_with("# limits of the account\n[nurt-trash]\n"));
        assert!(written.contains("max_age = \"1h\""));
        assert!(written.contains("max_ops = 10"));
        let writes = store.user_writes();
        assert_eq!(writes.len(), 1);
        let mark = store
            .steps()
            .unwrap()
            .into_iter()
            .find(|mark| mark.op == writes[0])
            .unwrap();
        assert_eq!(mark.kind, StepKind::NotCounted);
    }

    /// Covers the case: user scope preview writes nothing.
    #[test]
    fn user_scope_preview_writes_nothing() {
        let store = store();
        let mut request = steps(10, LimitsScope::User, true);
        request.age = Some(AgeLimit::Unlimited);
        request.size = Some(SizeLimit::Unlimited);
        let outcome = limits_store(&store, &request).unwrap();
        assert!(!outcome.applied);
        assert_eq!(
            outcome.effective[0].limits.max_age.value,
            AgeLimit::Unlimited
        );
        assert_eq!(store.user_config(), None);
        assert!(store.user_writes().is_empty());
    }

    /// Checks that user scope writes volume settings in their table.
    #[test]
    fn user_scope_writes_volume_settings_in_their_table() {
        let store = store();
        let mut request = steps(15, LimitsScope::User, false);
        request.volume = Some(mount("/home"));
        request.age = Some(AgeLimit::Limited(DurationSetting::from_secs(2 * HOUR)));
        limits_store(&store, &request).unwrap();
        let written = store.user_config().unwrap();
        let table = format!(
            "[nurt-trash.volume.\"{}\"]",
            nurt_testkit::paths::abs("/home")
        );
        assert!(written.contains(&table), "{written}");
        assert!(written.contains("max_ops = 15"));
        assert!(written.contains("max_age = \"2h\""));

        request.steps = Some(StepLimit::Unlimited);
        request.size = Some(SizeLimit::Unlimited);
        let outcome = limits_store(&store, &request).unwrap();
        let written = store.user_config().unwrap();
        assert!(written.contains("max_size = \"unlimited\""), "{written}");
        let home = &outcome.effective[0];
        assert_eq!(home.volume, mount("/home"));
        assert_eq!(home.limits.max_size.value, SizeLimit::Unlimited);
        assert_eq!(home.limits.max_size.source, ConfigLevel::User);
    }

    /// Checks that user scope refuses an invalid configuration file.
    #[test]
    fn user_scope_refuses_an_invalid_configuration_file() {
        let store = store();
        store.set_user_config("[nurt-log\n");
        let error = limits_store(&store, &steps(10, LimitsScope::User, false)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Config);
        store.set_user_config("nurt-log = 5\n");
        let error = limits_store(&store, &steps(10, LimitsScope::User, false)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Config);
        assert!(store.user_writes().is_empty());
    }

    /// Checks that the status reports entries, space and limits.
    #[test]
    fn status_reports_entries_space_and_limits() {
        let store = store();
        store.layer(ConfigLevel::User, json!({ "nurt-log": { "max_ops": 2 } }));
        store.commit("/home", [1]);
        let mut partial = entry(2, "/home");
        partial.state = EntryState::Partial;
        partial.bytes_physical = 0;
        store.add(partial, StepKind::Operation);
        let mut undone = entry(3, "/home");
        undone.state = EntryState::Undone;
        store.add(undone, StepKind::Undo);
        for op in [7, 8] {
            tomb::write(
                &store,
                &mount("/home"),
                &tomb::Tombstone::of(&entry(op, "/home"), ExpiryReason::Time),
            )
            .unwrap();
        }
        let states = status_store(&store, &StatusRequest::account(None)).unwrap();
        assert_eq!(states.len(), 1);
        let state = &states[0];
        assert_eq!(state.volume, mount("/home"));
        assert_eq!(
            (
                state.entries_total,
                state.entries_available,
                state.entries_expired
            ),
            (5, 2, 2)
        );
        assert_eq!((state.bytes_held, state.bytes_physical), (3 * MIB, 2 * MIB));
        assert_eq!(
            (state.bytes_expiring, state.bytes_reclaimable),
            (0, 3 * MIB)
        );
        assert_eq!(
            (state.entries_in_active_sessions, state.session_idle_secs),
            (0, 4 * 3600)
        );
        assert_eq!(state.oldest.as_ref().map(|oldest| oldest.op), Some(OpId(1)));
        assert_eq!(state.limits.max_ops.source, ConfigLevel::User);
        assert_eq!(state.over_limit, 1);
        assert_eq!(state.inactive, None);
        assert_eq!(state.floor, None);
        assert!(state.notes.is_empty());
        assert_eq!(store.live("/home"), [1, 2, 3]);
    }

    /// Covers the case: status keeps the entries being released out of the held bytes.
    #[test]
    fn status_keeps_the_entries_being_released_out_of_the_held_bytes() {
        let store = store();
        store.commit("/home", [1]);
        let mut expiring = entry(2, "/home");
        expiring.state = EntryState::Expiring;
        store.add(expiring, StepKind::Operation);
        let state = status_store(&store, &StatusRequest::account(None))
            .unwrap()
            .remove(0);
        assert_eq!(
            (
                state.bytes_held,
                state.bytes_expiring,
                state.bytes_reclaimable
            ),
            (MIB, MIB, MIB)
        );
    }

    /// Checks that status notes ignored project settings and raised limits.
    #[test]
    fn status_notes_ignored_project_settings_and_raised_limits() {
        let store = store();
        store.layer(
            ConfigLevel::System,
            json!({ "nurt-log": { "floor": { "max_ops": 20 } } }),
        );
        store.layer(ConfigLevel::User, json!({ "nurt-log": { "max_ops": 5 } }));
        store.layer(
            ConfigLevel::Project,
            json!({ "nurt-log": { "max_ops": 1 }, "nurt-trash": { "max_age": "10s" } }),
        );
        let state = status_store(&store, &StatusRequest::account(Some(mount("/home/user"))))
            .unwrap()
            .remove(0);
        assert_eq!(state.limits.max_ops.value, StepLimit::Limited(20));
        let floor = state.floor.unwrap();
        assert_eq!(floor.source, ConfigLevel::System);
        assert!(floor.raised_to_floor);
        assert_eq!(
            state.notes,
            [
                LogNotable::TrashConfigIgnored {
                    file: "project.toml".to_owned()
                },
                LogNotable::RaisedToFloor {
                    setting: "nurt-log.max_ops".to_owned()
                },
            ]
        );
    }

    /// Checks that results carry no expiry time.
    #[test]
    fn results_carry_no_expiry_time() {
        let store = store();
        store.commit("/home", 1..=3);
        let limits = limits_store(&store, &steps(1, session("s1"), false)).unwrap();
        let purge: PurgeOutcome = purge_store(
            &store,
            &PurgeRequest {
                volume: None,
                selector: PurgeSelector::All,
                scope: nurt_contracts::log::LogScope::AllAccounts,
                session: None,
            },
        )
        .unwrap();
        for value in [
            serde_json::to_value(&limits).unwrap(),
            serde_json::to_value(&purge).unwrap(),
        ] {
            let text = value.to_string();
            for forbidden in ["expires", "deadline", "remaining", "until"] {
                assert!(!text.contains(forbidden), "{forbidden} in {text}");
            }
        }
        let mut keys: Vec<String> = serde_json::to_value(&limits)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(keys, ["applied", "effective", "expiring", "expiring_bytes"]);
    }

    /// Covers the case: session limit files are named by a digest of the identifier.
    #[test]
    fn session_limit_files_are_named_by_a_digest_of_the_identifier() {
        let mut names = BTreeSet::new();
        for id in ["s1", "", "../../etc/passwd", "sesja żółć", "a/b\\c\0d"] {
            let name = session_file(&SessionId(id.to_owned()));
            assert_eq!(name, session_file(&SessionId(id.to_owned())));
            let file = name.strip_prefix("journal-limits/").unwrap();
            let stem = file.strip_suffix(".json").unwrap();
            assert_eq!(stem.len(), 64, "{id:?}");
            assert!(stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
            names.insert(name);
        }
        assert_eq!(names.len(), 5);
    }

    /// Covers the case: the latest change wins and equal times are ordered by session.
    #[test]
    fn the_latest_change_wins_and_equal_times_are_ordered_by_session() {
        let content = |session: &str, steps: u32, changed: u64| {
            format!(
                r#"{{"session":"{session}","changed":{changed},"touched":0,"limits":{{"all":{{"steps":{steps}}}}}}}"#
            )
            .into_bytes()
        };
        let tie = sessions_from_contents(&[content("a", 5, 10), content("b", 6, 10)]).unwrap();
        assert_eq!(tie.all.steps, Some(StepLimit::Limited(6)));
        let reversed = sessions_from_contents(&[content("b", 6, 10), content("a", 5, 10)]).unwrap();
        assert_eq!(reversed.all.steps, Some(StepLimit::Limited(6)));
        let newer = sessions_from_contents(&[content("b", 6, 10), content("a", 5, 11)]).unwrap();
        assert_eq!(newer.all.steps, Some(StepLimit::Limited(5)));
    }

    /// Covers the case: unreadable or empty session contents set no limits.
    #[test]
    fn unreadable_or_empty_session_contents_set_no_limits() {
        assert!(sessions_from_contents(&[]).is_none());
        assert!(sessions_from_contents(&[b"{}".to_vec(), b"\xff".to_vec(), Vec::new()]).is_none());
        let empty = br#"{"session":"a","changed":1,"touched":1,"limits":{}}"#.to_vec();
        assert!(sessions_from_contents(&[empty]).is_none());
    }

    /// Checks that user configuration edits keep comments and replace values.
    #[test]
    fn user_configuration_edits_keep_comments_and_replace_values() {
        let values = LimitValues {
            steps: Some(StepLimit::Limited(10)),
            age: Some(AgeLimit::Limited(DurationSetting::from_secs(2 * HOUR))),
            size: Some(SizeLimit::Unlimited),
        };
        let fresh = edit_user_config(None, None, &values).unwrap();
        assert!(fresh.contains("[nurt-trash]"), "{fresh}");
        assert!(fresh.contains("max_ops = 10"), "{fresh}");
        assert!(fresh.contains("max_age = \"2h\""), "{fresh}");
        assert!(fresh.contains("max_size = \"unlimited\""), "{fresh}");

        let current = "# limits\n[nurt-trash]\nother = true\n\n[nurt-log]\nmax_ops = 5\n";
        let edited = edit_user_config(Some(current), None, &values).unwrap();
        assert!(edited.starts_with("# limits\n"), "{edited}");
        assert!(edited.contains("other = true"), "{edited}");
        assert!(edited.contains("max_ops = 10"), "{edited}");
        assert!(!edited.contains("max_ops = 5"), "{edited}");

        let volume = edit_user_config(None, Some("/mnt/zażółć"), &values).unwrap();
        assert!(
            volume.contains("[nurt-trash.volume.\"/mnt/zażółć\"]"),
            "{volume}"
        );

        let unlimited = LimitValues {
            steps: Some(StepLimit::Unlimited),
            ..LimitValues::default()
        };
        let text = edit_user_config(None, None, &unlimited).unwrap();
        assert!(text.contains("max_ops = \"unlimited\""), "{text}");
    }

    /// Checks that user configuration edits refuse files that are not tables.
    #[test]
    fn user_configuration_edits_refuse_files_that_are_not_tables() {
        let values = LimitValues {
            steps: Some(StepLimit::Limited(10)),
            ..LimitValues::default()
        };
        for current in [
            "[nurt-log",
            "nurt-trash = 5\n",
            "[nurt-trash]\nvolume = 1\n",
        ] {
            let error = edit_user_config(Some(current), Some("/mnt/data"), &values).unwrap_err();
            assert_eq!(error.code(), ErrorCode::Config, "{current:?}");
        }
    }

    /// Checks that the tested code limits are added to the user layer in their tables.
    #[test]
    fn limits_are_added_to_the_user_layer_in_their_tables() {
        let values = LimitValues {
            steps: Some(StepLimit::Limited(10)),
            ..LimitValues::default()
        };
        let layers = with_user_values(Vec::new(), None, &values).unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].level, ConfigLevel::User);
        assert_eq!(layers[0].values["nurt-log"]["max_ops"], 10);
        let layers = with_user_values(layers, Some("/mnt/data"), &values).unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(
            layers[0].values["nurt-trash"]["volume"]["/mnt/data"]["max_ops"],
            10
        );
        let broken = ConfigLayer::new(
            ConfigLevel::User,
            "user",
            json!({ "nurt-log": 5 }).as_object().cloned().unwrap(),
        );
        let error = with_user_values(vec![broken], None, &values).err().unwrap();
        assert_eq!(error.code(), ErrorCode::Config);
    }

    /// Covers the case: step limits are accepted from one to one hundred thousand.
    #[test]
    fn step_limits_are_accepted_from_one_to_one_hundred_thousand() {
        for count in [1, 100_000] {
            let store = store();
            assert!(limits_store(&store, &steps(count, session("s1"), false)).is_ok());
        }
        for count in [0, 100_001] {
            let store = store();
            let error = limits_store(&store, &steps(count, session("s1"), false))
                .err()
                .unwrap();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{count}");
        }
    }

    /// Covers the case: limits for an unknown volume are refused without storing anything.
    #[test]
    fn limits_for_an_unknown_volume_are_refused_without_storing_anything() {
        let store = store();
        let mut request = steps(5, session("s1"), false);
        request.volume = Some(mount("/srv"));
        let error = limits_store(&store, &request).err().unwrap();
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert!(store.list_dir(Area::State, SESSION_DIR).unwrap().is_empty());
    }

    /// Returns the expiry configuration resolved from the store.
    fn expiry_config(store: &MemStore) -> Resolved {
        super::super::expiry::resolve_config(store).unwrap()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
