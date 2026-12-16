// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::expiry::tests
// Responsibility:   Tests of expiry.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::config::{ConfigLayer, ConfigLevel};
use serde_json::{Value, json};

use super::super::age::EntryTimeBasis;
use super::super::testing::{GIB, MIB, MemStore, entry, mount, stamp_at};
use super::*;

/// Store with the volume `/home` of 500 GiB, 200 GiB free, and an age limit
/// of 30 minutes in the system layer: shorter than the built-in 24 hours, so
/// that the tests reach it in a few hours of the clock. A user layer of a test
/// overrides it.
fn store() -> MemStore {
    let store = MemStore::new();
    store.volume("/home", 500 * GIB, 200 * GIB);
    store.layer(
        ConfigLevel::System,
        json!({ "nurt-trash": { "max_age": "30m" } }),
    );
    store
}

/// Builds the entry facts of the operation with the size on the volume.
fn sized(op: u64, volume: &str, bytes: u64) -> EntryFacts {
    let mut facts = entry(op, volume);
    facts.bytes_held = bytes;
    facts.bytes_physical = bytes;
    facts
}

/// Returns the operation numbers and the reasons of the expired entries.
fn expired(report: &SweepReport) -> Vec<(u64, ExpiryReason)> {
    report
        .expired
        .iter()
        .map(|entry| (entry.op.0, entry.reason))
        .collect()
}

/// Effective retention of the volume `/home` for the limits `log`
/// given in the user configuration layer.
fn effective(log: Value) -> EffectiveRetention {
    let values = crate::retention::resolve::config_sections(log);
    let layer = ConfigLayer::new(
        ConfigLevel::User,
        "user.toml",
        values.as_object().cloned().unwrap_or_default(),
    );
    let resolved = resolve(&[layer], false).unwrap();
    RetentionResolver::new(&resolved, None).resolve(&ResolutionInput {
        mount: "/home",
        capacity: 500 * GIB,
        free_with_log: 200 * GIB,
    })
}

/// Entry of `session` committed `secs` seconds after the start.
fn of_session(op: u64, session: Option<&str>, secs: u64) -> EntryFacts {
    let stamp = stamp_at(secs);
    let mut facts = entry(op, "/home");
    facts.session = session.map(str::to_owned);
    facts.time = stamp.wall;
    facts.basis = EntryTimeBasis {
        effective_wall: stamp.wall,
        active_at_commit: stamp.since_boot_active,
        committed: stamp,
    };
    facts
}

const HOUR: u64 = 3600;

/// Covers the case: entries of a session that has not ended ignore the step and age limits.
#[test]
fn entries_of_a_session_that_has_not_ended_ignore_the_step_and_age_limits() {
    let store = store();
    for op in 1..=40 {
        store.add(of_session(op, Some("s1"), op), StepKind::Operation);
    }
    store.set_clock(2 * HOUR);
    assert!(
        sweep_store(&store).unwrap().expired.is_empty(),
        "the session made an operation two hours ago and may be undone"
    );
    store.set_clock(5 * HOUR);
    let report = sweep_store(&store).unwrap();
    assert_eq!(report.expired.len(), 40, "the session ended after 4 hours");
}

/// Covers the case: a review with a spent time budget reclaims one entry per
/// pass and reports the pass as incomplete until every entry is handled.
#[test]
fn a_review_with_a_time_budget_leaves_the_rest_for_later_passes() {
    let store = store();
    for op in 1..=40 {
        store.add(of_session(op, Some("s1"), op), StepKind::Operation);
    }
    store.set_clock(5 * HOUR);
    let first = sweep_store_within(&store, Some(Duration::ZERO)).unwrap();
    let first_ops: Vec<u64> = expired(&first.report).iter().map(|(op, _)| *op).collect();
    assert_eq!(first_ops, vec![1], "the oldest entry goes first");
    assert!(!first.complete, "39 entries are left for later passes");
    let mut passes = 1;
    let mut total = first.report.expired.len();
    loop {
        let pass = sweep_store_within(&store, Some(Duration::ZERO)).unwrap();
        total += pass.report.expired.len();
        passes += 1;
        if pass.complete {
            break;
        }
        assert!(passes <= 41, "every pass reclaims at least one entry");
    }
    assert_eq!(total, 40);
    assert!(sweep_store(&store).unwrap().expired.is_empty());
}

/// Covers the case: only the session that has not ended is exempt.
#[test]
fn only_the_session_that_has_not_ended_is_exempt() {
    let store = store();
    for op in 1..=3 {
        store.add(of_session(op, Some("old"), op * 10), StepKind::Operation);
    }
    store.add(of_session(4, Some("now"), 3 * HOUR), StepKind::Operation);
    store.add(of_session(5, Some("now"), 4 * HOUR), StepKind::Operation);
    store.add(of_session(6, None, 3 * HOUR), StepKind::Operation);
    store.set_clock(5 * HOUR);
    let report = sweep_store(&store).unwrap();
    assert_eq!(
        expired(&report),
        [
            (1, ExpiryReason::Time),
            (2, ExpiryReason::Time),
            (3, ExpiryReason::Time),
            (6, ExpiryReason::Time)
        ]
    );
}

/// Checks that the idle time of a session is configurable and zero ends it at once.
#[test]
fn the_idle_time_of_a_session_is_configurable_and_zero_ends_it_at_once() {
    let store = store();
    store.add(of_session(1, Some("s1"), HOUR), StepKind::Operation);
    store.set_clock(2 * HOUR);
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-log": { "session_idle": "0s" } }),
    );
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Time)]
    );

    let kept = self::store();
    kept.add(of_session(1, Some("s1"), HOUR), StepKind::Operation);
    kept.set_clock(2 * HOUR);
    kept.layer(
        ConfigLevel::User,
        json!({ "nurt-log": { "session_idle": "90m" } }),
    );
    assert!(sweep_store(&kept).unwrap().expired.is_empty());
}

/// Checks that the size budget still applies to a session that has not ended.
#[test]
fn the_size_budget_still_applies_to_a_session_that_has_not_ended() {
    let store = store();
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "2gib" } }),
    );
    for op in 1..=3 {
        let mut facts = of_session(op, Some("s1"), op);
        facts.bytes_held = GIB;
        facts.bytes_physical = GIB;
        store.add(facts, StepKind::Operation);
    }
    store.set_clock(HOUR);
    let report = sweep_store(&store).unwrap();
    assert_eq!(expired(&report), [(1, ExpiryReason::Size)]);
}

/// Covers the case: expires the oldest entry at the thirty first operation.
#[test]
fn expires_the_oldest_entry_at_the_thirty_first_operation() {
    let store = store();
    store.commit("/home", 1..=31);
    store.set_clock(40);
    let report = sweep_store(&store).unwrap();
    assert_eq!(expired(&report), [(1, ExpiryReason::Ops)]);
    assert_eq!(report.bytes, MIB);
    assert_eq!(store.live("/home"), (2..=31).collect::<Vec<_>>());
    let tombstone = tomb::read(&store, &mount("/home"), OpId(1))
        .unwrap()
        .unwrap();
    assert_eq!(tombstone.reason, ExpiryReason::Ops);
    assert_eq!(tombstone.state, EntryState::Expired);
    assert!(store.locks_taken() >= 1);
    assert!(
        store
            .read_file(Area::State, AGE_STATE_FILE)
            .unwrap()
            .is_some()
    );
    assert!(sweep_store(&store).unwrap().expired.is_empty());
}

/// Covers the case: the sweep leaves an entry whose lock another process holds.
#[test]
fn the_sweep_leaves_an_entry_whose_lock_another_process_holds() {
    let store = store();
    store.commit("/home", 1..=32);
    store.set_clock(40);
    store.hold_lock(OpId(1));
    let report = sweep_store(&store).unwrap();
    assert_eq!(expired(&report), [(2, ExpiryReason::Ops)]);
    assert_eq!(report.bytes, MIB);
    assert_eq!(store.live("/home")[0], 1);
    assert!(
        tomb::read(&store, &mount("/home"), OpId(1))
            .unwrap()
            .is_none()
    );
}

/// Checks that a purge of an entry whose lock is held ends with in use.
#[test]
fn a_purge_of_an_entry_whose_lock_is_held_ends_with_in_use() {
    let store = store();
    store.commit("/home", 1..=3);
    store.hold_lock(OpId(2));
    let request = PurgeRequest {
        volume: None,
        selector: PurgeSelector::Ids(vec![OpId(2)]),
        scope: nurt_contracts::log::LogScope::AllAccounts,
        session: None,
    };
    let error = purge_store(&store, &request).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InUse);
    assert!(store.live("/home").contains(&2));
}

/// Covers the case: bulk and external operations count one step each.
#[test]
fn bulk_and_external_operations_count_one_step_each() {
    let store = store();
    let mut bulk = entry(1, "/home");
    bulk.files = 1000;
    store.add(bulk, StepKind::Operation);
    let mut external = entry(2, "/home");
    external.bytes_held = 0;
    store.add(external, StepKind::Operation);
    store.commit("/home", 3..=30);
    assert!(sweep_store(&store).unwrap().expired.is_empty());
    store.commit("/home", [31]);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Ops)]
    );
}

/// Checks that undo counts as a step unless disabled.
#[test]
fn undo_counts_as_a_step_unless_disabled() {
    let build = || {
        let store = store();
        store.commit("/home", 1..=29);
        let mut undo = entry(30, "/home");
        undo.kind = nurt_contracts::log::OpKind::undo();
        store.add(undo, StepKind::Undo);
        store.commit("/home", [31]);
        store
    };
    let counted = build();
    assert_eq!(
        expired(&sweep_store(&counted).unwrap()),
        [(1, ExpiryReason::Ops)]
    );

    let uncounted = build();
    uncounted.layer(
        ConfigLevel::User,
        json!({ "nurt-log": { "count_undo_as_op": false } }),
    );
    assert!(sweep_store(&uncounted).unwrap().expired.is_empty());
}

/// Covers the case: entries that count no step do not age others.
#[test]
fn entries_that_count_no_step_do_not_age_others() {
    let store = store();
    store.commit("/home", 1..=29);
    store.add(entry(30, "/home"), StepKind::NotCounted);
    store.commit("/home", [32]);
    assert!(sweep_store(&store).unwrap().expired.is_empty());
    store.commit("/home", [33]);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Ops)]
    );
}

/// Covers the case: expires entries that reach the age limit.
#[test]
fn expires_entries_that_reach_the_age_limit() {
    let store = store();
    store.commit("/home", [1, 2]);
    store.set_clock(1801);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Time)]
    );
    assert_eq!(store.live("/home"), [2]);
}

/// Checks that size budget expires the oldest entries first.
#[test]
fn size_budget_expires_the_oldest_entries_first() {
    let store = store();
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "20gib" } }),
    );
    for op in 1..=3 {
        store.add(sized(op, "/home", 8 * GIB), StepKind::Operation);
    }
    let report = sweep_store(&store).unwrap();
    assert_eq!(expired(&report), [(1, ExpiryReason::Size)]);
    assert_eq!(report.bytes, 8 * GIB);
}

/// Checks that oversize keep protects an entry above the budget.
#[test]
fn oversize_keep_protects_an_entry_above_the_budget() {
    let keep = store();
    keep.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "20gib", "oversize": "keep" } }),
    );
    keep.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
    keep.add(sized(2, "/home", 25 * GIB), StepKind::Operation);
    assert_eq!(
        expired(&sweep_store(&keep).unwrap()),
        [(1, ExpiryReason::Size)]
    );
    assert_eq!(keep.live("/home"), [2]);

    let skip = store();
    skip.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "20gib" } }),
    );
    skip.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
    skip.add(sized(2, "/home", 25 * GIB), StepKind::Operation);
    assert_eq!(
        expired(&sweep_store(&skip).unwrap()),
        [(1, ExpiryReason::Size), (2, ExpiryReason::Size)]
    );
}

/// Checks that volumes have independent budgets.
#[test]
fn volumes_have_independent_budgets() {
    let store = store();
    store.volume("/mnt/data", 500 * GIB, 200 * GIB);
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "10gib" } }),
    );
    store.add(sized(1, "/home", 6 * GIB), StepKind::Operation);
    store.add(sized(2, "/mnt/data", 6 * GIB), StepKind::Operation);
    store.add(sized(3, "/home", 6 * GIB), StepKind::Operation);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Size)]
    );
    assert_eq!(store.live("/mnt/data"), [2]);
}

/// Checks that total budget expires the oldest entry of any volume.
#[test]
fn total_budget_expires_the_oldest_entry_of_any_volume() {
    let store = store();
    store.volume("/mnt/data", 500 * GIB, 200 * GIB);
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size_total": "10gib" } }),
    );
    store.add(sized(1, "/mnt/data", 6 * GIB), StepKind::Operation);
    store.add(sized(2, "/home", 6 * GIB), StepKind::Operation);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Size)]
    );
    assert_eq!(store.live("/home"), [2]);
}

/// Checks that overdue entries expire before the size budget in a stable order.
#[test]
fn overdue_entries_expire_before_the_size_budget_in_a_stable_order() {
    let store = store();
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-log": { "max_ops": 2 }, "nurt-trash": { "max_size": "2gib" } }),
    );
    store.add(sized(1, "/home", GIB), StepKind::Operation);
    store.add(sized(2, "/home", GIB), StepKind::Operation);
    store.add(sized(3, "/home", GIB + GIB / 2), StepKind::Operation);
    let snapshot = Snapshot::load(&store).unwrap();
    let limits = snapshot.limits();
    let first = snapshot.plan(&limits);
    assert_eq!(first, snapshot.plan(&limits));
    assert_eq!(
        first,
        [
            ExpiredEntry {
                op: OpId(1),
                reason: ExpiryReason::Ops
            },
            ExpiredEntry {
                op: OpId(2),
                reason: ExpiryReason::Size
            },
        ]
    );
}

/// Builds the entry facts owned by the account.
fn owned(op: u64, account: &str) -> EntryFacts {
    let mut facts = entry(op, "/home");
    facts.account = Some(account.to_owned());
    facts
}

/// Checks that the step limit of one account does not expire the entries of another.
#[test]
fn the_step_limit_of_one_account_does_not_expire_the_entries_of_another() {
    let store = store();
    store.set_account("a");
    store.layer(ConfigLevel::User, json!({ "nurt-log": { "max_ops": 1 } }));
    store.add(owned(1, "b"), StepKind::Operation);
    store.add(owned(2, "a"), StepKind::Operation);
    store.add(owned(3, "a"), StepKind::Operation);
    store.add(entry(4, "/home"), StepKind::Operation);
    store.add(owned(5, "a"), StepKind::Operation);
    let report = sweep_store(&store).unwrap();
    assert_eq!(
        expired(&report),
        [
            (2, ExpiryReason::Ops),
            (3, ExpiryReason::Ops),
            (4, ExpiryReason::Ops)
        ]
    );
    assert_eq!(store.live("/home"), [1, 5]);
}

/// Checks that the age limit of one account does not expire the entries of another.
#[test]
fn the_age_limit_of_one_account_does_not_expire_the_entries_of_another() {
    let store = store();
    store.set_account("a");
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-log": { "max_ops": "unlimited" }, "nurt-trash": { "max_age": "1h" } }),
    );
    store.add(owned(1, "b"), StepKind::Operation);
    store.add(owned(2, "a"), StepKind::Operation);
    store.set_clock(7200);
    let report = sweep_store(&store).unwrap();
    assert_eq!(expired(&report), [(2, ExpiryReason::Time)]);
    assert_eq!(store.live("/home"), [1]);
}

/// Checks that the shared size budget evicts only entries of the account.
#[test]
fn the_shared_size_budget_evicts_only_entries_of_the_account() {
    let store = store();
    store.set_account("a");
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-log": { "max_ops": "unlimited" }, "nurt-trash": { "max_size": "1gib" } }),
    );
    let mut foreign = sized(1, "/home", GIB);
    foreign.account = Some("b".to_owned());
    store.add(foreign, StepKind::Operation);
    let mut own = sized(2, "/home", GIB);
    own.account = Some("a".to_owned());
    store.add(own, StepKind::Operation);
    let report = sweep_store(&store).unwrap();
    assert_eq!(expired(&report), [(2, ExpiryReason::Size)]);
    assert_eq!(store.live("/home"), [1]);
}

/// Checks that pinned entries survive the step, age and size limits.
#[test]
fn pinned_entries_survive_steps_age_and_size() {
    let store = store();
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "1mib" } }),
    );
    let mut pinned = entry(1, "/home");
    pinned.pinned = true;
    store.add(pinned, StepKind::Operation);
    store.commit("/home", 2..=32);
    store.set_clock(7200);
    let report = sweep_store(&store).unwrap();
    assert!(report.expired.iter().all(|entry| entry.op != OpId(1)));
    assert_eq!(store.live("/home"), [1]);
}

/// Checks that an entry on several volumes expires as a whole.
#[test]
fn entry_on_several_volumes_expires_as_a_whole() {
    let store = store();
    store.volume("/mnt/data", 500 * GIB, 200 * GIB);
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "4gib" } }),
    );
    store.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
    store.add(sized(1, "/mnt/data", MIB), StepKind::Operation);
    store.add(sized(2, "/mnt/data", MIB), StepKind::Operation);
    let report = sweep_store(&store).unwrap();
    assert_eq!(expired(&report), [(1, ExpiryReason::Size)]);
    assert_eq!(report.bytes, 5 * GIB + MIB);
    assert_eq!(store.live("/mnt/data"), [2]);
    for volume in ["/home", "/mnt/data"] {
        assert!(
            tomb::read(&store, &mount(volume), OpId(1))
                .unwrap()
                .is_some()
        );
    }
}

/// Checks that purge releases all entries of a volume.
#[test]
fn purge_releases_all_entries_of_a_volume() {
    let store = store();
    store.volume("/mnt/data", 500 * GIB, 200 * GIB);
    store.commit("/home", [1, 3]);
    store.commit("/mnt/data", [2]);
    let mut pinned = entry(4, "/home");
    pinned.pinned = true;
    store.add(pinned, StepKind::Operation);
    let outcome = purge_store(
        &store,
        &PurgeRequest {
            volume: Some(mount("/home/user/project")),
            selector: PurgeSelector::All,
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        },
    )
    .unwrap();
    assert_eq!(outcome.released, [OpId(1), OpId(3), OpId(4)]);
    assert_eq!(outcome.bytes, 3 * MIB);
    assert!(store.live("/home").is_empty());
    assert_eq!(store.live("/mnt/data"), [2]);
    let tombstone = tomb::read(&store, &mount("/home"), OpId(4))
        .unwrap()
        .unwrap();
    assert_eq!(tombstone.reason, ExpiryReason::Purge);
    let audit = store.audit_records();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event"], "trash.purge");
    assert_eq!(audit[0]["released"], json!([1, 3, 4]));
}

/// Checks that purge up to includes the given entry.
#[test]
fn purge_up_to_includes_the_given_entry() {
    let store = store();
    store.commit("/home", 1..=5);
    let outcome = purge_store(
        &store,
        &PurgeRequest {
            volume: None,
            selector: PurgeSelector::UpTo(OpId(3)),
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        },
    )
    .unwrap();
    assert_eq!(outcome.released, [OpId(1), OpId(2), OpId(3)]);
    assert_eq!(store.live("/home"), [4, 5]);
}

/// Checks that purge by id keeps older entries.
#[test]
fn purge_by_id_keeps_older_entries() {
    let store = store();
    store.commit("/home", 1..=5);
    let outcome = purge_store(
        &store,
        &PurgeRequest {
            volume: None,
            selector: PurgeSelector::Ids(vec![OpId(4), OpId(9)]),
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        },
    )
    .unwrap();
    assert_eq!(outcome.released, [OpId(4)]);
    assert_eq!(store.live("/home"), [1, 2, 3, 5]);
    assert!(store.steps().unwrap().len() == 5);
}

/// Entries 1, 2 and 3 of the account `a` (1 and 2 of the session `s1`, 3 of
/// `s2`) and entries 2 and 4 of the account `b`, for a call of `a`.
fn two_accounts_and_two_sessions() -> MemStore {
    let store = store();
    store.set_account("a");
    for (op, session) in [(1, "s1"), (2, "s1"), (3, "s2")] {
        let mut facts = owned(op, "a");
        facts.session = Some(session.to_owned());
        store.add(facts, StepKind::Operation);
    }
    for op in [2, 4] {
        let mut facts = owned(op, "b");
        facts.session = Some("other".to_owned());
        store.add(facts, StepKind::Operation);
    }
    store
}

/// Builds a purge request for `scope` with `selector`, for `session` when one is given, and for every volume.
fn scoped(scope: LogScope, session: Option<&str>, selector: PurgeSelector) -> PurgeRequest {
    PurgeRequest {
        volume: None,
        selector,
        scope,
        session: session.map(|id| nurt_contracts::log::SessionId(id.to_owned())),
    }
}

/// Checks that the default scope of a purge is the session of the call.
#[test]
fn the_default_scope_of_a_purge_is_the_session_of_the_call() {
    let store = two_accounts_and_two_sessions();
    let request = scoped(LogScope::Session, Some("s1"), PurgeSelector::All);
    let plan = purge_plan_store(&store, &request).unwrap();
    assert_eq!(
        plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
        [OpId(1)],
        "entry 2 belongs to both accounts and to no single session"
    );
    let outcome = purge_store(&store, &request).unwrap();
    assert_eq!(outcome.released, [OpId(1)]);
}

/// Checks that the scope account leaves the entries of other accounts and the preview agrees.
#[test]
fn the_scope_account_leaves_the_entries_of_other_accounts_and_the_preview_agrees() {
    let store = two_accounts_and_two_sessions();
    let request = scoped(LogScope::Account, Some("s1"), PurgeSelector::All);
    let plan = purge_plan_store(&store, &request).unwrap();
    let outcome = purge_store(&store, &request).unwrap();
    assert_eq!(
        plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
        outcome.released,
        "the preview shows what the release takes, and no more"
    );
    assert!(
        outcome.released.iter().all(|op| *op != OpId(4)),
        "the entry of the account `b` stays: {:?}",
        outcome.released
    );
}

/// Checks that a number that another account holds is never released by an account scope.
#[test]
fn a_number_that_another_account_holds_is_never_released_by_an_account_scope() {
    let store = two_accounts_and_two_sessions();
    let request = scoped(LogScope::Account, None, PurgeSelector::Ids(vec![OpId(4)]));
    assert!(purge_plan_store(&store, &request).unwrap().is_empty());
    assert!(purge_store(&store, &request).unwrap().released.is_empty());
}

/// Checks that the scope all accounts reaches every entry.
#[test]
fn the_scope_all_accounts_reaches_every_entry() {
    let store = two_accounts_and_two_sessions();
    let request = scoped(LogScope::AllAccounts, None, PurgeSelector::All);
    let plan = purge_plan_store(&store, &request).unwrap();
    assert!(plan.iter().any(|facts| facts.op == OpId(4)));
    assert!(
        purge_store(&store, &request)
            .unwrap()
            .released
            .contains(&OpId(4))
    );
}

/// Checks that the plan of a purge names the entries and bytes that the purge releases.
#[test]
fn the_plan_of_a_purge_names_the_entries_and_bytes_that_the_purge_releases() {
    let store = store();
    store.commit("/home", 1..=5);
    let request = PurgeRequest {
        volume: None,
        selector: PurgeSelector::UpTo(OpId(3)),
        scope: nurt_contracts::log::LogScope::AllAccounts,
        session: None,
    };
    let plan = purge_plan_store(&store, &request).unwrap();
    assert_eq!(
        plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
        [OpId(1), OpId(2), OpId(3)]
    );
    assert_eq!(
        store.live("/home"),
        [1, 2, 3, 4, 5],
        "the plan releases nothing"
    );
    let outcome = purge_store(&store, &request).unwrap();
    assert_eq!(
        plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
        outcome.released
    );
    assert_eq!(
        plan.iter().map(|facts| facts.bytes).sum::<u64>(),
        outcome.bytes
    );
    let error = purge_plan_store(
        &store,
        &PurgeRequest {
            volume: Some(mount("/srv")),
            selector: PurgeSelector::All,
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        },
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
}

/// Checks that purge of an unknown volume is not found.
#[test]
fn purge_of_an_unknown_volume_is_not_found() {
    let store = store();
    let error = purge_store(
        &store,
        &PurgeRequest {
            volume: Some(mount("/srv")),
            selector: PurgeSelector::All,
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        },
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
}

/// Checks that interrupted reclaim is completed once.
#[test]
fn interrupted_reclaim_is_completed_once() {
    let store = store();
    store.commit("/home", [1, 2]);
    store.set_clock(1801);
    store.fail_at(FailPoint::ReclaimMoved);
    assert!(sweep_store(&store).is_err());
    assert_eq!(store.state("/home", 1), Some(EntryState::Expiring));

    let first = complete_reap_store(&store, OpId(1)).unwrap();
    assert_eq!(
        first,
        ExpiredEntry {
            op: OpId(1),
            reason: ExpiryReason::Time
        }
    );
    assert_eq!(store.state("/home", 1), None);
    assert_eq!(complete_reap_store(&store, OpId(1)).unwrap(), first);
    let error = complete_reap_store(&store, OpId(2)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::LogNoop);
}

/// Covers the case: reclaim without a recorded reason is reported as space.
#[test]
fn reclaim_without_a_recorded_reason_is_reported_as_space() {
    let store = store();
    let mut moved = entry(7, "/home");
    moved.state = EntryState::Expiring;
    store.add(moved, StepKind::Operation);
    assert_eq!(
        complete_reap_store(&store, OpId(7)).unwrap().reason,
        ExpiryReason::Space
    );
}

/// Covers the case: budget admission lists the oldest entries to expire.
#[test]
fn budget_admission_lists_the_oldest_entries_to_expire() {
    let limits = effective(json!({ "max_size": "4gib" }));
    let mut pinned = sized(1, "/home", GIB);
    pinned.pinned = true;
    let entries = [
        pinned,
        sized(2, "/home", GIB),
        sized(3, "/home", GIB),
        sized(4, "/home", GIB),
    ];
    assert_eq!(
        budget_admission(&entries, 2 * GIB, 2 * GIB, &limits),
        BudgetAdmission::Fits {
            victims: vec![OpId(2), OpId(3)]
        }
    );
    assert_eq!(
        budget_admission(&entries, 0, MIB, &limits),
        BudgetAdmission::Fits {
            victims: Vec::new()
        }
    );
}

/// Covers the case: budget admission skips an operation larger than the budget.
#[test]
fn budget_admission_skips_an_operation_larger_than_the_budget() {
    let entries = [sized(1, "/home", GIB)];
    let skip = effective(json!({ "max_size": "4gib" }));
    assert_eq!(
        budget_admission(&entries, 5 * GIB, 5 * GIB, &skip),
        BudgetAdmission::TooLarge {
            size: 5 * GIB,
            limit: 4 * GIB
        }
    );
    let keep = effective(json!({ "max_size": "4gib", "oversize": "keep" }));
    assert_eq!(
        budget_admission(&entries, 5 * GIB, 5 * GIB, &keep),
        BudgetAdmission::Fits {
            victims: vec![OpId(1)]
        }
    );
    let single = effective(json!({ "max_op_size": "1gib" }));
    assert_eq!(
        budget_admission(&entries, 2 * GIB, 2 * GIB, &single),
        BudgetAdmission::TooLarge {
            size: 2 * GIB,
            limit: GIB
        }
    );
    let unlimited = effective(json!({}));
    assert_eq!(
        budget_admission(&entries, 900 * GIB, 900 * GIB, &unlimited),
        BudgetAdmission::Fits {
            victims: Vec::new()
        }
    );
}

/// Checks that oversize note reports the smaller exceeded limit.
#[test]
fn oversize_note_reports_the_smaller_exceeded_limit() {
    let limits = effective(json!({ "max_size": "4gib", "max_op_size": "2gib" }));
    assert_eq!(
        oversize_note(3 * GIB, &limits),
        Some(LogNotable::TrashOversize {
            size: 3 * GIB,
            limit: 2 * GIB
        })
    );
    assert_eq!(oversize_note(GIB, &limits), None);
    assert_eq!(oversize_note(GIB, &effective(json!({}))), None);
}

/// Covers the case: step distance counts only newer counted entries.
#[test]
fn step_distance_counts_only_newer_counted_entries() {
    let marks = [
        StepMark {
            op: OpId(1),
            kind: StepKind::Operation,
        },
        StepMark {
            op: OpId(2),
            kind: StepKind::Operation,
        },
        StepMark {
            op: OpId(3),
            kind: StepKind::NotCounted,
        },
        StepMark {
            op: OpId(4),
            kind: StepKind::Undo,
        },
        StepMark {
            op: OpId(4),
            kind: StepKind::Undo,
        },
    ];
    let counted = Distances::new(&marks, true);
    assert_eq!(counted.after(OpId(0)), 3);
    assert_eq!(counted.after(OpId(1)), 2);
    assert_eq!(counted.after(OpId(3)), 1);
    assert_eq!(counted.after(OpId(4)), 0);
    assert_eq!(counted.after(OpId(u64::MAX)), 0);
    let uncounted = Distances::new(&marks, false);
    assert_eq!(uncounted.after(OpId(0)), 2);
    assert_eq!(Distances::new(&[], true).after(OpId(0)), 0);
}

/// Checks that sweep of an empty log expires nothing.
#[test]
fn sweep_of_an_empty_log_expires_nothing() {
    let store = store();
    let report = sweep_store(&store).unwrap();
    assert!(report.expired.is_empty());
    assert_eq!(report.bytes, 0);
    let empty = MemStore::new();
    assert!(sweep_store(&empty).unwrap().expired.is_empty());
}

/// Covers the case: entry expires exactly when its age reaches the limit.
#[test]
fn entry_expires_exactly_when_its_age_reaches_the_limit() {
    let store = store();
    store.commit("/home", [1]);
    store.set_clock(1800);
    assert!(sweep_store(&store).unwrap().expired.is_empty());
    store.set_clock(1801);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Time)]
    );
}

/// Checks that size budget is exceeded only by a byte above it.
#[test]
fn size_budget_is_exceeded_only_by_a_byte_above_it() {
    let store = store();
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size": "20gib" } }),
    );
    store.add(sized(1, "/home", 10 * GIB), StepKind::Operation);
    store.add(sized(2, "/home", 10 * GIB), StepKind::Operation);
    assert!(sweep_store(&store).unwrap().expired.is_empty());
    store.add(sized(3, "/home", 1), StepKind::Operation);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Size)]
    );
    assert_eq!(store.live("/home"), [2, 3]);
}

/// Checks that total budget is exceeded only by a byte above it.
#[test]
fn total_budget_is_exceeded_only_by_a_byte_above_it() {
    let store = store();
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-trash": { "max_size_total": "10gib" } }),
    );
    store.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
    store.add(sized(2, "/home", 5 * GIB), StepKind::Operation);
    assert!(sweep_store(&store).unwrap().expired.is_empty());
    store.add(sized(3, "/home", 1), StepKind::Operation);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Size)]
    );
}

/// Checks that unlimited steps and age never expire entries.
#[test]
fn unlimited_steps_and_age_never_expire_entries() {
    let store = store();
    store.layer(
        ConfigLevel::User,
        json!({ "nurt-log": { "max_ops": "unlimited" }, "nurt-trash": { "max_age": "unlimited" } }),
    );
    store.commit("/home", 1..=100);
    store.set_clock(10 * 365 * 24 * 3600);
    assert!(sweep_store(&store).unwrap().expired.is_empty());
    assert_eq!(store.live("/home").len(), 100);
}

/// Covers the case: entries in transient or corrupt states are never expired by limits.
#[test]
fn entries_in_transient_or_corrupt_states_are_never_expired_by_limits() {
    let store = store();
    let mut prepared = entry(1, "/home");
    prepared.state = EntryState::Prepared;
    store.add(prepared, StepKind::Operation);
    let mut corrupt = entry(2, "/home");
    corrupt.state = EntryState::Corrupt;
    store.add(corrupt, StepKind::Operation);
    store.commit("/home", 3..=33);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(3, ExpiryReason::Ops)]
    );
    let mut live = vec![1, 2];
    live.extend(4..=33);
    assert_eq!(store.live("/home"), live);
}

/// Covers the case: undone entries expire like available ones.
#[test]
fn undone_entries_expire_like_available_ones() {
    let store = store();
    let mut undone = entry(1, "/home");
    undone.state = EntryState::Undone;
    store.add(undone, StepKind::Operation);
    store.commit("/home", 2..=31);
    assert_eq!(
        expired(&sweep_store(&store).unwrap()),
        [(1, ExpiryReason::Ops)]
    );
}

/// Covers the case: entries rolled back before commit leave no tombstone and no report.
#[test]
fn entries_rolled_back_before_commit_leave_no_tombstone_and_no_report() {
    let store = store();
    let mut rolled_back = entry(1, "/home");
    rolled_back.state = EntryState::Undone;
    rolled_back.rolled_back = true;
    store.add(rolled_back, StepKind::Operation);
    let report = sweep_store(&store).unwrap();
    assert!(report.expired.is_empty());
    assert_eq!(report.bytes, 0);
    assert!(store.live("/home").is_empty());
    assert!(tomb::list(&store, &mount("/home")).unwrap().is_empty());
}

/// Checks that purge of nothing selected releases nothing but is audited.
#[test]
fn purge_of_nothing_selected_releases_nothing_but_is_audited() {
    let store = store();
    store.commit("/home", 1..=3);
    for selector in [PurgeSelector::UpTo(OpId(0)), PurgeSelector::Ids(Vec::new())] {
        let outcome = purge_store(
            &store,
            &PurgeRequest {
                volume: None,
                selector,
                scope: nurt_contracts::log::LogScope::AllAccounts,
                session: None,
            },
        )
        .unwrap();
        assert!(outcome.released.is_empty());
        assert_eq!(outcome.bytes, 0);
    }
    assert_eq!(store.live("/home"), [1, 2, 3]);
    assert_eq!(store.audit_records().len(), 2);
}

/// Covers the case: select volumes takes the longest mount that contains the path.
#[test]
fn select_volumes_takes_the_longest_mount_that_contains_the_path() {
    let facts = |path: &str| VolumeFacts {
        mount: mount(path),
        capacity: GIB,
        free: GIB,
        inactive: None,
    };
    let volumes = [facts("/"), facts("/mnt/data"), facts("/mnt/data/archive")];
    let selected = |path: &str| {
        select_volumes(&volumes, Some(&mount(path)))
            .map(|found| found.iter().map(|v| v.mount.clone()).collect::<Vec<_>>())
    };
    assert_eq!(
        selected("/mnt/data/archive/2026").unwrap(),
        [mount("/mnt/data/archive")]
    );
    assert_eq!(selected("/mnt/data").unwrap(), [mount("/mnt/data")]);
    assert_eq!(selected("/mnt/data2/x").unwrap(), [mount("/")]);
    assert_eq!(select_volumes(&volumes, None).unwrap().len(), 3);
    let without_root = &volumes[1..];
    let error = select_volumes(without_root, Some(&mount("/srv"))).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
    assert!(select_volumes(&[], None).unwrap().is_empty());
}

/// Covers the case: admission at the budget expires nothing and one byte more expires the oldest.
#[test]
fn admission_at_the_budget_expires_nothing_and_one_byte_more_expires_the_oldest() {
    let limits = effective(json!({ "max_size": "4gib" }));
    let entries = [sized(1, "/home", GIB), sized(2, "/home", GIB)];
    assert_eq!(
        budget_admission(&entries, 2 * GIB, 2 * GIB, &limits),
        BudgetAdmission::Fits {
            victims: Vec::new()
        }
    );
    assert_eq!(
        budget_admission(&entries, 2 * GIB + 1, 2 * GIB + 1, &limits),
        BudgetAdmission::Fits {
            victims: vec![OpId(1)]
        }
    );
    assert_eq!(
        budget_admission(&[], 4 * GIB, 4 * GIB, &limits),
        BudgetAdmission::Fits {
            victims: Vec::new()
        }
    );
}

/// Checks that single operation limit is exceeded only by a byte above it.
#[test]
fn single_operation_limit_is_exceeded_only_by_a_byte_above_it() {
    let limits = effective(json!({ "max_op_size": "1gib" }));
    assert_eq!(
        budget_admission(&[], GIB, GIB, &limits),
        BudgetAdmission::Fits {
            victims: Vec::new()
        }
    );
    assert_eq!(
        budget_admission(&[], GIB + 1, GIB + 1, &limits),
        BudgetAdmission::TooLarge {
            size: GIB + 1,
            limit: GIB
        }
    );
    assert_eq!(oversize_note(GIB, &limits), None);
    assert_eq!(
        oversize_note(GIB + 1, &limits),
        Some(LogNotable::TrashOversize {
            size: GIB + 1,
            limit: GIB
        })
    );
}

/// Covers the case: admission never expires the entries of another account.
#[test]
fn admission_never_expires_the_entries_of_another_account() {
    let limits = effective(json!({ "max_size": "4gib" }));
    let mut foreign = sized(1, "/home", GIB);
    foreign.account = Some("b".to_owned());
    let mut own = sized(2, "/home", GIB);
    own.account = Some("a".to_owned());
    let entries = [foreign, own, sized(3, "/home", GIB), sized(4, "/home", GIB)];
    assert_eq!(
        budget_admission_for(&entries, 2 * GIB, 2 * GIB, &limits, Some("a"), &[]),
        BudgetAdmission::Fits {
            victims: vec![OpId(2), OpId(3)]
        }
    );
}

/// An undo restores from its source entries after admission: they are never
/// expired to make room for the entry of the undo, even when they are the
/// oldest.
#[test]
fn admission_never_expires_the_sources_of_an_undo() {
    let limits = effective(json!({ "max_size": "4gib" }));
    let entries = [sized(1, "/home", 2 * GIB), sized(2, "/home", 2 * GIB)];
    assert_eq!(
        budget_admission_for(&entries, 2 * GIB, 2 * GIB, &limits, None, &[]),
        BudgetAdmission::Fits {
            victims: vec![OpId(1)]
        }
    );
    assert_eq!(
        budget_admission_for(&entries, 2 * GIB, 2 * GIB, &limits, None, &[OpId(1)]),
        BudgetAdmission::Fits {
            victims: vec![OpId(2)]
        }
    );
}

/// Covers the case: rolled back entries do not count against the admission budget.
#[test]
fn rolled_back_entries_do_not_count_against_the_admission_budget() {
    let limits = effective(json!({ "max_size": "4gib" }));
    let mut rolled_back = sized(1, "/home", 4 * GIB);
    rolled_back.rolled_back = true;
    let entries = [rolled_back, sized(2, "/home", GIB)];
    assert_eq!(
        budget_admission(&entries, 2 * GIB, 2 * GIB, &limits),
        BudgetAdmission::Fits {
            victims: Vec::new()
        }
    );
}

/// Checks that invalid configuration is reported.
#[test]
fn invalid_configuration_is_reported() {
    let store = store();
    store.layer(ConfigLevel::User, json!({ "nurt-log": { "max_ops": 0 } }));
    assert_eq!(sweep_store(&store).unwrap_err().code(), ErrorCode::Config);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
