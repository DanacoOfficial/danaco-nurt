// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/details/acl_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (acl_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::value::Fields;

use super::*;

fn entry(tag: &str, id: Option<Value>, perms: &str) -> Value {
    let mut fields = Fields::new();
    fields.insert(TAG_KEY.to_owned(), Value::Text(tag.to_owned()));
    if let Some(id) = id {
        fields.insert(ID_KEY.to_owned(), id);
    }
    fields.insert(PERMS_KEY.to_owned(), Value::Text(perms.to_owned()));
    Value::Map(fields)
}

fn minimal() -> Vec<Value> {
    vec![
        entry("user", None, "rw-"),
        entry("group", None, "r"),
        entry("other", None, ""),
    ]
}

#[test]
fn encoded_entries_decode_to_the_same_list() {
    let entries = parse(&Value::List(minimal()), &Accounts::default()).unwrap();
    let bytes = encode(&entries);
    assert_eq!(bytes.len(), HEADER_LEN + 3 * ENTRY_LEN);
    assert_eq!(&bytes[..HEADER_LEN], &VERSION.to_le_bytes());
    assert_eq!(decode(&bytes), Some(entries));
}

#[test]
fn named_entries_get_a_computed_mask() {
    let mut items = minimal();
    items.push(entry("user", Some(Value::Int(1001)), "rwx"));
    items.push(entry("group", Some(Value::Int(50)), "r-x"));
    let entries = parse(&Value::List(items), &Accounts::default()).unwrap();
    let mask = entries.iter().find(|entry| entry.tag == Tag::Mask).unwrap();
    assert_eq!(mask.perms, ALL_PERMISSIONS);
    assert_eq!(
        render(&entries, &Accounts::default()),
        [
            "user::rw-",
            "user:1001:rwx",
            "group::r--",
            "group:50:r-x",
            "mask::rwx",
            "other::---"
        ]
    );
}

#[test]
fn malformed_lists_are_rejected() {
    let accounts = Accounts::default();
    let cases = [
        vec![entry("user", None, "r"), entry("other", None, "r")],
        vec![
            entry("user", None, "r"),
            entry("user", None, "w"),
            entry("group", None, "r"),
            entry("other", None, ""),
        ],
        vec![entry("owner", None, "r")],
        vec![entry("user", None, "rq")],
        vec![entry("mask", Some(Value::Int(1)), "r")],
        vec![entry(
            "user",
            Some(Value::Text("nobody-here".to_owned())),
            "r",
        )],
    ];
    for items in cases {
        let error = parse(&Value::List(items), &accounts).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{}", error.message);
    }
    let error = parse(&Value::Text("user::rw-".to_owned()), &accounts).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    let mut fields = Fields::new();
    fields.insert("who".to_owned(), Value::Text("user".to_owned()));
    let error = parse(&Value::List(vec![Value::Map(fields)]), &accounts).unwrap_err();
    assert_eq!(error.found.as_deref(), Some("who"));
}

#[test]
fn foreign_bytes_are_not_an_acl() {
    assert_eq!(decode(b""), None);
    assert_eq!(decode(&[1, 0, 0, 0]), None);
    let mut bytes = VERSION.to_le_bytes().to_vec();
    bytes.extend_from_slice(&[0x40, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(decode(&bytes), None);
    bytes.truncate(HEADER_LEN + 3);
    assert_eq!(decode(&bytes), None);
}

#[test]
fn permissions_render_in_fixed_order() {
    assert_eq!(perms_text(READ | EXECUTE), "r-x");
    assert_eq!(perms_text(0), "---");
    assert_eq!(parse_perms("x-r").unwrap(), READ | EXECUTE);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
