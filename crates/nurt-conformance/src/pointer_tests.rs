// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-conformance/src/pointer_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (pointer_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use serde_json::json;

struct Fixed {
    base: Option<String>,
    results: Vec<Value>,
}

impl Bindings for Fixed {
    fn variable(&self, name: &str) -> Option<String> {
        match name {
            variable::BASE => self.base.clone(),
            variable::HTTP_BASE => Some("http://127.0.0.1:8080".to_owned()),
            _ => None,
        }
    }
    fn step(&self, number: usize, pointer: &str) -> Option<Value> {
        self.results
            .get(number.checked_sub(1)?)?
            .pointer(pointer)
            .cloned()
    }
}

fn fixed() -> Fixed {
    Fixed {
        base: Some("/tmp/case/work".to_owned()),
        results: vec![json!({"report": {"op": 7, "next_cursor": "c1"}})],
    }
}

#[test]
fn segments_and_join_are_inverse() {
    let pointer = "/a~1b/c~0d/0";
    let parts = segments(pointer);
    assert_eq!(parts, vec!["a/b", "c~d", "0"]);
    assert_eq!(join(&parts), pointer);
    assert!(segments("").is_empty());
}

#[test]
fn empty_member_names_keep_their_segments() {
    assert_eq!(segments("/"), vec![""]);
    assert_eq!(segments("//a"), vec!["", "a"]);
    assert_eq!(segments("/a//b"), vec!["a", "", "b"]);
    let value = json!({"": {"a": 1}});
    assert_eq!(find_matches(&value, &segments("//a")), ["//a"]);
}

#[test]
fn insert_creates_objects_and_merges() {
    let mut value = json!({"report": {"status": "ok"}});
    insert(&mut value, "/report/error/code", json!("E_IO"));
    insert(&mut value, "/report", json!({"kind": "find"}));
    assert_eq!(
        value,
        json!({"report": {"status": "ok", "kind": "find", "error": {"code": "E_IO"}}})
    );
    let mut scalar = json!(1);
    insert(&mut scalar, "/a", json!(2));
    assert_eq!(scalar, json!({"a": 2}));
    let mut array = json!([1, 2]);
    insert(&mut array, "/1", json!(5));
    insert(&mut array, "/9", json!(5));
    assert_eq!(array, json!([1, 5]));
}

#[test]
fn wildcard_patterns_visit_every_member_and_index() {
    let mut value = json!({"rows": [{"t": 1}, {"t": 2}], "other": {"t": 3}});
    let mut seen = Vec::new();
    for_each_match(&mut value, &segments("/rows/*/t"), &mut |v| {
        seen.push(v.clone())
    });
    assert_eq!(seen, vec![json!(1), json!(2)]);
    for_each_match(&mut value, &segments("/*/t"), &mut |v| *v = json!(0));
    assert_eq!(value["other"]["t"], json!(0));
    for_each_match(&mut value, &segments("/rows/1/t"), &mut |v| *v = json!(9));
    assert_eq!(value["rows"][1]["t"], json!(9));
}

#[test]
fn matches_are_found_with_their_pointers_and_removed() {
    let value = json!({"rows": [{"t": 1}, {"u": 2}], "o": {"a/b": {"t": 3}}, "s": 4});
    assert_eq!(find_matches(&value, &segments("/rows/*/t")), ["/rows/0/t"]);
    let mut nested = find_matches(&value, &segments("/*/*/t"));
    nested.sort();
    assert_eq!(nested, ["/o/a~1b/t", "/rows/0/t"]);
    assert_eq!(find_matches(&value, &segments("/rows/1")), ["/rows/1"]);
    assert_eq!(find_matches(&value, &segments("")), [""]);
    assert!(find_matches(&value, &segments("/s/x")).is_empty());
    assert!(find_matches(&value, &segments("/rows/7")).is_empty());

    let mut removed = value.clone();
    remove_matches(&mut removed, &segments("/rows/*/t"));
    remove_matches(&mut removed, &segments("/o/*"));
    remove_matches(&mut removed, &segments("/rows/0"));
    remove_matches(&mut removed, &segments(""));
    assert_eq!(removed, json!({"rows": [{}, {"u": 2}], "o": {}, "s": 4}));
}

#[test]
fn whole_placeholder_keeps_the_json_type() {
    let value = json!({"op": "${step1/report/op}", "cursor": "${step1/report/next_cursor}"});
    let replaced = substitute(&value, &fixed()).unwrap();
    assert_eq!(replaced, json!({"op": 7, "cursor": "c1"}));
}

#[test]
fn embedded_placeholders_are_inserted_as_text() {
    let value = json!([
        "journal.undo op: ${step1/report/op}",
        "find \"${base}/src\"",
        "http.request \"${http_base}/echo\""
    ]);
    let replaced = substitute(&value, &fixed()).unwrap();
    assert_eq!(
        replaced,
        json!([
            "journal.undo op: 7",
            "find \"/tmp/case/work/src\"",
            "http.request \"http://127.0.0.1:8080/echo\""
        ])
    );
}

#[test]
fn unresolvable_placeholders_are_errors() {
    let bindings = Fixed {
        base: None,
        results: Vec::new(),
    };
    for text in [
        "${base}",
        "${second_volume}",
        "${step1/report/op}",
        "${stepx/a}",
        "${other}",
        "a ${base",
    ] {
        assert!(substitute(&json!(text), &bindings).is_err(), "{text}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
