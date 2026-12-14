// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::formats::json::corpus_tests::model
// Responsibility:   Value model of the JSON corpus edit runs: paths of all values and the expected value after a set, a removal or an addition.
// Dependencies:     indexmap, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-09
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Value model of the JSON corpus edit runs: the paths of all values of a
//! document and the value expected after a set, a removal or an addition.

use indexmap::IndexMap;
use nurt_contracts::keypath::KeySegment;
use nurt_contracts::value::Value;

use super::AddedPaths;

/// Paths of all values in pre-order with their current values.
pub(super) fn collect_paths(
    value: &Value,
    prefix: &mut Vec<KeySegment>,
    out: &mut Vec<(Vec<KeySegment>, Value)>,
) {
    out.push((prefix.clone(), value.clone()));
    match value {
        Value::Map(fields) => {
            for (name, item) in fields {
                prefix.push(KeySegment::Key(name.clone()));
                collect_paths(item, prefix, out);
                prefix.pop();
            }
        }
        Value::List(items) => {
            for (index, item) in items.iter().enumerate() {
                prefix.push(KeySegment::Index(i64::try_from(index).unwrap()));
                collect_paths(item, prefix, out);
                prefix.pop();
            }
        }
        _ => {}
    }
}

/// Returns a value of another kind than `current`: a number for a container, a map for a scalar.
pub(super) fn replacement_of_other_kind(current: &Value) -> Value {
    match current {
        Value::Map(_) | Value::List(_) => Value::Int(-12),
        _ => Value::Map(IndexMap::from([
            ("kind".to_owned(), Value::Text("changed".to_owned())),
            (
                "values".to_owned(),
                Value::List(vec![Value::Bool(true), Value::Null]),
            ),
        ])),
    }
}

/// Returns the child of `value` addressed by `segment`; collected paths always exist.
fn child_mut<'v>(value: &'v mut Value, segment: &KeySegment) -> &'v mut Value {
    match (value, segment) {
        (Value::Map(fields), KeySegment::Key(name)) => fields.get_mut(name).unwrap(),
        (Value::List(items), KeySegment::Index(index)) => {
            &mut items[usize::try_from(*index).unwrap()]
        }
        _ => unreachable!("collected paths follow the value"),
    }
}

/// Returns `model` with the value at `segments` replaced by `value`.
pub(super) fn set_at(model: &Value, segments: &[KeySegment], value: Value) -> Value {
    let mut result = model.clone();
    let mut slot = &mut result;
    for segment in segments {
        slot = child_mut(slot, segment);
    }
    *slot = value;
    result
}

/// Returns `model` without the member or element at `segments`.
pub(super) fn remove_at(model: &Value, segments: &[KeySegment]) -> Value {
    let mut result = model.clone();
    let (last, parents) = segments.split_last().unwrap();
    let mut slot = &mut result;
    for segment in parents {
        slot = child_mut(slot, segment);
    }
    match (slot, last) {
        (Value::Map(fields), KeySegment::Key(name)) => {
            fields.shift_remove(name);
        }
        (Value::List(items), KeySegment::Index(index)) => {
            items.remove(usize::try_from(*index).unwrap());
        }
        _ => unreachable!("collected paths follow the value"),
    }
    result
}

/// Path of a new member or element inside the container at `segments`,
/// and the model after adding `value` there; `None` for scalars.
pub(super) fn add_below(
    model: &Value,
    segments: &[KeySegment],
    value: &Value,
) -> (Option<AddedPaths>, Value) {
    let mut result = model.clone();
    let mut slot = &mut result;
    for segment in segments {
        slot = child_mut(slot, segment);
    }
    let mut added = segments.to_vec();
    let mut reread = segments.to_vec();
    match slot {
        Value::Map(fields) => {
            let name = (0..)
                .map(|n| format!("nurt_added_{n}"))
                .find(|name| !fields.contains_key(name))
                .unwrap();
            fields.insert(name.clone(), value.clone());
            added.push(KeySegment::Key(name.clone()));
            reread.push(KeySegment::Key(name));
        }
        Value::List(items) => {
            reread.push(KeySegment::Index(i64::try_from(items.len()).unwrap()));
            items.push(value.clone());
            added.push(KeySegment::Append);
        }
        _ => return (None, result),
    }
    (Some((added, reread)), result)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
