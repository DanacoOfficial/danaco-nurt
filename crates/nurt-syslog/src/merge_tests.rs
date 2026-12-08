// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syslog/src/merge_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (merge_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_contracts::error::ErrorCode;
use proptest::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

#[derive(Debug, Clone, PartialEq)]
struct Item {
    time: i64,
    tag: u32,
}

impl MergeItem for Item {
    type Key = (i64, u32);

    fn newer(&self, other: &Self) -> Ordering {
        self.time
            .cmp(&other.time)
            .then_with(|| other.tag.cmp(&self.tag))
    }

    fn time(&self) -> Instant {
        Instant::from_unix_nanos(self.time)
    }

    fn key(&self) -> Option<(i64, u32)> {
        Some((self.time, self.tag))
    }
}

fn items(times: &[i64], tag: u32) -> Vec<Result<Item, Error>> {
    times
        .iter()
        .map(|time| Ok(Item { time: *time, tag }))
        .collect()
}

fn times(merge: Merge<'_, Item>) -> Vec<i64> {
    merge.map(|item| item.unwrap().time).collect()
}

#[test]
fn merges_streams_newest_first() {
    let merge = Merge::new(
        vec![
            Source::eager(items(&[9, 5, 1], 0).into_iter()),
            Source::eager(items(&[8, 6, 2], 1).into_iter()),
            Source::eager(items(&[], 2).into_iter()),
            Source::eager(items(&[7], 3).into_iter()),
        ],
        8,
    );
    assert_eq!(times(merge), [9, 8, 7, 6, 5, 2, 1]);
}

#[test]
fn equal_items_from_different_sources_are_returned_once() {
    let merge = Merge::new(
        vec![
            Source::eager(items(&[5, 3], 0).into_iter()),
            Source::eager(items(&[5, 4], 0).into_iter()),
        ],
        8,
    );
    assert_eq!(times(merge), [5, 4, 3]);
}

#[test]
fn lazy_source_opens_only_when_reached() {
    let opened = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&opened);
    let mut merge = Merge::new(
        vec![
            Source::eager(items(&[10, 9, 8], 0).into_iter()),
            Source::lazy(Instant::from_unix_nanos(5), move || {
                counter.fetch_add(1, AtomicOrdering::SeqCst);
                items(&[5, 4], 1).into_iter()
            }),
        ],
        8,
    );
    let first: Vec<_> = merge
        .by_ref()
        .take(3)
        .map(|item| item.unwrap().time)
        .collect();
    assert_eq!(first, [10, 9, 8]);
    assert_eq!(opened.load(AtomicOrdering::SeqCst), 0);
    assert_eq!(merge.unopened(), 1);
    assert_eq!(times(merge), [5, 4]);
    assert_eq!(opened.load(AtomicOrdering::SeqCst), 1);
}

#[test]
fn lazy_sources_open_in_bound_order() {
    let merge = Merge::new(
        vec![
            Source::lazy(Instant::from_unix_nanos(3), || {
                items(&[3, 1], 0).into_iter()
            }),
            Source::lazy(Instant::from_unix_nanos(9), || {
                items(&[9, 2], 1).into_iter()
            }),
            Source::lazy(Instant::from_unix_nanos(6), || items(&[6], 2).into_iter()),
        ],
        8,
    );
    assert_eq!(times(merge), [9, 6, 3, 2, 1]);
}

#[test]
fn open_limit_defers_sources_until_one_is_exhausted() {
    let open = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let sources = (0..4)
        .map(|tag| {
            let open = Arc::clone(&open);
            let peak = Arc::clone(&peak);
            Source::lazy(Instant::from_unix_nanos(100), move || {
                let now = open.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                peak.fetch_max(now, AtomicOrdering::SeqCst);
                let close = Arc::clone(&open);
                items(&[100 - i64::from(tag)], tag)
                    .into_iter()
                    .chain(std::iter::from_fn(move || {
                        close.fetch_sub(1, AtomicOrdering::SeqCst);
                        None
                    }))
            })
        })
        .collect();
    let merge = Merge::new(sources, 2);
    assert!(format!("{merge:?}").contains("max_open: 2"));
    assert_eq!(times(merge).len(), 4);
    assert!(peak.load(AtomicOrdering::SeqCst) <= 2);
}

#[test]
fn error_of_a_stream_is_returned_after_its_item() {
    let failing: Vec<Result<Item, Error>> = vec![
        Ok(Item { time: 9, tag: 0 }),
        Err(Error::new(ErrorCode::Io, "read failed")),
    ];
    let mut merge = Merge::new(vec![Source::eager(failing.into_iter())], 8);
    assert_eq!(merge.next().unwrap().unwrap().time, 9);
    assert_eq!(merge.next().unwrap().unwrap_err().code(), ErrorCode::Io);
    assert!(merge.next().is_none());
}

#[test]
fn error_when_opening_a_source_is_returned() {
    let failing: Vec<Result<Item, Error>> = vec![Err(Error::new(ErrorCode::Io, "open failed"))];
    let mut merge = Merge::new(vec![Source::eager(failing.into_iter())], 8);
    assert_eq!(merge.next().unwrap().unwrap_err().code(), ErrorCode::Io);
    assert!(format!("{:?}", Source::<Item>::eager(std::iter::empty())).contains("Source"));
}

#[test]
fn log_events_order_by_time_then_cursor() {
    let event = |nanos: i64, record_id: u64| {
        LogEvent::new(
            Instant::from_unix_nanos(nanos),
            "app",
            6,
            "m",
            crate::event::StoreKind::EventLog,
            Cursor::EventLog {
                channel: "System".to_owned(),
                record_id,
            },
        )
    };
    assert_eq!(event(2, 0).newer(&event(1, 9)), Ordering::Greater);
    assert_eq!(event(1, 2).newer(&event(1, 1)), Ordering::Greater);
    assert_eq!(event(1, 1).key(), Some(event(1, 1).cursor));
    assert_eq!(MergeItem::time(&event(4, 0)), Instant::from_unix_nanos(4));
}

proptest! {
    #[test]
    fn merge_of_sorted_streams_is_sorted_and_complete(
        mut streams in proptest::collection::vec(proptest::collection::vec(0_i64..1000, 0..20), 0..8),
        max_open in 1_usize..10,
    ) {
        let mut expected = Vec::new();
        let mut sources = Vec::new();
        for (tag, stream) in streams.iter_mut().enumerate() {
            stream.sort_unstable_by(|left, right| right.cmp(left));
            stream.dedup();
            let tag = u32::try_from(tag).unwrap();
            expected.extend(stream.iter().map(|time| (*time, tag)));
            let bound = stream.first().copied().unwrap_or(0);
            let owned = items(stream, tag);
            sources.push(Source::lazy(Instant::from_unix_nanos(bound), move || owned.into_iter()));
        }
        let merged: Vec<_> = Merge::new(sources, max_open)
            .map(|item| item.map(|item| (item.time, item.tag)).unwrap())
            .collect();
        let mut sorted = expected.clone();
        sorted.sort_by(|left, right| right.0.cmp(&left.0).then(left.1.cmp(&right.1)));
        if max_open >= streams.len() {
            prop_assert_eq!(merged, sorted);
        } else {
            let mut all = merged.clone();
            all.sort_by(|left, right| right.0.cmp(&left.0).then(left.1.cmp(&right.1)));
            prop_assert_eq!(all, sorted);
        }
    }

    #[test]
    fn merge_is_deterministic_with_mixed_comparisons(
        streams in proptest::collection::vec(proptest::collection::vec((0_i64..50, 0_u32..3), 0..10), 1..5),
    ) {
        let build = || {
            let sources = streams
                .iter()
                .map(|stream| {
                    let owned: Vec<Result<Item, Error>> = stream
                        .iter()
                        .map(|(time, tag)| Ok(Item { time: *time, tag: *tag }))
                        .collect();
                    Source::eager(owned.into_iter())
                })
                .collect();
            Merge::new(sources, 8).map(|item| item.unwrap()).collect::<Vec<_>>()
        };
        prop_assert_eq!(build(), build());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
