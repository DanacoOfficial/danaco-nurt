// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::continuation::lock_tests
// Responsibility:   Tests of continuation.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use nurt_contracts::continuation::ResumedPart;
use nurt_contracts::error::Result as StageResult;
use nurt_contracts::value::{RecordKind, Value};

use super::*;

/// Creates a row with the number for the tests.
fn row(number: i64) -> Record {
    Record::new(RecordKind::Row).with("n", Value::Int(number))
}

/// Returns the time zero for the tests.
fn at() -> WallTime {
    WallTime::from_unix_nanos(0)
}

/// Creates the resume request with the cursor for the tests.
fn resume_request(cursor: &str) -> ContinuationRequest {
    ContinuationRequest {
        id: None,
        source: ContinuationSource::Resume {
            cursor: cursor.to_owned(),
        },
        unit: ContinuationUnit::Records,
        shown: 5,
        remaining: -1,
        cut_lines: 0,
    }
}

/// Creates the registration used by the tests.
fn registration() -> Registration {
    Registration {
        program: Some("logs".to_owned()),
        session: None,
        part: 5,
        options: None,
    }
}

/// Events 100 down to 1; every call takes `delay`.
struct Slow {
    delay: Duration,
}

impl ResumeRunner for Slow {
    /// Resumes the program and returns the next part for the tests.
    fn resume(&self, _program: &str, resume: ResumeOverride) -> StageResult<ResumedPart> {
        std::thread::sleep(self.delay);
        let before: i64 = resume.cursor.parse().unwrap();
        let limit = usize::try_from(resume.count.unwrap()).unwrap();
        let part: Vec<i64> = (1..before).rev().take(limit).collect();
        let next = part
            .last()
            .filter(|last| **last > 1)
            .map(|last| ContinuationRequest {
                id: None,
                source: ContinuationSource::Resume {
                    cursor: last.to_string(),
                },
                unit: ContinuationUnit::Records,
                shown: 0,
                remaining: -1,
                cut_lines: 0,
            });
        Ok(ResumedPart {
            records: part.into_iter().map(row).collect(),
            next,
        })
    }
}

/// A query that reports its start and then waits until it is released,
/// so that a test does not depend on the speed of the machine.
struct Gated {
    started: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl ResumeRunner for Gated {
    /// Resumes the program and returns the next part for the tests.
    fn resume(&self, program: &str, resume: ResumeOverride) -> StageResult<ResumedPart> {
        self.started.send(()).ok();
        lock(&self.release)
            .recv_timeout(Duration::from_secs(30))
            .expect("the test releases the query");
        Slow {
            delay: Duration::ZERO,
        }
        .resume(program, resume)
    }
}

/// Covers the case: a slow query does not hold the lock and registrations get distinct identifiers.
#[test]
fn a_slow_query_does_not_hold_the_lock_and_registrations_get_distinct_identifiers() {
    let dir = tempfile::tempdir().unwrap();
    let config = Arc::new(ContinuationConfig::default());
    let store = Arc::new(ContinuationStore::new(Some(dir.path().to_path_buf())));
    store
        .register(resume_request("101"), &registration(), &config, at())
        .unwrap();
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let reader = {
        let store = Arc::clone(&store);
        let config = Arc::clone(&config);
        std::thread::spawn(move || {
            let runner = Gated {
                started: started_tx,
                release: Mutex::new(release_rx),
            };
            store
                .read(&NextQuery::default(), None, Some(&runner), &config, at())
                .unwrap()
        })
    };
    started_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("the query started");
    let other = ContinuationStore::new(Some(dir.path().to_path_buf()));
    let mut ids = vec!["c1".to_owned()];
    for _ in 0..5 {
        ids.push(
            other
                .register(resume_request("50"), &registration(), &config, at())
                .unwrap()
                .id,
        );
    }
    release_tx.send(()).unwrap();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 6);
    let part = reader.join().unwrap();
    assert_eq!(part.records.len(), 5);
}

/// Covers the case: two readers of a query continuation never get the same events.
#[test]
fn two_readers_of_a_query_continuation_never_get_the_same_events() {
    let dir = tempfile::tempdir().unwrap();
    let config = Arc::new(ContinuationConfig::default());
    let store = ContinuationStore::new(Some(dir.path().to_path_buf()));
    store
        .register(resume_request("101"), &registration(), &config, at())
        .unwrap();
    let handles: Vec<_> = (0..3)
        .map(|_| {
            let path = dir.path().to_path_buf();
            let config = Arc::clone(&config);
            std::thread::spawn(move || {
                let store = ContinuationStore::new(Some(path));
                let runner = Slow {
                    delay: Duration::from_millis(60),
                };
                (0..4)
                    .flat_map(|_| {
                        loop {
                            match store.read(
                                &NextQuery::default(),
                                None,
                                Some(&runner),
                                &config,
                                at(),
                            ) {
                                Ok(part) => break part.records,
                                Err(error) if error.code == ErrorCode::ContinuationExpired => {}
                                Err(error) => panic!("{error:?}"),
                            }
                        }
                    })
                    .map(|record| match record.get("n") {
                        Some(Value::Int(n)) => *n,
                        other => panic!("{other:?}"),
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
    let before = all.len();
    all.dedup();
    assert_eq!(all.len(), before, "an event was given twice");
}

/// Covers the case: cut lines come from the text kept with the response.
#[test]
fn cut_lines_come_from_the_text_kept_with_the_response() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let request = ContinuationRequest {
        id: None,
        source: ContinuationSource::Records {
            rows: Vec::new(),
            cut: vec![CutLine {
                path: "/gone/file.txt".to_owned(),
                no: 7,
                text: "the whole original line".to_owned(),
            }],
            resume: None,
        },
        unit: ContinuationUnit::Records,
        shown: 1,
        remaining: 0,
        cut_lines: 1,
    };
    store
        .register(request, &registration(), &config, at())
        .unwrap();
    let part = store
        .read(
            &NextQuery {
                full: true,
                ..NextQuery::default()
            },
            None,
            None,
            &config,
            at(),
        )
        .unwrap();
    match part.records[0].get("text") {
        Some(Value::Text(text)) => assert_eq!(text, "the whole original line"),
        other => panic!("{other:?}"),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
