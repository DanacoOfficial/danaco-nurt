// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::linq
// Responsibility:   System.Linq.Enumerable called statically with script block delegates.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Linq.Enumerable`.
//!
//! Every method evaluates eagerly and returns an array. A delegate argument
//! is a script block that receives the element (and, for `Where` and
//! `Select`, optionally the index) as arguments.

use std::cmp::Ordering;
use std::collections::HashSet;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{HashKey, Value, arg};
use rust_decimal::Decimal;

use crate::base::{BclType, MemberResult, Module, defs, make_generic, type_ref};
use crate::collections::{call_bool, call_value};
use crate::util::{
    arg_null, arg_range, no_overload, to_f64, to_i64, to_usize, typed_array, value_list,
};

/// Returns the items of the source value.
fn source_of(cx: &mut dyn CallContext, value: &Value) -> Result<Vec<Value>, RuntimeError> {
    if value.is_null() {
        return Err(arg_null("source"));
    }
    Ok(value_list(cx, value))
}

/// Builds the error that reports that nothing matches.
fn no_match(what: &str) -> RuntimeError {
    RuntimeError::invalid_operation(what)
}

/// Compares the two values for ordering.
fn compare(cx: &mut dyn CallContext, a: &Value, b: &Value) -> Ordering {
    if let (Value::String(x), Value::String(y)) = (a, b) {
        return crate::culture::culture_compare(x, y);
    }
    cx.compare(a, b, true).unwrap_or(Ordering::Equal)
}

/// Calls the delegate with the item and its index.
fn call_with_index(
    cx: &mut dyn CallContext,
    delegate: &Value,
    item: &Value,
    index: usize,
) -> Result<Value, RuntimeError> {
    let _ = index;
    call_value(cx, delegate, vec![item.clone()])
}

/// Builds the list value from the items.
fn list_of(items: Vec<Value>) -> Result<Value, RuntimeError> {
    let object = type_ref("System.Object")
        .ok_or_else(|| RuntimeError::dotnet_unavailable("System.Object"))?;
    make_generic(
        "System.Collections.Generic.List`1",
        &[object],
        crate::collections::list_state(items),
    )
}

/// Returns the total of the numeric items.
fn numeric_total(cx: &mut dyn CallContext, items: &[Value]) -> Result<Value, RuntimeError> {
    if items.is_empty() {
        return Ok(Value::Int32(0));
    }
    if items.iter().any(|v| matches!(v, Value::Decimal(_))) {
        let mut total = Decimal::ZERO;
        for v in items {
            total += crate::util::to_decimal(cx, v)?;
        }
        return Ok(Value::Decimal(total));
    }
    if items
        .iter()
        .any(|v| matches!(v, Value::Double(_) | Value::Single(_)))
    {
        let mut total = 0.0;
        for v in items {
            total += to_f64(cx, v)?;
        }
        return Ok(Value::Double(total));
    }
    let mut total: i128 = 0;
    for v in items {
        total += i128::from(to_i64(cx, v)?);
    }
    if items.iter().all(|v| matches!(v, Value::Int32(_))) {
        return i32::try_from(total).map(Value::Int32).map_err(|_| {
            RuntimeError::new(
                "System.OverflowException",
                "Arithmetic operation resulted in an overflow.",
            )
        });
    }
    i64::try_from(total).map(Value::Int64).map_err(|_| {
        RuntimeError::new(
            "System.OverflowException",
            "Arithmetic operation resulted in an overflow.",
        )
    })
}

/// Returns the items with their keys computed by the selector.
fn keyed(
    cx: &mut dyn CallContext,
    items: &[Value],
    selector: Option<&Value>,
) -> Result<Vec<(Value, Value)>, RuntimeError> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let key = match selector {
            Some(s) => call_value(cx, s, vec![item.clone()])?,
            None => item.clone(),
        };
        out.push((key, item.clone()));
    }
    Ok(out)
}

/// Returns the items sorted by the keys that the selector computes.
fn sorted(
    cx: &mut dyn CallContext,
    items: &[Value],
    selector: Option<&Value>,
    descending: bool,
) -> Result<Vec<Value>, RuntimeError> {
    let mut pairs = keyed(cx, items, selector)?;
    pairs.sort_by(|a, b| {
        let order = compare(cx, &a.0, &b.0);
        if descending { order.reverse() } else { order }
    });
    Ok(pairs.into_iter().map(|(_, v)| v).collect())
}

/// Returns the distinct items in their original order.
fn distinct(items: Vec<Value>) -> Vec<Value> {
    let mut seen: HashSet<HashKey> = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if seen.insert(HashKey::from_value(&item, true)) {
            out.push(item);
        }
    }
    out
}

/// `System.Linq.Enumerable`.
pub(crate) struct EnumerableModule;

impl Module for EnumerableModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let argc = args.len();
        match (name, argc) {
            ("range", 2) => {
                let (start, count) = (to_i64(cx, &arg(args, 0))?, to_i64(cx, &arg(args, 1))?);
                if count < 0
                    || start
                        .checked_add(count - 1)
                        .is_none_or(|e| e > i64::from(i32::MAX))
                {
                    return Err(arg_range("count"));
                }
                let items: Vec<Value> = (0..count)
                    .map(|i| Value::Int32(num_traits::AsPrimitive::<i32>::as_(start + i)))
                    .collect();
                return Ok(Some(typed_array(cx, "System.Int32", items)));
            }
            ("repeat", 2) => {
                let count = to_usize(cx, &arg(args, 1), "count")?;
                return Ok(Some(Value::array(vec![arg(args, 0); count])));
            }
            ("empty", 0) => return Ok(Some(Value::array(Vec::new()))),
            _ => {}
        }
        if argc == 0 {
            return Ok(None);
        }
        let known = is_known_member(name);
        if !known {
            return Ok(None);
        }
        let mut items = source_of(cx, &arg(args, 0))?;
        for group in LINQ_GROUPS {
            match group(cx, name, args, items)? {
                Ok(value) => return Ok(value),
                Err(unused) => items = unused,
            }
        }
        Err(no_overload(name, argc))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Aggregate",
                    "TSource Aggregate(IEnumerable source, System.Func func)",
                ),
                ("All", "bool All(IEnumerable source, System.Func predicate)"),
                (
                    "Any",
                    "bool Any(IEnumerable source), bool Any(IEnumerable source, System.Func predicate)",
                ),
                (
                    "Append",
                    "IEnumerable Append(IEnumerable source, TSource element)",
                ),
                ("Average", "double Average(IEnumerable source)"),
                ("Chunk", "IEnumerable Chunk(IEnumerable source, int size)"),
                (
                    "Concat",
                    "IEnumerable Concat(IEnumerable first, IEnumerable second)",
                ),
                (
                    "Contains",
                    "bool Contains(IEnumerable source, TSource value)",
                ),
                (
                    "Count",
                    "int Count(IEnumerable source), int Count(IEnumerable source, System.Func predicate)",
                ),
                (
                    "DefaultIfEmpty",
                    "IEnumerable DefaultIfEmpty(IEnumerable source)",
                ),
                ("Distinct", "IEnumerable Distinct(IEnumerable source)"),
                (
                    "ElementAt",
                    "TSource ElementAt(IEnumerable source, int index)",
                ),
                (
                    "ElementAtOrDefault",
                    "TSource ElementAtOrDefault(IEnumerable source, int index)",
                ),
                ("Empty", "IEnumerable Empty()"),
                (
                    "Except",
                    "IEnumerable Except(IEnumerable first, IEnumerable second)",
                ),
                (
                    "First",
                    "TSource First(IEnumerable source), TSource First(IEnumerable source, System.Func predicate)",
                ),
                (
                    "FirstOrDefault",
                    "TSource FirstOrDefault(IEnumerable source), TSource FirstOrDefault(IEnumerable source, System.Func predicate)",
                ),
                (
                    "Intersect",
                    "IEnumerable Intersect(IEnumerable first, IEnumerable second)",
                ),
                (
                    "Last",
                    "TSource Last(IEnumerable source), TSource Last(IEnumerable source, System.Func predicate)",
                ),
                ("LastOrDefault", "TSource LastOrDefault(IEnumerable source)"),
                ("Max", "TSource Max(IEnumerable source)"),
                ("Min", "TSource Min(IEnumerable source)"),
                (
                    "OrderBy",
                    "IEnumerable OrderBy(IEnumerable source, System.Func keySelector)",
                ),
                (
                    "OrderByDescending",
                    "IEnumerable OrderByDescending(IEnumerable source, System.Func keySelector)",
                ),
                (
                    "Prepend",
                    "IEnumerable Prepend(IEnumerable source, TSource element)",
                ),
                ("Range", "IEnumerable[int] Range(int start, int count)"),
                ("Repeat", "IEnumerable Repeat(TResult element, int count)"),
                ("Reverse", "IEnumerable Reverse(IEnumerable source)"),
                (
                    "Select",
                    "IEnumerable Select(IEnumerable source, System.Func selector)",
                ),
                (
                    "SelectMany",
                    "IEnumerable SelectMany(IEnumerable source, System.Func selector)",
                ),
                (
                    "SequenceEqual",
                    "bool SequenceEqual(IEnumerable first, IEnumerable second)",
                ),
                ("Single", "TSource Single(IEnumerable source)"),
                ("Skip", "IEnumerable Skip(IEnumerable source, int count)"),
                (
                    "SkipWhile",
                    "IEnumerable SkipWhile(IEnumerable source, System.Func predicate)",
                ),
                (
                    "Sum",
                    "int Sum(IEnumerable source), double Sum(IEnumerable source)",
                ),
                ("Take", "IEnumerable Take(IEnumerable source, int count)"),
                (
                    "TakeWhile",
                    "IEnumerable TakeWhile(IEnumerable source, System.Func predicate)",
                ),
                ("ToArray", "TSource[] ToArray(IEnumerable source)"),
                (
                    "ToDictionary",
                    "Dictionary ToDictionary(IEnumerable source, System.Func keySelector)",
                ),
                ("ToHashSet", "HashSet ToHashSet(IEnumerable source)"),
                ("ToList", "List ToList(IEnumerable source)"),
                (
                    "Union",
                    "IEnumerable Union(IEnumerable first, IEnumerable second)",
                ),
                (
                    "Where",
                    "IEnumerable Where(IEnumerable source, System.Func predicate)",
                ),
                (
                    "Zip",
                    "IEnumerable Zip(IEnumerable first, IEnumerable second)",
                ),
            ],
            true,
        )
    }
}

/// Handles the members of `linq` from `where` onward that belong to this group.
fn linq_where(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("where", 2) => {
            let mut out = Vec::new();
            for (i, item) in items.iter().enumerate() {
                let verdict = call_with_index(cx, &arg(args, 1), item, i)?;
                if cx.to_bool(&verdict) {
                    out.push(item.clone());
                }
            }
            Value::array(out)
        }
        ("select", 2) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                out.push(call_with_index(cx, &arg(args, 1), item, i)?);
            }
            Value::array(out)
        }
        ("selectmany", 2) => {
            let mut out = Vec::new();
            for item in &items {
                let inner = call_value(cx, &arg(args, 1), vec![item.clone()])?;
                out.extend(value_list(cx, &inner));
            }
            Value::array(out)
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `first` onward that belong to this group.
fn linq_first(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let delegate = args.get(1);
    let result: Value = match (name, argc) {
        (
            "first" | "firstordefault" | "last" | "lastordefault" | "single" | "singleordefault",
            1 | 2,
        ) => {
            let mut matched = Vec::new();
            for item in &items {
                let keep = match delegate {
                    Some(d) => call_bool(cx, d, vec![item.clone()])?,
                    None => true,
                };
                if keep {
                    matched.push(item.clone());
                }
            }
            let or_default = name.ends_with("ordefault");
            let base = name.trim_end_matches("ordefault");
            match (base, matched.as_slice()) {
                (_, []) if or_default => Value::Null,
                (_, []) => {
                    return Err(no_match(if delegate.is_some() {
                        "Sequence contains no matching element"
                    } else {
                        "Sequence contains no elements"
                    }));
                }
                ("first", [first, ..]) => first.clone(),
                ("last", [.., last]) => last.clone(),
                (_, [only]) => only.clone(),
                _ => return Err(no_match("Sequence contains more than one matching element")),
            }
        }
        ("count" | "longcount", 1) => {
            if name == "count" {
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(items.len()))
            } else {
                Value::Int64(num_traits::AsPrimitive::<i64>::as_(items.len()))
            }
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `count` onward that belong to this group.
fn linq_count(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("count" | "longcount", 2) => {
            let mut n = 0i64;
            for item in &items {
                if call_bool(cx, &arg(args, 1), vec![item.clone()])? {
                    n += 1;
                }
            }
            if name == "count" {
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(n))
            } else {
                Value::Int64(n)
            }
        }
        ("any", 1) => Value::Bool(!items.is_empty()),
        ("any", 2) => {
            for item in &items {
                if call_bool(cx, &arg(args, 1), vec![item.clone()])? {
                    return Ok(Ok(Some(Value::Bool(true))));
                }
            }
            Value::Bool(false)
        }
        ("all", 2) => {
            for item in &items {
                if !call_bool(cx, &arg(args, 1), vec![item.clone()])? {
                    return Ok(Ok(Some(Value::Bool(false))));
                }
            }
            Value::Bool(true)
        }
        ("toarray" | "asenumerable" | "cast" | "oftype", 1) => Value::array(items),
        ("tolist", 1) => list_of(items)?,
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `tohashset` onward that belong to this group.
fn linq_tohashset(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("tohashset", 1) => {
            let object = type_ref("System.Object")
                .ok_or_else(|| RuntimeError::dotnet_unavailable("System.Object"))?;
            let unique = distinct(items);
            make_generic(
                "System.Collections.Generic.HashSet`1",
                &[object],
                crate::collections::set_state(unique),
            )?
        }
        ("todictionary", 2 | 3) => {
            let object = type_ref("System.Object")
                .ok_or_else(|| RuntimeError::dotnet_unavailable("System.Object"))?;
            let mut pairs = Vec::with_capacity(items.len());
            for item in &items {
                let key = call_value(cx, &arg(args, 1), vec![item.clone()])?;
                let value = if argc == 3 {
                    call_value(cx, &arg(args, 2), vec![item.clone()])?
                } else {
                    item.clone()
                };
                pairs.push((key, value));
            }
            make_generic(
                "System.Collections.Generic.Dictionary`2",
                &[object.clone(), object],
                crate::collections::map_state(pairs),
            )?
        }
        ("distinct", 1) => Value::array(distinct(items)),
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `distinctby` onward that belong to this group.
fn linq_distinctby(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("distinctby", 2) => {
            let mut seen: HashSet<HashKey> = HashSet::new();
            let mut out = Vec::new();
            for item in items {
                let key = call_value(cx, &arg(args, 1), vec![item.clone()])?;
                if seen.insert(HashKey::from_value(&key, true)) {
                    out.push(item);
                }
            }
            Value::array(out)
        }
        ("orderby", 2) => Value::array(sorted(cx, &items, Some(&arg(args, 1)), false)?),
        ("orderbydescending", 2) => Value::array(sorted(cx, &items, Some(&arg(args, 1)), true)?),
        ("order", 1) => Value::array(sorted(cx, &items, None, false)?),
        ("orderdescending", 1) => Value::array(sorted(cx, &items, None, true)?),
        ("sum", 1) => numeric_total(cx, &items)?,
        ("sum", 2) => {
            let mut mapped = Vec::with_capacity(items.len());
            for item in &items {
                mapped.push(call_value(cx, &arg(args, 1), vec![item.clone()])?);
            }
            numeric_total(cx, &mapped)?
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `average` onward that belong to this group.
fn linq_average(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let delegate = args.get(1);
    let result: Value = match (name, argc) {
        ("average", 1 | 2) => {
            let mut mapped = Vec::with_capacity(items.len());
            for item in &items {
                mapped.push(match delegate {
                    Some(d) => call_value(cx, d, vec![item.clone()])?,
                    None => item.clone(),
                });
            }
            if mapped.is_empty() {
                return Err(no_match("Sequence contains no elements"));
            }
            let mut total = 0.0;
            for v in &mapped {
                total += to_f64(cx, v)?;
            }
            Value::Double(total / mapped.len() as f64)
        }
        ("max" | "min", 1 | 2) => {
            let mut mapped = Vec::with_capacity(items.len());
            for item in &items {
                mapped.push(match delegate {
                    Some(d) => call_value(cx, d, vec![item.clone()])?,
                    None => item.clone(),
                });
            }
            let Some(mut best) = mapped.first().cloned() else {
                return Err(no_match("Sequence contains no elements"));
            };
            for v in mapped.iter().skip(1) {
                let order = compare(cx, v, &best);
                if (name == "max" && order == Ordering::Greater)
                    || (name == "min" && order == Ordering::Less)
                {
                    best = v.clone();
                }
            }
            best
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `maxby` onward that belong to this group.
fn linq_maxby(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("maxby" | "minby", 2) => {
            let pairs = keyed(cx, &items, Some(&arg(args, 1)))?;
            let Some(mut best) = pairs.first().cloned() else {
                return Err(no_match("Sequence contains no elements"));
            };
            for p in pairs.iter().skip(1) {
                let order = compare(cx, &p.0, &best.0);
                if (name == "maxby" && order == Ordering::Greater)
                    || (name == "minby" && order == Ordering::Less)
                {
                    best = p.clone();
                }
            }
            best.1
        }
        ("reverse", 1) => {
            let mut r = items;
            r.reverse();
            Value::array(r)
        }
        ("skip", 2) => {
            let n = num_traits::AsPrimitive::<usize>::as_(to_i64(cx, &arg(args, 1))?.max(0));
            Value::array(items.into_iter().skip(n).collect())
        }
        ("take", 2) => {
            let n = num_traits::AsPrimitive::<usize>::as_(to_i64(cx, &arg(args, 1))?.max(0));
            Value::array(items.into_iter().take(n).collect())
        }
        ("skiplast", 2) => {
            let n = num_traits::AsPrimitive::<usize>::as_(to_i64(cx, &arg(args, 1))?.max(0));
            let keep = items.len().saturating_sub(n);
            Value::array(items.into_iter().take(keep).collect())
        }
        ("takelast", 2) => {
            let n = num_traits::AsPrimitive::<usize>::as_(to_i64(cx, &arg(args, 1))?.max(0));
            let skip = items.len().saturating_sub(n);
            Value::array(items.into_iter().skip(skip).collect())
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `skipwhile` onward that belong to this group.
fn linq_skipwhile(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("skipwhile" | "takewhile", 2) => {
            let mut cut = items.len();
            for (i, item) in items.iter().enumerate() {
                if !call_bool(cx, &arg(args, 1), vec![item.clone()])? {
                    cut = i;
                    break;
                }
            }
            if name == "skipwhile" {
                Value::array(items.into_iter().skip(cut).collect())
            } else {
                Value::array(items.into_iter().take(cut).collect())
            }
        }
        ("concat", 2) => {
            let mut all = items;
            all.extend(source_of(cx, &arg(args, 1))?);
            Value::array(all)
        }
        ("append", 2) => {
            let mut all = items;
            all.push(arg(args, 1));
            Value::array(all)
        }
        ("prepend", 2) => {
            let mut all = vec![arg(args, 1)];
            all.extend(items);
            Value::array(all)
        }
        ("union", 2) => {
            let mut all = items;
            all.extend(source_of(cx, &arg(args, 1))?);
            Value::array(distinct(all))
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `intersect` onward that belong to this group.
fn linq_intersect(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("intersect" | "except", 2) => {
            let other: HashSet<HashKey> = source_of(cx, &arg(args, 1))?
                .iter()
                .map(|v| HashKey::from_value(v, true))
                .collect();
            let keep_if_present = name == "intersect";
            let filtered: Vec<Value> = items
                .into_iter()
                .filter(|v| other.contains(&HashKey::from_value(v, true)) == keep_if_present)
                .collect();
            Value::array(distinct(filtered))
        }
        ("zip", 2 | 3) => {
            let second = source_of(cx, &arg(args, 1))?;
            let mut out = Vec::new();
            for (a, b) in items.iter().zip(second.iter()) {
                if argc == 3 {
                    out.push(call_value(cx, &arg(args, 2), vec![a.clone(), b.clone()])?);
                } else {
                    out.push(Value::array(vec![a.clone(), b.clone()]));
                }
            }
            Value::array(out)
        }
        ("contains", 2) => {
            for item in &items {
                if cx.equals(item, &arg(args, 1), true) {
                    return Ok(Ok(Some(Value::Bool(true))));
                }
            }
            Value::Bool(false)
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `sequenceequal` onward that belong to this group.
fn linq_sequenceequal(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("sequenceequal", 2) => {
            let other = source_of(cx, &arg(args, 1))?;
            if other.len() != items.len() {
                return Ok(Ok(Some(Value::Bool(false))));
            }
            for (a, b) in items.iter().zip(other.iter()) {
                if !cx.equals(a, b, true) {
                    return Ok(Ok(Some(Value::Bool(false))));
                }
            }
            Value::Bool(true)
        }
        ("elementat" | "elementatordefault", 2) => {
            let i = to_i64(cx, &arg(args, 1))?;
            match usize::try_from(i).ok().and_then(|i| items.get(i)) {
                Some(v) => v.clone(),
                None if name == "elementatordefault" => Value::Null,
                None => return Err(arg_range("index")),
            }
        }
        ("defaultifempty", 1 | 2) => {
            if items.is_empty() {
                Value::array(vec![args.get(1).cloned().unwrap_or(Value::Null)])
            } else {
                Value::array(items)
            }
        }
        ("aggregate", 2) => {
            let mut iter = items.into_iter();
            let Some(mut acc) = iter.next() else {
                return Err(no_match("Sequence contains no elements"));
            };
            for item in iter {
                acc = call_value(cx, &arg(args, 1), vec![acc, item])?;
            }
            acc
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `linq` from `aggregate` onward that belong to this group.
fn linq_aggregate(
    cx: &mut dyn CallContext,
    name: &str,
    args: &[Value],
    items: Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError> {
    let argc = args.len();
    let result: Value = match (name, argc) {
        ("aggregate", 3) => {
            let mut acc = arg(args, 1);
            for item in items {
                acc = call_value(cx, &arg(args, 2), vec![acc, item])?;
            }
            acc
        }
        ("chunk", 2) => {
            let size = to_usize(cx, &arg(args, 1), "size")?;
            if size == 0 {
                return Err(arg_range("size"));
            }
            Value::array(
                items
                    .chunks(size)
                    .map(|c| Value::array(c.to_vec()))
                    .collect(),
            )
        }
        _ => return Ok(Err(items)),
    };
    Ok(Ok(Some(result)))
}

/// The groups of `linq`, tried in order until one handles the call.
const LINQ_GROUPS: [fn(
    &mut dyn CallContext,
    &str,
    &[Value],
    Vec<Value>,
) -> Result<Result<Option<Value>, Vec<Value>>, RuntimeError>; 11] = [
    linq_where,
    linq_first,
    linq_count,
    linq_tohashset,
    linq_distinctby,
    linq_average,
    linq_maxby,
    linq_skipwhile,
    linq_intersect,
    linq_sequenceequal,
    linq_aggregate,
];

/// Tells whether `name` is a member of `System.Linq.Enumerable` that takes a source sequence as its first argument.
fn is_known_member(name: &str) -> bool {
    matches!(
        name,
        "where"
            | "select"
            | "selectmany"
            | "first"
            | "firstordefault"
            | "last"
            | "lastordefault"
            | "single"
            | "singleordefault"
            | "count"
            | "longcount"
            | "any"
            | "all"
            | "toarray"
            | "tolist"
            | "todictionary"
            | "tohashset"
            | "distinct"
            | "orderby"
            | "orderbydescending"
            | "order"
            | "orderdescending"
            | "sum"
            | "max"
            | "min"
            | "average"
            | "reverse"
            | "skip"
            | "take"
            | "skipwhile"
            | "takewhile"
            | "concat"
            | "union"
            | "intersect"
            | "except"
            | "zip"
            | "contains"
            | "sequenceequal"
            | "elementat"
            | "elementatordefault"
            | "defaultifempty"
            | "aggregate"
            | "cast"
            | "oftype"
            | "append"
            | "prepend"
            | "chunk"
            | "skiplast"
            | "takelast"
            | "distinctby"
            | "maxby"
            | "minby"
            | "asenumerable"
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
