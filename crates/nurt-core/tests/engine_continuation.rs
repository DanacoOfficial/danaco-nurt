// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/engine_continuation.rs
// Responsibility:   The continuation of a query that has its own cursor, end to end through the engine.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json, support
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The continuation of a query that has its own cursor, end to end through
//! the engine: the first response cuts the result at the page size, the
//! stage cuts it again at its own limit, and events arrive between the parts.

// Test code asserts with unwrap, expect and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::{Arc, Mutex};

use nurt_contracts::continuation::{
    ContinuationRequest, ContinuationSink, ContinuationSource, ContinuationUnit, ResumeOverride,
    TEXT_PART_FIELD,
};
use nurt_contracts::envelope::Request;
use nurt_contracts::error::Result;
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_core::config::{ConfigSources, toml_table};
use nurt_core::{Engine, EngineConfig};
use nurt_testkit::clock::VirtualClock;
use nurt_testkit::host::TestHost;
use nurt_testkit::vfs::VirtualFs;
use serde_json::json;
use support::{Programs, find_stage, program};

/// Events, newest first, read by the stage `find` page by page after a cursor.
struct Events(Arc<Mutex<Vec<i64>>>);

impl StageImpl for Events {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "find".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Events {
    fn execute<'a>(
        &'a self,
        _args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let resume = ctx.extensions().get::<ResumeOverride>();
        let before = resume
            .as_ref()
            .map_or(i64::MAX, |resume| resume.cursor.parse().unwrap());
        let limit = resume
            .as_ref()
            .and_then(|resume| resume.count)
            .map_or(100, |count| usize::try_from(count).unwrap());
        let older: Vec<i64> = self
            .0
            .lock()
            .unwrap()
            .iter()
            .copied()
            .filter(|id| *id < before)
            .collect();
        let part: Vec<i64> = older.iter().copied().take(limit).collect();
        if older.len() > part.len()
            && let Some(sink) = ctx.extensions().get::<ContinuationSink>()
        {
            sink.push(ContinuationRequest {
                id: None,
                source: ContinuationSource::Resume {
                    cursor: part.last().unwrap().to_string(),
                },
                unit: ContinuationUnit::Records,
                shown: u64::try_from(part.len()).unwrap(),
                remaining: -1,
                cut_lines: 0,
            });
        }
        let records = part
            .into_iter()
            .map(|id| Record::new(RecordKind::Row).with("id", Value::Int(id)))
            .collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

fn ids(response: &nurt_contracts::envelope::Response) -> Vec<i64> {
    response
        .report
        .records
        .as_ref()
        .map(|page| {
            page.rows
                .iter()
                .filter(|row| row.get(TEXT_PART_FIELD).is_none())
                .map(|row| match row.get("id") {
                    Some(Value::Int(id)) => *id,
                    other => panic!("not an event: {other:?}"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The stage that reads a part of a shortened result, under `name`, with
/// the bound arguments `args`.
fn reader(name: &str, args: serde_json::Value) -> nurt_contracts::bound::BoundDocument {
    program(
        json!({"t": "stage", "name": name, "effect": "read", "phase": "source", "args": args}),
        Vec::new(),
    )
}

/// An engine whose `find /data` reads `events`; `overrides` is a TOML text of
/// configuration keys.
fn engine_of(events: &Arc<Mutex<Vec<i64>>>, overrides: &str) -> Engine {
    let frontend = Programs::default()
        .with("find /data", program(find_stage(), Vec::new()))
        .with("next", reader("next", json!([])))
        .with(
            "next all",
            reader(
                "next",
                json!([{"name": "all", "value": {"t": "bool", "v": true}}]),
            ),
        );
    let clock = Arc::new(VirtualClock::new());
    Engine::open(
        EngineConfig::new(clock.clone(), Arc::new(TestHost::linux()))
            .with_sources(
                ConfigSources::isolated().with_overrides(toml_table(overrides, "test").unwrap()),
            )
            .without_state_dir()
            .with_fs(Arc::new(VirtualFs::new(clock.clone())))
            .with_frontend(Arc::new(frontend))
            .with_stage(Arc::new(Events(Arc::clone(events)))),
    )
    .unwrap()
}

/// The text of a response and, when the text was shortened, its summary line.
fn text_and_summary(response: &nurt_contracts::envelope::Response) -> (String, Option<String>) {
    let text = response.rendered.as_ref().expect("a text").text.clone();
    match text.rsplit_once('\n') {
        Some((body, last)) if last.starts_with('[') && last.ends_with(']') => {
            (body.to_owned(), Some(last.to_owned()))
        }
        _ => (text, None),
    }
}

const WHOLE_TEXT: &str = "[output]\nfirst_chars = 0\n";

/// Reads the rest of a kept text with `next`, part by part, where `left`
/// characters are left. A part that is not the last has at most `part`
/// characters, and a rest of up to `whole` characters is given whole.
fn rest_of_the_text(engine: &Engine, mut left: i64, part: usize, whole: i64) -> Vec<String> {
    let mut parts = Vec::new();
    for _ in 0..100 {
        let response = engine.run(&Request::program("next"));
        assert_eq!(response.report.error, None);
        let (body, summary) = text_and_summary(&response);
        if left <= whole {
            assert_eq!(summary, None, "a rest of {left} characters is given whole");
        } else {
            assert!(body.chars().count() <= part, "{body}");
        }
        parts.push(body);
        if summary.is_none() {
            break;
        }
        left = response
            .report
            .continuation
            .as_ref()
            .expect("a continuation")
            .remaining;
    }
    parts
}

#[test]
fn parts_of_a_query_cut_twice_join_without_gap_or_overlap_while_events_arrive() {
    let events = Arc::new(Mutex::new((1..=230).rev().collect::<Vec<i64>>()));
    let engine = engine_of(&events, WHOLE_TEXT);
    let first = engine.run(&Request::program("find /data"));
    assert_eq!(first.report.error, None);
    let continuation = first.report.continuation.clone().expect("the page is cut");
    assert_eq!(continuation.id, "c1");
    assert_eq!(continuation.shown, 50);
    assert_eq!(continuation.remaining, -1);
    let mut seen = ids(&first);
    assert_eq!(seen.len(), 50);
    let mut arrived = 230;
    for _ in 0..40 {
        arrived += 1;
        events.lock().unwrap().insert(0, arrived);
        let part = engine.run(&Request::program("next"));
        assert_eq!(part.report.error, None);
        seen.extend(ids(&part));
        let more = part.report.continuation.as_ref().expect("a continuation");
        if more.remaining == 0 {
            break;
        }
    }
    assert_eq!(seen, (1..=230).rev().collect::<Vec<_>>());
}

#[test]
fn a_text_longer_than_the_first_part_is_given_in_parts_that_join_to_the_whole_text() {
    let events = Arc::new(Mutex::new((1..=40).rev().collect::<Vec<i64>>()));
    let whole = engine_of(&events, WHOLE_TEXT).run(&Request::program("find /data"));
    let (whole_text, no_summary) = text_and_summary(&whole);
    assert_eq!(no_summary, None);
    assert_eq!(whole.report.continuation, None);
    let total = whole_text.chars().count();
    assert!(total > 100, "the text is too short for the test: {total}");

    // The first part is longer than the verdict line, so that every part ends
    // at the end of a line and the parts join with the line ending.
    let engine = engine_of(&events, "[output]\nfirst_chars = 40\n");
    let first = engine.run(&Request::program("find /data"));
    assert_eq!(first.report.error, None);
    let continuation = first.report.continuation.clone().expect("the text is cut");
    assert_eq!(continuation.unit, ContinuationUnit::Chars);
    assert_eq!(
        usize::try_from(continuation.shown).unwrap()
            + usize::try_from(continuation.remaining).unwrap(),
        total
    );
    let (head, summary) = text_and_summary(&first);
    assert!(head.chars().count() <= 40, "{head}");
    let summary = summary.expect("a summary line");
    assert!(
        summary.contains(&format!("of {total} chars")) && summary.ends_with("the rest: next all]"),
        "{summary}"
    );

    let mut parts = vec![head];
    parts.extend(rest_of_the_text(&engine, continuation.remaining, 40, 60));
    assert_eq!(parts.join("\n"), whole_text);
}

#[test]
fn a_text_up_to_the_budget_is_given_whole() {
    let events = Arc::new(Mutex::new((1..=40).rev().collect::<Vec<i64>>()));
    let whole = engine_of(&events, WHOLE_TEXT).run(&Request::program("find /data"));
    let (whole_text, _) = text_and_summary(&whole);
    let fits = whole_text.chars().count();

    let at_the_limit = engine_of(&events, &format!("[output]\nbudget_chars = {fits}\n"))
        .run(&Request::program("find /data"));
    assert_eq!(at_the_limit.report.continuation, None);
    assert_eq!(text_and_summary(&at_the_limit), (whole_text, None));

    let part = fits - 1;
    let over_the_limit = engine_of(&events, &format!("[output]\nbudget_chars = {part}\n"))
        .run(&Request::program("find /data"));
    let (head, summary) = text_and_summary(&over_the_limit);
    assert!(head.chars().count() <= part, "{head}");
    assert!(summary.is_some(), "a longer text is cut at the first part");
}

#[test]
fn a_text_whose_length_the_call_gave_with_max_chars_is_never_cut_into_parts() {
    let events = Arc::new(Mutex::new((1..=40).rev().collect::<Vec<i64>>()));
    let whole = engine_of(&events, WHOLE_TEXT).run(&Request::program("find /data"));
    let (whole_text, _) = text_and_summary(&whole);

    let engine = engine_of(&events, "[output]\nfirst_chars = 30\n");
    let mut asked = Request::program("find /data");
    asked.options.max_chars = Some(1000);
    let response = engine.run(&asked);
    assert_eq!(response.report.error, None);
    assert_eq!(response.report.continuation, None);
    assert_eq!(text_and_summary(&response), (whole_text, None));
}

#[test]
fn next_all_gives_the_whole_rest_of_a_text_at_once() {
    let events = Arc::new(Mutex::new((1..=40).rev().collect::<Vec<i64>>()));
    let whole = engine_of(&events, WHOLE_TEXT).run(&Request::program("find /data"));
    let (whole_text, _) = text_and_summary(&whole);

    let engine = engine_of(&events, "[output]\nfirst_chars = 40\n");
    let first = engine.run(&Request::program("find /data"));
    let (head, _) = text_and_summary(&first);
    let rest = engine.run(&Request::program("next all"));
    assert_eq!(rest.report.error, None);
    let (body, summary) = text_and_summary(&rest);
    assert_eq!(summary, None);
    assert_eq!(format!("{head}\n{body}"), whole_text);
    let after = engine.run(&Request::program("next"));
    assert!(after.report.error.is_some(), "nothing is left to read");
}

/// A `limit` of the call of `next` is the size of the part, as a count is.
#[test]
fn next_gives_the_number_of_records_that_limit_names() {
    let events = Arc::new(Mutex::new((1..=120).rev().collect::<Vec<i64>>()));
    let engine = engine_of(&events, "[output]\nfirst_chars = 40\n");
    let first = engine.run(&Request::program("find /data"));
    assert_eq!(first.report.error, None);
    let mut sizes = Vec::new();
    for _ in 0..100 {
        let mut asked = Request::program("next");
        asked.options.limit = Some(7);
        let part = engine.run(&asked);
        assert_eq!(part.report.error, None, "{:?}", part.rendered);
        let read = ids(&part);
        if !read.is_empty() {
            sizes.push(read.len());
        }
        if sizes.len() >= 3 {
            break;
        }
    }
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    assert!(sizes.iter().all(|size| *size <= 7), "{sizes:?}");
}

#[test]
fn a_text_within_the_first_part_is_given_whole_without_a_summary() {
    let events = Arc::new(Mutex::new((1..=3).rev().collect::<Vec<i64>>()));
    let engine = engine_of(&events, "");
    let response = engine.run(&Request::program("find /data"));
    assert_eq!(response.report.error, None);
    assert_eq!(response.report.continuation, None);
    let (text, summary) = text_and_summary(&response);
    assert!(text.chars().count() <= 500, "{text}");
    assert_eq!(summary, None);
}

#[test]
fn after_the_text_of_a_page_next_reads_the_records_of_the_query() {
    let events = Arc::new(Mutex::new((1..=120).rev().collect::<Vec<i64>>()));
    let engine = engine_of(&events, "[output]\nfirst_chars = 40\n");
    let first = engine.run(&Request::program("find /data"));
    assert_eq!(first.report.error, None);
    assert_eq!(
        first.report.continuation.as_ref().map(|kept| kept.unit),
        Some(ContinuationUnit::Chars)
    );
    let mut seen = ids(&first);
    assert_eq!(seen.len(), 50);
    let mut pages = 1;
    for _ in 0..400 {
        let part = engine.run(&Request::program("next"));
        assert_eq!(part.report.error, None, "{:?}", part.rendered);
        let read = ids(&part);
        if !read.is_empty() {
            pages += 1;
            seen.extend(read);
        }
        if part
            .report
            .continuation
            .as_ref()
            .is_none_or(|continuation| !continuation.has_more())
        {
            break;
        }
    }
    assert_eq!(pages, 3);
    assert_eq!(seen, (1..=120).rev().collect::<Vec<_>>());
}

#[test]
fn a_result_of_up_to_a_page_and_a_half_is_given_whole_when_the_call_gave_no_limit() {
    let events = Arc::new(Mutex::new((1..=70).rev().collect::<Vec<i64>>()));
    let whole = engine_of(&events, WHOLE_TEXT).run(&Request::program("find /data"));
    assert_eq!(whole.report.error, None);
    assert_eq!(ids(&whole).len(), 70);
    assert_eq!(whole.report.next_cursor, None);
    assert_eq!(whole.report.continuation, None);

    let longer = Arc::new(Mutex::new((1..=80).rev().collect::<Vec<i64>>()));
    let cut = engine_of(&longer, WHOLE_TEXT).run(&Request::program("find /data"));
    assert_eq!(ids(&cut).len(), 50);
    assert!(cut.report.next_cursor.is_some());

    let mut asked = Request::program("find /data");
    asked.options.limit = Some(50);
    let exact = engine_of(&events, WHOLE_TEXT).run(&asked);
    assert_eq!(ids(&exact).len(), 50);
    assert!(exact.report.next_cursor.is_some());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
