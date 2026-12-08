// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::values
// Responsibility:   Construction and inspection of PowerShell values: custom objects, members, numbers, wildcards.
// Dependencies:     nurt_ps_runtime, regex
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Construction and inspection of PowerShell values: custom objects,
//! members, numbers and wildcard patterns.

use std::sync::Arc;

use nurt_ps_runtime::{CallContext, PsMember, PsObject, RuntimeError, Value};

/// A custom object with note properties in the given order.
pub(crate) fn custom(properties: Vec<(&str, Value)>) -> Value {
    let object = PsObject::custom();
    for (name, value) in properties {
        object.set_member(PsMember::NoteProperty {
            name: name.to_owned(),
            value,
        });
    }
    Value::Object(Arc::new(object))
}

/// A custom object whose type names start with `type_names` (most derived
/// first).
pub(crate) fn custom_typed(type_names: &[&str], properties: Vec<(&str, Value)>) -> Value {
    let object = PsObject::custom();
    for (name, value) in properties {
        object.set_member(PsMember::NoteProperty {
            name: name.to_owned(),
            value,
        });
    }
    for name in type_names.iter().rev() {
        object.insert_type_name(name);
    }
    Value::Object(Arc::new(object))
}

/// A custom object from owned property names.
pub(crate) fn custom_owned(properties: Vec<(String, Value)>) -> Value {
    Value::Object(Arc::new(PsObject::with_properties(properties)))
}

/// The elements of an array, nothing for `$null`, otherwise the value.
pub(crate) fn items_of(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(array) => array.to_vec(),
        Value::Null | Value::AutomationNull => Vec::new(),
        other => vec![other.clone()],
    }
}

/// Collapses the output of a script block: nothing is `$null`, one value is
/// itself, more values are an array.
pub(crate) fn collapse(mut values: Vec<Value>) -> Value {
    match values.len() {
        0 => Value::Null,
        1 => values.remove(0),
        _ => Value::array(values),
    }
}

/// The value as a floating-point number, when it is numeric.
pub(crate) fn num_f64(value: &Value) -> Option<f64> {
    match value {
        Value::SByte(v) => Some(f64::from(*v)),
        Value::Byte(v) => Some(f64::from(*v)),
        Value::Int16(v) => Some(f64::from(*v)),
        Value::UInt16(v) => Some(f64::from(*v)),
        Value::Int32(v) => Some(f64::from(*v)),
        Value::UInt32(v) => Some(f64::from(*v)),
        Value::Int64(v) => Some(*v as f64),
        Value::UInt64(v) => Some(*v as f64),
        Value::Single(v) => Some(f64::from(*v)),
        Value::Double(v) => Some(*v),
        Value::Bool(_) | Value::Switch(_) => None,
        Value::String(text) => text.trim().parse::<f64>().ok(),
        Value::Object(object) => object.base_value().and_then(|base| num_f64(&base)),
        _ => None,
    }
}

/// The value as an integer, when it is numeric and whole.
pub(crate) fn num_i64(value: &Value) -> Option<i64> {
    match value {
        Value::SByte(v) => Some(i64::from(*v)),
        Value::Byte(v) => Some(i64::from(*v)),
        Value::Int16(v) => Some(i64::from(*v)),
        Value::UInt16(v) => Some(i64::from(*v)),
        Value::Int32(v) => Some(i64::from(*v)),
        Value::UInt32(v) => Some(i64::from(*v)),
        Value::Int64(v) => Some(*v),
        Value::UInt64(v) => i64::try_from(*v).ok(),
        Value::Single(_) | Value::Double(_) => {
            let number = num_f64(value)?;
            if number.is_finite() {
                Some(num_traits::AsPrimitive::<i64>::as_(number.round()))
            } else {
                None
            }
        }
        Value::String(text) => {
            let trimmed = text.trim();
            trimmed
                .parse::<i64>()
                .ok()
                .or_else(|| trimmed.parse::<f64>().ok().map(|f| num_traits::AsPrimitive::<i64>::as_(f.round())))
        }
        Value::Object(object) => object.base_value().and_then(|base| num_i64(&base)),
        _ => None,
    }
}

/// Shortest text of a double as .NET prints it with the invariant culture:
/// whole numbers without a fraction, `NaN`, `Infinity`.
pub(crate) fn double_text(number: f64) -> String {
    if number.is_nan() {
        return "NaN".to_owned();
    }
    if number.is_infinite() {
        return if number > 0.0 {
            "Infinity".to_owned()
        } else {
            "-Infinity".to_owned()
        };
    }
    let magnitude = number.abs();
    if magnitude >= 1e15 || (magnitude != 0.0 && magnitude < 1e-4) {
        let scientific = format!("{number:e}");
        if let Some((mantissa, exponent)) = scientific.split_once('e') {
            let exponent: i32 = exponent.parse().unwrap_or(0);
            let sign = if exponent < 0 { '-' } else { '+' };
            return format!("{mantissa}E{sign}{:02}", exponent.abs());
        }
    }
    format!("{number}")
}

/// The value of the property `name`, resolving note, alias and script
/// properties, wrapped values, hashtable keys and members of emulated .NET
/// instances.
pub(crate) fn get_member(
    cx: &mut dyn CallContext,
    value: &Value,
    name: &str,
) -> Result<Option<Value>, RuntimeError> {
    match value {
        Value::Object(object) => {
            if let Some(member) = object.member(name) {
                match member {
                    PsMember::NoteProperty { value: stored, .. } => return Ok(Some(stored)),
                    PsMember::AliasProperty { target, .. } => {
                        if !target.eq_ignore_ascii_case(name) {
                            return get_member(cx, value, &target);
                        }
                    }
                    PsMember::ScriptProperty {
                        getter: Some(getter),
                        ..
                    } => {
                        let output =
                            cx.invoke_script_block(&getter, Some(value.clone()), None, Vec::new())?;
                        return Ok(Some(collapse(output)));
                    }
                    _ => {}
                }
            }
            match object.base_value() {
                Some(base) => get_member(cx, &base, name),
                None => Ok(None),
            }
        }
        Value::Hashtable(table) => Ok(table.get_str(name)),
        Value::Instance(instance) => instance.get_property(name, cx),
        Value::Array(array) => {
            if name.eq_ignore_ascii_case("Length") || name.eq_ignore_ascii_case("Count") {
                return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(array.len()))));
            }
            Ok(None)
        }
        Value::String(text) => {
            if name.eq_ignore_ascii_case("Length") {
                return Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(text.encode_utf16().count()))));
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// Names of the properties of a value: note properties, hashtable keys and
/// properties of emulated instances.
pub(crate) fn member_names(value: &Value) -> Vec<String> {
    match value {
        Value::Object(object) => {
            let mut names: Vec<String> = Vec::new();
            for member in object.members() {
                if member.is_property() {
                    names.push(member.name().to_owned());
                }
            }
            if let Some(base) = object.base_value() {
                for name in member_names(&base) {
                    if !names
                        .iter()
                        .any(|existing| existing.eq_ignore_ascii_case(&name))
                    {
                        names.push(name);
                    }
                }
            }
            names
        }
        Value::Hashtable(table) => table
            .entries()
            .iter()
            .map(|(key, _)| match key {
                Value::String(text) => text.to_string(),
                other => other.to_string(),
            })
            .collect(),
        Value::Instance(instance) => instance
            .members()
            .into_iter()
            .filter(|member| {
                matches!(
                    member.kind,
                    nurt_ps_runtime::MemberKind::Property | nurt_ps_runtime::MemberKind::Field
                ) && !member.is_static
            })
            .map(|member| member.name)
            .collect(),
        _ => Vec::new(),
    }
}

/// Property names of `value` that match a wildcard pattern; a pattern
/// without wildcards names the property itself, even when it is missing.
pub(crate) fn expand_property(value: &Value, pattern: &str) -> Vec<String> {
    if !has_wildcard(pattern) {
        return vec![pattern.to_owned()];
    }
    match wildcard_regex(pattern) {
        Some(regex) => member_names(value)
            .into_iter()
            .filter(|name| regex.is_match(name))
            .collect(),
        None => Vec::new(),
    }
}

/// Whether the text has PowerShell wildcard characters.
pub(crate) fn has_wildcard(text: &str) -> bool {
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '`' => escaped = true,
            '*' | '?' | '[' => return true,
            _ => {}
        }
    }
    false
}

/// Removes the backtick escapes of a wildcard pattern.
pub(crate) fn unescape_wildcard(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            out.push(character);
            escaped = false;
        } else if character == '`' {
            escaped = true;
        } else {
            out.push(character);
        }
    }
    out
}

/// The regular expression of a PowerShell wildcard pattern (`*`, `?`,
/// `[a-z]`, backtick escape), matching the whole text without regard to
/// case.
pub(crate) fn wildcard_regex(pattern: &str) -> Option<regex::Regex> {
    wildcard_regex_case(pattern, false)
}

/// As [`wildcard_regex`], with case sensitivity chosen.
pub(crate) fn wildcard_regex_case(pattern: &str, case_sensitive: bool) -> Option<regex::Regex> {
    let mut source = String::from(if case_sensitive { "(?s)^" } else { "(?is)^" });
    let mut chars = pattern.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '`' => {
                if let Some(next) = chars.next() {
                    source.push_str(&regex::escape(&next.to_string()));
                }
            }
            '*' => source.push_str(".*"),
            '?' => source.push('.'),
            '[' => {
                let mut class = String::from("[");
                let mut closed = false;
                if chars.peek() == Some(&'!') || chars.peek() == Some(&'^') {
                    chars.next();
                    class.push('^');
                }
                for inner in chars.by_ref() {
                    if inner == ']' {
                        closed = true;
                        break;
                    }
                    if inner == '\\' || inner == '[' || inner == '&' || inner == '~' {
                        class.push('\\');
                    }
                    class.push(inner);
                }
                if closed && class.len() > 1 {
                    class.push(']');
                    source.push_str(&class);
                } else {
                    source.push_str(&regex::escape("["));
                    source.push_str(&regex::escape(&class[1..]));
                }
            }
            other => source.push_str(&regex::escape(&other.to_string())),
        }
    }
    source.push('$');
    regex::Regex::new(&source).ok()
}

/// Whether `text` matches the wildcard `pattern` without regard to case.
pub(crate) fn wildcard_match(pattern: &str, text: &str) -> bool {
    match wildcard_regex(pattern) {
        Some(regex) => regex.is_match(text),
        None => false,
    }
}

/// A fingerprint of a value for equality of uniqueness checks: scalars by
/// their text, custom objects by their property names and value texts.
pub(crate) fn fingerprint(cx: &mut dyn CallContext, value: &Value) -> String {
    match value {
        Value::Object(object) if object.is_custom() => {
            let mut text = String::from("{");
            for (name, stored) in object.note_properties() {
                text.push_str(&name.to_lowercase());
                text.push('=');
                text.push_str(&fingerprint(cx, &stored));
                text.push(';');
            }
            text.push('}');
            text
        }
        Value::Array(array) => {
            let mut text = String::from("[");
            for item in array.to_vec() {
                text.push_str(&fingerprint(cx, &item));
                text.push(',');
            }
            text.push(']');
            text
        }
        Value::Null | Value::AutomationNull => "\u{0}null".to_owned(),
        other => {
            let kind = other.type_name().unwrap_or_default();
            format!("{kind}:{}", cx.to_text(other))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{double_text, has_wildcard, unescape_wildcard, wildcard_match};

    #[test]
    fn wildcards_match_whole_names_without_case() {
        assert!(wildcard_match("*.txt", "A.TXT"));
        assert!(wildcard_match("[a-c]?.md", "b1.md"));
        assert!(!wildcard_match("[a-c]?.md", "d1.md"));
        assert!(!wildcard_match("*.txt", "a.txt.bak"));
        assert!(wildcard_match("a`*b", "a*b"));
        assert!(!wildcard_match("a`*b", "axb"));
        assert!(wildcard_match("file[0-9]", "file7"));
    }

    #[test]
    fn wildcard_detection_and_unescaping() {
        assert!(has_wildcard("a*"));
        assert!(has_wildcard("a[0]"));
        assert!(!has_wildcard("a`*"));
        assert!(!has_wildcard("plain"));
        assert_eq!(unescape_wildcard("a`*b`[1`]"), "a*b[1]");
    }

    #[test]
    fn doubles_print_as_net_does() {
        assert_eq!(double_text(2.0), "2");
        assert_eq!(double_text(1.5), "1.5");
        assert_eq!(double_text(f64::NAN), "NaN");
        assert_eq!(double_text(f64::INFINITY), "Infinity");
        assert_eq!(double_text(1e15), "1E+15");
        assert_eq!(double_text(0.00001), "1E-05");
        assert_eq!(double_text(-2.5), "-2.5");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
