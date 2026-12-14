// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::collections::collection_members
// Responsibility:   Member calls of the list, queue, linked list, set and map types, and the Hashtable and Delegate modules.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Handles the members of `list_call` from `indexof` onward that belong to this group.
pub(super) fn list_call_indexof(
    _obj: &BclObject,
    c: &CollData,
    _ty: &BclType,
    _kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("indexof", 1..=3) => {
            let items = snapshot(c);
            let start = if args.len() >= 2 {
                to_usize(cx, &arg(args, 1), "index")?
            } else {
                0
            };
            let found = items
                .iter()
                .enumerate()
                .skip(start)
                .find(|(_, v)| cx.equals(v, &arg(args, 0), true))
                .map(|(i, _)| i);
            Ok(Some(Value::Int32(
                found.map_or(-1, num_traits::AsPrimitive::<i32>::as_),
            )))
        }
        ("lastindexof", 1) => {
            let items = snapshot(c);
            let found = items
                .iter()
                .rposition(|v| cx.equals(v, &arg(args, 0), true));
            Ok(Some(Value::Int32(
                found.map_or(-1, num_traits::AsPrimitive::<i32>::as_),
            )))
        }
        ("sort", 0 | 1) => {
            let mut items = snapshot(c);
            let comparison = args.first().filter(|a| matches!(a, Value::ScriptBlock(_)));
            sort_items(cx, &mut items, comparison)?;
            with_items(c, |v| *v = items);
            Ok(Some(Value::AutomationNull))
        }
        ("reverse", 0) => {
            with_items(c, |v| v.reverse());
            Ok(Some(Value::AutomationNull))
        }
        ("toarray", 0) => Ok(Some(Value::array(snapshot(c)))),
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `getrange` onward that belong to this group.
pub(super) fn list_call_getrange(
    _obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    _kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("getrange", 2) => {
            let (i, n) = (
                to_usize(cx, &arg(args, 0), "index")?,
                to_usize(cx, &arg(args, 1), "count")?,
            );
            let items = snapshot(c);
            if i + n > items.len() {
                return Err(arg_range("count"));
            }
            let part = items
                .get(i..i + n)
                .map(<[Value]>::to_vec)
                .unwrap_or_default();
            new_coll(ty, Store::Items(part), c.case_sensitive).map(Some)
        }
        ("copyto", 1..=3) => {
            let Value::Array(target) = &arg(args, 0) else {
                return Err(arg_null("array"));
            };
            let start = if args.len() >= 2 {
                to_usize(cx, &arg(args, 1), "arrayIndex")?
            } else {
                0
            };
            let items = snapshot(c);
            let mut slots = target.items.write();
            if start + items.len() > slots.len() {
                return Err(RuntimeError::argument(
                    "Destination array is not long enough to copy all the items in the collection. Check array index and length.",
                ));
            }
            for (slot, item) in slots.iter_mut().skip(start).zip(items) {
                *slot = item;
            }
            Ok(Some(Value::AutomationNull))
        }
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `find` onward that belong to this group.
pub(super) fn list_call_find(
    _obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    _kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("find" | "findlast", 1) => {
            let items = snapshot(c);
            let ordered: Vec<Value> = if name == "findlast" {
                items.into_iter().rev().collect()
            } else {
                items
            };
            for item in ordered {
                if call_bool(cx, &arg(args, 0), vec![item.clone()])? {
                    return Ok(Some(item));
                }
            }
            Ok(Some(Value::Null))
        }
        ("findall", 1) => {
            let items = snapshot(c);
            let mut hits = Vec::new();
            for item in items {
                if call_bool(cx, &arg(args, 0), vec![item.clone()])? {
                    hits.push(item);
                }
            }
            new_coll(ty, Store::Items(hits), c.case_sensitive).map(Some)
        }
        ("findindex" | "findlastindex", 1) => {
            let items = snapshot(c);
            let mut order: Vec<usize> = (0..items.len()).collect();
            if name == "findlastindex" {
                order.reverse();
            }
            for i in order {
                let Some(item) = items.get(i) else {
                    continue;
                };
                if call_bool(cx, &arg(args, 0), vec![item.clone()])? {
                    return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(i))));
                }
            }
            Ok(Some(Value::Int32(-1)))
        }
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `exists` onward that belong to this group.
pub(super) fn list_call_exists(
    _obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    _kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("exists", 1) => {
            for item in snapshot(c) {
                if call_bool(cx, &arg(args, 0), vec![item])? {
                    return Ok(Some(Value::Bool(true)));
                }
            }
            Ok(Some(Value::Bool(false)))
        }
        ("trueforall", 1) => {
            for item in snapshot(c) {
                if !call_bool(cx, &arg(args, 0), vec![item])? {
                    return Ok(Some(Value::Bool(false)));
                }
            }
            Ok(Some(Value::Bool(true)))
        }
        ("foreach", 1) => {
            for item in snapshot(c) {
                call_value(cx, &arg(args, 0), vec![item])?;
            }
            Ok(Some(Value::AutomationNull))
        }
        ("convertall", 1) => {
            let mut converted = Vec::new();
            for item in snapshot(c) {
                converted.push(call_value(cx, &arg(args, 0), vec![item])?);
            }
            new_coll(ty, Store::Items(converted), c.case_sensitive).map(Some)
        }
        ("getenumerator", 0) => Ok(Some(Value::array(snapshot(c)))),
        ("clone", 0) => new_coll(ty, Store::Items(snapshot(c)), c.case_sensitive).map(Some),
        ("trimtosize" | "trimexcess" | "ensurecapacity", _) => Ok(Some(Value::AutomationNull)),
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `binarysearch` onward that belong to this group.
pub(super) fn list_call_binarysearch(
    obj: &BclObject,
    c: &CollData,
    _ty: &BclType,
    _kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let this = obj.this();
    match (name, args.len()) {
        ("binarysearch", 1) => {
            let items = snapshot(c);
            let (mut lo, mut hi) = (0i64, num_traits::AsPrimitive::<i64>::as_(items.len()) - 1);
            while lo <= hi {
                let mid = (lo + hi) / 2;
                let Some(probe) = items.get(num_traits::AsPrimitive::<usize>::as_(mid)) else {
                    break;
                };
                match cmp_values(cx, probe, &arg(args, 0)) {
                    Ordering::Equal => {
                        return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(mid))));
                    }
                    Ordering::Less => lo = mid + 1,
                    Ordering::Greater => hi = mid - 1,
                }
            }
            Ok(Some(Value::Int32(!num_traits::AsPrimitive::<i32>::as_(lo))))
        }
        ("equals", 1) => Ok(Some(Value::Bool(this == arg(args, 0)))),
        _ => Ok(None),
    }
}

/// Calls the method of the queue or stack with the name on the object.
pub(super) fn queue_call(
    obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let what = if kind == Kind::Queue {
        "Queue"
    } else {
        "Stack"
    };
    let _ = obj;
    match (name, args.len()) {
        ("enqueue", 1) | ("push", 1) => {
            let v = conv(cx, ty, 0, &arg(args, 0))?;
            with_items(c, |items| items.push(v));
            Ok(Some(Value::AutomationNull))
        }
        ("dequeue", 0) | ("pop", 0) => {
            let taken = with_items(c, |items| {
                if items.is_empty() {
                    None
                } else if kind == Kind::Queue {
                    Some(items.remove(0))
                } else {
                    items.pop()
                }
            })
            .flatten();
            taken.map(Some).ok_or_else(|| empty_error(what))
        }
        ("peek", 0) => {
            let item = with_items(c, |items| {
                if kind == Kind::Queue {
                    items.first().cloned()
                } else {
                    items.last().cloned()
                }
            })
            .flatten();
            item.map(Some).ok_or_else(|| empty_error(what))
        }
        ("trydequeue" | "trypop" | "trypeek", 1) => {
            let item = with_items(c, |items| match (name, kind) {
                ("trypeek", Kind::Queue) => items.first().cloned(),
                ("trypeek", _) => items.last().cloned(),
                (_, Kind::Queue) => {
                    if items.is_empty() {
                        None
                    } else {
                        Some(items.remove(0))
                    }
                }
                _ => items.pop(),
            })
            .flatten();
            let found = item.is_some();
            set_ref(&arg(args, 0), item.unwrap_or(Value::Null));
            Ok(Some(Value::Bool(found)))
        }
        ("clear", 0) => {
            with_items(c, Vec::clear);
            Ok(Some(Value::AutomationNull))
        }
        ("contains", 1) => {
            let items = snapshot(c);
            Ok(Some(Value::Bool(
                find_index(cx, &items, &arg(args, 0)).is_some(),
            )))
        }
        ("toarray", 0) => {
            let mut items = snapshot(c);
            if kind == Kind::Stack {
                items.reverse();
            }
            Ok(Some(Value::array(items)))
        }
        ("getenumerator", 0) => {
            let mut items = snapshot(c);
            if kind == Kind::Stack {
                items.reverse();
            }
            Ok(Some(Value::array(items)))
        }
        ("copyto", 2) => {
            let Value::Array(target) = &arg(args, 0) else {
                return Err(arg_null("array"));
            };
            let start = to_usize(cx, &arg(args, 1), "index")?;
            let mut items = snapshot(c);
            if kind == Kind::Stack {
                items.reverse();
            }
            let mut slots = target.items.write();
            if start + items.len() > slots.len() {
                return Err(RuntimeError::argument(
                    "Destination array is not long enough.",
                ));
            }
            for (slot, item) in slots.iter_mut().skip(start).zip(items) {
                *slot = item;
            }
            Ok(Some(Value::AutomationNull))
        }
        ("clone", 0) => new_coll(ty, Store::Items(snapshot(c)), c.case_sensitive).map(Some),
        ("trimexcess", _) => Ok(Some(Value::AutomationNull)),
        _ => Ok(None),
    }
}

/// Calls the method of the linked list with the name on the object.
pub(super) fn linked_call(
    obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let _ = obj;
    match (name, args.len()) {
        ("addfirst", 1) => {
            let v = conv(cx, ty, 0, &arg(args, 0))?;
            with_items(c, |items| items.insert(0, v.clone()));
            Ok(Some(node_value(v)?))
        }
        ("addlast", 1) => {
            let v = conv(cx, ty, 0, &arg(args, 0))?;
            with_items(c, |items| items.push(v.clone()));
            Ok(Some(node_value(v)?))
        }
        ("removefirst", 0) | ("removelast", 0) => {
            let taken = with_items(c, |items| {
                if items.is_empty() {
                    false
                } else {
                    if name == "removefirst" {
                        items.remove(0);
                    } else {
                        items.pop();
                    }
                    true
                }
            })
            .unwrap_or(false);
            if taken {
                Ok(Some(Value::AutomationNull))
            } else {
                Err(RuntimeError::invalid_operation("The LinkedList is empty."))
            }
        }
        ("remove", 1) => {
            let items = snapshot(c);
            match find_index(cx, &items, &arg(args, 0)) {
                Some(i) => {
                    with_items(c, |v| v.remove(i));
                    Ok(Some(Value::Bool(true)))
                }
                None => Ok(Some(Value::Bool(false))),
            }
        }
        ("contains", 1) => {
            let items = snapshot(c);
            Ok(Some(Value::Bool(
                find_index(cx, &items, &arg(args, 0)).is_some(),
            )))
        }
        ("clear", 0) => {
            with_items(c, Vec::clear);
            Ok(Some(Value::AutomationNull))
        }
        ("getenumerator", 0) => Ok(Some(Value::array(snapshot(c)))),
        ("copyto", 2) => list_call(obj, c, ty, Kind::List, name, args, cx),
        _ => Ok(None),
    }
}

/// Runs the function on the set of the collection.
pub(super) fn with_set<R>(
    c: &CollData,
    f: impl FnOnce(&mut IndexMap<HashKey, Value>) -> R,
) -> Option<R> {
    match &mut *c.store.lock() {
        Store::Set(set) => Some(f(set)),
        _ => None,
    }
}

/// Calls the method of the set with the name on the object.
pub(super) fn set_call(
    obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let _ = obj;
    let cs = c.case_sensitive;
    let other_keys =
        |cx: &mut dyn CallContext, source: &Value| -> Result<Vec<(HashKey, Value)>, RuntimeError> {
            let items = CollectionModule::items_for(cx, ty, source)?;
            Ok(items.into_iter().map(|v| (hash_of(&v, cs), v)).collect())
        };
    match (name, args.len()) {
        ("add", 1) => {
            let v = conv(cx, ty, 0, &arg(args, 0))?;
            let key = hash_of(&v, cs);
            let added = with_set(c, |set| {
                if set.contains_key(&key) {
                    false
                } else {
                    set.insert(key, v);
                    true
                }
            })
            .unwrap_or(false);
            Ok(Some(Value::Bool(added)))
        }
        ("remove", 1) => {
            let v = conv(cx, ty, 0, &arg(args, 0))?;
            let key = hash_of(&v, cs);
            Ok(Some(Value::Bool(
                with_set(c, |set| set.shift_remove(&key).is_some()).unwrap_or(false),
            )))
        }
        ("contains", 1) => {
            let v = conv(cx, ty, 0, &arg(args, 0))?;
            let key = hash_of(&v, cs);
            Ok(Some(Value::Bool(
                with_set(c, |set| set.contains_key(&key)).unwrap_or(false),
            )))
        }
        ("clear", 0) => {
            with_set(c, IndexMap::clear);
            Ok(Some(Value::AutomationNull))
        }
        ("unionwith", 1) => {
            let new = other_keys(cx, &arg(args, 0))?;
            with_set(c, |set| {
                for (k, v) in new {
                    set.entry(k).or_insert(v);
                }
            });
            Ok(Some(Value::AutomationNull))
        }
        ("intersectwith", 1) => {
            let keep: Vec<HashKey> = other_keys(cx, &arg(args, 0))?
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            with_set(c, |set| set.retain(|k, _| keep.contains(k)));
            Ok(Some(Value::AutomationNull))
        }
        ("exceptwith", 1) => {
            let drop_keys: Vec<HashKey> = other_keys(cx, &arg(args, 0))?
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            with_set(c, |set| set.retain(|k, _| !drop_keys.contains(k)));
            Ok(Some(Value::AutomationNull))
        }
        ("symmetricexceptwith", 1) => {
            let new = other_keys(cx, &arg(args, 0))?;
            with_set(c, |set| {
                for (k, v) in new {
                    if set.shift_remove(&k).is_none() {
                        set.insert(k, v);
                    }
                }
            });
            Ok(Some(Value::AutomationNull))
        }
        (
            "issubsetof" | "issupersetof" | "setequals" | "overlaps" | "ispropersubsetof"
            | "ispropersupersetof",
            1,
        ) => {
            let other: Vec<HashKey> = other_keys(cx, &arg(args, 0))?
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            let mine: Vec<HashKey> =
                with_set(c, |set| set.keys().cloned().collect()).unwrap_or_default();
            let sub = mine.iter().all(|k| other.contains(k));
            let sup = other.iter().all(|k| mine.contains(k));
            Ok(Some(Value::Bool(match name {
                "issubsetof" => sub,
                "issupersetof" => sup,
                "setequals" => sub && sup,
                "ispropersubsetof" => sub && !sup,
                "ispropersupersetof" => sup && !sub,
                _ => mine.iter().any(|k| other.contains(k)),
            })))
        }
        ("removewhere", 1) => {
            let items: Vec<(HashKey, Value)> = with_set(c, |set| {
                set.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
            })
            .unwrap_or_default();
            let mut removed = 0;
            for (k, v) in items {
                if call_bool(cx, &arg(args, 0), vec![v])? {
                    with_set(c, |set| set.shift_remove(&k));
                    removed += 1;
                }
            }
            Ok(Some(Value::Int32(removed)))
        }
        ("getenumerator", 0) => {
            let items: Vec<Value> =
                with_set(c, |set| set.values().cloned().collect()).unwrap_or_default();
            Ok(Some(Value::array(items)))
        }
        ("copyto", 1 | 2) => {
            let Value::Array(target) = &arg(args, 0) else {
                return Err(arg_null("array"));
            };
            let start = if args.len() == 2 {
                to_usize(cx, &arg(args, 1), "arrayIndex")?
            } else {
                0
            };
            let items: Vec<Value> =
                with_set(c, |set| set.values().cloned().collect()).unwrap_or_default();
            let mut slots = target.items.write();
            if start + items.len() > slots.len() {
                return Err(RuntimeError::argument(
                    "Destination array is not long enough.",
                ));
            }
            for (slot, item) in slots.iter_mut().skip(start).zip(items) {
                *slot = item;
            }
            Ok(Some(Value::AutomationNull))
        }
        ("trimexcess", _) => Ok(Some(Value::AutomationNull)),
        _ => Ok(None),
    }
}

/// Runs the function on the map of the collection.
pub(super) fn with_map<R>(
    c: &CollData,
    f: impl FnOnce(&mut IndexMap<HashKey, (Value, Value)>) -> R,
) -> Option<R> {
    match &mut *c.store.lock() {
        Store::Map(map) => Some(f(map)),
        _ => None,
    }
}

/// Calls the method of the dictionary with the name on the object.
pub(super) fn map_call(
    obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let _ = obj;
    let cs = c.case_sensitive;
    let insert = |cx: &mut dyn CallContext,
                  k: Value,
                  v: Value,
                  allow_replace: bool|
     -> Result<bool, RuntimeError> {
        if k.is_null() {
            return Err(arg_null("key"));
        }
        let hk = hash_of(&k, cs);
        let exists = with_map(c, |m| m.contains_key(&hk)).unwrap_or(false);
        if exists && !allow_replace {
            return Ok(false);
        }
        let mut guard = c.store.lock();
        if let Store::Map(map) = &mut *guard {
            if kind == Kind::Sorted {
                sorted_insert(cx, map, hk, k, v);
            } else {
                map.insert(hk, (k, v));
            }
        }
        Ok(true)
    };
    match (name, args.len()) {
        ("add", 2) => {
            let k = conv(cx, ty, 0, &arg(args, 0))?;
            let v = conv(cx, ty, 1, &arg(args, 1))?;
            if !insert(cx, k.clone(), v, false)? {
                return Err(RuntimeError::argument(format!(
                    "An item with the same key has already been added. Key: {}",
                    cx.to_text(&k)
                )));
            }
            Ok(Some(Value::AutomationNull))
        }
        ("tryadd", 2) => {
            let k = conv(cx, ty, 0, &arg(args, 0))?;
            let v = conv(cx, ty, 1, &arg(args, 1))?;
            Ok(Some(Value::Bool(insert(cx, k, v, false)?)))
        }
        ("remove", 1) => {
            let k = conv(cx, ty, 0, &arg(args, 0))?;
            let hk = hash_of(&k, cs);
            let removed = with_map(c, |m| m.shift_remove(&hk).is_some()).unwrap_or(false);
            Ok(Some(if c.non_generic {
                Value::AutomationNull
            } else {
                Value::Bool(removed)
            }))
        }
        ("containskey" | "contains", 1) => {
            let k = conv(cx, ty, 0, &arg(args, 0))?;
            let hk = hash_of(&k, cs);
            Ok(Some(Value::Bool(
                with_map(c, |m| m.contains_key(&hk)).unwrap_or(false),
            )))
        }
        ("containsvalue", 1) => {
            let values: Vec<Value> =
                with_map(c, |m| m.values().map(|(_, v)| v.clone()).collect()).unwrap_or_default();
            Ok(Some(Value::Bool(
                values.iter().any(|v| cx.equals(v, &arg(args, 0), true)),
            )))
        }
        ("trygetvalue", 2) => {
            let k = conv(cx, ty, 0, &arg(args, 0))?;
            let hk = hash_of(&k, cs);
            let found = with_map(c, |m| m.get(&hk).map(|(_, v)| v.clone())).flatten();
            let ok = found.is_some();
            set_ref(&arg(args, 1), found.unwrap_or(Value::Null));
            Ok(Some(Value::Bool(ok)))
        }
        ("clear", 0) => {
            with_map(c, IndexMap::clear);
            Ok(Some(Value::AutomationNull))
        }
        ("getenumerator", 0) => {
            let mut out = Vec::new();
            for (k, v) in entries_of(c) {
                out.push(kvp_value(c.non_generic, k, v)?);
            }
            Ok(Some(Value::array(out)))
        }
        ("copyto", 2) => {
            let Value::Array(target) = &arg(args, 0) else {
                return Err(arg_null("array"));
            };
            let start = to_usize(cx, &arg(args, 1), "arrayIndex")?;
            let entries = entries_of(c);
            let mut slots = target.items.write();
            if start + entries.len() > slots.len() {
                return Err(RuntimeError::argument(
                    "Destination array is not long enough.",
                ));
            }
            for (slot, (k, v)) in slots.iter_mut().skip(start).zip(entries) {
                *slot = kvp_value(c.non_generic, k, v)?;
            }
            Ok(Some(Value::AutomationNull))
        }
        ("getkey" | "getbyindex" | "getkeylist", 1) if kind == Kind::Sorted => {
            let i = to_usize(cx, &arg(args, 0), "index")?;
            let entries = entries_of(c);
            match entries.get(i) {
                Some((k, v)) => Ok(Some(if name == "getkey" {
                    k.clone()
                } else {
                    v.clone()
                })),
                None => Err(range_error()),
            }
        }
        ("indexofkey", 1) if kind == Kind::Sorted => {
            let k = conv(cx, ty, 0, &arg(args, 0))?;
            let hk = hash_of(&k, cs);
            Ok(Some(Value::Int32(
                with_map(c, |m| m.get_index_of(&hk))
                    .flatten()
                    .map_or(-1, num_traits::AsPrimitive::<i32>::as_),
            )))
        }
        ("removeat", 1) if kind == Kind::Sorted => {
            let i = to_usize(cx, &arg(args, 0), "index")?;
            let ok = with_map(c, |m| m.shift_remove_index(i).is_some()).unwrap_or(false);
            if ok {
                Ok(Some(Value::AutomationNull))
            } else {
                Err(range_error())
            }
        }
        ("clone", 0) => {
            let store = match &*c.store.lock() {
                Store::Map(m) => Store::Map(m.clone()),
                _ => Store::Map(IndexMap::new()),
            };
            new_coll(ty, store, c.case_sensitive).map(Some)
        }
        ("trimexcess", _) => Ok(Some(Value::AutomationNull)),
        _ => Ok(None),
    }
}

/// Returns the key of the hash table for the value.
pub(super) fn ht_key(cx: &mut dyn CallContext, value: &Value) -> Result<Value, RuntimeError> {
    if value.is_null() {
        return Err(arg_null("key"));
    }
    let _ = cx;
    Ok(value.clone())
}

/// Builds the dictionary entry of the key and the value.
pub(super) fn ht_pair(key: Value, value: Value) -> ValueResult {
    kvp_value(true, key, value)
}

/// `System.Collections.Hashtable` and `OrderedDictionary`, on the
/// hashtable value of the runtime.
pub(crate) struct HashtableModule {
    pub(crate) ordered: bool,
}

impl HashtableModule {
    /// Returns the hash table held by the target when it is one.
    pub(super) fn table(&self, target: &Value) -> Option<PsHashtable> {
        match target {
            Value::Hashtable(t) => Some(t.clone()),
            _ => None,
        }
    }
}

impl Module for HashtableModule {
    /// Constructs the hash table from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let table = PsHashtable::new(self.ordered);
        let mut case_sensitive = true;
        for arg in args {
            if let Some(ignore) = ignores_case(arg) {
                case_sensitive = !ignore;
            }
        }
        table.data.write().case_sensitive = case_sensitive;
        for arg in args {
            match arg {
                Value::Hashtable(src) => {
                    for (k, v) in src.entries() {
                        table.insert(k, v);
                    }
                }
                Value::Instance(instance) => {
                    if let Some(entries) = instance.dictionary_entries() {
                        for (k, v) in entries {
                            table.insert(k, v);
                        }
                    }
                }
                other => {
                    if let Some(n) = plain_i128(other)
                        && n < 0
                    {
                        return Err(arg_range("capacity"));
                    }
                }
            }
        }
        let _ = cx;
        Ok(Value::Hashtable(table))
    }

    /// Returns whether the value is an instance of the type.
    fn is_instance(&self, ty: &BclType, value: &Value) -> Option<bool> {
        match value {
            Value::Hashtable(t) => Some(if ty.entry.name.ends_with("OrderedDictionary") {
                t.is_ordered()
            } else {
                true
            }),
            _ => None,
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
        let Some(t) = self.table(target) else {
            return Ok(None);
        };
        Ok(Some(match name {
            "count" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(t.len())),
            "keys" => Value::array(t.entries().into_iter().map(|(k, _)| k).collect()),
            "values" => Value::array(t.entries().into_iter().map(|(_, v)| v).collect()),
            "isreadonly" | "isfixedsize" | "issynchronized" => Value::Bool(false),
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
        let Some(t) = self.table(target) else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("add", 2) => {
                let key = ht_key(cx, &arg(args, 0))?;
                if t.contains_key(&key) {
                    return Err(RuntimeError::argument(format!(
                        "Item has already been added. Key in dictionary: '{}'  Key being added: '{}'",
                        cx.to_text(&key),
                        cx.to_text(&key)
                    )));
                }
                t.insert(key, arg(args, 1));
                Ok(Some(Value::AutomationNull))
            }
            ("remove", 1) => {
                t.remove(&arg(args, 0));
                Ok(Some(Value::AutomationNull))
            }
            ("containskey" | "contains", 1) => Ok(Some(Value::Bool(t.contains_key(&arg(args, 0))))),
            ("containsvalue", 1) => {
                let values: Vec<Value> = t.entries().into_iter().map(|(_, v)| v).collect();
                Ok(Some(Value::Bool(
                    values.iter().any(|v| cx.equals(v, &arg(args, 0), true)),
                )))
            }
            ("clear", 0) => {
                t.data.write().entries.clear();
                Ok(Some(Value::AutomationNull))
            }
            ("clone", 0) => {
                let copy = PsHashtable::new(t.is_ordered());
                copy.data.write().case_sensitive = t.data.read().case_sensitive;
                for (k, v) in t.entries() {
                    copy.insert(k, v);
                }
                Ok(Some(Value::Hashtable(copy)))
            }
            ("getenumerator", 0) => {
                let mut out = Vec::new();
                for (k, v) in t.entries() {
                    out.push(ht_pair(k, v)?);
                }
                Ok(Some(Value::array(out)))
            }
            ("copyto", 2) => {
                let Value::Array(target_array) = &arg(args, 0) else {
                    return Err(arg_null("array"));
                };
                let start = to_usize(cx, &arg(args, 1), "arrayIndex")?;
                let entries = t.entries();
                let mut slots = target_array.items.write();
                if start + entries.len() > slots.len() {
                    return Err(RuntimeError::argument(
                        "Destination array is not long enough.",
                    ));
                }
                for (slot, (k, v)) in slots.iter_mut().skip(start).zip(entries) {
                    *slot = ht_pair(k, v)?;
                }
                Ok(Some(Value::AutomationNull))
            }
            ("insert", 3) if t.is_ordered() => {
                let i = to_usize(cx, &arg(args, 0), "index")?;
                let key = ht_key(cx, &arg(args, 1))?;
                let mut data = t.data.write();
                if i > data.entries.len() {
                    return Err(range_error());
                }
                let hk = HashKey::from_value(&key, data.case_sensitive);
                if data.entries.contains_key(&hk) {
                    return Err(RuntimeError::argument(
                        "An item with the same key has already been added.",
                    ));
                }
                data.entries.shift_insert(i, hk, (key, arg(args, 2)));
                Ok(Some(Value::AutomationNull))
            }
            ("removeat", 1) if t.is_ordered() => {
                let i = to_usize(cx, &arg(args, 0), "index")?;
                let removed = t.data.write().entries.shift_remove_index(i).is_some();
                if removed {
                    Ok(Some(Value::AutomationNull))
                } else {
                    Err(range_error())
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns no static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Count", "int Count {get;}"),
                ("IsFixedSize", "bool IsFixedSize {get;}"),
                ("IsReadOnly", "bool IsReadOnly {get;}"),
                ("IsSynchronized", "bool IsSynchronized {get;}"),
                ("Item", "System.Object Item(System.Object key) {get;set;}"),
                ("Keys", "System.Collections.ICollection Keys {get;}"),
                ("SyncRoot", "System.Object SyncRoot {get;}"),
                ("Values", "System.Collections.ICollection Values {get;}"),
                ("Add", "void Add(System.Object key, System.Object value)"),
                ("Clear", "void Clear()"),
                ("Clone", "System.Object Clone()"),
                ("Contains", "bool Contains(System.Object key)"),
                ("ContainsKey", "bool ContainsKey(System.Object key)"),
                ("ContainsValue", "bool ContainsValue(System.Object value)"),
                ("CopyTo", "void CopyTo(array array, int arrayIndex)"),
                (
                    "GetEnumerator",
                    "System.Collections.IDictionaryEnumerator GetEnumerator()",
                ),
                ("Remove", "void Remove(System.Object key)"),
                ("Equals", "bool Equals(System.Object obj)"),
                ("GetHashCode", "int GetHashCode()"),
                ("GetType", "type GetType()"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// State of a list holding `items`, for the modules that build lists.
pub(crate) fn list_state(items: Vec<Value>) -> CollData {
    CollData {
        store: Mutex::new(Store::Items(items)),
        case_sensitive: true,
        non_generic: false,
    }
}

/// State of a set holding `items`.
pub(crate) fn set_state(items: Vec<Value>) -> CollData {
    let set = items
        .into_iter()
        .map(|v| (hash_of(&v, true), v))
        .collect::<IndexMap<HashKey, Value>>();
    CollData {
        store: Mutex::new(Store::Set(set)),
        case_sensitive: true,
        non_generic: false,
    }
}

/// State of a dictionary holding `pairs`.
pub(crate) fn map_state(pairs: Vec<(Value, Value)>) -> CollData {
    let map = pairs
        .into_iter()
        .map(|(k, v)| (hash_of(&k, true), (k, v)))
        .collect::<IndexMap<HashKey, (Value, Value)>>();
    CollData {
        store: Mutex::new(Store::Map(map)),
        case_sensitive: true,
        non_generic: false,
    }
}

/// Delegate types: a script block converted to `Func`, `Action` and the
/// like stays a script block.
pub(crate) struct DelegateModule;

impl Module for DelegateModule {
    /// Converts the value to the type.
    fn convert_from(
        &self,
        _ty: &BclType,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match value {
            Value::ScriptBlock(_) => Ok(Some(value.clone())),
            _ => Ok(None),
        }
    }

    /// Returns whether the value is an instance of the type.
    fn is_instance(&self, _ty: &BclType, value: &Value) -> Option<bool> {
        match value {
            Value::ScriptBlock(_) => Some(true),
            _ => None,
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
