// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-types/tests/declared_fields.rs
// Responsibility:   A field that a record kind declares and a record lacks reads as null.
// Dependencies:     nurt_contracts, nurt_types
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A field that the kind of a record declares and one record lacks (the
//! `extension` of a directory or of a file with no dot in its name) reads as
//! `null`; a name that no record of the kind declares is `E_UNKNOWN_FIELD`.
//! A list of one scalar is that scalar for an argument (`@c.etag`).

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::error::ErrorCode;
use nurt_contracts::record::TypedRecord;
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_types::{get_field, single_item};

fn directory() -> Record {
    Record::new(RecordKind::Entry).with("name", Value::from("sub"))
}

#[test]
fn a_declared_field_that_a_record_lacks_is_null() {
    let value = Value::Record(directory());
    assert_eq!(get_field(&value, "extension").unwrap(), Value::Null);
    assert_eq!(get_field(&value, "stem").unwrap(), Value::Null);
    assert_eq!(get_field(&value, "name").unwrap(), Value::from("sub"));
}

#[test]
fn a_name_that_no_record_of_the_kind_declares_is_an_error() {
    let value = Value::Record(directory());
    let error = get_field(&value, "nope").unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownField);
}

#[test]
fn only_a_kind_with_a_typed_structure_declares_fields() {
    assert!(TypedRecord::is_declared_field(
        RecordKind::Entry,
        "extension"
    ));
    assert!(!TypedRecord::is_declared_field(RecordKind::Entry, "nope"));
    assert!(!TypedRecord::is_declared_field(
        RecordKind::Map,
        "extension"
    ));
}

#[test]
fn a_list_of_one_scalar_is_the_scalar() {
    let one = Value::List(vec![Value::from("tag")]);
    assert_eq!(single_item(one), Value::from("tag"));
    let two = Value::List(vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(single_item(two.clone()), two);
    let nested = Value::List(vec![Value::List(vec![Value::Int(1)])]);
    assert_eq!(single_item(nested.clone()), nested);
}
