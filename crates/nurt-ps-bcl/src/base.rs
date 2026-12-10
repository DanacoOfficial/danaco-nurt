// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::base
// Responsibility:   Type entries, the member dispatch trait and the emulated object wrapper.
// Dependencies:     nurt-ps-runtime, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Core of the emulated base class library.
//!
//! Every emulated type is an [`Entry`] of the table in `table.rs` with a
//! [`Module`] that implements its members. [`BclType`] is the [`PsType`]
//! the runtime sees; [`BclObject`] is the [`NetInstance`] of a reference
//! object. Member names reach a module already folded to lower case.

use std::any::Any;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::instance::NetInstance;
use nurt_ps_runtime::types::{MemberInfo, PsType, TypeKind, TypeRef};
use nurt_ps_runtime::value::{HashKey, Value, fold_case};
use parking_lot::RwLock;

use crate::table::TABLE;

/// Result of a member lookup: `Ok(None)` when the member does not exist.
pub(crate) type MemberResult = Result<Option<Value>, RuntimeError>;

/// Result of an operation that always yields a value.
pub(crate) type ValueResult = Result<Value, RuntimeError>;

/// Behaviour of one family of emulated types.
///
/// Member names are passed in lower case. A method returns `Ok(None)` for
/// a name it does not know and an error for a known name with arguments
/// that match no overload.
pub(crate) trait Module: Send + Sync {
    /// `[T]::new(args)`.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let _ = (args, cx);
        Err(crate::util::no_ctor(&ty.name))
    }

    /// Conversion of a value to the type before the general rules.
    fn convert_from(&self, ty: &BclType, value: &Value, cx: &mut dyn CallContext) -> MemberResult {
        let _ = (ty, value, cx);
        Ok(None)
    }

    /// Static property or field.
    fn static_get(&self, ty: &BclType, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let _ = (ty, name, cx);
        Ok(None)
    }

    /// Static property setter; `Ok(false)` when there is none.
    fn static_set(
        &self,
        ty: &BclType,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (ty, name, value, cx);
        Ok(false)
    }

    /// Static method.
    fn static_call(
        &self,
        ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let _ = (ty, name, args, cx);
        Ok(None)
    }

    /// Instance property of a value that is not an emulated object.
    fn prop(
        &self,
        ty: &BclType,
        target: &Value,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let _ = (ty, target, name, cx);
        Ok(None)
    }

    /// Instance method of a value that is not an emulated object.
    fn call(
        &self,
        ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let _ = (ty, target, name, args, cx);
        Ok(None)
    }

    /// Whether the module claims `value` as an instance of the type.
    fn is_instance(&self, ty: &BclType, value: &Value) -> Option<bool> {
        let _ = (ty, value);
        None
    }

    /// Static members for `Get-Member -Static`.
    fn static_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Instance members for `Get-Member`.
    fn instance_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Values of an enum type.
    fn enum_values(&self) -> Option<Vec<(String, i128)>> {
        None
    }

    /// Whether the enum is a flags enum.
    fn is_flags(&self) -> bool {
        false
    }

    /// Property of an emulated object.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let _ = (obj, name, cx);
        Ok(None)
    }

    /// Property setter of an emulated object.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (obj, name, value, cx);
        Ok(false)
    }

    /// Method of an emulated object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let _ = (obj, name, args, cx);
        Ok(None)
    }

    /// Elements of an enumerable object.
    fn obj_enumerate(&self, obj: &BclObject, cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        let _ = (obj, cx);
        None
    }

    /// Entries of a dictionary object.
    fn obj_entries(&self, obj: &BclObject) -> Option<Vec<(Value, Value)>> {
        let _ = obj;
        None
    }

    /// Indexer read.
    fn obj_index_get(
        &self,
        obj: &BclObject,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let _ = (obj, index, cx);
        Ok(None)
    }

    /// Indexer write.
    fn obj_index_set(
        &self,
        obj: &BclObject,
        index: &Value,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (obj, index, value, cx);
        Ok(false)
    }

    /// `ToString()` of an object.
    fn obj_text(&self, obj: &BclObject, cx: &mut dyn CallContext) -> String {
        let _ = cx;
        obj.ty.name.clone()
    }

    /// `Equals` of an object.
    fn obj_equals(&self, obj: &BclObject, other: &Value, cx: &mut dyn CallContext) -> bool {
        let _ = (obj, other, cx);
        false
    }

    /// `CompareTo` of an object.
    fn obj_compare(
        &self,
        obj: &BclObject,
        other: &Value,
        cx: &mut dyn CallContext,
    ) -> Option<Ordering> {
        let _ = (obj, other, cx);
        None
    }

    /// Hashtable key text of an object.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        let _ = obj;
        None
    }

    /// `Dispose()` of an object.
    fn obj_dispose(&self, obj: &BclObject) {
        let _ = obj;
    }
}

/// One row of the type table.
pub(crate) struct Entry {
    /// Full name; a generic definition carries its arity (`List`1`).
    pub(crate) name: &'static str,
    /// Kind of the type.
    pub(crate) kind: TypeKind,
    /// Full name of the base type; empty for none.
    pub(crate) base: &'static str,
    /// Full names of the implemented interfaces.
    pub(crate) interfaces: &'static [&'static str],
    /// Implementation.
    pub(crate) module: &'static dyn Module,
}

/// An emulated .NET type as the runtime sees it.
pub(crate) struct BclType {
    /// Full name; for a generic type the PowerShell form with arguments.
    pub(crate) name: String,
    /// The table row.
    pub(crate) entry: &'static Entry,
    /// Resolved generic arguments.
    pub(crate) args: Vec<TypeRef>,
}

impl fmt::Debug for BclType {
    /// Formats the type for debug output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BclType({})", self.name)
    }
}

static INDEX: LazyLock<HashMap<String, &'static Entry>> =
    LazyLock::new(|| TABLE.iter().map(|e| (fold_case(e.name), e)).collect());

static CACHE: LazyLock<RwLock<HashMap<String, Arc<BclType>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// The table row named `name`, compared without regard to case.
pub(crate) fn lookup_entry(name: &str) -> Option<&'static Entry> {
    INDEX.get(&fold_case(name)).copied()
}

/// Returns the number of the generic parameters of the type name.
fn arity_of(name: &str) -> usize {
    match name.rsplit_once('`') {
        Some((_, digits)) => digits.parse::<usize>().unwrap_or(0),
        None => 0,
    }
}

/// Returns the display name of the entry with the generic arguments.
fn display_name(entry: &Entry, args: &[TypeRef]) -> String {
    if args.is_empty() {
        return entry.name.to_owned();
    }
    let base = match entry.name.rsplit_once('`') {
        Some((head, _)) => head,
        None => entry.name,
    };
    let inner: Vec<&str> = args.iter().map(|a| a.full_name()).collect();
    format!("{base}[{}]", inner.join(","))
}

/// Resolves a type by full name and generic arguments, with a shared cache.
pub(crate) fn resolve_bt(name: &str, args: &[TypeRef]) -> Option<Arc<BclType>> {
    let entry = lookup_entry(name)?;
    if arity_of(entry.name) != args.len() {
        return None;
    }
    let key = display_name(entry, args);
    let cache_key = fold_case(&key);
    if let Some(found) = CACHE.read().get(&cache_key) {
        return Some(found.clone());
    }
    let created = Arc::new(BclType {
        name: key,
        entry,
        args: args.to_vec(),
    });
    CACHE.write().insert(cache_key, created.clone());
    Some(created)
}

/// Resolves a non-generic type as a [`TypeRef`].
pub(crate) fn type_ref(name: &str) -> Option<TypeRef> {
    let found: Option<Arc<BclType>> = resolve_bt(name, &[]);
    found.map(|t| -> TypeRef { t })
}

/// Default of [`PsType::is_instance`], shared with the overrides.
pub(crate) fn default_is_instance(ty: &dyn PsType, value: &Value) -> bool {
    let target = fold_case(ty.full_name());
    let mut current = match value {
        Value::Instance(instance) => Some(instance.ps_type()),
        other => {
            return other
                .type_name()
                .is_some_and(|name| fold_case(&name) == target);
        }
    };
    while let Some(t) = current {
        if fold_case(t.full_name()) == target
            || t.interfaces()
                .iter()
                .any(|interface| fold_case(interface) == target)
        {
            return true;
        }
        current = t.base_type();
    }
    false
}

/// Returns the hash code of the value.
fn value_hash(value: &Value) -> i32 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    HashKey::from_value(value, true).hash(&mut hasher);
    (hasher.finish() & 0x7fff_ffff) as i32
}

impl PsType for BclType {
    /// Returns the full name of the type.
    fn full_name(&self) -> &str {
        &self.name
    }

    /// Returns the kind of the type.
    fn kind(&self) -> TypeKind {
        self.entry.kind
    }

    /// Returns the base type when the type has one.
    fn base_type(&self) -> Option<TypeRef> {
        if self.entry.base.is_empty() {
            None
        } else {
            type_ref(self.entry.base)
        }
    }

    /// Returns the names of the interfaces of the type.
    fn interfaces(&self) -> Vec<String> {
        self.entry
            .interfaces
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    /// Returns the generic arguments of the type.
    fn generic_arguments(&self) -> Vec<TypeRef> {
        self.args.clone()
    }

    /// Returns whether the value is an instance of the type.
    fn is_instance(&self, value: &Value) -> bool {
        match self.entry.module.is_instance(self, value) {
            Some(answer) => answer,
            None => default_is_instance(self, value),
        }
    }

    /// Converts the value to the type.
    fn convert_from(
        &self,
        value: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.entry.module.convert_from(self, value, cx)
    }

    /// Constructs a value of the type from the arguments.
    fn construct(&self, args: &[Value], cx: &mut dyn CallContext) -> Result<Value, RuntimeError> {
        self.entry.module.construct(self, args, cx)
    }

    /// Returns the value of the static member with the name.
    fn get_static(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.entry.module.static_get(self, &name.to_lowercase(), cx)
    }

    /// Sets the static member with the name to the value.
    fn set_static(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        self.entry
            .module
            .static_set(self, &name.to_lowercase(), value, cx)
    }

    /// Invokes the static method with the name.
    fn invoke_static(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let key = name.to_lowercase();
        if let Some(found) = self.entry.module.static_call(self, &key, args, cx)? {
            return Ok(Some(found));
        }
        match (key.as_str(), args) {
            ("equals", [left, right]) => Ok(Some(Value::Bool(cx.equals(left, right, true)))),
            ("referenceequals", [left, right]) => Ok(Some(Value::Bool(left == right))),
            _ => Ok(None),
        }
    }

    /// Returns the value of the instance property of the target.
    fn get_instance_property(
        &self,
        target: &Value,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.entry
            .module
            .prop(self, target, &name.to_lowercase(), cx)
    }

    /// Invokes the instance method of the target.
    fn invoke_instance_method(
        &self,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let key = name.to_lowercase();
        if let Some(found) = self.entry.module.call(self, target, &key, args, cx)? {
            return Ok(Some(found));
        }
        match (key.as_str(), args) {
            ("tostring", []) => Ok(Some(Value::string(cx.to_text(target)))),
            ("equals", [other]) => Ok(Some(Value::Bool(cx.equals(target, other, true)))),
            ("gethashcode", []) => Ok(Some(Value::Int32(value_hash(target)))),
            ("compareto", [other]) => {
                let order = cx.compare(target, other, true)?;
                Ok(Some(Value::Int32(match order {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                })))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        self.entry.module.static_members()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        self.entry.module.instance_members()
    }

    /// Returns the names and the values of the enumeration.
    fn enum_values(&self) -> Option<Vec<(String, i128)>> {
        self.entry.module.enum_values()
    }

    /// Returns whether the enumeration is a set of flags.
    fn is_flags(&self) -> bool {
        self.entry.module.is_flags()
    }
}

/// An object of an emulated reference type.
pub(crate) struct BclObject {
    /// Type of the object.
    pub(crate) ty: Arc<BclType>,
    /// State owned by the module of the type.
    pub(crate) data: Box<dyn Any + Send + Sync>,
    me: std::sync::Weak<BclObject>,
}

impl fmt::Debug for BclObject {
    /// Formats the object for debug output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BclObject({})", self.ty.name)
    }
}

impl BclObject {
    /// The state as `T`, when the object holds a `T`.
    pub(crate) fn data<T: 'static>(&self) -> Option<&T> {
        self.data.downcast_ref::<T>()
    }

    /// The object as a value, for methods that return `this`.
    pub(crate) fn this(&self) -> Value {
        match self.me.upgrade() {
            Some(arc) => Value::Instance(arc),
            None => Value::Null,
        }
    }
}

/// Creates an object of the non-generic type `name`.
pub(crate) fn make<T: Any + Send + Sync>(name: &str, data: T) -> Result<Value, RuntimeError> {
    make_generic(name, &[], data)
}

/// Creates an object of the type `name` with generic arguments.
pub(crate) fn make_generic<T: Any + Send + Sync>(
    name: &str,
    args: &[TypeRef],
    data: T,
) -> Result<Value, RuntimeError> {
    match resolve_bt(name, args) {
        Some(ty) => Ok(wrap(ty, data)),
        None => Err(RuntimeError::dotnet_unavailable(name)),
    }
}

/// Wraps `data` as an object of `ty`.
pub(crate) fn wrap<T: Any + Send + Sync>(ty: Arc<BclType>, data: T) -> Value {
    let object = Arc::new_cyclic(|me| BclObject {
        ty,
        data: Box::new(data),
        me: me.clone(),
    });
    Value::Instance(object)
}

/// The object inside `value` when it is an emulated object holding `T`.
pub(crate) fn as_obj(value: &Value) -> Option<&BclObject> {
    match value {
        Value::Instance(instance) => instance.as_any().downcast_ref::<BclObject>(),
        _ => None,
    }
}

/// The state of `value` as `T`.
pub(crate) fn state_of<T: 'static>(value: &Value) -> Option<&T> {
    as_obj(value).and_then(|o| o.data::<T>())
}

impl NetInstance for BclObject {
    /// Returns the type of the object.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
    }

    /// Returns the object as a dynamic value.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property with the name.
    fn get_property(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.ty.entry.module.obj_get(self, &name.to_lowercase(), cx)
    }

    /// Sets the property with the name to the value.
    fn set_property(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        self.ty
            .entry
            .module
            .obj_set(self, &name.to_lowercase(), value, cx)
    }

    /// Invokes the method with the name.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let key = name.to_lowercase();
        if let Some(found) = self.ty.entry.module.obj_call(self, &key, args, cx)? {
            return Ok(Some(found));
        }
        match (key.as_str(), args) {
            ("tostring", []) => Ok(Some(Value::string(self.to_text(cx)))),
            ("equals", [other]) => Ok(Some(Value::Bool(self.equals(other, cx)))),
            ("gethashcode", []) => {
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                match self.hash_key() {
                    Some(text) => text.hash(&mut hasher),
                    None => (self as *const BclObject as usize).hash(&mut hasher),
                }
                Ok(Some(Value::Int32((hasher.finish() & 0x7fff_ffff) as i32)))
            }
            ("gettype", []) => Ok(Some(Value::Type(self.ty.clone()))),
            ("compareto", [other]) => match self.compare(other, cx) {
                Some(Ordering::Less) => Ok(Some(Value::Int32(-1))),
                Some(Ordering::Equal) => Ok(Some(Value::Int32(0))),
                Some(Ordering::Greater) => Ok(Some(Value::Int32(1))),
                None => Err(RuntimeError::argument(
                    "Object must be of the same type as this instance.",
                )),
            },
            ("dispose", []) => {
                self.dispose();
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the members of the object.
    fn members(&self) -> Vec<MemberInfo> {
        self.ty.entry.module.instance_members()
    }

    /// Returns the items that the object enumerates.
    fn enumerate(&self, cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        self.ty.entry.module.obj_enumerate(self, cx)
    }

    /// Returns the entries of the object as a dictionary.
    fn dictionary_entries(&self) -> Option<Vec<(Value, Value)>> {
        self.ty.entry.module.obj_entries(self)
    }

    /// Returns the item at the index.
    fn index_get(
        &self,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.ty.entry.module.obj_index_get(self, index, cx)
    }

    /// Sets the item at the index to the value.
    fn index_set(
        &self,
        index: &Value,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        self.ty.entry.module.obj_index_set(self, index, value, cx)
    }

    /// Returns the text of the object.
    fn to_text(&self, cx: &mut dyn CallContext) -> String {
        self.ty.entry.module.obj_text(self, cx)
    }

    /// Returns whether the object equals the other value.
    fn equals(&self, other: &Value, cx: &mut dyn CallContext) -> bool {
        self.ty.entry.module.obj_equals(self, other, cx)
    }

    /// Compares the object with the other value.
    fn compare(&self, other: &Value, cx: &mut dyn CallContext) -> Option<Ordering> {
        self.ty.entry.module.obj_compare(self, other, cx)
    }

    /// Returns the key under which the object is hashed.
    fn hash_key(&self) -> Option<String> {
        self.ty.entry.module.obj_hash_key(self)
    }

    /// Disposes the object.
    fn dispose(&self) {
        self.ty.entry.module.obj_dispose(self);
    }
}

/// Builds `Get-Member` rows from name and definition pairs; a definition
/// that contains `{get` describes a property, any other a method.
pub(crate) fn defs(rows: &[(&str, &str)], is_static: bool) -> Vec<MemberInfo> {
    let mut out: Vec<MemberInfo> = Vec::new();
    for (name, definition) in rows {
        let mut member = if definition.contains("{get") {
            MemberInfo::property(name, definition)
        } else {
            MemberInfo::method(name, definition)
        };
        if is_static {
            member = member.into_static();
        }
        out.push(member);
    }
    out
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
