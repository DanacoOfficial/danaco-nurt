// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::continuation::session_tests
// Responsibility:   Tests of continuation.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;

use nurt_contracts::continuation::ResumedPart;
use nurt_contracts::error::Result as StageResult;
use nurt_contracts::value::{RecordKind, Value};

use super::*;

/// Creates a row with the number for the tests.
fn row(number: i64) -> Record {
    Record::new(RecordKind::Row).with("n", Value::Int(number))
}

/// Returns the number of the record for the tests.
fn number(record: &Record) -> i64 {
    match record.get("n") {
        Some(Value::Int(number)) => *number,
        other => panic!("not a row: {other:?}"),
    }
}

/// Returns the time zero for the tests.
fn at() -> WallTime {
    WallTime::from_unix_nanos(0)
}

/// Creates the request for the rows for the tests.
fn request(rows: std::ops::RangeInclusive<i64>, resume: Option<&str>) -> ContinuationRequest {
    ContinuationRequest {
        id: None,
        unit: ContinuationUnit::Records,
        shown: 50,
        remaining: if resume.is_some() { -1 } else { 10 },
        cut_lines: 0,
        source: ContinuationSource::Records {
            rows: rows.map(row).collect(),
            cut: Vec::new(),
            resume: resume.map(str::to_owned),
        },
    }
}

/// Creates the registration of the session for the tests.
fn registration(session: Option<&str>) -> Registration {
    Registration {
        program: Some("find /data".to_owned()),
        session: session.map(str::to_owned),
        part: 50,
        options: None,
    }
}

/// Events newest first; the cursor is the identifier of the last event
/// given, so events that arrive later never shift the parts.
struct Events(Mutex<Vec<i64>>);

impl ResumeRunner for Events {
    /// Resumes the program and returns the next part for the tests.
    fn resume(&self, _program: &str, resume: ResumeOverride) -> StageResult<ResumedPart> {
        let before: i64 = resume.cursor.parse().unwrap();
        let limit = usize::try_from(resume.count.unwrap()).unwrap();
        let older: Vec<i64> = lock(&self.0)
            .iter()
            .copied()
            .filter(|id| *id < before)
            .collect();
        let part: Vec<i64> = older.iter().copied().take(limit).collect();
        let next = (older.len() > part.len()).then(|| ContinuationRequest {
            id: None,
            source: ContinuationSource::Resume {
                cursor: part.last().unwrap().to_string(),
            },
            unit: ContinuationUnit::Records,
            shown: count_of(part.len()),
            remaining: -1,
            cut_lines: 0,
        });
        Ok(ResumedPart {
            records: part.into_iter().map(row).collect(),
            next,
        })
    }
}

/// Covers the case: kept records are followed by the cursor without gap or overlap.
#[test]
fn kept_records_are_followed_by_the_cursor_without_gap_or_overlap() {
    let events = Events(Mutex::new((1..=250).rev().collect()));
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    // The first response showed events 250..201; 200..151 are kept, and the
    // query continues after event 151.
    let kept = request(151..=200, Some("151"));
    store
        .register(kept, &registration(None), &config, at())
        .unwrap();
    let mut seen = Vec::new();
    let mut arrived = 250;
    loop {
        let part = store
            .read(&NextQuery::default(), None, Some(&events), &config, at())
            .unwrap();
        seen.extend(part.records.iter().map(number));
        arrived += 1;
        lock(&events.0).insert(0, arrived);
        if part.continuation.unwrap().remaining == 0 {
            break;
        }
    }
    let expected: Vec<i64> = (151..=200).chain((1..=150).rev()).collect();
    let mut sorted = seen.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), seen.len(), "an event came twice");
    assert_eq!(seen.len(), expected.len());
    assert_eq!(
        seen.iter().copied().collect::<BTreeSet<_>>(),
        (1..=200).collect::<BTreeSet<_>>()
    );
}

/// Covers the case: a continuation of another session is not read.
#[test]
fn a_continuation_of_another_session_is_not_read() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    store
        .register(
            request(1..=9, None),
            &registration(Some("a")),
            &config,
            at(),
        )
        .unwrap();
    let query = NextQuery {
        id: Some("c1".to_owned()),
        ..NextQuery::default()
    };
    let error = store
        .read(&query, Some("b"), None, &config, at())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
    assert!(store.read(&query, Some("a"), None, &config, at()).is_ok());
}

/// Covers the case: the end of a session removes only its own results.
#[test]
fn the_end_of_a_session_removes_only_its_own_results() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    for session in [Some("a"), Some("b"), None] {
        store
            .register(request(1..=9, None), &registration(session), &config, at())
            .unwrap();
    }
    store.end_session(Some("a"));
    assert_eq!(store.len(), 2);
    let query = |id: &str| NextQuery {
        id: Some(id.to_owned()),
        ..NextQuery::default()
    };
    assert!(
        store
            .read(&query("c2"), Some("b"), None, &config, at())
            .is_ok()
    );
    assert!(store.read(&query("c3"), None, None, &config, at()).is_ok());
}

/// Covers the case: registrations of several stores of one directory get distinct identifiers.
#[test]
fn registrations_of_several_stores_of_one_directory_get_distinct_identifiers() {
    let dir = tempfile::tempdir().unwrap();
    let config = Arc::new(ContinuationConfig::default());
    let path = dir.path().to_path_buf();
    let handles: Vec<_> = (0..4)
        .map(|worker| {
            let path = path.clone();
            let config = Arc::clone(&config);
            std::thread::spawn(move || {
                let store = ContinuationStore::new(Some(path));
                (0..10)
                    .map(|_| {
                        store
                            .register(
                                request(1..=3, None),
                                &registration(Some(&format!("s{worker}"))),
                                &config,
                                at(),
                            )
                            .unwrap()
                            .id
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut ids: Vec<String> = handles
        .into_iter()
        .flat_map(|handle| handle.join().unwrap())
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 40);
}

/// Covers the case: two readers of one continuation never get the same part.
#[test]
fn two_readers_of_one_continuation_never_get_the_same_part() {
    let dir = tempfile::tempdir().unwrap();
    let config = Arc::new(ContinuationConfig::default());
    let store = ContinuationStore::new(Some(dir.path().to_path_buf()));
    let mut kept = request(1..=100, None);
    kept.shown = 10;
    store
        .register(kept, &registration(None), &config, at())
        .unwrap();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let path = dir.path().to_path_buf();
            let config = Arc::clone(&config);
            std::thread::spawn(move || {
                let store = ContinuationStore::new(Some(path));
                (0..5)
                    .flat_map(|_| {
                        store
                            .read(&NextQuery::default(), None, None, &config, at())
                            .unwrap()
                            .records
                            .iter()
                            .map(number)
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut all: Vec<i64> = handles
        .into_iter()
        .flat_map(|handle| handle.join().unwrap())
        .collect();
    all.sort_unstable();
    assert_eq!(all, (1..=100).collect::<Vec<_>>());
}

/// Covers the case: a result above max size is not kept and says why.
#[test]
fn a_result_above_max_size_is_not_kept_and_says_why() {
    let store = ContinuationStore::new(None);
    let mut config = ContinuationConfig::default();
    config.max_size = nurt_contracts::config::SizeSetting::from_bytes(10);
    let refused = store
        .register(request(1..=50, None), &registration(None), &config, at())
        .unwrap_err();
    assert!(refused.0.contains("max_size"), "{refused:?}");
    assert!(store.is_empty());
}

/// Covers the case: a removed spool file names the original call.
#[test]
fn a_removed_spool_file_names_the_original_call() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.txt");
    std::fs::write(&path, "a\nb\n").unwrap();
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let request = ContinuationRequest {
        id: None,
        source: ContinuationSource::Lines {
            path: path.display().to_string(),
            first_line: 1,
            last_line: 2,
            cut: Vec::new(),
            next: Vec::new(),
        },
        unit: ContinuationUnit::Lines,
        shown: 1,
        remaining: 2,
        cut_lines: 0,
    };
    store
        .register(
            request,
            &Registration {
                program: Some("run [\"make\"]".to_owned()),
                session: None,
                part: 1,
                options: None,
            },
            &config,
            at(),
        )
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    let error = store
        .read(&NextQuery::default(), None, None, &config, at())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
    assert_eq!(error.next_steps, ["run [\"make\"]"]);
}

/// Covers the case: the ranges of two streams are read one after the other.
#[test]
fn the_ranges_of_two_streams_are_read_one_after_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.txt");
    let err = dir.path().join("err.txt");
    std::fs::write(&out, "o1\no2\no3\n").unwrap();
    std::fs::write(&err, "e1\ne2\n").unwrap();
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let request = ContinuationRequest {
        id: None,
        source: ContinuationSource::Lines {
            path: out.display().to_string(),
            first_line: 2,
            last_line: 3,
            cut: Vec::new(),
            next: vec![nurt_contracts::continuation::LineRange {
                path: err.display().to_string(),
                first_line: 1,
                last_line: 2,
                cut: Vec::new(),
            }],
        },
        unit: ContinuationUnit::Lines,
        shown: 2,
        remaining: 4,
        cut_lines: 0,
    };
    store
        .register(request, &registration(None), &config, at())
        .unwrap();
    let query = NextQuery {
        all: true,
        ..NextQuery::default()
    };
    let part = store.read(&query, None, None, &config, at()).unwrap();
    let texts: Vec<String> = part
        .records
        .iter()
        .map(|record| match record.get("text") {
            Some(Value::Text(text)) => text.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(texts, ["o2", "o3", "e1", "e2"]);
    assert_eq!(part.continuation.unwrap().remaining, 0);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
