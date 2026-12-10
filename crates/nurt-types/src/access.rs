// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::access
// Responsibility:   Access to the fields of records and maps by name and by path.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Access to the fields of records and maps by name and by path.

use nurt_contracts::error::Result;
use nurt_contracts::value::{RecordKind, Value};

use crate::errors::{type_error, unknown_field};

/// Names of the fields of a record or the keys of a map, in order; empty
/// for other values.
///
/// The list is the `expected` member of `E_UNKNOWN_FIELD` and the field list
/// of `describe`.
#[must_use]
pub fn field_names(value: &Value) -> Vec<&str> {
    match value {
        Value::Record(record) => record.field_names().collect(),
        Value::Map(map) => map.keys().map(String::as_str).collect(),
        _ => Vec::new(),
    }
}

/// Value of one path segment of `value`.
///
/// * record: the field, or the cell of its `cells` field when it has no such
///   field; a missing field is `E_UNKNOWN_FIELD`;
/// * map: the entry; a missing key gives `null`, because maps have no fixed
///   keys;
/// * list: a segment of decimal digits is an index (`null` past the end);
///   any other segment reads the field of every item and gives the list of
///   results;
/// * `null`: `null`.
///
/// # Errors
///
/// * `E_UNKNOWN_FIELD` with the fields of the record in `expected`;
/// * `E_TYPE` when the value has no fields.
///
/// # Examples
///
/// ```rust
/// use nurt_contracts::value::{Record, RecordKind, Value};
/// use nurt_types::get_field;
///
/// let record = Record::new(RecordKind::Map).with("name", Value::from("a.txt"));
/// let list = Value::List(vec![Value::Record(record.clone()), Value::Record(record)]);
/// let names = get_field(&list, "name")?;
/// assert_eq!(names, Value::List(vec![Value::from("a.txt"), Value::from("a.txt")]));
/// assert!(get_field(&list, "size").is_err());
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
/// The example shows the use of `get_field`.
pub fn get_field(value: &Value, name: &str) -> Result<Value> {
    match value {
        Value::Null => Ok(Value::Null),
        Value::Record(record) => match record.lookup(name) {
            Some(value) => Ok(value.clone()),
            // A field that the kind declares and this record lacks is null.
            None if nurt_contracts::record::TypedRecord::is_declared_field(record.kind, name) => {
                Ok(Value::Null)
            }
            None => Err(unknown_field(
                name,
                Some(record.kind.as_str()),
                record.lookup_names().into_iter(),
            )),
        },
        Value::Map(map) => Ok(map.get(name).cloned().unwrap_or(Value::Null)),
        Value::List(items) => list_field(items, name),
        other => Err(type_error(
            &format!("field `{name}`"),
            &["record", "map", "list"],
            other,
        )),
    }
}

/// Value at a path of segments, each read with [`get_field`]: `a.b.0`.
///
/// # Errors
///
/// As [`get_field`], for the first segment that fails.
pub fn get_path<S: AsRef<str>>(value: &Value, path: &[S]) -> Result<Value> {
    path.iter().try_fold(value.clone(), |current, segment| {
        get_field(&current, segment.as_ref())
    })
}

/// The value held by a named result that is a list of exactly one record:
/// the field `value` of a record of the kind `value`, or the only field that
/// is not `null`.
///
/// A `let` stores the records of its pipeline, so `let i = evaluate 0` holds
/// a list with one record of the kind `value`, whose field `value` is `0`.
/// Operands of an operator read that value; every other value, and every
/// list of another shape, is returned unchanged.
///
/// # Examples
///
/// ```rust
/// use nurt_contracts::value::{Record, RecordKind, Value};
/// use nurt_types::single_value;
///
/// let record = Record::new(RecordKind::Value).with("value", Value::Int(0));
/// let held = Value::List(vec![Value::Record(record)]);
/// assert_eq!(single_value(held), Value::Int(0));
/// assert_eq!(single_value(Value::Int(3)), Value::Int(3));
/// ```
/// The example shows the use of `single_value`.
#[must_use]
pub fn single_value(value: Value) -> Value {
    let held = match &value {
        Value::List(items) => match items.as_slice() {
            [Value::Record(record)] if record.kind == RecordKind::Value => {
                record.get("value").cloned()
            }
            [Value::Record(record)] => {
                let mut fields = record
                    .fields
                    .iter()
                    .filter(|(_, field)| !matches!(field, Value::Null));
                match (fields.next(), fields.next()) {
                    (Some((_, field)), None) => Some(field.clone()),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    };
    held.unwrap_or(value)
}

/// The one item of a list of exactly one scalar item: `@c.etag` of a named
/// result that holds one record is the etag, not a list of it. A list of
/// several items, a list that holds a list, a map or a record, and every other
/// value stay as they are.
///
/// # Examples
///
/// ```
/// use nurt_contracts::value::Value;
/// use nurt_types::single_item;
///
/// let held = Value::List(vec![Value::Text("tag".to_owned())]);
/// assert_eq!(single_item(held), Value::Text("tag".to_owned()));
/// let two = Value::List(vec![Value::Int(1), Value::Int(2)]);
/// assert_eq!(single_item(two.clone()), two);
/// ```
/// The example shows the use of `single_item`.
#[must_use]
pub fn single_item(value: Value) -> Value {
    match value {
        Value::List(mut items)
            if items.len() == 1
                && !matches!(
                    items.first(),
                    Some(Value::List(_) | Value::Map(_) | Value::Record(_))
                ) =>
        {
            items.remove(0)
        }
        other => other,
    }
}

/// Reads the field of a list: a numeric name selects an item, any other name is read from every item.
fn list_field(items: &[Value], name: &str) -> Result<Value> {
    if !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()) {
        let item = name
            .parse::<usize>()
            .ok()
            .and_then(|index| items.get(index));
        return Ok(item.cloned().unwrap_or(Value::Null));
    }
    items
        .iter()
        .map(|item| get_field(item, name))
        .collect::<Result<Vec<_>>>()
        .map(Value::List)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
