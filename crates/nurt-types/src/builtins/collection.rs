// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::builtins::collection
// Responsibility:   Functions of lists of scalars: sum, sort, reverse and the item at a position.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Functions of lists of scalars: `sum`, `sort`, `reverse` and `at`.
//!
//! The commands `sort` and `summarize` work on records; these functions work
//! on a list that an expression holds. A `null` list gives `null`.

use nurt_contracts::error::Result;
use nurt_contracts::value::Value;

use super::{Args, context};
use crate::access::single_value;
use crate::arith::MAX_INT;
use crate::compare::{comparable, compare};
use crate::errors::{invalid_argument, overflow, type_error};

/// Calls the collection function `name`; `None` when `name` is not one of
/// them.
pub(super) fn call(name: &str, args: &Args) -> Option<Result<Value>> {
    let result = match name {
        "sum" => sum(args),
        "sort" => sort(args),
        "reverse" => reverse(args),
        "at" => at(args),
        _ => return None,
    };
    Some(result)
}

/// The items of the list argument; `None` for `null`.
fn items(function: &str, args: &Args) -> Result<Option<Vec<Value>>> {
    match single_value(args.get(0).clone()) {
        Value::Null => Ok(None),
        Value::List(items) => Ok(Some(items.into_iter().map(single_value).collect())),
        other => Err(type_error(&context(function), &["list"], &other)),
    }
}

/// `sum(list)`: the sum of integers is an `int`, the sum of numbers a
/// `number`; the sum of an empty list is `0`.
fn sum(args: &Args) -> Result<Value> {
    args.exactly("sum", 1)?;
    let Some(items) = items("sum", args)? else {
        return Ok(Value::Null);
    };
    let mut whole: i64 = 0;
    let mut fraction: Option<f64> = None;
    for item in &items {
        match (item, fraction) {
            (Value::Int(int), None) => {
                whole = whole
                    .checked_add(*int)
                    .ok_or_else(|| overflow("`sum`", "int"))?;
            }
            (Value::Int(int), Some(total)) => fraction = Some(total + *int as f64),
            (Value::Number(number), None) => fraction = Some(whole as f64 + number),
            (Value::Number(number), Some(total)) => fraction = Some(total + number),
            (other, _) => {
                return Err(type_error(&context("sum"), &["int", "number"], other));
            }
        }
    }
    match fraction {
        Some(total) => Ok(Value::Number(total)),
        None if (-MAX_INT..=MAX_INT).contains(&whole) => Ok(Value::Int(whole)),
        None => Err(overflow("`sum`", "int")),
    }
}

/// `sort(list)` and `sort(list, "desc")`: the items in ascending or
/// descending order; the items are of one family (numbers, texts, instants…).
fn sort(args: &Args) -> Result<Value> {
    args.between("sort", 1, 2)?;
    let descending = match args.values.get(1) {
        None => false,
        Some(Value::Text(order) | Value::Enum(order)) => match order.as_str() {
            "asc" => false,
            "desc" => true,
            _ => {
                return Err(invalid_argument("sort", "the order is \"asc\" or \"desc\""));
            }
        },
        Some(other) => return Err(type_error(&context("sort"), &["text"], other)),
    };
    let Some(mut items) = items("sort", args)? else {
        return Ok(Value::Null);
    };
    if let Some(first) = items.first()
        && let Some(odd) = items.iter().find(|item| !comparable(first, item))
    {
        return Err(type_error(&context("sort"), &[first.type_name()], odd));
    }
    items.sort_by(compare);
    if descending {
        items.reverse();
    }
    Ok(Value::List(items))
}

/// `reverse(list)`: the items in the opposite order.
fn reverse(args: &Args) -> Result<Value> {
    args.exactly("reverse", 1)?;
    Ok(match items("reverse", args)? {
        Some(mut items) => {
            items.reverse();
            Value::List(items)
        }
        None => Value::Null,
    })
}

/// `at(list, index)`: the item at a position counted from 0, from the end
/// when negative; `null` outside the list. This is `xs[0]`. With a text key,
/// `at(map, key)` is the value under the key (see [`by_key`]).
fn at(args: &Args) -> Result<Value> {
    args.exactly("at", 2)?;
    if let Value::Text(key) = args.get(1) {
        return by_key(key, args.get(0).clone());
    }
    let Value::Int(index) = args.get(1) else {
        return Err(type_error(&context("at"), &["int"], args.get(1)));
    };
    let Some(items) = items("at", args)? else {
        return Ok(Value::Null);
    };
    let length = i64::try_from(items.len()).unwrap_or(i64::MAX);
    let position = if *index < 0 { length + index } else { *index };
    Ok(usize::try_from(position)
        .ok()
        .and_then(|position| items.get(position).cloned())
        .unwrap_or(Value::Null))
}

/// `at(map, key)`: the value under a key of a map, or the field of a record,
/// `null` when absent; this is `headers["content-type"]`, the way to a key
/// that is not a name (a hyphen in an expression is a subtraction). A list of
/// exactly one record, the result of a `let`, is that record.
fn by_key(key: &str, of: Value) -> Result<Value> {
    let of = match of {
        Value::List(mut items)
            if items.len() == 1 && matches!(items.first(), Some(Value::Record(_))) =>
        {
            items.pop().unwrap_or(Value::Null)
        }
        other => other,
    };
    match of {
        Value::Null => Ok(Value::Null),
        Value::Map(fields) => Ok(fields.get(key).cloned().unwrap_or(Value::Null)),
        Value::Record(record) => Ok(record.get(key).cloned().unwrap_or(Value::Null)),
        other => Err(type_error(&context("at"), &["map", "record"], &other)),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
