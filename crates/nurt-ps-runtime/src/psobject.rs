// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::psobject
// Responsibility:   PSObject: custom objects and extended members of values.
// Dependencies:     indexmap, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `PSObject`: custom objects and extended members of values.
//!
//! A [`PsObject`] either has no base (`[pscustomobject]@{…}`, the objects of
//! `Select-Object` and `ConvertFrom-Json`) or wraps a base value and adds
//! members to it (`Add-Member` on a string, the `PSPath` properties that the
//! provider cmdlets add to `FileInfo`). Member names are compared without
//! regard to case and kept in insertion order, which is the property order
//! of formatting and of `ConvertTo-Json`.

use indexmap::IndexMap;
use parking_lot::RwLock;

use crate::value::{ScriptBlockRef, Value, fold_case};

/// An extended member of a `PSObject`.
#[derive(Clone, Debug)]
pub enum PsMember {
    /// `NoteProperty`: a stored value.
    NoteProperty {
        /// Member name as written.
        name: String,
        /// Value.
        value: Value,
    },
    /// `AliasProperty`: another name of a property.
    AliasProperty {
        /// Member name as written.
        name: String,
        /// Name of the referenced property.
        target: String,
        /// Type the value is converted to, as a type name.
        conversion_type: Option<String>,
    },
    /// `ScriptProperty`: a property computed by script blocks; `$this` is the
    /// object.
    ScriptProperty {
        /// Member name as written.
        name: String,
        /// Getter.
        getter: Option<ScriptBlockRef>,
        /// Setter; receives the new value as `$args[0]`.
        setter: Option<ScriptBlockRef>,
    },
    /// `ScriptMethod`: a method implemented by a script block.
    ScriptMethod {
        /// Member name as written.
        name: String,
        /// Body; arguments arrive in `$args`, the object in `$this`.
        script: ScriptBlockRef,
    },
    /// `PropertySet`: a named list of properties, such as
    /// `DefaultDisplayPropertySet` in `PSStandardMembers`.
    PropertySet {
        /// Member name as written.
        name: String,
        /// Names of the referenced properties.
        properties: Vec<String>,
    },
    /// `MemberSet`: a group of members, such as `PSStandardMembers`.
    MemberSet {
        /// Member name as written.
        name: String,
        /// Members of the set.
        members: Vec<PsMember>,
    },
    /// `CodeProperty`: a property computed by a static method of a type, named
    /// `Type::Method`; the method receives the object as its argument.
    CodeProperty {
        /// Member name as written.
        name: String,
        /// Static method that reads the value, as `Type::Method`.
        getter: Option<String>,
        /// Static method that sets the value; receives the object and the value.
        setter: Option<String>,
    },
    /// `CodeMethod`: a method implemented by a static method of a type, named
    /// `Type::Method`; the method receives the object and then the arguments.
    CodeMethod {
        /// Member name as written.
        name: String,
        /// Static method, as `Type::Method`.
        method: String,
    },
    /// `ParameterizedProperty`: a property read with arguments, `$o.Name(args)`,
    /// by script blocks; `$this` is the object.
    ParameterizedProperty {
        /// Member name as written.
        name: String,
        /// Getter; arguments arrive in `$args`.
        getter: Option<ScriptBlockRef>,
        /// Setter; the arguments and then the new value arrive in `$args`.
        setter: Option<ScriptBlockRef>,
    },
}

impl PsMember {
    /// Name of the member as written.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            PsMember::NoteProperty { name, .. }
            | PsMember::AliasProperty { name, .. }
            | PsMember::ScriptProperty { name, .. }
            | PsMember::ScriptMethod { name, .. }
            | PsMember::PropertySet { name, .. }
            | PsMember::MemberSet { name, .. }
            | PsMember::CodeProperty { name, .. }
            | PsMember::CodeMethod { name, .. }
            | PsMember::ParameterizedProperty { name, .. } => name,
        }
    }

    /// Whether the member is a property (note, alias or script property).
    #[must_use]
    pub fn is_property(&self) -> bool {
        matches!(
            self,
            PsMember::NoteProperty { .. }
                | PsMember::AliasProperty { .. }
                | PsMember::ScriptProperty { .. }
                | PsMember::CodeProperty { .. }
        )
    }

    /// Name of the member type as `Get-Member` prints it in `MemberType`.
    #[must_use]
    pub fn member_type(&self) -> &'static str {
        match self {
            PsMember::NoteProperty { .. } => "NoteProperty",
            PsMember::AliasProperty { .. } => "AliasProperty",
            PsMember::ScriptProperty { .. } => "ScriptProperty",
            PsMember::ScriptMethod { .. } => "ScriptMethod",
            PsMember::PropertySet { .. } => "PropertySet",
            PsMember::MemberSet { .. } => "MemberSet",
            PsMember::CodeProperty { .. } => "CodeProperty",
            PsMember::CodeMethod { .. } => "CodeMethod",
            PsMember::ParameterizedProperty { .. } => "ParameterizedProperty",
        }
    }
}

/// Mutable state of a `PSObject`.
#[derive(Clone, Debug, Default)]
pub struct PsObjectState {
    /// Extended members by folded name, in insertion order.
    pub members: IndexMap<String, PsMember>,
    /// `PSObject.TypeNames`, most derived first. A custom object starts
    /// with `System.Management.Automation.PSCustomObject` and
    /// `System.Object`; inserting a name at the front (`PSTypeName`) selects
    /// formatting views.
    pub type_names: Vec<String>,
}

/// A `PSObject`.
#[derive(Debug)]
pub struct PsObject {
    /// Wrapped value; `None` for a custom object.
    base: Option<Value>,
    /// Members and type names.
    state: RwLock<PsObjectState>,
}

impl PsObject {
    /// Creates an empty custom object.
    #[must_use]
    pub fn custom() -> Self {
        PsObject {
            base: None,
            state: RwLock::new(PsObjectState {
                members: IndexMap::new(),
                type_names: vec![
                    "System.Management.Automation.PSCustomObject".to_owned(),
                    "System.Object".to_owned(),
                ],
            }),
        }
    }

    /// Creates a custom object with note properties in the given order.
    #[must_use]
    pub fn with_properties(properties: impl IntoIterator<Item = (String, Value)>) -> Self {
        let object = PsObject::custom();
        for (name, value) in properties {
            object.set_member(PsMember::NoteProperty { name, value });
        }
        object
    }

    /// Wraps `base` so that members can be added to it; `type_names` are the
    /// .NET type names of the base, most derived first.
    #[must_use]
    pub fn wrap(base: Value, type_names: Vec<String>) -> Self {
        PsObject {
            base: Some(base),
            state: RwLock::new(PsObjectState {
                members: IndexMap::new(),
                type_names,
            }),
        }
    }

    /// The wrapped value; `None` for a custom object.
    #[must_use]
    pub fn base_value(&self) -> Option<Value> {
        self.base.clone()
    }

    /// Whether the object is a custom object.
    #[must_use]
    pub fn is_custom(&self) -> bool {
        self.base.is_none()
    }

    /// The first type name: the type `GetType()` reports for a wrapped value
    /// and `System.Management.Automation.PSCustomObject` for a custom object.
    #[must_use]
    pub fn type_name(&self) -> String {
        match &self.base {
            Some(base) => base
                .type_name()
                .unwrap_or_else(|| "System.Object".to_owned()),
            None => "System.Management.Automation.PSCustomObject".to_owned(),
        }
    }

    /// A copy of `PSObject.TypeNames`.
    #[must_use]
    pub fn type_names(&self) -> Vec<String> {
        self.state.read().type_names.clone()
    }

    /// Inserts `name` at the front of the type names, unless present.
    pub fn insert_type_name(&self, name: &str) {
        let mut state = self.state.write();
        if !state.type_names.iter().any(|existing| existing == name) {
            state.type_names.insert(0, name.to_owned());
        }
    }

    /// The member named `name`, compared without regard to case.
    #[must_use]
    pub fn member(&self, name: &str) -> Option<PsMember> {
        self.state.read().members.get(&fold_case(name)).cloned()
    }

    /// Adds `member` or replaces the member of the same name, keeping its
    /// position.
    pub fn set_member(&self, member: PsMember) {
        let key = fold_case(member.name());
        self.state.write().members.insert(key, member);
    }

    /// Adds `member` unless a member of the same name exists; returns
    /// whether it was added (`Add-Member` without `-Force`).
    pub fn add_member(&self, member: PsMember) -> bool {
        let key = fold_case(member.name());
        let mut state = self.state.write();
        if state.members.contains_key(&key) {
            return false;
        }
        state.members.insert(key, member);
        true
    }

    /// Removes the member named `name`; returns whether it existed.
    pub fn remove_member(&self, name: &str) -> bool {
        self.state
            .write()
            .members
            .shift_remove(&fold_case(name))
            .is_some()
    }

    /// A copy of the members in order.
    #[must_use]
    pub fn members(&self) -> Vec<PsMember> {
        self.state.read().members.values().cloned().collect()
    }

    /// Names and values of the note properties in order; other property
    /// kinds need the runtime to evaluate them.
    #[must_use]
    pub fn note_properties(&self) -> Vec<(String, Value)> {
        self.state
            .read()
            .members
            .values()
            .filter_map(|member| match member {
                PsMember::NoteProperty { name, value } => Some((name.clone(), value.clone())),
                _ => None,
            })
            .collect()
    }

    /// Sets the value of the note property `name`, adding it when missing.
    pub fn set_note(&self, name: &str, value: Value) {
        let key = fold_case(name);
        let mut state = self.state.write();
        match state.members.get_mut(&key) {
            Some(PsMember::NoteProperty { value: slot, .. }) => *slot = value,
            _ => {
                state.members.insert(
                    key,
                    PsMember::NoteProperty {
                        name: name.to_owned(),
                        value,
                    },
                );
            }
        }
    }

    /// A shallow copy: the same base, a copy of the members and type names
    /// (`PSObject.Copy()`).
    #[must_use]
    pub fn shallow_copy(&self) -> PsObject {
        PsObject {
            base: self.base.clone(),
            state: RwLock::new(self.state.read().clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PsMember, PsObject};
    use crate::value::Value;

    /// Covers the case: properties keep order and ignore case.
    #[test]
    fn properties_keep_order_and_ignore_case() {
        let object = PsObject::with_properties([
            ("Name".to_owned(), Value::from("a")),
            ("Length".to_owned(), Value::from(3)),
        ]);
        object.set_note("NAME", Value::from("b"));
        let notes = object.note_properties();
        assert_eq!(notes[0], ("Name".to_owned(), Value::from("b")));
        assert_eq!(notes[1].0, "Length");
        assert!(!object.add_member(PsMember::NoteProperty {
            name: "length".to_owned(),
            value: Value::Null,
        }));
        assert!(object.remove_member("LENGTH"));
        assert_eq!(object.members().len(), 1);
    }

    /// Covers the case: custom object type names.
    #[test]
    fn custom_object_type_names() {
        let object = PsObject::custom();
        object.insert_type_name("My.Type");
        assert_eq!(object.type_names()[0], "My.Type");
        assert_eq!(
            object.type_name(),
            "System.Management.Automation.PSCustomObject"
        );
        assert!(object.is_custom());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
