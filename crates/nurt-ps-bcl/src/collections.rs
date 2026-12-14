// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::collections
// Responsibility:   System.Collections, System.Collections.Generic and related collection types.
// Dependencies:     nurt-ps-runtime, indexmap, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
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

/// Builds the string comparer with the case and ordinal settings.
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
    /// Returns the value of the static member with the name.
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

    /// Calls the method with the name on the object.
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

    /// Returns the descriptions of the instance members.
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

    /// Returns the descriptions of the static members.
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

/// Returns whether the comparer in the value ignores the case.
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

/// Returns the kind of the collection with the type name.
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

/// Converts the value at the index to the type.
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

/// Compares the two values for ordering.
fn cmp_values(cx: &mut dyn CallContext, a: &Value, b: &Value) -> Ordering {
    if let (Value::String(x), Value::String(y)) = (a, b) {
        return culture_compare(x, y);
    }
    cx.compare(a, b, true).unwrap_or(Ordering::Equal)
}

/// Runs the script block with the arguments and returns its result.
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

/// Returns the hash key of the value.
fn hash_of(value: &Value, case_sensitive: bool) -> HashKey {
    HashKey::from_value(value, case_sensitive)
}

/// Creates the collection of the type with the store.
fn new_coll(ty: &BclType, store: Store, case_sensitive: bool) -> ValueResult {
    let non_generic = !ty.entry.name.contains('`');
    let data = CollData {
        store: Mutex::new(store),
        case_sensitive,
        non_generic,
    };
    make_generic(ty.entry.name, &ty.args, data)
}

/// Inserts the key and the value into the sorted map.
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

/// Builds the error that reports that the key was not found.
fn key_not_found(cx: &mut dyn CallContext, key: &Value) -> RuntimeError {
    RuntimeError::new(
        "System.Collections.Generic.KeyNotFoundException",
        format!(
            "The given key '{}' was not present in the dictionary.",
            cx.to_text(key)
        ),
    )
}

/// Builds the error that reports that the collection is empty.
fn empty_error(what: &str) -> RuntimeError {
    RuntimeError::invalid_operation(format!("{what} empty."))
}

/// Returns the object type.
fn object_type() -> Result<TypeRef, RuntimeError> {
    type_ref("System.Object").ok_or_else(|| RuntimeError::dotnet_unavailable("System.Object"))
}

/// Builds the key and value pair.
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
    /// Constructs the value of the type from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let [k, v] = args else {
            return Err(crate::util::no_ctor(&ty.name));
        };
        let key = conv(cx, ty, 0, k)?;
        let value = conv(cx, ty, 1, v)?;
        make_generic(ty.entry.name, &ty.args, PairData { key, value })
    }

    /// Returns the value of the property with the name.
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

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, cx: &mut dyn CallContext) -> String {
        match obj.data::<PairData>() {
            Some(p) => format!("[{}, {}]", cx.to_text(&p.key), cx.to_text(&p.value)),
            None => String::new(),
        }
    }

    /// Returns the descriptions of the instance members.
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

/// Returns the entries of the collection.
fn entries_of(coll: &CollData) -> Vec<(Value, Value)> {
    match &*coll.store.lock() {
        Store::Map(map) => map.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// Collection objects.
pub(crate) struct CollectionModule;

impl CollectionModule {
    /// Returns the items of the source for the type.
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

/// Returns the key and value pairs of the source.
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
    /// Constructs the value of the type from the arguments.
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

    /// Returns the value of the property with the name.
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

    /// Sets the property with the name to the value.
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

    /// Calls the method with the name on the object.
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

    /// Returns the items that the object enumerates.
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

    /// Returns the entries of the object as a dictionary.
    fn obj_entries(&self, obj: &BclObject) -> Option<Vec<(Value, Value)>> {
        let c = obj.data::<CollData>()?;
        match &*c.store.lock() {
            Store::Map(m) => Some(m.values().cloned().collect()),
            _ => None,
        }
    }

    /// Returns the item at the index.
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

    /// Sets the item at the index to the value.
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

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.ty.name.clone()
    }

    /// Returns the descriptions of the instance members.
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

/// Builds the linked list node holding the value.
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
    /// Returns the value of the property with the name.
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

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(&[("Value", "System.Object Value {get;}")], false)
    }
}

/// Runs the function on the items of the list collection when it is a list.
fn with_items<R>(c: &CollData, f: impl FnOnce(&mut Vec<Value>) -> R) -> Option<R> {
    match &mut *c.store.lock() {
        Store::Items(items) => Some(f(items)),
        _ => None,
    }
}

/// Returns a copy of the items of the collection.
fn snapshot(c: &CollData) -> Vec<Value> {
    with_items(c, |v| v.clone()).unwrap_or_default()
}

/// Returns the index of the wanted value in the items when it is present.
fn find_index(cx: &mut dyn CallContext, items: &[Value], wanted: &Value) -> Option<usize> {
    items.iter().position(|v| cx.equals(v, wanted, true))
}

/// Sorts the items, optionally with the comparison script block.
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

/// Builds the error that reports an index out of range.
fn range_error() -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentOutOfRangeException",
        "Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')",
    )
}

/// Calls the method of the list with the name on the object.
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

mod collection_members;
pub(crate) use self::collection_members::*;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
