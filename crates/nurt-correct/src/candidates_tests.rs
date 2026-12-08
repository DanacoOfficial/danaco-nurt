// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/src/candidates_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (candidates_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn candidate(program: &str) -> Candidate {
    Candidate {
        program: program.into(),
        why: format!("Reads the program as {program}."),
        probable: 0,
        targets: 0,
        distance: 0,
    }
}

#[test]
fn ranks_by_probable_corrections_targets_and_distance() {
    let mut a = candidate("a");
    a.distance = 2;
    let mut b = candidate("b");
    b.distance = 1;
    let mut c = candidate("c");
    c.targets = 1;
    let mut d = candidate("d");
    d.probable = 1;
    let ranked = rank(vec![d, c, a.clone(), b, a]);
    assert_eq!(
        ranked
            .iter()
            .map(|c| c.program.as_str())
            .collect::<Vec<_>>(),
        ["b", "a", "c"]
    );
}

#[test]
fn keeps_at_most_three_ranked_candidates() {
    let ranked = rank(["d", "c", "b", "a"].map(candidate).to_vec());
    assert_eq!(
        ranked
            .iter()
            .map(|c| c.program.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    assert!(rank(Vec::new()).is_empty());
}

#[test]
fn an_empty_set_is_kept_but_offers_nothing() {
    let clock = ManualClock::new();
    let mut store = Store::new(DEFAULT_TTL, &clock);
    assert!(store.insert(Vec::new()).is_empty());
    assert_eq!(store.len(), 1);
    assert_eq!(
        store.accept("c1").unwrap_err().code(),
        ErrorCode::ExpiredCandidate
    );
}

#[test]
fn keeps_multibyte_programs_exactly() {
    let clock = ManualClock::new();
    let mut store = Store::new(DEFAULT_TTL, &clock);
    let offered = store.insert(vec![candidate("remove \"/srv/zażółć\"")]);
    assert_eq!(offered[0].program, "remove \"/srv/zażółć\"");
    assert_eq!(store.accept("c1").unwrap(), "remove \"/srv/zażółć\"");
}

#[test]
fn numbers_candidates_without_reuse() {
    let clock = ManualClock::new();
    let mut store = Store::new(DEFAULT_TTL, &clock);
    assert!(store.is_empty());
    let first = store.insert(vec![candidate("x"), candidate("y")]);
    let second = store.insert(vec![candidate("z")]);
    let ids: Vec<_> = first
        .iter()
        .chain(&second)
        .filter_map(|c| c.reference.clone())
        .collect();
    assert_eq!(ids, ["c1", "c2", "c3"]);
    assert_eq!(first[1].rank, 2);
    assert_eq!(store.len(), 2);
    assert_eq!(store.accept("c2").unwrap(), "y");
}

#[test]
fn keeps_the_eight_most_recently_used_sets() {
    let clock = ManualClock::new();
    let mut store = Store::new(DEFAULT_TTL, &clock);
    for index in 0..STORE_CAPACITY {
        store.insert(vec![candidate(&format!("p{index}"))]);
    }
    assert_eq!(store.accept("c1").unwrap(), "p0");
    store.insert(vec![candidate("p8")]);
    assert_eq!(store.len(), STORE_CAPACITY);
    assert_eq!(store.accept("c1").unwrap(), "p0");
    assert_eq!(
        store.accept("c2").unwrap_err().code(),
        ErrorCode::ExpiredCandidate
    );
    assert_eq!(store.accept("c9").unwrap(), "p8");
}

#[test]
fn expires_sets_after_the_lifetime() {
    let clock = ManualClock::new();
    let mut store = Store::new(DEFAULT_TTL, &clock);
    store.insert(vec![candidate("x")]);
    clock.advance(DEFAULT_TTL);
    assert_eq!(store.accept("c1").unwrap(), "x");
    clock.advance(Duration::from_millis(1));
    let error = store.accept("c1").unwrap_err();
    assert_eq!(error.code(), ErrorCode::ExpiredCandidate);
    assert_eq!(error.stage(), Some(Stage::Parse));
    assert_eq!(error.found.as_deref(), Some("c1"));
    assert!(store.is_empty());
}

#[test]
fn rejects_unknown_identifiers() {
    let mut store = Store::from_config(&CorrectionConfig::default());
    assert_eq!(
        store.accept("c1").unwrap_err().code(),
        ErrorCode::ExpiredCandidate
    );
    assert_eq!(
        store.accept("").unwrap_err().code(),
        ErrorCode::ExpiredCandidate
    );
}

#[test]
fn builds_ambiguous_errors() {
    let clock = ManualClock::new();
    let mut store = Store::new(DEFAULT_TTL, &clock);
    let offered = store.insert(vec![candidate("a"), candidate("b")]);
    let error = ambiguous("the size unit `10M` has two readings", offered);
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    assert_eq!(error.candidates.len(), 2);
    assert_eq!(error.candidates[0].program, "a");
    assert!(SystemClock::default().now() < Duration::from_secs(1));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
