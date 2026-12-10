// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::members
// Responsibility:   Member access, method calls, indexing and the intrinsic members.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Member access.
//!
//! `$x.Name` looks at the extended members of a `PSObject`, at the
//! properties of an emulated instance, at the keys of a hashtable, at the
//! properties of the type of the value and at the intrinsic members `Count`,
//! `Length`, `ForEach()`, `Where()`, `PSObject` and `GetType()`. A property
//! read on an array that has no such property is enumerated over the
//! elements (member enumeration).

use std::any::Any;
use std::sync::Arc;

use crate::context::CallContext;
use crate::convert::int_of;
use crate::error::{ErrorCategory, RuntimeError};
use crate::instance::NetInstance;
use crate::interp::{Flow, Interp, R, rt_err};
use crate::lang_types::plain_type_direct;
use crate::psobject::{PsMember, PsObject};
use crate::types::{MemberInfo, MemberKind, TypeRef};
use crate::value::{PsArray, Value, arg, fold_case};

/// Builds the error for the property that was not found.
fn property_not_found(name: &str, settable: bool) -> RuntimeError {
    let message = if settable {
        format!(
            "The property '{name}' cannot be found on this object. Verify that the property exists and can be set."
        )
    } else {
        format!(
            "The property '{name}' cannot be found on this object. Verify that the property exists."
        )
    };
    RuntimeError::new(
        "System.Management.Automation.PropertyNotFoundException",
        message,
    )
    .with_id(if settable {
        "PropertyAssignmentException"
    } else {
        "PropertyNotFoundStrict"
    })
    .with_category(ErrorCategory::InvalidOperation)
}

/// Builds the error for the method that was not found.
fn method_not_found(target: &Value, name: &str) -> RuntimeError {
    let type_name = target
        .type_name()
        .map_or_else(|| "null".to_owned(), |n| format!("[{n}]"));
    RuntimeError::new(
        "System.Management.Automation.RuntimeException",
        format!(
            "Method invocation failed because {type_name} does not contain a method named '{name}'."
        ),
    )
    .with_id("MethodNotFound")
    .with_category(ErrorCategory::InvalidOperation)
}

/// Builds the error for the method call on a null value.
fn null_method_call() -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.RuntimeException",
        "You cannot call a method on a null-valued expression.",
    )
    .with_id("InvokeMethodOnNull")
    .with_category(ErrorCategory::InvalidOperation)
}

/// Builds the error for the invalid index.
fn index_error(message: &str, id: &str) -> RuntimeError {
    RuntimeError::new("System.Management.Automation.RuntimeException", message)
        .with_id(id)
        .with_category(ErrorCategory::InvalidOperation)
}

/// A `PSObject` view of a value: `$x.PSObject`.
#[derive(Debug)]
pub(crate) struct PsObjectView {
    target: Value,
    ty: TypeRef,
}

/// A collection of member descriptions: `$x.PSObject.Properties`.
#[derive(Debug)]
pub(crate) struct MemberCollection {
    items: Vec<Value>,
    ty: TypeRef,
}

impl MemberCollection {
    /// Builds the member collection from the items.
    fn new(items: Vec<Value>) -> Value {
        Value::Instance(Arc::new(MemberCollection {
            items,
            ty: plain_type_direct("System.Management.Automation.PSMemberInfoCollection"),
        }))
    }

    /// Returns the name of the member item.
    fn name_of(item: &Value) -> Option<String> {
        if let Value::Object(object) = item
            && let Some(PsMember::NoteProperty {
                value: Value::String(name),
                ..
            }) = object.member("Name")
        {
            return Some(name.to_string());
        }
        None
    }
}

impl NetInstance for MemberCollection {
    /// Returns the type of the collection.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
    }

    /// Returns the collection for downcasting.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "count" | "length" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                self.items.len(),
            ))),
            _ => None,
        })
    }

    /// Invokes the method of the collection.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        if name.eq_ignore_ascii_case("match") && args.len() == 1 {
            let pattern = cx.to_text(&arg(args, 0));
            let found: Vec<Value> = self
                .items
                .iter()
                .filter(|item| {
                    MemberCollection::name_of(item)
                        .is_some_and(|n| crate::operators::wildcard_match(&pattern, &n, true))
                })
                .cloned()
                .collect();
            return Ok(Some(MemberCollection::new(found)));
        }
        Ok(None)
    }

    /// Returns the items of the collection for enumeration.
    fn enumerate(&self, _cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        Some(self.items.clone())
    }

    /// Returns the item at the index.
    fn index_get(
        &self,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        match index {
            Value::String(name) => Ok(Some(
                self.items
                    .iter()
                    .find(|item| {
                        MemberCollection::name_of(item)
                            .is_some_and(|n| n.eq_ignore_ascii_case(name))
                    })
                    .cloned()
                    .unwrap_or(Value::Null),
            )),
            other => match int_of(other) {
                Some(position) => Ok(Some(
                    usize::try_from(position)
                        .ok()
                        .and_then(|i| self.items.get(i).cloned())
                        .unwrap_or(Value::Null),
                )),
                None => {
                    let _ = cx;
                    Ok(None)
                }
            },
        }
    }
}

/// Builds the description of the member.
fn member_description(name: &str, value: Value, member_type: &str, type_name: &str) -> Value {
    let object = PsObject::custom();
    object.insert_type_name("System.Management.Automation.PSMemberInfo");
    object.set_note("Name", Value::from(name));
    object.set_note("Value", value);
    object.set_note("MemberType", Value::from(member_type));
    object.set_note("TypeNameOfValue", Value::from(type_name));
    object.set_note("IsSettable", Value::Bool(true));
    object.set_note("IsGettable", Value::Bool(true));
    Value::Object(Arc::new(object))
}

impl NetInstance for PsObjectView {
    /// Returns the type of the member object.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
    }

    /// Returns the member object for downcasting.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let lower = name.to_ascii_lowercase();
        Ok(match lower.as_str() {
            "baseobject" => Some(match &self.target {
                Value::Object(object) => object.base_value().unwrap_or_else(|| self.target.clone()),
                other => other.clone(),
            }),
            "typenames" => {
                let names: Vec<String> = match &self.target {
                    Value::Object(object) if object.is_custom() => object.type_names(),
                    other => {
                        let mut names = Vec::new();
                        let mut current =
                            cx.types()
                                .resolve(&other.type_name().unwrap_or_default(), &[], &[]);
                        if let Value::Instance(instance) = other {
                            current = Some(instance.ps_type());
                        }
                        while let Some(ty) = current {
                            names.push(ty.full_name().to_owned());
                            current = ty.base_type();
                        }
                        if names.is_empty() {
                            names.push(other.type_name().unwrap_or_default());
                        }
                        if !names.iter().any(|n| n == "System.Object") {
                            names.push("System.Object".to_owned());
                        }
                        names
                    }
                };
                Some(Value::array(names.into_iter().map(Value::from).collect()))
            }
            "properties" | "members" => {
                let mut items = Vec::new();
                match &self.target {
                    Value::Object(object) => {
                        for member in object.members() {
                            if let PsMember::NoteProperty { name, value } = &member {
                                let type_name = value.type_name().unwrap_or_default();
                                items.push(member_description(
                                    name,
                                    value.clone(),
                                    "NoteProperty",
                                    &type_name,
                                ));
                            } else if member.is_property() {
                                items.push(member_description(
                                    member.name(),
                                    Value::Null,
                                    member.member_type(),
                                    "System.Object",
                                ));
                            }
                        }
                        if let Some(base) = object.base_value() {
                            items.extend(base_properties(&base, cx));
                        }
                    }
                    other => items.extend(base_properties(other, cx)),
                }
                Some(MemberCollection::new(items))
            }
            "methods" => Some(MemberCollection::new(Vec::new())),
            _ => None,
        })
    }

    /// Invokes the method of the member object.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        // `$o.PSObject.Copy()`: a new object with the same members; the
        // values themselves are shared, as in PowerShell.
        if name.eq_ignore_ascii_case("copy") && args.is_empty() {
            return Ok(Some(match &self.target {
                Value::Object(object) => Value::Object(Arc::new(object.shallow_copy())),
                other => other.clone(),
            }));
        }
        Ok(None)
    }
}

/// Returns the base properties of the value.
fn base_properties(value: &Value, cx: &mut dyn CallContext) -> Vec<Value> {
    let mut items = Vec::new();
    match value {
        Value::Instance(instance) => {
            for member in instance.members() {
                if matches!(member.kind, MemberKind::Property | MemberKind::Field)
                    && !member.is_static
                {
                    let property = instance
                        .get_property(&member.name, cx)
                        .ok()
                        .flatten()
                        .unwrap_or(Value::Null);
                    let type_name = property.type_name().unwrap_or_default();
                    items.push(member_description(
                        &member.name,
                        property,
                        "Property",
                        &type_name,
                    ));
                }
            }
        }
        Value::Hashtable(table) => {
            for (key, entry) in table.entries() {
                let name = cx.to_text(&key);
                let type_name = entry.type_name().unwrap_or_default();
                items.push(member_description(&name, entry, "Property", &type_name));
            }
        }
        _ => {}
    }
    items
}

impl Interp {
    /// `$x.PSObject`.
    fn ps_object_view(&self, target: &Value) -> Value {
        Value::Instance(Arc::new(PsObjectView {
            target: target.clone(),
            ty: plain_type_direct("System.Management.Automation.PSObject"),
        }))
    }

    /// Reads the value of the extended member.
    fn read_extended(&mut self, object: &Arc<PsObject>, member: &PsMember) -> R<Value> {
        match member {
            PsMember::NoteProperty { value, .. } => Ok(value.clone()),
            PsMember::AliasProperty {
                target,
                conversion_type,
                ..
            } => {
                let value = self.get_member(&Value::Object(object.clone()), target)?;
                match conversion_type {
                    Some(type_name) => Ok(self.convert_to_name(&value, type_name)?),
                    None => Ok(value),
                }
            }
            PsMember::ScriptProperty { getter, .. } => match getter {
                Some(block) => {
                    let output =
                        self.invoke_with_this(block, Value::Object(object.clone()), vec![])?;
                    Ok(crate::eval::value_of_output(output))
                }
                None => Ok(Value::Null),
            },
            PsMember::ScriptMethod { .. }
            | PsMember::CodeMethod { .. }
            | PsMember::ParameterizedProperty { .. } => Ok(Value::Null),
            PsMember::CodeProperty { getter, .. } => match getter {
                Some(method) => {
                    self.invoke_code_method(method, Value::Object(object.clone()), vec![])
                }
                None => Ok(Value::Null),
            },
            PsMember::PropertySet { name, .. } | PsMember::MemberSet { name, .. } => {
                Ok(Value::from(name.as_str()))
            }
        }
    }

    /// Calls the static method `Type::Method` of a `CodeProperty` or a
    /// `CodeMethod` with the object first and then the arguments.
    pub(crate) fn invoke_code_method(
        &mut self,
        reference: &str,
        this: Value,
        args: Vec<Value>,
    ) -> R<Value> {
        let Some((type_name, method)) = reference.rsplit_once("::") else {
            return Err(Flow::from(RuntimeError::runtime(format!(
                "The code reference '{reference}' must have the form 'Type::Method'."
            ))));
        };
        let ty = self.resolve_type_text(type_name.trim_matches(['[', ']']))?;
        let mut all = vec![this];
        all.extend(args);
        self.invoke_static_member(&ty, method, all)
    }

    /// Converts to the type named `type_name`.
    pub(crate) fn convert_to_name(
        &mut self,
        value: &Value,
        type_name: &str,
    ) -> Result<Value, RuntimeError> {
        let ty = self.resolve_type_text(type_name)?;
        self.convert_value(value, &ty)
    }

    /// Reads a member without reporting a missing one.
    pub(crate) fn try_get_member(&mut self, target: &Value, name: &str) -> R<Option<Value>> {
        let lower = name.to_ascii_lowercase();
        match target {
            Value::Null | Value::AutomationNull => {
                return Ok(match lower.as_str() {
                    "count" | "length" => Some(Value::Int32(0)),
                    _ => None,
                });
            }
            Value::Object(object) => {
                if let Some(member) = object.member(name) {
                    return Ok(Some(self.read_extended(object, &member)?));
                }
                if let Some(base) = object.base_value()
                    && let Some(found) = self.try_get_member(&base, name)?
                {
                    return Ok(Some(found));
                }
            }
            Value::Hashtable(table) => {
                if let Some(found) = table.get(&Value::from(name)) {
                    return Ok(Some(found));
                }
            }
            Value::Instance(instance) => {
                let instance = instance.clone();
                if let Some(found) = instance.get_property(name, self)? {
                    return Ok(Some(found));
                }
                if let Some(entries) = instance.dictionary_entries() {
                    for (key, entry) in entries {
                        if self.text_of(&key).eq_ignore_ascii_case(name) {
                            return Ok(Some(entry));
                        }
                    }
                }
            }
            Value::Type(ty) => {
                if let Some(found) = type_property(ty, &lower) {
                    return Ok(Some(found));
                }
            }
            _ => {}
        }
        if lower == "psobject" {
            return Ok(Some(self.ps_object_view(target)));
        }
        if lower == "psbase" || lower == "psadapted" || lower == "psextended" {
            return Ok(Some(match target {
                Value::Object(object) => object.base_value().unwrap_or_else(|| target.clone()),
                other => other.clone(),
            }));
        }
        if lower == "pstypenames" {
            let view = self.ps_object_view(target);
            return self.try_get_member(&view, "typenames");
        }
        if let Some(ty) = self.type_of(target) {
            let scalar = match target {
                Value::Object(object) => object.base_value(),
                other => Some(other.clone()),
            };
            if let Some(scalar) = scalar
                && let Some(found) = ty.get_instance_property(&scalar, name, self)?
            {
                return Ok(Some(found));
            }
        }
        let enumerable: Option<Vec<Value>> = match target {
            Value::Array(array) => Some(array.to_vec()),
            Value::Instance(instance) => {
                let instance = instance.clone();
                instance.enumerate(self)
            }
            _ => None,
        };
        if let Some(items) = enumerable {
            if lower == "count" || lower == "length" {
                return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    items.len(),
                ))));
            }
            let mut results = Vec::new();
            for item in items {
                if item.is_null() {
                    continue;
                }
                if let Some(found) = self.try_get_member(&item, name)? {
                    results.push(found);
                }
            }
            return Ok(match results.len() {
                0 => None,
                1 => results.pop(),
                _ => Some(Value::array(results)),
            });
        }
        if (lower == "count" || lower == "length")
            && (!matches!(target, Value::Instance(_)) || target.type_name().is_some())
        {
            let enumerated = match target {
                Value::Instance(instance) => {
                    let instance = instance.clone();
                    instance.enumerate(self)
                }
                _ => None,
            };
            return Ok(Some(Value::Int32(enumerated.map_or(1, |items| {
                num_traits::AsPrimitive::<i32>::as_(items.len())
            }))));
        }
        Ok(None)
    }

    /// `$x.Name`.
    pub(crate) fn get_member(&mut self, target: &Value, name: &str) -> R<Value> {
        if let Some(found) = self.try_get_member(target, name)? {
            return Ok(found);
        }
        if self.strict_version() >= 2 || (self.strict_version() >= 1 && !target.is_null()) {
            return Err(Flow::from(property_not_found(name, false)));
        }
        Ok(Value::Null)
    }

    /// `$x.Name = value`.
    pub(crate) fn set_member_value(
        &mut self,
        target: &Value,
        name: &str,
        value: Value,
    ) -> Result<(), RuntimeError> {
        match target {
            Value::Hashtable(table) => {
                table.insert(Value::from(name), value);
                return Ok(());
            }
            Value::Object(object) => {
                if let Some(member) = object.member(name) {
                    match member {
                        PsMember::NoteProperty { .. } => {
                            object.set_note(name, value);
                            return Ok(());
                        }
                        PsMember::ScriptProperty {
                            setter: Some(block),
                            ..
                        } => {
                            self.invoke_with_this(&block, target.clone(), vec![value])
                                .map_err(Flow::into_error)?;
                            return Ok(());
                        }
                        PsMember::AliasProperty { target: alias, .. } => {
                            return self.set_member_value(target, &alias, value);
                        }
                        _ => {}
                    }
                }
                if let Some(base) = object.base_value() {
                    return self.set_member_value(&base, name, value);
                }
                return Err(property_not_found(name, true));
            }
            Value::Instance(instance) => {
                let instance = instance.clone();
                if instance.set_property(name, value.clone(), self)? {
                    return Ok(());
                }
                if let Some(ty) = self.type_of(target)
                    && ty.set_instance_property(target, name, value, self)?
                {
                    return Ok(());
                }
                return Err(property_not_found(name, true));
            }
            _ => {}
        }
        if let Some(ty) = self.type_of(target)
            && ty.set_instance_property(target, name, value, self)?
        {
            return Ok(());
        }
        Err(property_not_found(name, true))
    }

    /// `[T]::Name`.
    pub(crate) fn get_static_member(&mut self, ty: &TypeRef, name: &str) -> R<Value> {
        if let Some(found) = ty.get_static(name, self)? {
            return Ok(found);
        }
        if let Some(values) = ty.enum_values()
            && let Some((_, number)) = values
                .iter()
                .find(|(entry, _)| entry.eq_ignore_ascii_case(name))
        {
            return Ok(Value::Enum(crate::value::EnumValue {
                enum_type: ty.clone(),
                value: *number,
            }));
        }
        if self.strict_version() >= 1 {
            return Err(Flow::from(
                RuntimeError::runtime(format!(
                    "Unable to find type [{}] or static member '{name}'.",
                    ty.full_name()
                ))
                .with_id("StaticMemberNotFound"),
            ));
        }
        Ok(Value::Null)
    }

    /// `[T]::Name = value`.
    pub(crate) fn set_static_member(&mut self, ty: &TypeRef, name: &str, value: Value) -> R<()> {
        if ty.set_static(name, value, self)? {
            return Ok(());
        }
        Err(Flow::from(property_not_found(name, true)))
    }

    /// `[T]::Name(args)`.
    pub(crate) fn invoke_static_member(
        &mut self,
        ty: &TypeRef,
        name: &str,
        args: Vec<Value>,
    ) -> R<Value> {
        if let Some(found) = ty.invoke_static(name, &args, self)? {
            return Ok(match found {
                Value::AutomationNull => Value::AutomationNull,
                other => other,
            });
        }
        if name.eq_ignore_ascii_case("new") {
            return Ok(ty.construct(&args, self)?);
        }
        if name.eq_ignore_ascii_case("equals") && args.len() == 2 {
            return Ok(Value::Bool(self.values_equal(
                &arg(&args, 0),
                &arg(&args, 1),
                true,
            )));
        }
        if name.eq_ignore_ascii_case("referenceequals") && args.len() == 2 {
            let same = match (&arg(&args, 0), &arg(&args, 1)) {
                (Value::Array(a), Value::Array(b)) => a.same(b),
                (Value::Hashtable(a), Value::Hashtable(b)) => Arc::ptr_eq(&a.data, &b.data),
                (Value::Object(a), Value::Object(b)) => Arc::ptr_eq(a, b),
                (Value::Instance(a), Value::Instance(b)) => Arc::ptr_eq(a, b),
                (a, b) => a == b,
            };
            return Ok(Value::Bool(same));
        }
        Err(Flow::from(
            RuntimeError::new(
                "System.Management.Automation.RuntimeException",
                format!(
                    "Method invocation failed because [{}] does not contain a method named '{name}'.",
                    ty.full_name()
                ),
            )
            .with_id("MethodNotFound")
            .with_category(ErrorCategory::InvalidOperation),
        ))
    }

    /// Returns the elements of the target as a list.
    fn elements_of(&mut self, target: &Value) -> Vec<Value> {
        match target {
            Value::Null | Value::AutomationNull => Vec::new(),
            other => match self.enumerate_value(other) {
                Some(items) => items,
                None => vec![other.clone()],
            },
        }
    }

    /// Evaluates the intrinsic Where method.
    fn intrinsic_where(&mut self, target: &Value, args: &[Value]) -> R<Value> {
        let Some(Value::ScriptBlock(block)) = args.first() else {
            return Err(rt_err("The Where method requires a script block."));
        };
        let mode = match args.get(1) {
            Some(value) => self.text_of(value).to_ascii_lowercase(),
            None => "default".to_owned(),
        };
        let limit = args
            .get(2)
            .and_then(int_of)
            .map(|n| num_traits::AsPrimitive::<usize>::as_(n.max(0)));
        let items = self.elements_of(target);
        let mut matched = Vec::new();
        let mut rest = Vec::new();
        let mut skipping = mode == "skipuntil";
        let mut stopped = false;
        for item in items {
            if stopped {
                rest.push(item);
                continue;
            }
            let output = self.invoke_script_block_values(block, Some(item.clone()), vec![])?;
            let outcome = {
                let value = crate::eval::value_of_output(output);
                self.truth(&value)
            };
            match mode.as_str() {
                "skipuntil" => {
                    if skipping && outcome {
                        skipping = false;
                    }
                    if !skipping {
                        matched.push(item);
                    }
                }
                "until" => {
                    if outcome {
                        stopped = true;
                        rest.push(item);
                    } else {
                        matched.push(item);
                    }
                }
                _ => {
                    if outcome {
                        matched.push(item);
                    } else {
                        rest.push(item);
                    }
                }
            }
        }
        match mode.as_str() {
            "first" => {
                matched.truncate(limit.unwrap_or(1));
                Ok(Value::array(matched))
            }
            "last" => {
                let count = limit.unwrap_or(1);
                let start = matched.len().saturating_sub(count);
                Ok(Value::array(
                    matched.get(start..).unwrap_or_default().to_vec(),
                ))
            }
            "split" => {
                if let Some(count) = limit
                    && matched.len() > count
                {
                    let extra = matched.split_off(count);
                    let mut combined = extra;
                    combined.extend(rest);
                    rest = combined;
                }
                Ok(Value::array(vec![
                    Value::array(matched),
                    Value::array(rest),
                ]))
            }
            _ => {
                if let Some(count) = limit {
                    matched.truncate(count);
                }
                Ok(Value::array(matched))
            }
        }
    }

    /// Evaluates the intrinsic ForEach method.
    fn intrinsic_foreach(&mut self, target: &Value, args: &[Value]) -> R<Value> {
        let items = self.elements_of(target);
        let mut results = Vec::new();
        match args.first() {
            Some(Value::ScriptBlock(block)) => {
                let extra: Vec<Value> = args.get(1..).unwrap_or_default().to_vec();
                for item in items {
                    let output =
                        self.invoke_script_block_values(block, Some(item), extra.clone())?;
                    results.extend(output);
                }
            }
            Some(Value::Type(ty)) => {
                for item in items {
                    results.push(self.convert_value(&item, ty)?);
                }
            }
            Some(other) => {
                let name = self.text_of(other);
                for item in items {
                    if args.len() > 1 {
                        results.push(self.invoke_member(
                            &item,
                            &name,
                            args.get(1..).unwrap_or_default().to_vec(),
                        )?);
                    } else if let Some(found) = self.try_get_member(&item, &name)? {
                        results.push(found);
                    }
                }
            }
            None => return Err(rt_err("The ForEach method requires an argument.")),
        }
        Ok(Value::array(
            results
                .into_iter()
                .filter(|value| !matches!(value, Value::AutomationNull))
                .collect(),
        ))
    }

    /// `$x.Name(args)`.
    pub(crate) fn invoke_member(
        &mut self,
        target: &Value,
        name: &str,
        args: Vec<Value>,
    ) -> R<Value> {
        let lower = name.to_ascii_lowercase();
        if target.is_null() {
            return Err(Flow::from(null_method_call()));
        }
        if let Value::Object(object) = target {
            if let Some(member) = object.member(name) {
                match member {
                    PsMember::ScriptMethod { script, .. } => {
                        let output = self.invoke_with_this(&script, target.clone(), args)?;
                        return Ok(crate::eval::value_of_output(output));
                    }
                    PsMember::CodeMethod { method, .. } => {
                        return self.invoke_code_method(&method, target.clone(), args);
                    }
                    PsMember::ParameterizedProperty {
                        getter: Some(script),
                        ..
                    } => {
                        let output = self.invoke_with_this(&script, target.clone(), args)?;
                        return Ok(crate::eval::value_of_output(output));
                    }
                    PsMember::NoteProperty {
                        value: Value::ScriptBlock(block),
                        ..
                    } => {
                        let output = self.invoke_script_block_values(&block, None, args)?;
                        return Ok(crate::eval::value_of_output(output));
                    }
                    _ => {}
                }
            }
            if let Some(base) = object.base_value() {
                return self.invoke_member(&base, name, args);
            }
        }
        if let Value::Instance(instance) = target {
            let instance = instance.clone();
            if let Some(found) = instance.invoke_method(name, &args, self)? {
                return Ok(found);
            }
        }
        if let Value::Hashtable(table) = target
            && let Some(Value::ScriptBlock(block)) = table.get(&Value::from(name))
        {
            let output = self.invoke_script_block_values(&block, None, args)?;
            return Ok(crate::eval::value_of_output(output));
        }
        if let Some(ty) = self.type_of(target)
            && let Some(found) = ty.invoke_instance_method(target, name, &args, self)?
        {
            return Ok(found);
        }
        match lower.as_str() {
            "foreach" => return self.intrinsic_foreach(target, &args),
            "where" => return self.intrinsic_where(target, &args),
            "gettype" if args.is_empty() => {
                return match self.type_of(target) {
                    Some(ty) => Ok(Value::Type(ty)),
                    None => Err(Flow::from(null_method_call())),
                };
            }
            "tostring" => {
                if args.is_empty() {
                    return Ok(Value::from(self.text_of(target)));
                }
            }
            "equals" if args.len() == 1 => {
                return Ok(Value::Bool(self.values_equal(target, &arg(&args, 0), true)));
            }
            "gethashcode" if args.is_empty() => {
                let text = self.text_of(target);
                let mut hash: i32 = 17;
                for c in text.chars() {
                    hash = hash.wrapping_mul(31).wrapping_add(c as i32);
                }
                return Ok(Value::Int32(hash));
            }
            "getenumerator" if args.is_empty() => {
                let items = self.elements_of(target);
                return Ok(Value::array(items));
            }
            _ => {}
        }
        if let Value::Array(array) = target {
            let mut results = Vec::new();
            let mut any = false;
            for item in array.to_vec() {
                if item.is_null() {
                    continue;
                }
                any = true;
                let value = self.invoke_member(&item, name, args.clone())?;
                if !matches!(value, Value::AutomationNull) {
                    results.push(value);
                }
            }
            if any {
                return Ok(match results.len() {
                    0 => Value::AutomationNull,
                    1 => results.remove(0),
                    _ => Value::array(results),
                });
            }
        }
        Err(Flow::from(method_not_found(target, name)))
    }

    /// Returns the position that the index denotes.
    fn index_position(&mut self, index: &Value) -> Option<i64> {
        match index {
            Value::String(_) | Value::Bool(_) => None,
            other => int_of(other)
                .map(num_traits::AsPrimitive::<i64>::as_)
                .or_else(|| match other {
                    Value::Double(d) => {
                        Some(num_traits::AsPrimitive::<i64>::as_(d.round_ties_even()))
                    }
                    Value::Char(c) => Some(i64::from(*c)),
                    _ => None,
                }),
        }
    }

    /// `$x[index]`.
    pub(crate) fn index_value(&mut self, target: &Value, index: &Value) -> R<Value> {
        match target {
            Value::Null | Value::AutomationNull => Err(Flow::from(index_error(
                "Cannot index into a null array.",
                "NullArray",
            ))),
            Value::Array(array) => self.index_sequence(&array.to_vec(), index, false),
            Value::String(text) => {
                let chars: Vec<Value> = text
                    .chars()
                    .map(|c| Value::Char(num_traits::AsPrimitive::<u16>::as_(c as u32)))
                    .collect();
                self.index_sequence(&chars, index, true)
            }
            Value::Hashtable(table) => {
                if let Value::Array(keys) = index {
                    let mut values = Vec::new();
                    for key in keys.to_vec() {
                        values.push(table.get(&key).unwrap_or(Value::Null));
                    }
                    return Ok(Value::array(values));
                }
                if let Some(found) = table.get(index) {
                    return Ok(found);
                }
                if table.is_ordered()
                    && let Some(position) = self.index_position(index)
                {
                    let entries = table.entries();
                    if let Some((_, value)) =
                        usize::try_from(position).ok().and_then(|i| entries.get(i))
                    {
                        return Ok(value.clone());
                    }
                }
                Ok(Value::Null)
            }
            Value::Instance(instance) => {
                let instance = instance.clone();
                if let Value::Array(many) = index {
                    let mut values = Vec::new();
                    for item in many.to_vec() {
                        match instance.index_get(&item, self)? {
                            Some(found) => values.push(found),
                            None => return Err(self.not_indexable(target)),
                        }
                    }
                    return Ok(Value::array(values));
                }
                match instance.index_get(index, self)? {
                    Some(found) => Ok(found),
                    None => {
                        if let Some(items) = instance.enumerate(self) {
                            return self.index_sequence(&items, index, false);
                        }
                        Err(self.not_indexable(target))
                    }
                }
            }
            Value::Object(object) => match object.base_value() {
                Some(base) => self.index_value(&base, index),
                None => Err(self.not_indexable(target)),
            },
            _ => Err(self.not_indexable(target)),
        }
    }

    /// Builds the flow for the target that cannot be indexed.
    fn not_indexable(&mut self, target: &Value) -> Flow {
        let name = target.type_name().unwrap_or_default();
        Flow::from(index_error(
            &format!("Unable to index into an object of type \"{name}\"."),
            "NotSupported",
        ))
    }

    /// Returns the item or the items of the sequence at the index.
    fn index_sequence(&mut self, items: &[Value], index: &Value, is_text: bool) -> R<Value> {
        let length = num_traits::AsPrimitive::<i64>::as_(items.len());
        let pick = |position: i64| -> Value {
            let resolved = if position < 0 {
                position + length
            } else {
                position
            };
            if resolved < 0 || resolved >= length {
                Value::Null
            } else {
                items
                    .get(num_traits::AsPrimitive::<usize>::as_(resolved))
                    .cloned()
                    .unwrap_or(Value::Null)
            }
        };
        match index {
            Value::Array(many) => {
                let mut values = Vec::new();
                for entry in many.to_vec() {
                    match self.index_position(&entry) {
                        Some(position) => values.push(pick(position)),
                        None => {
                            return Err(Flow::from(index_error(
                                &format!(
                                    "Cannot convert value \"{}\" to type \"System.Int32\". Error: \"The input string '{0}' was not in a correct format.\"",
                                    self.text_of(&entry)
                                ),
                                "InvalidCastFromStringToInteger",
                            )));
                        }
                    }
                }
                Ok(Value::array(values))
            }
            other => match self.index_position(other) {
                Some(position) => {
                    let resolved = if position < 0 {
                        position + length
                    } else {
                        position
                    };
                    if is_text && (resolved < 0 || resolved >= length) {
                        return Err(Flow::from(index_error(
                            "Index was outside the bounds of the array.",
                            "IndexOutOfRange",
                        )));
                    }
                    Ok(pick(position))
                }
                None => {
                    let converted = self.convert_prim(other, crate::convert::Prim::Int32);
                    match converted {
                        Ok(Value::Int32(position)) => Ok(pick(i64::from(position))),
                        _ => Err(Flow::from(index_error(
                            &format!(
                                "Cannot convert value \"{}\" to type \"System.Int32\". Error: \"The input string '{}' was not in a correct format.\"",
                                self.text_of(other),
                                self.text_of(other)
                            ),
                            "InvalidCastFromStringToInteger",
                        ))),
                    }
                }
            },
        }
    }

    /// `$x[index] = value`.
    pub(crate) fn set_index_value(&mut self, target: &Value, index: &Value, value: Value) -> R<()> {
        match target {
            Value::Array(array) => {
                let position = match self.index_position(index) {
                    Some(p) => p,
                    None => {
                        let text = self.text_of(index);
                        return Err(rt_err(format!(
                            "Cannot convert value \"{text}\" to type \"System.Int32\". Error: \"The input string '{text}' was not in a correct format.\""
                        )));
                    }
                };
                let length = num_traits::AsPrimitive::<i64>::as_(array.len());
                let resolved = if position < 0 {
                    position + length
                } else {
                    position
                };
                if resolved < 0 || resolved >= length {
                    return Err(Flow::from(
                        RuntimeError::new(
                            "System.IndexOutOfRangeException",
                            "Index was outside the bounds of the array.",
                        )
                        .with_id("IndexOutOfRange"),
                    ));
                }
                let stored = match &array.element_type {
                    Some(element) => self.convert_value(&value, element)?,
                    None => value,
                };
                if let Some(slot) = array
                    .items
                    .write()
                    .get_mut(num_traits::AsPrimitive::<usize>::as_(resolved))
                {
                    *slot = stored;
                }
                Ok(())
            }
            Value::Hashtable(table) => {
                if table.is_ordered()
                    && !table.contains_key(index)
                    && let (Some(position), true) =
                        (self.index_position(index), matches!(index, Value::Int32(_)))
                {
                    let entries = table.entries();
                    if let Some((key, _)) =
                        usize::try_from(position).ok().and_then(|i| entries.get(i))
                    {
                        table.insert(key.clone(), value);
                        return Ok(());
                    }
                }
                if index.is_null() {
                    return Err(rt_err("Key cannot be null. (Parameter 'key')"));
                }
                table.insert(index.clone(), value);
                Ok(())
            }
            Value::Instance(instance) => {
                let instance = instance.clone();
                if instance.index_set(index, value, self)? {
                    Ok(())
                } else {
                    Err(self.not_indexable(target))
                }
            }
            Value::Object(object) => match object.base_value() {
                Some(base) => self.set_index_value(&base, index, value),
                None => Err(self.not_indexable(target)),
            },
            Value::Null | Value::AutomationNull => Err(Flow::from(index_error(
                "Cannot index into a null array.",
                "NullArray",
            ))),
            _ => Err(self.not_indexable(target)),
        }
    }
}

/// Returns the property of the type.
fn type_property(ty: &TypeRef, lower: &str) -> Option<Value> {
    let full = ty.full_name();
    Some(match lower {
        "name" => Value::from(full.rsplit('.').next().unwrap_or(full)),
        "fullname" | "assemblyqualifiedname" => Value::from(full),
        "namespace" => match full.rfind('.') {
            Some(index) => Value::from(&full[..index]),
            None => Value::Null,
        },
        "isenum" => Value::Bool(ty.kind() == crate::types::TypeKind::Enum),
        "isarray" => Value::Bool(ty.kind() == crate::types::TypeKind::Array),
        "isclass" => Value::Bool(ty.kind() == crate::types::TypeKind::Class),
        "isvaluetype" => Value::Bool(matches!(
            ty.kind(),
            crate::types::TypeKind::ValueType | crate::types::TypeKind::Enum
        )),
        "isinterface" => Value::Bool(ty.kind() == crate::types::TypeKind::Interface),
        "isprimitive" => Value::Bool(matches!(
            full,
            "System.Boolean"
                | "System.Byte"
                | "System.SByte"
                | "System.Int16"
                | "System.UInt16"
                | "System.Int32"
                | "System.UInt32"
                | "System.Int64"
                | "System.UInt64"
                | "System.Single"
                | "System.Double"
                | "System.Char"
        )),
        "ispublic" => Value::Bool(true),
        "isgenerictype" => Value::Bool(full.contains('[') && !full.ends_with("[]")),
        "basetype" => match ty.base_type() {
            Some(base) => Value::Type(base),
            None => Value::Null,
        },
        _ => return None,
    })
}

/// The member descriptions `Get-Member` lists for a value.
pub(crate) fn member_infos(ip: &mut Interp, value: &Value) -> Vec<(String, MemberInfo)> {
    let mut rows: Vec<(String, MemberInfo)> = Vec::new();
    if let Value::Object(object) = value {
        for member in object.members() {
            let definition = match &member {
                PsMember::NoteProperty { name, value } => {
                    let type_name = value.type_name().unwrap_or_else(|| "object".to_owned());
                    format!("{type_name} {name}={}", ip.text_of(value))
                }
                PsMember::ScriptProperty { name, .. } => format!("System.Object {name} {{get=…;}}"),
                PsMember::ScriptMethod { name, .. } => format!("System.Object {name}();"),
                PsMember::CodeMethod { name, method } => {
                    format!("System.Object {name}(); = {method}")
                }
                PsMember::ParameterizedProperty { name, .. } => {
                    format!("System.Object {name}(System.Object[] args) {{get=…;}}")
                }
                PsMember::CodeProperty { name, getter, .. } => {
                    format!(
                        "System.Object {name} {{get={};}}",
                        getter.as_deref().unwrap_or("")
                    )
                }
                PsMember::AliasProperty { name, target, .. } => format!("{name} = {target}"),
                other => other.name().to_owned(),
            };
            rows.push((
                member.member_type().to_owned(),
                MemberInfo {
                    name: member.name().to_owned(),
                    kind: if matches!(
                        member,
                        PsMember::ScriptMethod { .. }
                            | PsMember::CodeMethod { .. }
                            | PsMember::ParameterizedProperty { .. }
                    ) {
                        MemberKind::Method
                    } else {
                        MemberKind::Property
                    },
                    definition,
                    is_static: false,
                },
            ));
        }
        if let Some(base) = object.base_value() {
            rows.extend(member_infos(ip, &base));
        }
        return rows;
    }
    if let Value::Instance(instance) = value {
        for member in instance.members() {
            rows.push((member.kind.name().to_owned(), member));
        }
        return rows;
    }
    if let Some(ty) = ip.type_of(value) {
        for member in ty.instance_members() {
            rows.push((member.kind.name().to_owned(), member));
        }
    }
    let _ = fold_case;
    rows
}

/// An empty array value.
pub(crate) fn empty_array() -> Value {
    Value::Array(PsArray::new(Vec::new()))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
