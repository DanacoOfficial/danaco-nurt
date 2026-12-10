// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::continuation::tests
// Responsibility:   Tests of continuation.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::config::{DurationSetting, SizeSetting};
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

/// Returns the time of the seconds for the tests.
fn at(seconds: i128) -> WallTime {
    WallTime::from_unix_nanos(seconds * 1_000_000_000)
}

/// Creates the request for the records in the range for the tests.
fn records_request(from: i64, to: i64, shown: u64) -> ContinuationRequest {
    ContinuationRequest {
        id: None,
        source: ContinuationSource::Records {
            rows: (from..=to).map(row).collect(),
            cut: Vec::new(),
            resume: None,
        },
        unit: ContinuationUnit::Records,
        shown,
        remaining: to - from + 1,
        cut_lines: 0,
    }
}

/// Creates the registration of the program for the tests.
fn registration(program: &str, part: u64) -> Registration {
    Registration {
        program: Some(program.to_owned()),
        session: None,
        part,
        options: None,
    }
}

/// Reads the next part of the continuation for the tests.
fn read(store: &ContinuationStore, text: &str) -> Result<NextPart, Error> {
    let query = NextQuery {
        id: (!text.is_empty()).then(|| text.to_owned()),
        ..NextQuery::default()
    };
    store.read(&query, None, None, &ContinuationConfig::default(), at(0))
}

/// Creates the request for the text for the tests.
fn text_request(rest: &str, shown: u64, after: Option<&str>) -> ContinuationRequest {
    ContinuationRequest {
        id: None,
        source: ContinuationSource::Text {
            rest: rest.to_owned(),
            after: after.map(str::to_owned),
        },
        unit: ContinuationUnit::Chars,
        shown,
        remaining: count_signed(rest.chars().count()),
        cut_lines: 0,
    }
}

/// Covers the case: a part of a text ends at the end of the last line that fits.
#[test]
fn a_part_of_a_text_ends_at_the_end_of_the_last_line_that_fits() {
    let mut rest = "first line\nsecond line\nthird".to_owned();
    assert_eq!(split_text(&mut rest, 15), ("first line".to_owned(), 11));
    assert_eq!(rest, "second line\nthird");
    assert_eq!(split_text(&mut rest, 11), ("second line".to_owned(), 12));
    assert_eq!(split_text(&mut rest, 500), ("third".to_owned(), 5));
    assert_eq!(rest, "");
}

/// Covers the case: a line longer than the part is cut between characters.
#[test]
fn a_line_longer_than_the_part_is_cut_between_characters() {
    let mut rest = "αβγδεζ ηθικλ μνξο\nnext".to_owned();
    assert_eq!(split_text(&mut rest, 6), ("αβγδεζ".to_owned(), 6));
    assert_eq!(rest, " ηθικλ μνξο\nnext");
    let mut starts_with_line_end = "\nabcdef".to_owned();
    assert_eq!(
        split_text(&mut starts_with_line_end, 3),
        ("\nab".to_owned(), 3)
    );
}

/// Covers the case: a line end in the first half of the part does not end it.
#[test]
fn a_line_end_in_the_first_half_of_the_part_does_not_end_it() {
    let mut rest = format!("head\n{}\nlast", "x".repeat(40));
    let (part, consumed) = split_text(&mut rest, 20);
    assert_eq!(part, format!("head\n{}", "x".repeat(15)));
    assert_eq!(consumed, 20);
    assert_eq!(rest, format!("{}\nlast", "x".repeat(25)));

    let mut at_the_half = format!("0123456789\n{}", "x".repeat(40));
    assert_eq!(
        split_text(&mut at_the_half, 20),
        ("0123456789".to_owned(), 11)
    );
}

/// Covers the case: parts of a kept text join to the rest and the last part removes it.
#[test]
fn parts_of_a_kept_text_join_to_the_rest_and_the_last_part_removes_it() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let rest = "b\nc\nd\ne";
    let kept = store
        .register(
            text_request(rest, 2, None),
            &registration("read /f", 3),
            &config,
            at(0),
        )
        .unwrap();
    assert_eq!(
        (kept.unit, kept.shown, kept.remaining),
        (ContinuationUnit::Chars, 2, 7)
    );
    let mut texts = Vec::new();
    loop {
        let part = read(&store, "").unwrap();
        texts.push(part.text.clone().expect("a part of the text"));
        assert_eq!(
            part.records[0].get(TEXT_PART_FIELD),
            Some(&Value::Text(texts.last().unwrap().clone()))
        );
        let request = part.continuation.unwrap();
        assert_eq!(request.unit, ContinuationUnit::Chars);
        if request.remaining == 0 {
            assert_eq!(request.shown, 9);
            break;
        }
    }
    assert_eq!(texts.join("\n"), rest);
    assert!(store.is_empty());
    assert_eq!(
        read(&store, "").unwrap_err().code(),
        ErrorCode::ContinuationExpired
    );
}

/// Covers the case: a rest is given in parts of exactly the budget and a page has a margin.
#[test]
fn a_rest_is_given_in_parts_of_exactly_the_budget_and_a_page_has_a_margin() {
    assert_eq!(whole_limit(500), 750);
    assert_eq!(whole_limit(100_000), 150_000);
    assert_eq!(whole_limit(3), 4);
    assert_eq!(whole_limit(u64::MAX), u64::MAX);

    let config = ContinuationConfig::default();
    let within = "0123456789\nabcd";
    let store = ContinuationStore::new(None);
    store
        .register(
            text_request(within, 0, None),
            &registration("read /f", 10),
            &config,
            at(0),
        )
        .unwrap();
    let part = read(&store, "").unwrap();
    assert_eq!(part.text.as_deref(), Some("0123456789"));
    assert_eq!(part.continuation.unwrap().remaining, 4);
    let last = read(&store, "").unwrap();
    assert_eq!(last.text.as_deref(), Some("abcd"));
    assert_eq!(last.continuation.unwrap().remaining, 0);
    assert!(store.is_empty());

    let longer = "0123456789\nabcde";
    let store = ContinuationStore::new(None);
    store
        .register(
            text_request(longer, 0, None),
            &registration("read /f", 10),
            &config,
            at(0),
        )
        .unwrap();
    let part = read(&store, "").unwrap();
    assert_eq!(part.text.as_deref(), Some("0123456789"));
    assert_eq!(part.continuation.unwrap().remaining, 5);
}

/// Covers the case: a count given to the call is the length of the part.
#[test]
fn a_count_given_to_the_call_is_the_length_of_the_part() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    store
        .register(
            text_request("0123456789\nabcd", 0, None),
            &registration("read /f", 10),
            &config,
            at(0),
        )
        .unwrap();
    let query = NextQuery {
        count: Some(10),
        ..NextQuery::default()
    };
    let part = store.read(&query, None, None, &config, at(0)).unwrap();
    assert_eq!(part.text.as_deref(), Some("0123456789"));
    assert_eq!(part.continuation.unwrap().remaining, 4);
}

/// Covers the case: the end of a text names the continuation of the records of the same response.
#[test]
fn the_end_of_a_text_names_the_continuation_of_the_records_of_the_same_response() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let records = store
        .register(
            records_request(51, 130, 50),
            &registration("list /d", 50),
            &config,
            at(0),
        )
        .unwrap();
    let text = store
        .register(
            text_request("tail", 500, Some(&records.id)),
            &registration("list /d", 500),
            &config,
            at(0),
        )
        .unwrap();
    assert_eq!((records.id.as_str(), text.id.as_str()), ("c1", "c2"));
    let all = NextQuery {
        all: true,
        ..NextQuery::default()
    };
    let last = store.read(&all, None, None, &config, at(0)).unwrap();
    assert_eq!(last.text.as_deref(), Some("tail"));
    let request = last.continuation.unwrap();
    assert_eq!(request.id.as_deref(), Some("c1"));
    assert_eq!(
        (request.unit, request.remaining),
        (ContinuationUnit::Records, 80)
    );
    let page = read(&store, "").unwrap();
    assert_eq!(page.text, None);
    assert_eq!(page.records.len(), 50);
}

/// Covers the case: a part for further stages passes over the text to the records.
#[test]
fn a_part_for_further_stages_passes_over_the_text_to_the_records() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let records = store
        .register(
            records_request(51, 130, 50),
            &registration("list /d", 50),
            &config,
            at(0),
        )
        .unwrap();
    let _ = store
        .register(
            text_request("rest of the text", 500, Some(&records.id)),
            &registration("list /d", 500),
            &config,
            at(0),
        )
        .unwrap();
    let piped = NextQuery {
        records: true,
        ..NextQuery::default()
    };
    let page = store.read(&piped, None, None, &config, at(0)).unwrap();
    assert_eq!(page.text, None);
    assert_eq!(page.records.len(), 50);
    assert_eq!(
        store.len(),
        2,
        "the text stays for a call that stands alone"
    );
}

/// Covers the case: a part for further stages is refused when only text is left.
#[test]
fn a_part_for_further_stages_is_refused_when_only_text_is_left() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let _ = store
        .register(
            text_request("rest", 4, None),
            &registration("read /f", 4),
            &config,
            at(0),
        )
        .unwrap();
    let piped = NextQuery {
        records: true,
        ..NextQuery::default()
    };
    let error = store.read(&piped, None, None, &config, at(0)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(store.len(), 1);
}

/// Covers the case: a text has no cut lines to read whole.
#[test]
fn a_text_has_no_cut_lines_to_read_whole() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let _ = store
        .register(
            text_request("rest", 4, None),
            &registration("read /f", 4),
            &config,
            at(0),
        )
        .unwrap();
    let full = NextQuery {
        full: true,
        ..NextQuery::default()
    };
    let error = store.read(&full, None, None, &config, at(0)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

/// Covers the case: parts of the kept records concatenate to the rest.
#[test]
fn parts_of_the_kept_records_concatenate_to_the_rest() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let first = store.register(
        records_request(51, 130, 50),
        &registration("list /d", 50),
        &config,
        at(0),
    );
    let first = first.unwrap();
    assert_eq!(first.id, "c1");
    assert_eq!((first.shown, first.remaining), (50, 80));
    let mut numbers = Vec::new();
    let mut parts = 0;
    loop {
        let part = read(&store, "").unwrap();
        parts += 1;
        numbers.extend(part.records.iter().map(number));
        let request = part.continuation.unwrap();
        assert_eq!(request.id.as_deref(), Some("c1"));
        if request.remaining == 0 {
            assert_eq!(request.shown, 130);
            break;
        }
    }
    assert_eq!(parts, 2);
    assert_eq!(numbers, (51..=130).collect::<Vec<_>>());
}

/// Covers the case: count all and the default size decide the part.
#[test]
fn count_all_and_the_default_size_decide_the_part() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    store
        .register(
            records_request(11, 400, 10),
            &registration("p", 10),
            &config,
            at(0),
        )
        .ok();
    let query = |count, all| NextQuery {
        count,
        all,
        ..NextQuery::default()
    };
    let read = |query: NextQuery| {
        store
            .read(&query, None, None, &config, at(0))
            .unwrap()
            .records
            .len()
    };
    assert_eq!(read(query(None, false)), 10);
    assert_eq!(read(query(Some(200), false)), 200);
    assert_eq!(read(query(None, true)), 180);
    assert_eq!(read(query(None, false)), 0);
}

/// Covers the case: two continuations are read alternately and the latest is the default.
#[test]
fn two_continuations_are_read_alternately_and_the_latest_is_the_default() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    store
        .register(
            records_request(11, 100, 10),
            &registration("one", 10),
            &config,
            at(0),
        )
        .ok();
    store
        .register(
            records_request(1011, 1100, 10),
            &registration("two", 10),
            &config,
            at(0),
        )
        .ok();
    let numbers = |text: &str| -> Vec<i64> {
        read(&store, text)
            .unwrap()
            .records
            .iter()
            .map(number)
            .collect()
    };
    assert_eq!(numbers("c1")[0], 11);
    assert_eq!(numbers("c2")[0], 1011);
    assert_eq!(numbers("c1")[0], 21);
    assert_eq!(numbers("")[0], 1021);
    let older = read(&store, "c1").unwrap().continuation.unwrap();
    assert_eq!(older.id.as_deref(), Some("c1"));
    let register = |request: ContinuationRequest| {
        store.register(request, &registration("x", 1), &config, at(0))
    };
    assert!(register(older.clone()).unwrap().older);
}

/// Covers the case: a continuation expires by age with the original call.
#[test]
fn a_continuation_expires_by_age_with_the_original_call() {
    let store = ContinuationStore::new(None);
    let mut config = ContinuationConfig::default();
    config.max_age = DurationSetting::from_secs(60);
    store
        .register(
            records_request(2, 9, 1),
            &registration("find /srv", 1),
            &config,
            at(0),
        )
        .ok();
    assert!(
        store
            .read(&NextQuery::default(), None, None, &config, at(60))
            .is_ok()
    );
    let error = store
        .read(&NextQuery::default(), None, None, &config, at(61))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
    assert_eq!(error.next_steps, ["find /srv"]);
    assert!(store.is_empty());
}

/// Covers the case: the oldest continuation is removed by count and by size.
#[test]
fn the_oldest_continuation_is_removed_by_count_and_by_size() {
    let store = ContinuationStore::new(None);
    let mut config = ContinuationConfig::default();
    config.max_count = 2;
    for number in 0..3 {
        store
            .register(
                records_request(1, 5, 1),
                &registration(&format!("call {number}"), 1),
                &config,
                at(0),
            )
            .ok();
    }
    assert_eq!(store.len(), 2);
    let error = read(&store, "c1").unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
    assert_eq!(error.next_steps, ["call 0"]);
    assert!(read(&store, "c2").is_ok());
    let mut small = ContinuationConfig::default();
    small.max_size = SizeSetting::from_bytes(1);
    let refused = store.register(
        records_request(1, 5, 1),
        &registration("big", 1),
        &small,
        at(0),
    );
    assert!(refused.is_err());
    assert!(store.is_empty());
    let error = read(&store, "c4").unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
}

/// Covers the case: an unknown continuation and an empty store are expired.
#[test]
fn an_unknown_continuation_and_an_empty_store_are_expired() {
    let store = ContinuationStore::new(None);
    let error = read(&store, "").unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
    let error = read(&store, "c7").unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
    assert!(error.next_steps.is_empty());
}

/// Covers the case: the end of a session removes what is kept.
#[test]
fn the_end_of_a_session_removes_what_is_kept() {
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    store
        .register(
            records_request(1, 5, 1),
            &registration("x", 1),
            &config,
            at(0),
        )
        .ok();
    store.end_session(None);
    assert!(store.is_empty());
    assert!(read(&store, "c1").is_err());
}

/// Covers the case: kept results are shared by stores of one state directory.
#[test]
fn kept_results_are_shared_by_stores_of_one_state_directory() {
    let dir = tempfile::tempdir().unwrap();
    let config = ContinuationConfig::default();
    let first = ContinuationStore::new(Some(dir.path().to_path_buf()));
    first
        .register(
            records_request(11, 90, 10),
            &registration("list /d", 10),
            &config,
            at(0),
        )
        .ok();
    let second = ContinuationStore::new(Some(dir.path().to_path_buf()));
    let part = read(&second, "").unwrap();
    assert_eq!(part.records.len(), 10);
    let third = ContinuationStore::new(Some(dir.path().to_path_buf()));
    let id = third
        .register(
            records_request(1, 3, 1),
            &registration("again", 1),
            &config,
            at(0),
        )
        .unwrap()
        .id;
    assert_eq!(id, "c2");
    assert_eq!(
        read(&third, "c1")
            .unwrap()
            .records
            .iter()
            .map(number)
            .next(),
        Some(21)
    );
}

/// Creates the request for the lines of the file for the tests.
fn lines_request(
    path: &std::path::Path,
    first: u64,
    last: u64,
    cut: Vec<u64>,
) -> ContinuationRequest {
    ContinuationRequest {
        id: None,
        source: ContinuationSource::Lines {
            path: path.display().to_string(),
            first_line: first,
            last_line: last,
            cut,
            next: Vec::new(),
        },
        unit: ContinuationUnit::Lines,
        shown: 10,
        remaining: i64::try_from(last + 1 - first).unwrap(),
        cut_lines: 0,
    }
}

/// Returns the texts of the records of the part for the tests.
fn texts(part: &NextPart) -> Vec<String> {
    part.records
        .iter()
        .map(|record| match record.get("text") {
            Some(Value::Text(text)) => text.clone(),
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

/// Covers the case: lines are read from the file in parts that concatenate byte for byte.
#[test]
fn lines_are_read_from_the_file_in_parts_that_concatenate_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spool.txt");
    let content: String = (1..=500).map(|number| format!("line {number}\n")).collect();
    std::fs::write(&path, &content).unwrap();
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    store
        .register(
            lines_request(&path, 11, 490, Vec::new()),
            &registration("run", 60),
            &config,
            at(0),
        )
        .ok();
    let mut joined = String::new();
    loop {
        let part = read(&store, "").unwrap();
        for line in texts(&part) {
            joined.push_str(&line);
            joined.push('\n');
        }
        if part.continuation.unwrap().remaining == 0 {
            break;
        }
    }
    let expected: String = (11..=490)
        .map(|number| format!("line {number}\n"))
        .collect();
    assert_eq!(joined, expected);
}

/// Covers the case: cut lines are returned whole by full.
#[test]
fn cut_lines_are_returned_whole_by_full() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spool.txt");
    let long = "x".repeat(900);
    std::fs::write(&path, format!("a\n{long}\nb\nc\n{long}\nd\n")).unwrap();
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let mut request = lines_request(&path, 7, 6, vec![2, 5]);
    request.cut_lines = 2;
    request.remaining = 0;
    store
        .register(request, &registration("run", 6), &config, at(0))
        .ok();
    let query = NextQuery {
        full: true,
        ..NextQuery::default()
    };
    let part = store.read(&query, None, None, &config, at(0)).unwrap();
    assert_eq!(texts(&part), [long.clone(), long]);
    assert_eq!(part.continuation.unwrap().cut_lines, 0);
}

/// Events newest first with identifiers that never repeat; the cursor is
/// the identifier of the last event given, as a log cursor is.
struct Log {
    events: Mutex<Vec<i64>>,
}

impl ResumeRunner for Log {
    /// Resumes the program and returns the next part for the tests.
    fn resume(&self, _program: &str, resume: ResumeOverride) -> StageResult<ResumedPart> {
        let before: i64 = resume.cursor.parse().unwrap();
        let limit = usize::try_from(resume.count.unwrap()).unwrap();
        let events = lock(&self.events);
        let older: Vec<i64> = events.iter().copied().filter(|id| *id < before).collect();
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

/// Checks that a query continues after its cursor without overlap or gap.
#[test]
fn a_query_continues_after_its_cursor_without_overlap_or_gap() {
    let log = Log {
        events: Mutex::new((1..=100).rev().collect()),
    };
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let request = ContinuationRequest {
        id: None,
        source: ContinuationSource::Resume {
            cursor: "91".to_owned(),
        },
        unit: ContinuationUnit::Records,
        shown: 10,
        remaining: -1,
        cut_lines: 0,
    };
    store
        .register(request, &registration("logs", 10), &config, at(0))
        .ok();
    let mut seen = Vec::new();
    let mut arrived = 100;
    loop {
        let part = store
            .read(&NextQuery::default(), None, Some(&log), &config, at(0))
            .unwrap();
        seen.extend(part.records.iter().map(number));
        arrived += 1;
        lock(&log.events).insert(0, arrived);
        if part.continuation.unwrap().remaining == 0 {
            break;
        }
    }
    assert_eq!(seen, (1..=90).rev().collect::<Vec<_>>());
}

/// Checks that a query without its call cannot be continued.
#[test]
fn a_query_without_its_call_cannot_be_continued() {
    let log = Log {
        events: Mutex::new(Vec::new()),
    };
    let store = ContinuationStore::new(None);
    let config = ContinuationConfig::default();
    let request = ContinuationRequest {
        id: None,
        source: ContinuationSource::Resume {
            cursor: "5".to_owned(),
        },
        unit: ContinuationUnit::Records,
        shown: 1,
        remaining: -1,
        cut_lines: 0,
    };
    store
        .register(
            request,
            &Registration {
                part: 1,
                options: None,
                ..Registration::default()
            },
            &config,
            at(0),
        )
        .ok();
    let error = store
        .read(&NextQuery::default(), None, Some(&log), &config, at(0))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ContinuationExpired);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
