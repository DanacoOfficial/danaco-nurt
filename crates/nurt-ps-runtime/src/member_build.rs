// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::member_build
// Responsibility:   Builds the extended member that `Add-Member -MemberType` describes, for every member type including `MemberSet`.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The members that `Add-Member -MemberType` creates.
//!
//! The types are `NoteProperty`, `AliasProperty`, `ScriptProperty`,
//! `ScriptMethod`, `PropertySet`, `MemberSet`, `CodeProperty`, `CodeMethod`
//! and `ParameterizedProperty`. A `MemberSet` takes as its value a collection
//! of member descriptions: the objects with the fields `Name`, `MemberType`
//! and `Value` (and `SecondValue`) that `$o.PSObject.Properties` returns, or
//! hashtables with the same keys. A `CodeProperty` and a `CodeMethod` name a
//! static method as `Type::Method`; the method receives the object first.

use crate::error::RuntimeError;
use crate::psobject::PsMember;
use crate::value::{ScriptBlockRef, Value};

/// Converts a value to text, as the cmdlet does with `cx.to_text`.
pub(crate) type ToText<'a> = &'a mut dyn FnMut(&Value) -> String;

/// The script block that a value holds.
fn block(value: &Option<Value>) -> Option<ScriptBlockRef> {
    match value {
        Some(Value::ScriptBlock(block)) => Some(block.clone()),
        _ => None,
    }
}

/// The text of an optional value, `None` for no value or `$null`.
fn optional_text(value: &Option<Value>, text: ToText<'_>) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(other) => Some(text(other)),
    }
}

/// The items of a value as a list: an array, a single item or nothing.
fn items(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(array)) => array.to_vec(),
        Some(Value::Null) | None => Vec::new(),
        Some(single) => vec![single],
    }
}

/// Builds the member of the type `kind` named `name` from the values `Value`
/// and `SecondValue` of the cmdlet.
///
/// # Errors
///
/// A runtime error for a type that does not exist, a script block that is
/// missing and a member of a `MemberSet` that is not a description.
pub(crate) fn build(
    kind: &str,
    name: String,
    value: Option<Value>,
    second: Option<Value>,
    text: ToText<'_>,
) -> Result<PsMember, RuntimeError> {
    match kind.to_ascii_lowercase().as_str() {
        "noteproperty" => Ok(PsMember::NoteProperty {
            name,
            value: value.unwrap_or(Value::Null),
        }),
        "scriptproperty" => Ok(PsMember::ScriptProperty {
            name,
            getter: block(&value),
            setter: block(&second),
        }),
        "scriptmethod" => match block(&value) {
            Some(script) => Ok(PsMember::ScriptMethod { name, script }),
            None => Err(RuntimeError::runtime(
                "A ScriptMethod needs a script block as its value.",
            )),
        },
        "aliasproperty" => Ok(PsMember::AliasProperty {
            name,
            target: optional_text(&value, text).unwrap_or_default(),
            conversion_type: optional_text(&second, text),
        }),
        "propertyset" => Ok(PsMember::PropertySet {
            name,
            properties: items(value).iter().map(|item| text(item)).collect(),
        }),
        "memberset" => {
            let mut members = Vec::new();
            for item in items(value) {
                members.push(from_description(&item, text)?);
            }
            Ok(PsMember::MemberSet { name, members })
        }
        "codeproperty" => Ok(PsMember::CodeProperty {
            name,
            getter: optional_text(&value, text),
            setter: optional_text(&second, text),
        }),
        "codemethod" => match optional_text(&value, text) {
            Some(method) => Ok(PsMember::CodeMethod { name, method }),
            None => Err(RuntimeError::runtime(
                "A CodeMethod needs the name of a static method as its value.",
            )),
        },
        "parameterizedproperty" => Ok(PsMember::ParameterizedProperty {
            name,
            getter: block(&value),
            setter: block(&second),
        }),
        other => Err(RuntimeError::runtime(format!(
            "The member type '{other}' cannot be added with Add-Member."
        ))),
    }
}

/// A field of a member description, from an object (its note properties) or
/// from a hashtable.
fn field(description: &Value, key: &str) -> Option<Value> {
    match description {
        Value::Object(object) => match object.member(key) {
            Some(PsMember::NoteProperty { value, .. }) => Some(value),
            _ => None,
        },
        Value::Hashtable(table) => table.get(&Value::from(key)),
        _ => None,
    }
}

/// Builds a member from a description with the fields `Name`, `MemberType`
/// and `Value`, and optionally `SecondValue`.
///
/// # Errors
///
/// A runtime error when the description has no `Name` or no `MemberType`.
pub(crate) fn from_description(
    description: &Value,
    text: ToText<'_>,
) -> Result<PsMember, RuntimeError> {
    let name = field(description, "Name").map(|value| text(&value));
    let kind = field(description, "MemberType").map(|value| text(&value));
    match (name, kind) {
        (Some(name), Some(kind)) => build(
            &kind,
            name,
            field(description, "Value"),
            field(description, "SecondValue"),
            text,
        ),
        _ => Err(RuntimeError::runtime(
            "A member of a MemberSet must be a description with the fields Name, MemberType and Value.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::psobject::PsObject;

    /// The text of a string value, empty for any other value.
    fn text_of(value: &Value) -> String {
        match value {
            Value::String(text) => text.to_string(),
            _ => String::new(),
        }
    }

    /// A description object with the fields `Name`, `MemberType` and `Value`.
    fn described(name: &str, kind: &str, value: Value) -> Value {
        Value::Object(Arc::new(PsObject::with_properties([
            ("Name".to_owned(), Value::from(name)),
            ("MemberType".to_owned(), Value::from(kind)),
            ("Value".to_owned(), value),
        ])))
    }

    /// A member set is built from descriptions of its members, a code member keeps its static method, and a type that does not exist is refused.
    #[test]
    fn builds_a_member_set_and_the_code_members() {
        let set = build(
            "MemberSet",
            "PSStandardMembers".to_owned(),
            Some(Value::array(vec![
                described("Id", "NoteProperty", Value::Int32(7)),
                described(
                    "DefaultDisplayPropertySet",
                    "PropertySet",
                    Value::array(vec![Value::from("Id")]),
                ),
            ])),
            None,
            &mut text_of,
        )
        .expect("member set");
        let PsMember::MemberSet { name, members } = set else {
            panic!("not a member set");
        };
        assert_eq!(name, "PSStandardMembers");
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].member_type(), "NoteProperty");
        assert!(matches!(
            &members[1],
            PsMember::PropertySet { properties, .. } if properties == &["Id".to_owned()]
        ));
        let code = build(
            "CodeProperty",
            "Size".to_owned(),
            Some(Value::from("Sizes::Of")),
            None,
            &mut text_of,
        )
        .expect("code property");
        assert!(matches!(code, PsMember::CodeProperty { getter: Some(g), .. } if g == "Sizes::Of"));
        assert!(build("CodeMethod", "M".to_owned(), None, None, &mut text_of).is_err());
        assert!(build("Event", "E".to_owned(), None, None, &mut text_of).is_err());
        assert!(
            from_description(&Value::from("plain"), &mut text_of).is_err(),
            "a text is not a description"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
