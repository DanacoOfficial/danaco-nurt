// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-doc/src/formats/plist/plan_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (plan_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::formats::plist::PlistDocument;

const XML: &str = "<plist version=\"1.0\">\n<dict>\n\t<key>Name</key>\n\t<string>App</string>\n\t<key>List</key>\n\t<array>\n\t\t<integer>1</integer>\n\t</array>\n\t<key>Inner</key>\n\t<dict>\n\t\t<key>Flag</key>\n\t\t<true/>\n\t</dict>\n</dict>\n</plist>\n";

fn document() -> PlistDocument {
    PlistDocument::parse(XML.as_bytes()).unwrap()
}

fn key(text: &str) -> KeyPath {
    KeyPath::parse(text).unwrap()
}

fn set_error(key_text: &str, create: bool) -> String {
    plan_set(document().tree(), &key(key_text), &Value::Int(1), create)
        .unwrap_err()
        .code()
        .as_str()
        .to_owned()
}

#[test]
fn append_requires_an_array() {
    assert_eq!(set_error("Name[+]", false), "E_KEY_CONFLICT");
    assert_eq!(set_error("Inner[+]", true), "E_KEY_CONFLICT");
}

#[test]
fn missing_keys_need_concrete_segments() {
    assert_eq!(set_error("Missing[*]", true), "E_KEY_NOT_FOUND");
    assert_eq!(set_error("Inner.Missing.Deeper", false), "E_KEY_NOT_FOUND");
    assert_eq!(set_error("Inner.Missing", false), "E_KEY_NOT_FOUND");
}

#[test]
fn array_indexes_append_only_at_the_end() {
    let document = document();
    let ops = plan_set(document.tree(), &key("List[1]"), &Value::Int(2), false).unwrap();
    assert!(matches!(ops.as_slice(), [Op::Append { .. }]));
    assert_eq!(set_error("List[3]", false), "E_KEY_CONFLICT");
    let message = plan_set(document.tree(), &key("List[3]"), &Value::Int(2), false)
        .unwrap_err()
        .to_string();
    assert!(message.contains("the array has 1 elements"), "{message}");
}

#[test]
fn creates_members_below_an_appended_element() {
    let document = document();
    let ops = plan_set(document.tree(), &key("New[0]"), &Value::Int(2), true).unwrap();
    let [Op::Insert { name, value, .. }] = ops.as_slice() else {
        panic!("insert expected: {ops:?}")
    };
    assert_eq!(name, "New");
    assert_eq!(value, &Value::List(vec![Value::Int(2)]));
}

#[test]
fn rejects_paths_through_scalars_and_missing_arrays_past_zero() {
    assert_eq!(set_error("Name.Sub", true), "E_KEY_CONFLICT");
    assert_eq!(set_error("New[3]", true), "E_KEY_NOT_FOUND");
}

#[test]
fn removal_needs_a_selected_member() {
    let document = document();
    let error = plan_remove(document.tree(), &key("Missing")).unwrap_err();
    assert_eq!(error.code().as_str(), "E_KEY_NOT_FOUND");
    let error = plan_remove(document.tree(), &KeyPath::root()).unwrap_err();
    assert_eq!(error.code().as_str(), "E_KEY_CONFLICT");
}

#[test]
fn overlapping_replacements_conflict_and_removals_merge() {
    let edit = |range: Range<usize>, replacement: &[u8]| PlistEdit {
        range,
        replacement: replacement.to_vec(),
    };
    let path = key("a");
    let error = order(&path, vec![edit(0..10, b"x"), edit(2..4, b"y")]).unwrap_err();
    assert_eq!(error.code().as_str(), "E_KEY_CONFLICT");
    let error = order(&path, vec![edit(3..3, b"x"), edit(3..3, b"y")]).unwrap_err();
    assert_eq!(error.code().as_str(), "E_KEY_CONFLICT");
    let merged = order(
        &path,
        vec![edit(4..8, b""), edit(0..5, b""), edit(9..9, b"z")],
    )
    .unwrap();
    assert_eq!(merged, vec![edit(0..8, b""), edit(9..9, b"z")]);
}

#[test]
fn siblings_follow_document_order() {
    let document = document();
    let tree = document.tree();
    let root = tree.roots()[0];
    let members = tree[root].children.clone();
    assert_eq!(next_sibling(tree, members[0]), Some(members[1]));
    assert_eq!(next_sibling(tree, *members.last().unwrap()), None);
    assert_eq!(previous_sibling(tree, members[1]), Some(members[0]));
    assert_eq!(previous_sibling(tree, members[0]), None);
    assert_eq!(next_sibling(tree, root), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
