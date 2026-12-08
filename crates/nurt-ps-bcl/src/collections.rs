// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::collections
// Responsibility:   System.Collections, System.Collections.Generic and related collection types.
// Dependencies:     nurt-ps-runtime, indexmap, parking_lot
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Collections.
//!
//! `Hashtable` and `OrderedDictionary` are the hashtable value of the
//! runtime ([`PsHashtable`]); every other collection is an emulated object
//! holding its elements under a lock. Elements of generic collections are
//! converted to the type argument with [`CallContext::convert`]; keys are
//! compared the way .NET compares them (strings by ordinal value unless a
//! comparer that ignores case is given).

use std::cmp::Ordering;

use indexmap::IndexMap;
use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::{MemberInfo, TypeRef};
use nurt_ps_runtime::value::{HashKey, PsHashtable, ScriptBlockRef, Value, arg};
use parking_lot::Mutex;

use crate::base::{
    BclObject, BclType, MemberResult, Module, ValueResult, defs, make, make_generic, state_of,
    type_ref,
};
use crate::culture::culture_compare;
use crate::util::{
    arg_null, arg_range, plain_i128, set_ref, text_arg, to_i64, to_usize, value_list,
};

/// State of a case-comparing object (`StringComparer`).
pub(crate) struct CmpData {
    ignore_case: bool,
    ordinal: bool,
}

fn comparer_value(ignore_case: bool, ordinal: bool) -> ValueResult {
    make(
        "System.StringComparer",
        CmpData {
            ignore_case,
            ordinal,
        },
    )
}

/// `System.StringComparer`.
pub(crate) struct ComparerModule;

impl Module for ComparerModule {
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let (ignore, ordinal) = match name {
            "ordinal" => (false, true),
            "ordinalignorecase" => (true, true),
            "invariantculture" | "currentculture" => (false, false),
            "invariantcultureignorecase" | "currentcultureignorecase" => (true, false),
            _ => return Ok(None),
        };
        Ok(Some(comparer_value(ignore, ordinal)?))
    }

    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(c) = obj.data::<CmpData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("compare", 2) => {
                let (a, b) = (text_arg(cx, &arg(args, 0)), text_arg(cx, &arg(args, 1)));
                let order = if c.ordinal {
                    if c.ignore_case {
                        nurt_ps_runtime::value::fold_case(&a)
                            .cmp(&nurt_ps_runtime::value::fold_case(&b))
                    } else {
                        a.cmp(&b)
                    }
                } else if c.ignore_case {
                    culture_compare(&a.to_lowercase(), &b.to_lowercase())
                } else {
                    culture_compare(&a, &b)
                };
                Ok(Some(Value::Int32(match order {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                })))
            }
            ("equals", 2) => {
                let (a, b) = (text_arg(cx, &arg(args, 0)), text_arg(cx, &arg(args, 1)));
                Ok(Some(Value::Bool(if c.ignore_case {
                    nurt_ps_runtime::value::fold_case(&a) == nurt_ps_runtime::value::fold_case(&b)
                } else {
                    a == b
                })))
            }
            ("gethashcode", 1) => {
                let a = text_arg(cx, &arg(args, 0));
                let key = if c.ignore_case {
                    nurt_ps_runtime::value::fold_case(&a)
                } else {
                    a
                };
                Ok(Some(Value::Int32(key.bytes().fold(17i32, |h, b| {
                    h.wrapping_mul(31).wrapping_add(i32::from(b))
                }))))
            }
            _ => Ok(None),
        }
    }

    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Compare", "int Compare(string x, string y)"),
                ("Equals", "bool Equals(string x, string y)"),
                ("GetHashCode", "int GetHashCode(string obj)"),
            ],
            false,
        )
    }

    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Ordinal", "System.StringComparer Ordinal {get;}"),
                (
                    "OrdinalIgnoreCase",
                    "System.StringComparer OrdinalIgnoreCase {get;}",
                ),
                (
                    "InvariantCulture",
                    "System.StringComparer InvariantCulture {get;}",
                ),
                (
                    "InvariantCultureIgnoreCase",
                    "System.StringComparer InvariantCultureIgnoreCase {get;}",
                ),
                (
                    "CurrentCulture",
                    "System.StringComparer CurrentCulture {get;}",
                ),
                (
                    "CurrentCultureIgnoreCase",
                    "System.StringComparer CurrentCultureIgnoreCase {get;}",
                ),
            ],
            true,
        )
    }
}

fn ignores_case(value: &Value) -> Option<bool> {
    state_of::<CmpData>(value).map(|c| c.ignore_case)
}

/// What a collection object holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    List,
    ArrayList,
    Collection,
    Queue,
    Stack,
    Linked,
    Set,
    Dict,
    Sorted,
}

fn kind_of(name: &str) -> Kind {
    match name {
        "System.Collections.ArrayList" => Kind::ArrayList,
        "System.Collections.ObjectModel.Collection`1" => Kind::Collection,
        "System.Collections.Queue" | "System.Collections.Generic.Queue`1" => Kind::Queue,
        "System.Collections.Stack" | "System.Collections.Generic.Stack`1" => Kind::Stack,
        "System.Collections.Generic.LinkedList`1" => Kind::Linked,
        "System.Collections.Generic.HashSet`1" => Kind::Set,
        "System.Collections.Generic.Dictionary`2" => Kind::Dict,
        "System.Collections.SortedList"
        | "System.Collections.Generic.SortedList`2"
        | "System.Collections.Generic.SortedDictionary`2" => Kind::Sorted,
        _ => Kind::List,
    }
}

/// The contents of a collection object.
pub(crate) enum Store {
    Items(Vec<Value>),
    Set(IndexMap<HashKey, Value>),
    Map(IndexMap<HashKey, (Value, Value)>),
}

/// State of a collection object.
pub(crate) struct CollData {
    store: Mutex<Store>,
    case_sensitive: bool,
    non_generic: bool,
}

fn conv(
    cx: &mut dyn CallContext,
    ty: &BclType,
    index: usize,
    value: &Value,
) -> Result<Value, RuntimeError> {
    match ty.args.get(index) {
        Some(target) if target.full_name() != "System.Object" => cx.convert(value, target),
        _ => Ok(value.clone()),
    }
}

fn cmp_values(cx: &mut dyn CallContext, a: &Value, b: &Value) -> Ordering {
    if let (Value::String(x), Value::String(y)) = (a, b) {
        return culture_compare(x, y);
    }
    cx.compare(a, b, true).unwrap_or(Ordering::Equal)
}

fn block_result(
    cx: &mut dyn CallContext,
    block: &ScriptBlockRef,
    args: Vec<Value>,
) -> Result<Value, RuntimeError> {
    let input = args.first().cloned();
    let results = cx.invoke_script_block(block, None, input, args)?;
    Ok(match results.len() {
        0 => Value::Null,
        1 => results.into_iter().next().unwrap_or(Value::Null),
        _ => Value::array(results),
    })
}

/// Calls a delegate argument (a script block) as a predicate.
pub(crate) fn call_bool(
    cx: &mut dyn CallContext,
    delegate: &Value,
    args: Vec<Value>,
) -> Result<bool, RuntimeError> {
    match delegate {
        Value::ScriptBlock(block) => {
            let result = block_result(cx, block, args)?;
            Ok(cx.to_bool(&result))
        }
        _ => Err(RuntimeError::argument(
            "Argument must be a delegate or script block.",
        )),
    }
}

/// Calls a delegate argument (a script block) and returns its result.
pub(crate) fn call_value(
    cx: &mut dyn CallContext,
    delegate: &Value,
    args: Vec<Value>,
) -> Result<Value, RuntimeError> {
    match delegate {
        Value::ScriptBlock(block) => block_result(cx, block, args),
        _ => Err(RuntimeError::argument(
            "Argument must be a delegate or script block.",
        )),
    }
}

fn hash_of(value: &Value, case_sensitive: bool) -> HashKey {
    HashKey::from_value(value, case_sensitive)
}

fn new_coll(ty: &BclType, store: Store, case_sensitive: bool) -> ValueResult {
    let non_generic = !ty.entry.name.contains('`');
    let data = CollData {
        store: Mutex::new(store),
        case_sensitive,
        non_generic,
    };
    make_generic(ty.entry.name, &ty.args, data)
}

fn sorted_insert(
    cx: &mut dyn CallContext,
    map: &mut IndexMap<HashKey, (Value, Value)>,
    key: HashKey,
    original: Value,
    value: Value,
) {
    if let Some(slot) = map.get_mut(&key) {
        slot.1 = value;
        return;
    }
    let mut position = map.len();
    for (i, (_, (existing, _))) in map.iter().enumerate() {
        if cmp_values(cx, existing, &original) == Ordering::Greater {
            position = i;
            break;
        }
    }
    map.shift_insert(position, key, (original, value));
}

fn key_not_found(cx: &mut dyn CallContext, key: &Value) -> RuntimeError {
    RuntimeError::new(
        "System.Collections.Generic.KeyNotFoundException",
        format!(
            "The given key '{}' was not present in the dictionary.",
            cx.to_text(key)
        ),
    )
}

fn empty_error(what: &str) -> RuntimeError {
    RuntimeError::invalid_operation(format!("{what} empty."))
}

fn object_type() -> Result<TypeRef, RuntimeError> {
    type_ref("System.Object").ok_or_else(|| RuntimeError::dotnet_unavailable("System.Object"))
}

fn kvp_value(non_generic: bool, key: Value, value: Value) -> ValueResult {
    if non_generic {
        return make(
            "System.Collections.DictionaryEntry",
            PairData { key, value },
        );
    }
    let object = object_type()?;
    make_generic(
        "System.Collections.Generic.KeyValuePair`2",
        &[object.clone(), object],
        PairData { key, value },
    )
}

/// State of a `KeyValuePair` or `DictionaryEntry`.
pub(crate) struct PairData {
    key: Value,
    value: Value,
}

/// `KeyValuePair[K,V]` and `DictionaryEntry`.
pub(crate) struct PairModule;

impl Module for PairModule {
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let [k, v] = args else {
            return Err(crate::util::no_ctor(&ty.name));
        };
        let key = conv(cx, ty, 0, k)?;
        let value = conv(cx, ty, 1, v)?;
        make_generic(ty.entry.name, &ty.args, PairData { key, value })
    }

    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(p) = obj.data::<PairData>() else {
            return Ok(None);
        };
        Ok(match name {
            "key" | "name" => Some(p.key.clone()),
            "value" => Some(p.value.clone()),
            _ => None,
        })
    }

    fn obj_text(&self, obj: &BclObject, cx: &mut dyn CallContext) -> String {
        match obj.data::<PairData>() {
            Some(p) => format!("[{}, {}]", cx.to_text(&p.key), cx.to_text(&p.value)),
            None => String::new(),
        }
    }

    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Key", "System.Object Key {get;}"),
                ("Value", "System.Object Value {get;}"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

fn entries_of(coll: &CollData) -> Vec<(Value, Value)> {
    match &*coll.store.lock() {
        Store::Map(map) => map.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// Collection objects.
pub(crate) struct CollectionModule;

impl CollectionModule {
    fn items_for(
        cx: &mut dyn CallContext,
        ty: &BclType,
        source: &Value,
    ) -> Result<Vec<Value>, RuntimeError> {
        let raw = value_list(cx, source);
        let mut out = Vec::with_capacity(raw.len());
        for item in &raw {
            out.push(conv(cx, ty, 0, item)?);
        }
        Ok(out)
    }
}

fn pairs_from(cx: &mut dyn CallContext, source: &Value) -> Vec<(Value, Value)> {
    match source {
        Value::Hashtable(table) => table.entries(),
        Value::Instance(instance) => instance.dictionary_entries().unwrap_or_default(),
        other => {
            let _ = cx;
            let _ = other;
            Vec::new()
        }
    }
}

impl Module for CollectionModule {
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let kind = kind_of(ty.entry.name);
        let mut case_sensitive = true;
        let mut source: Option<&Value> = None;
        for arg in args {
            if let Some(ignore) = ignores_case(arg) {
                case_sensitive = !ignore;
            } else if plain_i128(arg).is_some() && !matches!(arg, Value::Enum(_)) {
                if to_i64(cx, arg)? < 0 {
                    return Err(arg_range("capacity"));
                }
            } else if !arg.is_null() {
                source = Some(arg);
            }
        }
        match kind {
            Kind::Dict | Kind::Sorted => {
                let mut map: IndexMap<HashKey, (Value, Value)> = IndexMap::new();
                if let Some(src) = source {
                    for (k, v) in pairs_from(cx, src) {
                        let key = conv(cx, ty, 0, &k)?;
                        let value = conv(cx, ty, 1, &v)?;
                        let hk = hash_of(&key, case_sensitive);
                        if kind == Kind::Sorted {
                            sorted_insert(cx, &mut map, hk, key, value);
                        } else {
                            map.insert(hk, (key, value));
                        }
                    }
                }
                new_coll(ty, Store::Map(map), case_sensitive)
            }
            Kind::Set => {
                let mut set: IndexMap<HashKey, Value> = IndexMap::new();
                if let Some(src) = source {
                    for item in Self::items_for(cx, ty, src)? {
                        set.insert(hash_of(&item, case_sensitive), item);
                    }
                }
                new_coll(ty, Store::Set(set), case_sensitive)
            }
            _ => {
                let items = match source {
                    Some(src) => Self::items_for(cx, ty, src)?,
                    None => Vec::new(),
                };
                new_coll(ty, Store::Items(items), case_sensitive)
            }
        }
    }

    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(c) = obj.data::<CollData>() else {
            return Ok(None);
        };
        let kind = kind_of(obj.ty.entry.name);
        let store = c.store.lock();
        let count = match &*store {
            Store::Items(v) => v.len(),
            Store::Set(s) => s.len(),
            Store::Map(m) => m.len(),
        };
        Ok(Some(match name {
            "count" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(count)),
            "capacity" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(count.max(4))),
            "isreadonly" | "issynchronized" => Value::Bool(false),
            "isfixedsize" => Value::Bool(false),
            "syncroot" => return Ok(None),
            "keys" => match &*store {
                Store::Map(m) => Value::array(m.values().map(|(k, _)| k.clone()).collect()),
                _ => return Ok(None),
            },
            "values" => match &*store {
                Store::Map(m) => Value::array(m.values().map(|(_, v)| v.clone()).collect()),
                _ => return Ok(None),
            },
            "first" if kind == Kind::Linked => match &*store {
                Store::Items(v) => match v.first() {
                    Some(x) => node_value(x.clone())?,
                    None => Value::Null,
                },
                _ => return Ok(None),
            },
            "last" if kind == Kind::Linked => match &*store {
                Store::Items(v) => match v.last() {
                    Some(x) => node_value(x.clone())?,
                    None => Value::Null,
                },
                _ => return Ok(None),
            },
            "comparer" => {
                let _ = cx;
                comparer_value(!c.case_sensitive, true)?
            }
            _ => return Ok(None),
        }))
    }

    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        _value: Value,
        _cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = obj;
        Ok(matches!(name, "capacity"))
    }

    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(c) = obj.data::<CollData>() else {
            return Ok(None);
        };
        let ty: &BclType = &obj.ty;
        let kind = kind_of(ty.entry.name);
        match kind {
            Kind::Dict | Kind::Sorted => map_call(obj, c, ty, kind, name, args, cx),
            Kind::Set => set_call(obj, c, ty, name, args, cx),
            Kind::Queue | Kind::Stack => queue_call(obj, c, ty, kind, name, args, cx),
            Kind::Linked => linked_call(obj, c, ty, name, args, cx),
            _ => list_call(obj, c, ty, kind, name, args, cx),
        }
    }

    fn obj_enumerate(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        let c = obj.data::<CollData>()?;
        let kind = kind_of(obj.ty.entry.name);
        match &*c.store.lock() {
            Store::Items(v) => {
                if kind == Kind::Stack {
                    Some(v.iter().rev().cloned().collect())
                } else {
                    Some(v.clone())
                }
            }
            Store::Set(s) => Some(s.values().cloned().collect()),
            Store::Map(_) => None,
        }
    }

    fn obj_entries(&self, obj: &BclObject) -> Option<Vec<(Value, Value)>> {
        let c = obj.data::<CollData>()?;
        match &*c.store.lock() {
            Store::Map(m) => Some(m.values().cloned().collect()),
            _ => None,
        }
    }

    fn obj_index_get(
        &self,
        obj: &BclObject,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(c) = obj.data::<CollData>() else {
            return Ok(None);
        };
        let ty: &BclType = &obj.ty;
        let kind = kind_of(ty.entry.name);
        match kind {
            Kind::Dict | Kind::Sorted => {
                let key = conv(cx, ty, 0, index)?;
                let found = with_map(c, |m| {
                    m.get(&hash_of(&key, c.case_sensitive))
                        .map(|(_, v)| v.clone())
                })
                .flatten();
                match found {
                    Some(v) => Ok(Some(v)),
                    None if c.non_generic => Ok(Some(Value::Null)),
                    None => Err(key_not_found(cx, &key)),
                }
            }
            Kind::Set => Ok(None),
            _ => {
                let i = to_i64(cx, index)?;
                let found = with_items(c, |items| {
                    usize::try_from(i).ok().and_then(|i| items.get(i).cloned())
                })
                .flatten();
                match found {
                    Some(v) => Ok(Some(v)),
                    None => Err(range_error()),
                }
            }
        }
    }

    fn obj_index_set(
        &self,
        obj: &BclObject,
        index: &Value,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(c) = obj.data::<CollData>() else {
            return Ok(false);
        };
        let ty: &BclType = &obj.ty;
        let kind = kind_of(ty.entry.name);
        match kind {
            Kind::Dict | Kind::Sorted => {
                let key = conv(cx, ty, 0, index)?;
                let v = conv(cx, ty, 1, &value)?;
                if key.is_null() {
                    return Err(arg_null("key"));
                }
                let hk = hash_of(&key, c.case_sensitive);
                let mut store = c.store.lock();
                if let Store::Map(map) = &mut *store {
                    if kind == Kind::Sorted {
                        sorted_insert(cx, map, hk, key, v);
                    } else {
                        map.insert(hk, (key, v));
                    }
                }
                Ok(true)
            }
            Kind::Set | Kind::Queue | Kind::Stack | Kind::Linked => Ok(false),
            _ => {
                let i = to_usize(cx, index, "index")?;
                let v = conv(cx, ty, 0, &value)?;
                let mut store = c.store.lock();
                if let Store::Items(items) = &mut *store {
                    match items.get_mut(i) {
                        Some(slot) => *slot = v,
                        None => {
                            return Err(RuntimeError::new(
                                "System.ArgumentOutOfRangeException",
                                "Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')",
                            ));
                        }
                    }
                }
                Ok(true)
            }
        }
    }

    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.ty.name.clone()
    }

    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Count", "int Count {get;}"),
                ("Item", "System.Object Item(int index) {get;set;}"),
                (
                    "Add",
                    "void Add(System.Object item), void Add(System.Object key, System.Object value)",
                ),
                (
                    "AddRange",
                    "void AddRange(System.Collections.ICollection c)",
                ),
                ("Clear", "void Clear()"),
                ("Contains", "bool Contains(System.Object item)"),
                ("ContainsKey", "bool ContainsKey(System.Object key)"),
                ("ContainsValue", "bool ContainsValue(System.Object value)"),
                (
                    "ConvertAll",
                    "System.Collections.Generic.List[TOutput] ConvertAll(System.Converter converter)",
                ),
                ("CopyTo", "void CopyTo(array array, int arrayIndex)"),
                ("Dequeue", "System.Object Dequeue()"),
                ("Enqueue", "void Enqueue(System.Object item)"),
                ("Exists", "bool Exists(System.Predicate match)"),
                ("Find", "System.Object Find(System.Predicate match)"),
                (
                    "FindAll",
                    "System.Collections.Generic.List[T] FindAll(System.Predicate match)",
                ),
                ("FindIndex", "int FindIndex(System.Predicate match)"),
                ("ForEach", "void ForEach(System.Action action)"),
                (
                    "GetEnumerator",
                    "System.Collections.IEnumerator GetEnumerator()",
                ),
                (
                    "GetRange",
                    "System.Collections.Generic.List[T] GetRange(int index, int count)",
                ),
                ("IndexOf", "int IndexOf(System.Object item)"),
                ("Insert", "void Insert(int index, System.Object item)"),
                (
                    "InsertRange",
                    "void InsertRange(int index, System.Collections.ICollection c)",
                ),
                ("LastIndexOf", "int LastIndexOf(System.Object item)"),
                ("Peek", "System.Object Peek()"),
                ("Pop", "System.Object Pop()"),
                ("Push", "void Push(System.Object item)"),
                ("Remove", "bool Remove(System.Object item)"),
                ("RemoveAll", "int RemoveAll(System.Predicate match)"),
                ("RemoveAt", "void RemoveAt(int index)"),
                ("RemoveRange", "void RemoveRange(int index, int count)"),
                ("Reverse", "void Reverse()"),
                (
                    "Sort",
                    "void Sort(), void Sort(System.Comparison comparison)",
                ),
                ("ToArray", "System.Object[] ToArray()"),
                ("TrimExcess", "void TrimExcess()"),
                ("TrueForAll", "bool TrueForAll(System.Predicate match)"),
                (
                    "TryGetValue",
                    "bool TryGetValue(System.Object key, [ref] System.Object value)",
                ),
                (
                    "TryAdd",
                    "bool TryAdd(System.Object key, System.Object value)",
                ),
                ("Keys", "System.Collections.ICollection Keys {get;}"),
                ("Values", "System.Collections.ICollection Values {get;}"),
                (
                    "UnionWith",
                    "void UnionWith(System.Collections.IEnumerable other)",
                ),
                (
                    "IntersectWith",
                    "void IntersectWith(System.Collections.IEnumerable other)",
                ),
                (
                    "ExceptWith",
                    "void ExceptWith(System.Collections.IEnumerable other)",
                ),
                (
                    "IsSubsetOf",
                    "bool IsSubsetOf(System.Collections.IEnumerable other)",
                ),
                (
                    "IsSupersetOf",
                    "bool IsSupersetOf(System.Collections.IEnumerable other)",
                ),
                (
                    "SetEquals",
                    "bool SetEquals(System.Collections.IEnumerable other)",
                ),
                (
                    "Overlaps",
                    "bool Overlaps(System.Collections.IEnumerable other)",
                ),
                (
                    "AddFirst",
                    "System.Collections.Generic.LinkedListNode[T] AddFirst(T value)",
                ),
                (
                    "AddLast",
                    "System.Collections.Generic.LinkedListNode[T] AddLast(T value)",
                ),
                ("RemoveFirst", "void RemoveFirst()"),
                ("RemoveLast", "void RemoveLast()"),
            ],
            false,
        )
    }
}

fn node_value(value: Value) -> ValueResult {
    let object = object_type()?;
    make_generic(
        "System.Collections.Generic.LinkedListNode`1",
        &[object],
        PairData {
            key: Value::Null,
            value,
        },
    )
}

/// `LinkedListNode[T]`.
pub(crate) struct NodeModule;

impl Module for NodeModule {
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(p) = obj.data::<PairData>() else {
            return Ok(None);
        };
        Ok(match name {
            "value" => Some(p.value.clone()),
            "next" | "previous" | "list" => Some(Value::Null),
            _ => None,
        })
    }

    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(&[("Value", "System.Object Value {get;}")], false)
    }
}

fn with_items<R>(c: &CollData, f: impl FnOnce(&mut Vec<Value>) -> R) -> Option<R> {
    match &mut *c.store.lock() {
        Store::Items(items) => Some(f(items)),
        _ => None,
    }
}

fn snapshot(c: &CollData) -> Vec<Value> {
    with_items(c, |v| v.clone()).unwrap_or_default()
}

fn find_index(cx: &mut dyn CallContext, items: &[Value], wanted: &Value) -> Option<usize> {
    items.iter().position(|v| cx.equals(v, wanted, true))
}

fn sort_items(
    cx: &mut dyn CallContext,
    items: &mut Vec<Value>,
    comparison: Option<&Value>,
) -> Result<(), RuntimeError> {
    let mut error: Option<RuntimeError> = None;
    let mut work = std::mem::take(items);
    work.sort_by(|a, b| match comparison {
        Some(cmp) => match call_value(cx, cmp, vec![a.clone(), b.clone()]) {
            Ok(v) => match plain_i128(&v) {
                Some(n) if n < 0 => Ordering::Less,
                Some(n) if n > 0 => Ordering::Greater,
                _ => Ordering::Equal,
            },
            Err(e) => {
                error = Some(e);
                Ordering::Equal
            }
        },
        None => cmp_values(cx, a, b),
    });
    *items = work;
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn range_error() -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentOutOfRangeException",
        "Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')",
    )
}

fn list_call(
    obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("add", 1) | ("addrange", 1) | ("insert", 2) => {
            list_call_add(obj, c, ty, kind, name, args, cx)
        }
        ("insertrange", 2) | ("remove", 1) => {
            list_call_insertrange(obj, c, ty, kind, name, args, cx)
        }
        ("removeat", 1) | ("removerange", 2) => {
            list_call_removeat(obj, c, ty, kind, name, args, cx)
        }
        ("removeall", 1) | ("clear", 0) | ("contains", 1) => {
            list_call_removeall(obj, c, ty, kind, name, args, cx)
        }
        ("indexof", 1..=3)
        | ("lastindexof", 1)
        | ("sort", 0 | 1)
        | ("reverse", 0)
        | ("toarray", 0) => list_call_indexof(obj, c, ty, kind, name, args, cx),
        ("getrange", 2) | ("copyto", 1..=3) => list_call_getrange(obj, c, ty, kind, name, args, cx),
        ("find" | "findlast", 1) | ("findall", 1) | ("findindex" | "findlastindex", 1) => {
            list_call_find(obj, c, ty, kind, name, args, cx)
        }
        ("exists", 1)
        | ("trueforall", 1)
        | ("foreach", 1)
        | ("convertall", 1)
        | ("getenumerator", 0)
        | ("clone", 0)
        | ("trimtosize" | "trimexcess" | "ensurecapacity", _) => {
            list_call_exists(obj, c, ty, kind, name, args, cx)
        }
        ("binarysearch", 1) | ("equals", 1) => {
            list_call_binarysearch(obj, c, ty, kind, name, args, cx)
        }
        _ => Ok(None),
    }
}
/// Handles the members of `list_call` from `add` onward that belong to this group.
fn list_call_add(
    _obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let arraylist = kind == Kind::ArrayList;
    match (name, args.len()) {
        ("add", 1) => {
            let v = conv(cx, ty, 0, &arg(args, 0))?;
            let n = with_items(c, |items| {
                items.push(v);
                items.len() - 1
            })
            .unwrap_or(0);
            Ok(Some(if arraylist {
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(n))
            } else {
                Value::AutomationNull
            }))
        }
        ("addrange", 1) => {
            let items = CollectionModule::items_for(cx, ty, &arg(args, 0))?;
            with_items(c, |v| v.extend(items));
            Ok(Some(Value::AutomationNull))
        }
        ("insert", 2) => {
            let i = to_usize(cx, &arg(args, 0), "index")?;
            let v = conv(cx, ty, 0, &arg(args, 1))?;
            let ok = with_items(c, |items| {
                if i > items.len() {
                    false
                } else {
                    items.insert(i, v);
                    true
                }
            })
            .unwrap_or(false);
            if ok {
                Ok(Some(Value::AutomationNull))
            } else {
                Err(range_error())
            }
        }
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `insertrange` onward that belong to this group.
fn list_call_insertrange(
    _obj: &BclObject,
    c: &CollData,
    ty: &BclType,
    kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let arraylist = kind == Kind::ArrayList;
    match (name, args.len()) {
        ("insertrange", 2) => {
            let i = to_usize(cx, &arg(args, 0), "index")?;
            let new = CollectionModule::items_for(cx, ty, &arg(args, 1))?;
            let ok = with_items(c, |items| {
                if i > items.len() {
                    false
                } else {
                    items.splice(i..i, new).for_each(drop);
                    true
                }
            })
            .unwrap_or(false);
            if ok {
                Ok(Some(Value::AutomationNull))
            } else {
                Err(range_error())
            }
        }
        ("remove", 1) => {
            let items = snapshot(c);
            match find_index(cx, &items, &arg(args, 0)) {
                Some(i) => {
                    with_items(c, |v| v.remove(i));
                    Ok(Some(if arraylist {
                        Value::AutomationNull
                    } else {
                        Value::Bool(true)
                    }))
                }
                None => Ok(Some(if arraylist {
                    Value::AutomationNull
                } else {
                    Value::Bool(false)
                })),
            }
        }
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `removeat` onward that belong to this group.
fn list_call_removeat(
    _obj: &BclObject,
    c: &CollData,
    _ty: &BclType,
    _kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("removeat", 1) => {
            let i = to_usize(cx, &arg(args, 0), "index")?;
            let ok = with_items(c, |v| {
                if i < v.len() {
                    v.remove(i);
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if ok {
                Ok(Some(Value::AutomationNull))
            } else {
                Err(range_error())
            }
        }
        ("removerange", 2) => {
            let (i, n) = (
                to_usize(cx, &arg(args, 0), "index")?,
                to_usize(cx, &arg(args, 1), "count")?,
            );
            let ok = with_items(c, |v| {
                if i + n <= v.len() {
                    v.drain(i..i + n);
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if ok {
                Ok(Some(Value::AutomationNull))
            } else {
                Err(arg_range("count"))
            }
        }
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `removeall` onward that belong to this group.
fn list_call_removeall(
    _obj: &BclObject,
    c: &CollData,
    _ty: &BclType,
    _kind: Kind,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("removeall", 1) => {
            let items = snapshot(c);
            let mut keep = Vec::with_capacity(items.len());
            let mut removed = 0;
            for item in items {
                if call_bool(cx, &arg(args, 0), vec![item.clone()])? {
                    removed += 1;
                } else {
                    keep.push(item);
                }
            }
            with_items(c, |v| *v = keep);
            Ok(Some(Value::Int32(removed)))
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
        _ => Ok(None),
    }
}

/// Handles the members of `list_call` from `indexof` onward that belong to this group.
fn list_call_indexof(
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
fn list_call_getrange(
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
fn list_call_find(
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
fn list_call_exists(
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
fn list_call_binarysearch(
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

fn queue_call(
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

fn linked_call(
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

fn with_set<R>(c: &CollData, f: impl FnOnce(&mut IndexMap<HashKey, Value>) -> R) -> Option<R> {
    match &mut *c.store.lock() {
        Store::Set(set) => Some(f(set)),
        _ => None,
    }
}

fn set_call(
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

fn with_map<R>(
    c: &CollData,
    f: impl FnOnce(&mut IndexMap<HashKey, (Value, Value)>) -> R,
) -> Option<R> {
    match &mut *c.store.lock() {
        Store::Map(map) => Some(f(map)),
        _ => None,
    }
}

fn map_call(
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

fn ht_key(cx: &mut dyn CallContext, value: &Value) -> Result<Value, RuntimeError> {
    if value.is_null() {
        return Err(arg_null("key"));
    }
    let _ = cx;
    Ok(value.clone())
}

fn ht_pair(key: Value, value: Value) -> ValueResult {
    kvp_value(true, key, value)
}

/// `System.Collections.Hashtable` and `OrderedDictionary`, on the
/// hashtable value of the runtime.
pub(crate) struct HashtableModule {
    pub(crate) ordered: bool,
}

impl HashtableModule {
    fn table(&self, target: &Value) -> Option<PsHashtable> {
        match target {
            Value::Hashtable(t) => Some(t.clone()),
            _ => None,
        }
    }
}

impl Module for HashtableModule {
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

    fn static_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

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
