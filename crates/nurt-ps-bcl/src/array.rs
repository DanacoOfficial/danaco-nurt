// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::array
// Responsibility:   System.Array: static helpers and the members of array values.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Array`.
//!
//! Arrays keep a fixed length: `Resize` replaces the array held by the
//! `[ref]` argument, the other helpers change the elements in place.

use std::cmp::Ordering;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{PsArray, Value, arg};

use crate::base::{BclType, MemberResult, Module, defs};
use crate::collections::{call_bool, call_value};
use crate::util::{arg_null, arg_range, no_overload, plain_i128, set_ref, to_i64, to_usize};

/// Returns the array held by the value or an error when the value is not an array.
fn array_arg(value: &Value) -> Result<&PsArray, RuntimeError> {
    match value {
        Value::Array(array) => Ok(array),
        Value::Null | Value::AutomationNull => Err(arg_null("array")),
        _ => Err(RuntimeError::argument(
            "Object must be an array. (Parameter 'array')",
        )),
    }
}

/// Builds an array with the items and the element type of the given array.
fn same_shape(like: &PsArray, items: Vec<Value>) -> PsArray {
    match &like.element_type {
        Some(t) => PsArray::typed(items, t.clone()),
        None => PsArray::new(items),
    }
}

/// Compares the two values for ordering.
fn order(cx: &mut dyn CallContext, a: &Value, b: &Value) -> Ordering {
    if let (Value::String(x), Value::String(y)) = (a, b) {
        return crate::culture::culture_compare(x, y);
    }
    cx.compare(a, b, true).unwrap_or(Ordering::Equal)
}

/// Reads the range arguments of the call for the array.
fn range_args(
    cx: &mut dyn CallContext,
    array: &PsArray,
    args: &[Value],
) -> Result<(usize, usize), RuntimeError> {
    match args {
        [] => Ok((0, array.len())),
        [index, length] => {
            let i = to_usize(cx, index, "index")?;
            let n = to_usize(cx, length, "length")?;
            if i + n > array.len() {
                return Err(RuntimeError::argument(
                    "Offset and length were out of bounds for the array or count is greater than the number of elements from index to the end of the source collection.",
                ));
            }
            Ok((i, n))
        }
        _ => Err(no_overload("Array", args.len())),
    }
}

/// Copies the range of the source array into the destination.
fn copy_range(
    cx: &mut dyn CallContext,
    src: &PsArray,
    si: usize,
    dst: &PsArray,
    di: usize,
    len: usize,
) -> Result<(), RuntimeError> {
    if si + len > src.len() || di + len > dst.len() {
        return Err(RuntimeError::argument(
            "Source array was not long enough. Check the source index, length, and the array's lower bounds. (Parameter 'sourceArray')",
        ));
    }
    let slice: Vec<Value> = src
        .items
        .read()
        .get(si..si + len)
        .map(<[Value]>::to_vec)
        .unwrap_or_default();
    let mut converted = Vec::with_capacity(len);
    for item in slice {
        converted.push(match &dst.element_type {
            Some(t) => cx.convert(&item, t)?,
            None => item,
        });
    }
    let mut slots = dst.items.write();
    for (i, item) in converted.into_iter().enumerate() {
        if let Some(slot) = slots.get_mut(di + i) {
            *slot = item;
        }
    }
    Ok(())
}

/// `System.Array`.
pub(crate) struct ArrayModule;

impl Module for ArrayModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("empty", 0) => return Ok(Some(Value::array(Vec::new()))),
            ("createinstance", 2) => {
                let Value::Type(t) = &arg(args, 0) else {
                    return Err(arg_null("elementType"));
                };
                let n = to_usize(cx, &arg(args, 1), "length")?;
                let zero = match t.full_name() {
                    "System.String" | "System.Object" => Value::Null,
                    other => cx
                        .convert_to(&Value::Int32(0), other)
                        .unwrap_or(Value::Null),
                };
                let items = vec![zero; n];
                return Ok(Some(Value::Array(PsArray::typed(items, t.clone()))));
            }
            _ => {}
        }
        if args.is_empty() {
            return Ok(None);
        }
        let known = matches!(
            name,
            "reverse"
                | "sort"
                | "indexof"
                | "lastindexof"
                | "copy"
                | "resize"
                | "clear"
                | "exists"
                | "find"
                | "findall"
                | "findindex"
                | "findlast"
                | "findlastindex"
                | "trueforall"
                | "foreach"
                | "binarysearch"
                | "convertall"
                | "fill"
                | "contains"
                | "clone"
        );
        if !known {
            return Ok(None);
        }
        if name == "resize" {
            if args.len() != 2 {
                return Err(no_overload("Resize", args.len()));
            }
            let current = match &arg(args, 0) {
                Value::Reference(r) => r.cell.read().clone(),
                other => other.clone(),
            };
            let n = to_usize(cx, &arg(args, 1), "newSize")?;
            let (mut items, like) = match &current {
                Value::Array(a) => (a.to_vec(), Some(a.clone())),
                Value::Null | Value::AutomationNull => (Vec::new(), None),
                _ => return Err(RuntimeError::argument("Object must be an array.")),
            };
            let filler = match &like {
                Some(a)
                    if a.element_type.as_ref().is_some_and(|t| {
                        t.full_name() != "System.String" && t.full_name() != "System.Object"
                    }) =>
                {
                    match &a.element_type {
                        Some(t) => cx.convert(&Value::Int32(0), t).unwrap_or(Value::Null),
                        None => Value::Null,
                    }
                }
                _ => Value::Null,
            };
            items.resize(n, filler);
            let resized = match &like {
                Some(a) => Value::Array(same_shape(a, items)),
                None => Value::array(items),
            };
            set_ref(&arg(args, 0), resized);
            return Ok(Some(Value::AutomationNull));
        }
        let _array = array_arg(&arg(args, 0))?.clone();
        match (name, args.len()) {
            ("reverse", 1 | 3) | ("sort", 1..=4) => array_static_call_reverse(name, args, cx),
            ("indexof" | "lastindexof", 2..=4) | ("contains", 2) => {
                array_static_call_indexof(name, args, cx)
            }
            ("copy", 3) | ("copy", 5) | ("clear", 3) | ("fill", 2) => {
                array_static_call_copy(name, args, cx)
            }
            ("exists" | "trueforall", 2) | ("find" | "findlast", 2) | ("findall", 2) => {
                array_static_call_exists(name, args, cx)
            }
            ("findindex" | "findlastindex", 2) | ("foreach", 2) | ("convertall", 2) => {
                array_static_call_findindex(name, args, cx)
            }
            ("binarysearch", 2) | ("clone", 1) => array_static_call_binarysearch(name, args, cx),
            _ => Err(no_overload(name, args.len())),
        }
    }

    /// Returns the value of the property of the target.
    fn prop(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Value::Array(array) = target else {
            return Ok(None);
        };
        Ok(Some(match name {
            "length" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(array.len())),
            "longlength" => Value::Int64(num_traits::AsPrimitive::<i64>::as_(array.len())),
            "rank" => Value::Int32(1),
            "isfixedsize" => Value::Bool(true),
            "isreadonly" | "issynchronized" => Value::Bool(false),
            "syncroot" => target.clone(),
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the target.
    fn call(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Value::Array(array) = target else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getvalue", 1) => {
                let i = to_i64(cx, &arg(args, 0))?;
                match usize::try_from(i)
                    .ok()
                    .and_then(|i| array.items.read().get(i).cloned())
                {
                    Some(v) => Ok(Some(v)),
                    None => Err(RuntimeError::new(
                        "System.IndexOutOfRangeException",
                        "Index was outside the bounds of the array.",
                    )),
                }
            }
            ("setvalue", 2) => {
                let i = to_usize(cx, &arg(args, 1), "index")?;
                let v = match &array.element_type {
                    Some(t) => cx.convert(&arg(args, 0), t)?,
                    None => arg(args, 0),
                };
                let mut slots = array.items.write();
                match slots.get_mut(i) {
                    Some(slot) => {
                        *slot = v;
                        Ok(Some(Value::AutomationNull))
                    }
                    None => Err(RuntimeError::new(
                        "System.IndexOutOfRangeException",
                        "Index was outside the bounds of the array.",
                    )),
                }
            }
            ("getlength", 1) => {
                if to_i64(cx, &arg(args, 0))? != 0 {
                    return Err(RuntimeError::new(
                        "System.IndexOutOfRangeException",
                        "Index was outside the bounds of the array.",
                    ));
                }
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    array.len(),
                ))))
            }
            ("getlowerbound", 1) => Ok(Some(Value::Int32(0))),
            ("getupperbound", 1) => Ok(Some(Value::Int32(
                num_traits::AsPrimitive::<i32>::as_(array.len()) - 1,
            ))),
            ("clone", 0) => Ok(Some(Value::Array(same_shape(array, array.to_vec())))),
            ("getenumerator", 0) => Ok(Some(Value::array(array.to_vec()))),
            ("contains", 1) => {
                for item in array.to_vec() {
                    if cx.equals(&item, &arg(args, 0), true) {
                        return Ok(Some(Value::Bool(true)));
                    }
                }
                Ok(Some(Value::Bool(false)))
            }
            ("indexof", 1) => {
                for (i, item) in array.to_vec().iter().enumerate() {
                    if cx.equals(item, &arg(args, 0), true) {
                        return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(i))));
                    }
                }
                Ok(Some(Value::Int32(-1)))
            }
            ("copyto", 2) => {
                let dst = array_arg(&arg(args, 0))?.clone();
                let start = to_usize(cx, &arg(args, 1), "index")?;
                let len = array.len();
                if start > dst.len() || start + len > dst.len() {
                    return Err(arg_range("index"));
                }
                copy_range(cx, array, 0, &dst, start, len)?;
                Ok(Some(Value::AutomationNull))
            }
            ("initialize", 0) => Ok(Some(Value::AutomationNull)),
            _ => Ok(None),
        }
    }

    /// Returns whether the value is an instance of the type.
    fn is_instance(&self, _ty: &BclType, value: &Value) -> Option<bool> {
        Some(matches!(value, Value::Array(_)))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "BinarySearch",
                    "int BinarySearch(array array, System.Object value)",
                ),
                ("Clear", "void Clear(array array, int index, int length)"),
                (
                    "ConvertAll",
                    "TOutput[] ConvertAll(TInput[] array, System.Converter converter)",
                ),
                (
                    "Copy",
                    "void Copy(array sourceArray, array destinationArray, int length), void Copy(array sourceArray, int sourceIndex, array destinationArray, int destinationIndex, int length)",
                ),
                (
                    "CreateInstance",
                    "array CreateInstance(type elementType, int length)",
                ),
                ("Empty", "T[] Empty()"),
                ("Exists", "bool Exists(T[] array, System.Predicate match)"),
                ("Fill", "void Fill(T[] array, T value)"),
                ("Find", "T Find(T[] array, System.Predicate match)"),
                ("FindAll", "T[] FindAll(T[] array, System.Predicate match)"),
                (
                    "FindIndex",
                    "int FindIndex(T[] array, System.Predicate match)",
                ),
                ("FindLast", "T FindLast(T[] array, System.Predicate match)"),
                (
                    "FindLastIndex",
                    "int FindLastIndex(T[] array, System.Predicate match)",
                ),
                ("ForEach", "void ForEach(T[] array, System.Action action)"),
                (
                    "IndexOf",
                    "int IndexOf(array array, System.Object value), int IndexOf(array array, System.Object value, int startIndex)",
                ),
                (
                    "LastIndexOf",
                    "int LastIndexOf(array array, System.Object value)",
                ),
                ("Resize", "void Resize([ref] T[] array, int newSize)"),
                (
                    "Reverse",
                    "void Reverse(array array), void Reverse(array array, int index, int length)",
                ),
                (
                    "Sort",
                    "void Sort(array array), void Sort(array array, System.Comparison comparison)",
                ),
                (
                    "TrueForAll",
                    "bool TrueForAll(T[] array, System.Predicate match)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("IsFixedSize", "bool IsFixedSize {get;}"),
                ("IsReadOnly", "bool IsReadOnly {get;}"),
                ("IsSynchronized", "bool IsSynchronized {get;}"),
                ("Length", "int Length {get;}"),
                ("LongLength", "long LongLength {get;}"),
                ("Rank", "int Rank {get;}"),
                ("SyncRoot", "System.Object SyncRoot {get;}"),
                ("Clone", "System.Object Clone()"),
                ("CopyTo", "void CopyTo(array array, int index)"),
                ("Equals", "bool Equals(System.Object obj)"),
                (
                    "GetEnumerator",
                    "System.Collections.IEnumerator GetEnumerator()",
                ),
                ("GetLength", "int GetLength(int dimension)"),
                ("GetLowerBound", "int GetLowerBound(int dimension)"),
                ("GetUpperBound", "int GetUpperBound(int dimension)"),
                ("GetValue", "System.Object GetValue(int index)"),
                ("Initialize", "void Initialize()"),
                ("SetValue", "void SetValue(System.Object value, int index)"),
            ],
            false,
        )
    }
}

/// Handles the members of `array_static_call` from `reverse` onward that belong to this group.
fn array_static_call_reverse(name: &str, args: &[Value], cx: &mut dyn CallContext) -> MemberResult {
    let array = array_arg(&arg(args, 0))?.clone();
    match (name, args.len()) {
        ("reverse", 1 | 3) => {
            let (i, n) = range_args(cx, &array, args.get(1..).unwrap_or_default())?;
            if let Some(part) = array.items.write().get_mut(i..i + n) {
                part.reverse();
            }
            Ok(Some(Value::AutomationNull))
        }
        ("sort", 1..=4) => {
            let comparison = args
                .get(1)
                .filter(|a| matches!(a, Value::ScriptBlock(_)))
                .cloned();
            let mut items = array.to_vec();
            let mut failure: Option<RuntimeError> = None;
            items.sort_by(|a, b| match &comparison {
                Some(c) => match call_value(cx, c, vec![a.clone(), b.clone()]) {
                    Ok(v) => match plain_i128(&v) {
                        Some(n) if n < 0 => Ordering::Less,
                        Some(n) if n > 0 => Ordering::Greater,
                        _ => Ordering::Equal,
                    },
                    Err(e) => {
                        failure = Some(e);
                        Ordering::Equal
                    }
                },
                None => order(cx, a, b),
            });
            if let Some(e) = failure {
                return Err(e);
            }
            *array.items.write() = items;
            Ok(Some(Value::AutomationNull))
        }
        _ => Ok(None),
    }
}

/// Handles the members of `array_static_call` from `indexof` onward that belong to this group.
fn array_static_call_indexof(name: &str, args: &[Value], cx: &mut dyn CallContext) -> MemberResult {
    let array = array_arg(&arg(args, 0))?.clone();
    match (name, args.len()) {
        ("indexof" | "lastindexof", 2..=4) => {
            let items = array.to_vec();
            let start = if args.len() >= 3 {
                to_usize(cx, &arg(args, 2), "startIndex")?
            } else {
                0
            };
            let found = if name == "indexof" {
                let mut hit = None;
                for (i, item) in items.iter().enumerate().skip(start) {
                    if cx.equals(item, &arg(args, 1), true) {
                        hit = Some(i);
                        break;
                    }
                }
                hit
            } else {
                let mut hit = None;
                for (i, item) in items.iter().enumerate().rev() {
                    if cx.equals(item, &arg(args, 1), true) {
                        hit = Some(i);
                        break;
                    }
                }
                hit
            };
            Ok(Some(Value::Int32(
                found.map_or(-1, num_traits::AsPrimitive::<i32>::as_),
            )))
        }
        ("contains", 2) => {
            let items = array.to_vec();
            for item in &items {
                if cx.equals(item, &arg(args, 1), true) {
                    return Ok(Some(Value::Bool(true)));
                }
            }
            Ok(Some(Value::Bool(false)))
        }
        _ => Ok(None),
    }
}

/// Handles the members of `array_static_call` from `copy` onward that belong to this group.
fn array_static_call_copy(name: &str, args: &[Value], cx: &mut dyn CallContext) -> MemberResult {
    let array = array_arg(&arg(args, 0))?.clone();
    match (name, args.len()) {
        ("copy", 3) => {
            let dst = array_arg(&arg(args, 1))?.clone();
            let len = to_usize(cx, &arg(args, 2), "length")?;
            copy_range(cx, &array, 0, &dst, 0, len)?;
            Ok(Some(Value::AutomationNull))
        }
        ("copy", 5) => {
            let si = to_usize(cx, &arg(args, 1), "sourceIndex")?;
            let dst = array_arg(&arg(args, 2))?.clone();
            let di = to_usize(cx, &arg(args, 3), "destinationIndex")?;
            let len = to_usize(cx, &arg(args, 4), "length")?;
            copy_range(cx, &array, si, &dst, di, len)?;
            Ok(Some(Value::AutomationNull))
        }
        ("clear", 3) => {
            let (i, n) = range_args(cx, &array, args.get(1..).unwrap_or_default())?;
            let zero = match &array.element_type {
                Some(t) if !matches!(t.full_name(), "System.String" | "System.Object") => {
                    cx.convert(&Value::Int32(0), t).unwrap_or(Value::Null)
                }
                _ => Value::Null,
            };
            let mut slots = array.items.write();
            if let Some(part) = slots.get_mut(i..i + n) {
                for slot in part {
                    *slot = zero.clone();
                }
            }
            Ok(Some(Value::AutomationNull))
        }
        ("fill", 2) => {
            let mut slots = array.items.write();
            for slot in slots.iter_mut() {
                *slot = arg(args, 1);
            }
            Ok(Some(Value::AutomationNull))
        }
        _ => Ok(None),
    }
}

/// Handles the members of `array_static_call` from `exists` onward that belong to this group.
fn array_static_call_exists(name: &str, args: &[Value], cx: &mut dyn CallContext) -> MemberResult {
    let array = array_arg(&arg(args, 0))?.clone();
    match (name, args.len()) {
        ("exists" | "trueforall", 2) => {
            for item in array.to_vec() {
                let hit = call_bool(cx, &arg(args, 1), vec![item])?;
                if name == "exists" && hit {
                    return Ok(Some(Value::Bool(true)));
                }
                if name == "trueforall" && !hit {
                    return Ok(Some(Value::Bool(false)));
                }
            }
            Ok(Some(Value::Bool(name == "trueforall")))
        }
        ("find" | "findlast", 2) => {
            let mut items = array.to_vec();
            if name == "findlast" {
                items.reverse();
            }
            for item in items {
                if call_bool(cx, &arg(args, 1), vec![item.clone()])? {
                    return Ok(Some(item));
                }
            }
            Ok(Some(Value::Null))
        }
        ("findall", 2) => {
            let mut hits = Vec::new();
            for item in array.to_vec() {
                if call_bool(cx, &arg(args, 1), vec![item.clone()])? {
                    hits.push(item);
                }
            }
            Ok(Some(Value::Array(same_shape(&array, hits))))
        }
        _ => Ok(None),
    }
}

/// Handles the members of `array_static_call` from `findindex` onward that belong to this group.
fn array_static_call_findindex(
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let array = array_arg(&arg(args, 0))?.clone();
    match (name, args.len()) {
        ("findindex" | "findlastindex", 2) => {
            let items = array.to_vec();
            let mut idx: Vec<usize> = (0..items.len()).collect();
            if name == "findlastindex" {
                idx.reverse();
            }
            for i in idx {
                let Some(item) = items.get(i) else {
                    continue;
                };
                if call_bool(cx, &arg(args, 1), vec![item.clone()])? {
                    return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(i))));
                }
            }
            Ok(Some(Value::Int32(-1)))
        }
        ("foreach", 2) => {
            for item in array.to_vec() {
                call_value(cx, &arg(args, 1), vec![item])?;
            }
            Ok(Some(Value::AutomationNull))
        }
        ("convertall", 2) => {
            let mut out = Vec::new();
            for item in array.to_vec() {
                out.push(call_value(cx, &arg(args, 1), vec![item])?);
            }
            Ok(Some(Value::array(out)))
        }
        _ => Ok(None),
    }
}

/// Handles the members of `array_static_call` from `binarysearch` onward that belong to this group.
fn array_static_call_binarysearch(
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let array = array_arg(&arg(args, 0))?.clone();
    match (name, args.len()) {
        ("binarysearch", 2) => {
            let items = array.to_vec();
            let (mut lo, mut hi) = (0i64, num_traits::AsPrimitive::<i64>::as_(items.len()) - 1);
            while lo <= hi {
                let mid = (lo + hi) / 2;
                let Some(probe) = items.get(num_traits::AsPrimitive::<usize>::as_(mid)) else {
                    break;
                };
                match order(cx, probe, &arg(args, 1)) {
                    Ordering::Equal => {
                        return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(mid))));
                    }
                    Ordering::Less => lo = mid + 1,
                    Ordering::Greater => hi = mid - 1,
                }
            }
            Ok(Some(Value::Int32(!num_traits::AsPrimitive::<i32>::as_(lo))))
        }
        ("clone", 1) => Ok(Some(Value::Array(same_shape(&array, array.to_vec())))),
        _ => Ok(None),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
