// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/src/cursor_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (cursor_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

const TTL: Duration = Duration::from_secs(3600);

fn at(secs: u64) -> WallTime {
    WallTime::from_unix_nanos(0).saturating_add(Duration::from_secs(secs))
}

fn records(count: usize) -> Report {
    let rows: Vec<_> = (0..count)
            .map(|index| json!({"kind": "entry", "fields": {"name": {"t": "text", "v": format!("f{index}")}}}))
            .collect();
    serde_json::from_value(json!({
        "nurt": "1.0", "status": "ok", "kind": "find",
        "records": {"type": "entry", "matched": count, "rows": rows}
    }))
    .unwrap()
}

fn changes(count: usize) -> Report {
    let changes: Vec<_> = (0..count)
        .map(|index| json!({"path": format!("/srv/f{index}.log"), "action": "delete"}))
        .collect();
    serde_json::from_value(json!({
        "nurt": "1.0", "status": "ok", "kind": "remove", "op": 7,
        "targets": {"count": count, "listed": count},
        "changes": changes
    }))
    .unwrap()
}

fn program() -> ProgramRef {
    ProgramRef::of(&json!({"statements": []}), Some("find \"/srv\"".to_owned()))
}

#[test]
fn short_results_have_no_cursor() {
    let store = CursorStore::new(None, TTL);
    let report = store.first_page(records(3), 50, &program(), at(0));
    assert_eq!(report.records.unwrap().rows.len(), 3);
    assert!(report.next_cursor.is_none());
}

#[test]
fn records_are_paged_in_order() {
    let store = CursorStore::new(None, TTL);
    let first = store.first_page(records(5), 2, &program(), at(0));
    let cursor = first.next_cursor.clone().unwrap();
    assert!(cursor.starts_with(CURSOR_PREFIX));
    assert!(cursor.ends_with("-2"));
    let second = store.page(&cursor, 2, at(1)).unwrap();
    let third = store
        .page(second.next_cursor.as_deref().unwrap(), 2, at(1))
        .unwrap();
    let names: Vec<String> = [first, second, third]
        .iter()
        .flat_map(|page| page.records.clone().unwrap().rows)
        .map(|row| serde_json::to_value(row).unwrap()["fields"]["name"]["v"].to_string())
        .collect();
    assert_eq!(names.len(), 5);
    assert_eq!(names[4], "\"f4\"");
}

#[test]
fn listed_targets_follow_the_page() {
    let store = CursorStore::new(None, TTL);
    let first = store.first_page(changes(3), 2, &program(), at(0));
    assert_eq!(first.targets.unwrap().listed, Some(2));
    first.validate().unwrap();
    let second = store
        .page(first.next_cursor.as_deref().unwrap(), 10, at(0))
        .unwrap();
    assert_eq!(second.changes.len(), 1);
    second.validate().unwrap();
}

#[test]
fn a_page_can_be_read_again() {
    let store = CursorStore::new(None, TTL);
    let first = store.first_page(records(4), 2, &program(), at(0));
    let cursor = first.next_cursor.unwrap();
    assert_eq!(
        store.page(&cursor, 2, at(1)).unwrap(),
        store.page(&cursor, 2, at(2)).unwrap()
    );
}

#[test]
fn expired_cursor_offers_the_reading_program() {
    let store = CursorStore::new(None, TTL);
    let cursor = store
        .first_page(records(4), 2, &program(), at(0))
        .next_cursor
        .unwrap();
    let error = store.page(&cursor, 2, at(3600)).unwrap_err();
    assert_eq!(error.code, ErrorCode::Arg);
    assert_eq!(error.fix, vec!["find \"/srv\"".to_owned()]);
}

#[test]
fn expired_cursor_of_a_changing_program_has_no_fix() {
    let store = CursorStore::new(None, TTL);
    let cursor = store
        .first_page(changes(4), 2, &program(), at(0))
        .next_cursor
        .unwrap();
    assert!(store.page(&cursor, 2, at(3600)).unwrap_err().fix.is_empty());
}

#[test]
fn malformed_and_foreign_cursors_are_rejected() {
    let store = CursorStore::new(None, TTL);
    let cursor = store
        .first_page(records(4), 2, &program(), at(0))
        .next_cursor
        .unwrap();
    for bad in [
        "c_91fe",
        "x_00000000-0000000000000000-1",
        "c_0000000g-0000000000000000-1",
    ] {
        let error = store.page(bad, 2, at(0)).unwrap_err();
        assert!(error.message.starts_with("malformed"), "{bad}");
    }
    let foreign = cursor.replacen(&cursor[2..10], "ffffffff", 1);
    let error = store.page(&foreign, 2, at(0)).unwrap_err();
    assert!(error.message.contains("unknown or expired"));
    let beyond = format!("{}-99", cursor.rsplit_once('-').unwrap().0);
    assert!(store.page(&beyond, 2, at(0)).is_err());
}

#[test]
fn pages_survive_a_new_process_and_expire() {
    let temp = tempfile::tempdir().unwrap();
    let first = CursorStore::new(Some(temp.path().to_path_buf()), TTL);
    let cursor = first
        .first_page(records(3), 1, &program(), at(0))
        .next_cursor
        .unwrap();
    let second = CursorStore::new(Some(temp.path().to_path_buf()), TTL);
    assert_eq!(
        second
            .page(&cursor, 1, at(5))
            .unwrap()
            .records
            .unwrap()
            .rows
            .len(),
        1
    );
    assert_eq!(second.sweep(at(10)), 0);
    assert_eq!(second.sweep(at(3600)), 2);
    assert!(
        CursorStore::new(Some(temp.path().to_path_buf()), TTL)
            .page(&cursor, 1, at(5))
            .is_err()
    );
}

#[test]
fn expired_cursor_of_a_preview_has_no_fix() {
    let store = CursorStore::new(None, TTL);
    let mut report = changes(4);
    report.status = ReportStatus::Planned;
    report.op = None;
    let cursor = store
        .first_page(report, 2, &program(), at(0))
        .next_cursor
        .unwrap();
    assert!(store.page(&cursor, 2, at(3600)).unwrap_err().fix.is_empty());
}

#[test]
fn adding_a_result_drops_the_expired_ones_from_memory_and_disk() {
    let temp = tempfile::tempdir().unwrap();
    let store = CursorStore::new(Some(temp.path().to_path_buf()), TTL);
    _ = store.first_page(records(3), 1, &program(), at(0));
    _ = store.first_page(records(3), 1, &program(), at(TTL.as_secs()));
    let files = fs::read_dir(temp.path().join(CURSOR_DIR)).unwrap().count();
    assert_eq!(files, 1);
    assert_eq!(store.sweep(at(TTL.as_secs())), 0);
}

#[test]
fn every_record_is_listed_once_across_the_pages() {
    let store = CursorStore::new(None, TTL);
    let mut page = store.first_page(records(7), 3, &program(), at(0));
    let mut sizes = vec![page.records.as_ref().unwrap().rows.len()];
    while let Some(cursor) = page.next_cursor.clone() {
        page = store.page(&cursor, 3, at(1)).unwrap();
        sizes.push(page.records.as_ref().unwrap().rows.len());
    }
    assert_eq!(sizes, [3, 3, 1]);
}

#[test]
fn page_size_below_one_is_raised_to_one() {
    let store = CursorStore::new(None, TTL);
    let first = store.first_page(records(3), 0, &program(), at(0));
    assert_eq!(first.records.unwrap().rows.len(), 1);
}

#[test]
fn cursor_at_the_end_gives_an_empty_page_and_beyond_it_is_malformed() {
    let store = CursorStore::new(None, TTL);
    let cursor = store
        .first_page(records(3), 2, &program(), at(0))
        .next_cursor
        .unwrap();
    let stem = cursor.rsplit_once('-').unwrap().0.to_owned();
    let page = store.page(&format!("{stem}-3"), 2, at(1)).unwrap();
    assert!(page.records.unwrap().rows.is_empty());
    assert!(page.next_cursor.is_none());
    let error = store.page(&format!("{stem}-4"), 2, at(1)).unwrap_err();
    assert!(error.message.starts_with("malformed"));
}

#[test]
fn diff_follows_the_changes_of_the_page() {
    let mut report = changes(2);
    report.diff = serde_json::from_value(json!([
        {"path": "/srv/f0.log", "lines": []},
        {"path": "/srv/f1.log", "lines": []}
    ]))
    .unwrap_or_default();
    let store = CursorStore::new(None, TTL);
    let first = store.first_page(report.clone(), 1, &program(), at(0));
    assert!(first.diff.len() <= 1);
    assert!(
        first
            .diff
            .iter()
            .all(|hunk| hunk.path.to_string() == "/srv/f0.log")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
