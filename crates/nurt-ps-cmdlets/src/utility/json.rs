// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::json
// Responsibility:   ConvertTo-Json and ConvertFrom-Json.
// Dependencies:     nurt_ps_runtime, serde_json, num_bigint
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `ConvertTo-Json` and `ConvertFrom-Json`.
//!
//! The text of `ConvertTo-Json` is the text of PowerShell 7: two spaces of
//! indentation, `"name": value`, `[]` and `{}` for empty containers, whole
//! doubles with a `.0`. Values below `-Depth` (2 by default) are written as
//! their text, with a warning. `ConvertFrom-Json` reads integers as `Int64`
//! (`BigInteger` above `Int64`), fractions as `Double` and ISO 8601 dates as
//! `DateTime`.

use std::sync::Arc;

use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, PsHashtable, PsObject, RuntimeError,
    Value,
};

use crate::clock::{format_net, parse_iso};
use crate::support::{Args, Flow, Run, Spec, collect_input, input_object, p, sw};
use crate::values::{double_text, get_member, member_names};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "ConvertTo-Json",
        MODULE,
        "Converts an object to a JSON-formatted string.",
    )
    .params(vec![
        input_object().position(0),
        p("Depth", "int"),
        sw("Compress"),
        sw("EnumsAsStrings"),
        sw("AsArray"),
        p("EscapeHandling", "string").one_of(&["Default", "EscapeNonAscii", "EscapeHtml"]),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, to_json_done)
    });

    Spec::new(
        "ConvertFrom-Json",
        MODULE,
        "Converts a JSON-formatted string to a custom object or a hash table.",
    )
    .params(vec![
        p("InputObject", "string")
            .position(0)
            .mandatory()
            .from_pipeline(),
        sw("AsHashtable"),
        p("Depth", "int"),
        sw("NoEnumerate"),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<String>::new(), from_json_step, from_json_done)
    });
}

/// A JSON document under construction.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

struct Settings {
    depth: i64,
    enums_as_strings: bool,
    truncated: bool,
}

/// Converts the scalar value to a JSON value.
fn scalar(cx: &mut dyn CmdletContext, value: &Value) -> Option<Json> {
    Some(match value {
        Value::Null | Value::AutomationNull => Json::Null,
        Value::Bool(v) | Value::Switch(v) => Json::Bool(*v),
        Value::SByte(v) => Json::Number(v.to_string()),
        Value::Byte(v) => Json::Number(v.to_string()),
        Value::Int16(v) => Json::Number(v.to_string()),
        Value::UInt16(v) => Json::Number(v.to_string()),
        Value::Int32(v) => Json::Number(v.to_string()),
        Value::UInt32(v) => Json::Number(v.to_string()),
        Value::Int64(v) => Json::Number(v.to_string()),
        Value::UInt64(v) => Json::Number(v.to_string()),
        Value::Single(v) => float_json(f64::from(*v)),
        Value::Double(v) => float_json(*v),
        Value::Decimal(v) => Json::Number(v.to_string()),
        Value::BigInt(v) => Json::Number(v.to_string()),
        Value::Char(_) | Value::String(_) => Json::Text(cx.to_text(value)),
        Value::DateTime(date) => Json::Text(iso_json(*date)),
        Value::TimeSpan(_) => Json::Text(cx.to_text(value)),
        Value::ScriptBlock(_) | Value::Type(_) | Value::Reference(_) => {
            Json::Text(cx.to_text(value))
        }
        _ => return None,
    })
}

/// Returns the ISO text of the date for JSON.
fn iso_json(date: nurt_ps_runtime::PsDateTime) -> String {
    let base = format_net(date, "yyyy-MM-dd'T'HH:mm:ss");
    let fraction = format_net(date, "FFFFFFF");
    let zone = format_net(date, "K");
    if fraction.is_empty() {
        format!("{base}{zone}")
    } else {
        format!("{base}.{fraction}{zone}")
    }
}

/// Converts the floating point number to a JSON value.
fn float_json(number: f64) -> Json {
    if number.is_finite() {
        let text = double_text(number);
        if text.contains('.') || text.contains('E') || text.contains('e') {
            Json::Number(text)
        } else {
            Json::Number(format!("{text}.0"))
        }
    } else {
        Json::Text(double_text(number))
    }
}

/// Converts the value to a JSON value up to the depth level.
fn convert(
    cx: &mut dyn CmdletContext,
    value: &Value,
    level: i64,
    settings: &mut Settings,
) -> Result<Json, RuntimeError> {
    if let Value::Enum(enum_value) = value {
        if settings.enums_as_strings {
            return Ok(Json::Text(cx.to_text(value)));
        }
        return Ok(Json::Number(enum_value.value.to_string()));
    }
    if let Some(json) = scalar(cx, value) {
        return Ok(json);
    }
    if level > settings.depth {
        settings.truncated = true;
        return Ok(Json::Text(cx.to_text(value)));
    }
    match value {
        Value::Array(array) => {
            let mut items = Vec::new();
            for item in array.to_vec() {
                items.push(convert(cx, &item, level + 1, settings)?);
            }
            Ok(Json::Array(items))
        }
        Value::Hashtable(table) => {
            let mut entries = Vec::new();
            for (key, stored) in table.entries() {
                let name = cx.to_text(&key);
                entries.push((name, convert(cx, &stored, level + 1, settings)?));
            }
            Ok(Json::Object(entries))
        }
        Value::Object(object) => {
            if let Some(base) = object.base_value()
                && scalar(cx, &base).is_some()
            {
                return convert(cx, &base, level, settings);
            }
            let mut entries = Vec::new();
            for name in member_names(value) {
                let stored = get_member(cx, value, &name)?.unwrap_or(Value::Null);
                entries.push((name, convert(cx, &stored, level + 1, settings)?));
            }
            Ok(Json::Object(entries))
        }
        Value::Instance(instance) => {
            if let Some(list) = instance.enumerate(cx) {
                let mut items = Vec::new();
                for item in list {
                    items.push(convert(cx, &item, level + 1, settings)?);
                }
                return Ok(Json::Array(items));
            }
            if let Some(entries) = instance.dictionary_entries() {
                let mut out = Vec::new();
                for (key, stored) in entries {
                    let name = cx.to_text(&key);
                    out.push((name, convert(cx, &stored, level + 1, settings)?));
                }
                return Ok(Json::Object(out));
            }
            let names = member_names(value);
            if names.is_empty() {
                return Ok(Json::Text(cx.to_text(value)));
            }
            let mut entries = Vec::new();
            for name in names {
                let stored = get_member(cx, value, &name)?.unwrap_or(Value::Null);
                entries.push((name, convert(cx, &stored, level + 1, settings)?));
            }
            Ok(Json::Object(entries))
        }
        other => Ok(Json::Text(cx.to_text(other))),
    }
}

/// Escapes a string as a JSON string literal.
pub(crate) fn quote(text: &str, escape_html: bool, escape_non_ascii: bool) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '<' | '>' | '&' | '\'' if escape_html => {
                out.push_str(&format!("\\u{:04x}", u32::from(character)));
            }
            control if (control as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", control as u32));
            }
            other if escape_non_ascii && !other.is_ascii() => {
                let mut units = [0u16; 2];
                for unit in other.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Writes the JSON value as text.
fn write_json(
    json: &Json,
    compress: bool,
    indent: usize,
    html: bool,
    non_ascii: bool,
    out: &mut String,
) {
    match json {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(text) => out.push_str(text),
        Json::Text(text) => out.push_str(&quote(text, html, non_ascii)),
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if !compress {
                    out.push('\n');
                    out.push_str(&"  ".repeat(indent + 1));
                }
                write_json(item, compress, indent + 1, html, non_ascii, out);
            }
            if !compress {
                out.push('\n');
                out.push_str(&"  ".repeat(indent));
            }
            out.push(']');
        }
        Json::Object(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (index, (name, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                if !compress {
                    out.push('\n');
                    out.push_str(&"  ".repeat(indent + 1));
                }
                out.push_str(&quote(name, html, non_ascii));
                out.push(':');
                if !compress {
                    out.push(' ');
                }
                write_json(item, compress, indent + 1, html, non_ascii, out);
            }
            if !compress {
                out.push('\n');
                out.push_str(&"  ".repeat(indent));
            }
            out.push('}');
        }
    }
}

/// The JSON text of a document.
pub(crate) fn render(json: &Json, compress: bool, html: bool, non_ascii: bool) -> String {
    let mut out = String::new();
    write_json(json, compress, 0, html, non_ascii, &mut out);
    out
}

/// `ConvertTo-Json` of values with the given depth; also used by the web
/// cmdlets to write request bodies.
pub(crate) fn to_json_text(
    cx: &mut dyn CmdletContext,
    values: &[Value],
    depth: i64,
    compress: bool,
    as_array: bool,
) -> Result<String, RuntimeError> {
    let mut settings = Settings {
        depth,
        enums_as_strings: false,
        truncated: false,
    };
    let json = match values {
        [only] if !as_array => convert(cx, only, 0, &mut settings)?,
        _ => {
            let mut items = Vec::new();
            for value in values {
                items.push(convert(cx, value, 1, &mut settings)?);
            }
            Json::Array(items)
        }
    };
    Ok(render(&json, compress, false, false))
}

/// Finishes the ConvertTo-Json cmdlet.
fn to_json_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let depth = args.int("Depth").unwrap_or(2);
    let mut settings = Settings {
        depth,
        enums_as_strings: args.flag("EnumsAsStrings"),
        truncated: false,
    };
    if items.is_empty() {
        return Ok(());
    }
    let json = match items.as_slice() {
        [only] if !args.flag("AsArray") => convert(cx, only, 0, &mut settings)?,
        [only] => match convert(cx, only, 1, &mut settings)? {
            Json::Array(inner) => Json::Array(inner),
            other => Json::Array(vec![other]),
        },
        _ => {
            let mut converted = Vec::new();
            for item in items.iter() {
                converted.push(convert(cx, item, 1, &mut settings)?);
            }
            Json::Array(converted)
        }
    };
    if settings.truncated {
        cx.write_warning(&format!(
            "Resulting JSON is truncated as serialization has exceeded the set depth of {depth}."
        ));
    }
    let handling = args.text(cx, "EscapeHandling").unwrap_or_default();
    let html = handling.eq_ignore_ascii_case("EscapeHtml");
    let non_ascii = handling.eq_ignore_ascii_case("EscapeNonAscii");
    let text = render(&json, args.flag("Compress"), html, non_ascii);
    cx.write_object(Value::from(text))
}

/// Collects the input text of the ConvertFrom-Json cmdlet.
fn from_json_step(state: &mut Vec<String>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let value = match args.get("InputObject") {
        Some(value) => value.clone(),
        None => match cx.input() {
            Some(value) => value.clone(),
            None => return Ok(()),
        },
    };
    if let Value::Array(array) = &value {
        for item in array.to_vec() {
            state.push(cx.to_text(&item));
        }
    } else {
        state.push(cx.to_text(&value));
    }
    Ok(())
}

/// Converts a parsed JSON value to a PowerShell value.
pub(crate) fn json_to_value(json: &serde_json::Value, as_hashtable: bool) -> Value {
    match json {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(v) => Value::Bool(*v),
        serde_json::Value::Number(number) => {
            if let Some(v) = number.as_i64() {
                Value::Int64(v)
            } else if let Some(v) = number.as_u64() {
                Value::BigInt(Arc::new(num_bigint::BigInt::from(v)))
            } else {
                Value::Double(number.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(text) => {
            if text.len() >= 19
                && text.as_bytes().get(10) == Some(&b'T')
                && let Some(date) = parse_iso(text)
            {
                return Value::DateTime(date);
            }
            Value::from(text.as_str())
        }
        serde_json::Value::Array(items) => Value::array(
            items
                .iter()
                .map(|item| json_to_value(item, as_hashtable))
                .collect(),
        ),
        serde_json::Value::Object(map) => {
            if as_hashtable {
                let table = PsHashtable::new(false);
                for (key, item) in map {
                    table.insert(Value::from(key.as_str()), json_to_value(item, true));
                }
                Value::Hashtable(table)
            } else {
                let properties: Vec<(String, Value)> = map
                    .iter()
                    .map(|(key, item)| (key.clone(), json_to_value(item, false)))
                    .collect();
                Value::Object(Arc::new(PsObject::with_properties(properties)))
            }
        }
    }
}

/// Parses JSON text into a value.
///
/// # Errors
///
/// An `ArgumentException` for text that is not JSON.
pub(crate) fn parse_json(text: &str, as_hashtable: bool) -> Result<Value, RuntimeError> {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(json) => Ok(json_to_value(&json, as_hashtable)),
        Err(error) => Err(RuntimeError::new(
            "System.ArgumentException",
            format!("Conversion from JSON failed with error: {error}"),
        )
        .with_id("System.ArgumentException,Microsoft.PowerShell.Commands.ConvertFromJsonCommand")
        .with_category(ErrorCategory::InvalidArgument)),
    }
}

/// Finishes the ConvertFrom-Json cmdlet.
fn from_json_done(state: &mut Vec<String>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if state.is_empty() {
        return Ok(());
    }
    let text = state.join("\n");
    if text.trim().is_empty() {
        return Ok(());
    }
    let value = parse_json(&text, args.flag("AsHashtable"))?;
    match value {
        Value::Array(array) if !args.flag("NoEnumerate") => cx.write_enumerated(array.to_vec()),
        other => cx.write_object(other),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
