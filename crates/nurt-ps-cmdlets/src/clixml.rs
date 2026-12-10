// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::clixml
// Responsibility:   The CLIXML serialization format of PowerShell: writer, reader and the small XML parser behind it.
// Dependencies:     nurt_ps_runtime, rust_decimal, num_bigint
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The CLIXML serialization format of PowerShell (`Export-Clixml`,
//! `Import-Clixml`, `-OutputFormat XML`).
//!
//! [`to_clixml`] writes values as `<Objs>` with the elements of the format:
//! `<S>` strings, `<I32>` integers, `<Db>` doubles, `<DT>` dates, `<Nil />`,
//! `<Obj>` with `<MS>` members for custom objects, `<DCT>` for hashtables and
//! `<LST>` for arrays. [`from_clixml`] reads the same elements back,
//! resolving `RefId` references. Objects of emulated .NET types are written
//! as their text.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use nurt_ps_runtime::{
    ErrorCategory, PsDateTime, PsHashtable, PsMember, PsObject, PsTimeSpan, RuntimeError, Value,
};

use crate::clock::{format_net, parse_iso};

/// Version attribute of the root element.
const VERSION: &str = "1.1.0.1";

/// Namespace of the format.
const NAMESPACE: &str = "http://schemas.microsoft.com/powershell/2004/04";

/// Escapes text for an XML element or attribute.
pub(crate) fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// Escapes a string as CLIXML does: characters XML cannot carry and the
/// sequence `_x` become `_xHHHH_`.
fn clixml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    for (index, character) in chars.iter().enumerate() {
        match character {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '_' if chars.get(index + 1) == Some(&'x') => out.push_str("_x005F_"),
            c if (*c as u32) < 0x20 => out.push_str(&format!("_x{:04X}_", *c as u32)),
            other => out.push(*other),
        }
    }
    out
}

/// Decodes `_xHHHH_` sequences.
fn clixml_decode(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(&current) = chars.get(index) {
        if let Some(&['_', 'x', first, second, third, fourth, '_']) = chars.get(index..index + 7)
            && let Ok(code) =
                u32::from_str_radix(&String::from_iter([first, second, third, fourth]), 16)
            && let Some(decoded) = char::from_u32(code)
        {
            out.push(decoded);
            index += 7;
            continue;
        }
        out.push(current);
        index += 1;
    }
    out
}

/// Base64 text of bytes.
pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let symbol = |value: u8| {
        TABLE
            .get(usize::from(value))
            .copied()
            .map_or('=', char::from)
    };
    for chunk in bytes.chunks(3) {
        let Some(&b0) = chunk.first() else {
            continue;
        };
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(symbol(b0 >> 2));
        out.push(symbol(((b0 & 0x03) << 4) | (b1 >> 4)));
        if chunk.len() > 1 {
            out.push(symbol(((b1 & 0x0f) << 2) | (b2 >> 6)));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(symbol(b2 & 0x3f));
        } else {
            out.push('=');
        }
    }
    out
}

/// Bytes of base64 text; `None` for an invalid character.
pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for character in text.chars() {
        let value = match character {
            'A'..='Z' => character as u32 - 'A' as u32,
            'a'..='z' => character as u32 - 'a' as u32 + 26,
            '0'..='9' => character as u32 - '0' as u32 + 52,
            '+' => 62,
            '/' => 63,
            '=' => break,
            c if c.is_whitespace() => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(bytes)
}

struct Writer<'a> {
    out: String,
    next_ref: usize,
    type_ids: HashMap<String, usize>,
    next_type: usize,
    depth: usize,
    text_of: &'a mut dyn FnMut(&Value) -> String,
}

impl Writer<'_> {
    /// Writes the indentation of the level.
    fn indent(&mut self, level: usize) {
        for _ in 0..level {
            self.out.push_str("  ");
        }
    }

    /// Returns the name attribute text of the element.
    fn name_attribute(name: Option<&str>) -> String {
        match name {
            Some(name) => format!(" N=\"{}\"", xml_escape(name)),
            None => String::new(),
        }
    }

    /// Writes an element with the text content.
    fn simple(&mut self, tag: &str, name: Option<&str>, text: &str, level: usize) {
        self.indent(level);
        let attribute = Writer::name_attribute(name);
        self.out
            .push_str(&format!("<{tag}{attribute}>{text}</{tag}>\n"));
    }

    /// Writes the type names of the object or refers to the earlier definition.
    fn type_names(&mut self, names: &[String], level: usize) {
        let key = names.join("|");
        self.indent(level);
        if let Some(id) = self.type_ids.get(&key) {
            self.out.push_str(&format!("<TNRef RefId=\"{id}\" />\n"));
            return;
        }
        let id = self.next_type;
        self.next_type += 1;
        self.type_ids.insert(key, id);
        self.out.push_str(&format!("<TN RefId=\"{id}\">"));
        for name in names {
            self.out.push_str(&format!("<T>{}</T>", xml_escape(name)));
        }
        self.out.push_str("</TN>\n");
    }

    /// Writes the opening of the object element.
    fn open_object(&mut self, name: Option<&str>, names: &[String], level: usize) {
        let id = self.next_ref;
        self.next_ref += 1;
        self.indent(level);
        let attribute = Writer::name_attribute(name);
        self.out
            .push_str(&format!("<Obj RefId=\"{id}\"{attribute}>\n"));
        self.type_names(names, level + 1);
    }

    /// Writes the closing of the object element.
    fn close_object(&mut self, level: usize) {
        self.indent(level);
        self.out.push_str("</Obj>\n");
    }

    /// Writes the value as an element.
    fn value(&mut self, value: &Value, name: Option<&str>, level: usize, depth: usize) {
        match value {
            Value::Null | Value::AutomationNull => {
                self.indent(level);
                let attribute = Writer::name_attribute(name);
                self.out.push_str(&format!("<Nil{attribute} />\n"));
            }
            Value::Bool(v) | Value::Switch(v) => {
                self.simple("B", name, if *v { "true" } else { "false" }, level);
            }
            Value::SByte(v) => self.simple("SB", name, &v.to_string(), level),
            Value::Byte(v) => self.simple("By", name, &v.to_string(), level),
            Value::Int16(v) => self.simple("I16", name, &v.to_string(), level),
            Value::UInt16(v) => self.simple("U16", name, &v.to_string(), level),
            Value::Int32(v) => self.simple("I32", name, &v.to_string(), level),
            Value::UInt32(v) => self.simple("U32", name, &v.to_string(), level),
            Value::Int64(v) => self.simple("I64", name, &v.to_string(), level),
            Value::UInt64(v) => self.simple("U64", name, &v.to_string(), level),
            Value::Single(v) => self.simple(
                "Sg",
                name,
                &crate::values::double_text(f64::from(*v)),
                level,
            ),
            Value::Double(v) => self.simple("Db", name, &crate::values::double_text(*v), level),
            Value::Decimal(v) => self.simple("D", name, &v.to_string(), level),
            Value::BigInt(v) => self.simple("BI", name, &v.to_string(), level),
            Value::Char(v) => self.simple("C", name, &v.to_string(), level),
            Value::String(text) => self.simple("S", name, &clixml_text(text), level),
            Value::DateTime(date) => self.simple("DT", name, &format_net(*date, "o"), level),
            Value::TimeSpan(span) => {
                let seconds = span.ticks as f64 / 10_000_000.0;
                self.simple(
                    "TS",
                    name,
                    &format!("PT{}S", crate::values::double_text(seconds)),
                    level,
                );
            }
            Value::Enum(enum_value) => {
                let text = (self.text_of)(value);
                let names = vec![
                    enum_value.enum_type.full_name().to_owned(),
                    "System.Enum".to_owned(),
                    "System.ValueType".to_owned(),
                    "System.Object".to_owned(),
                ];
                self.open_object(name, &names, level);
                self.indent(level + 1);
                self.out
                    .push_str(&format!("<ToString>{}</ToString>\n", clixml_text(&text)));
                self.simple("I32", None, &enum_value.value.to_string(), level + 1);
                self.close_object(level);
            }
            Value::Array(array) => {
                let items = array.to_vec();
                if items.iter().all(|item| matches!(item, Value::Byte(_))) && !items.is_empty() {
                    let bytes: Vec<u8> = items
                        .iter()
                        .filter_map(|item| match item {
                            Value::Byte(b) => Some(*b),
                            _ => None,
                        })
                        .collect();
                    self.simple("BA", name, &base64_encode(&bytes), level);
                    return;
                }
                if depth > self.depth {
                    let text = (self.text_of)(value);
                    self.simple("S", name, &clixml_text(&text), level);
                    return;
                }
                let names = vec![
                    "System.Object[]".to_owned(),
                    "System.Array".to_owned(),
                    "System.Object".to_owned(),
                ];
                self.open_object(name, &names, level);
                self.indent(level + 1);
                self.out.push_str("<LST>\n");
                for item in &items {
                    self.value(item, None, level + 2, depth + 1);
                }
                self.indent(level + 1);
                self.out.push_str("</LST>\n");
                self.close_object(level);
            }
            Value::Hashtable(table) => {
                if depth > self.depth {
                    let text = (self.text_of)(value);
                    self.simple("S", name, &clixml_text(&text), level);
                    return;
                }
                let names = vec![
                    if table.is_ordered() {
                        "System.Collections.Specialized.OrderedDictionary".to_owned()
                    } else {
                        "System.Collections.Hashtable".to_owned()
                    },
                    "System.Object".to_owned(),
                ];
                self.open_object(name, &names, level);
                self.indent(level + 1);
                self.out.push_str("<DCT>\n");
                for (key, stored) in table.entries() {
                    self.indent(level + 2);
                    self.out.push_str("<En>\n");
                    self.value(&key, Some("Key"), level + 3, depth + 1);
                    self.value(&stored, Some("Value"), level + 3, depth + 1);
                    self.indent(level + 2);
                    self.out.push_str("</En>\n");
                }
                self.indent(level + 1);
                self.out.push_str("</DCT>\n");
                self.close_object(level);
            }
            Value::Object(object) => {
                if let Some(base) = object.base_value()
                    && object.members().is_empty()
                {
                    self.value(&base, name, level, depth);
                    return;
                }
                if depth > self.depth {
                    let text = (self.text_of)(value);
                    self.simple("S", name, &clixml_text(&text), level);
                    return;
                }
                let names = object.type_names();
                self.open_object(name, &names, level);
                let properties = object.note_properties();
                if !properties.is_empty() {
                    self.indent(level + 1);
                    self.out.push_str("<MS>\n");
                    for (property, stored) in properties {
                        self.value(&stored, Some(property.as_str()), level + 2, depth + 1);
                    }
                    self.indent(level + 1);
                    self.out.push_str("</MS>\n");
                }
                self.close_object(level);
            }
            other => {
                let text = (self.text_of)(other);
                self.simple("S", name, &clixml_text(&text), level);
            }
        }
    }
}

/// Writes values as CLIXML. `text_of` gives the text of a value that has no
/// element of its own (an object of an emulated .NET type).
pub fn to_clixml_with(
    values: &[Value],
    depth: usize,
    text_of: &mut dyn FnMut(&Value) -> String,
) -> String {
    let mut writer = Writer {
        out: String::new(),
        next_ref: 0,
        type_ids: HashMap::new(),
        next_type: 0,
        depth,
        text_of,
    };
    writer.out.push_str(&format!(
        "<Objs Version=\"{VERSION}\" xmlns=\"{NAMESPACE}\">\n"
    ));
    for value in values {
        writer.value(value, None, 1, 0);
    }
    writer.out.push_str("</Objs>");
    writer.out
}

/// Writes values as CLIXML; objects of emulated .NET types are written as
/// their type name. `depth` is the number of levels of nested containers
/// written in full (`Export-Clixml -Depth`, 2 by default).
#[must_use]
pub fn to_clixml(values: &[Value], depth: usize) -> String {
    let mut text_of = |value: &Value| value.type_name().unwrap_or_default();
    to_clixml_with(values, depth, &mut text_of)
}

/// A node of the XML tree.
#[derive(Debug, Default)]
pub(crate) struct Node {
    pub(crate) name: String,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) text: String,
    pub(crate) children: Vec<Node>,
}

impl Node {
    /// Returns the value of the attribute with the name.
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Decodes the XML entities of the text.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        let tail = &rest[position..];
        match tail.find(';') {
            Some(end) => {
                let entity = &tail[1..end];
                let decoded = match entity {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "amp" => Some('&'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    other => {
                        if let Some(hex) = other.strip_prefix("#x") {
                            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                        } else if let Some(decimal) = other.strip_prefix('#') {
                            decimal.parse::<u32>().ok().and_then(char::from_u32)
                        } else {
                            None
                        }
                    }
                };
                match decoded {
                    Some(character) => {
                        out.push(character);
                        rest = &tail[end + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = &tail[1..];
                    }
                }
            }
            None => {
                out.push_str(tail);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Builds the XML error with the message.
fn xml_error(message: &str) -> RuntimeError {
    RuntimeError::new("System.Xml.XmlException", message)
        .with_id("XmlException")
        .with_category(ErrorCategory::InvalidData)
}

/// Parses an XML document into the tree of its root element.
pub(crate) fn parse_xml(text: &str) -> Result<Node, RuntimeError> {
    let text = text.trim_start_matches('\u{feff}');
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    let mut rest = text;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&decode_entities(rest));
            }
            break;
        };
        if open > 0
            && let Some(top) = stack.last_mut()
        {
            top.text.push_str(&decode_entities(&rest[..open]));
        }
        rest = &rest[open..];
        if let Some(after) = rest.strip_prefix("<?") {
            let end = after
                .find("?>")
                .ok_or_else(|| xml_error("Unterminated processing instruction."))?;
            rest = &after[end + 2..];
        } else if let Some(after) = rest.strip_prefix("<!--") {
            let end = after
                .find("-->")
                .ok_or_else(|| xml_error("Unterminated comment."))?;
            rest = &after[end + 3..];
        } else if let Some(after) = rest.strip_prefix("<![CDATA[") {
            let end = after
                .find("]]>")
                .ok_or_else(|| xml_error("Unterminated CDATA section."))?;
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&after[..end]);
            }
            rest = &after[end + 3..];
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after
                .find('>')
                .ok_or_else(|| xml_error("Unterminated end tag."))?;
            let name = after[..end].trim();
            let node = stack
                .pop()
                .ok_or_else(|| xml_error("An end tag has no start tag."))?;
            if node.name != name {
                return Err(xml_error(&format!(
                    "The end tag '{name}' does not match the start tag '{}'.",
                    node.name
                )));
            }
            match stack.last_mut() {
                Some(parent) => parent.children.push(node),
                None => root = Some(node),
            }
            rest = &after[end + 1..];
        } else {
            let after = &rest[1..];
            let end = find_tag_end(after).ok_or_else(|| xml_error("Unterminated start tag."))?;
            let mut inside = &after[..end];
            let self_closing = inside.ends_with('/');
            if self_closing {
                inside = &inside[..inside.len() - 1];
            }
            let node = parse_start_tag(inside)?;
            rest = &after[end + 1..];
            if self_closing {
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            } else {
                stack.push(node);
            }
        }
    }
    if !stack.is_empty() {
        return Err(xml_error("The document ends before an element is closed."));
    }
    root.ok_or_else(|| xml_error("The document has no root element."))
}

/// Returns the position of the end of the tag.
fn find_tag_end(text: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (index, character) in text.char_indices() {
        match quote {
            Some(open) => {
                if character == open {
                    quote = None;
                }
            }
            None => {
                if character == '"' || character == '\'' {
                    quote = Some(character);
                } else if character == '>' {
                    return Some(index);
                }
            }
        }
    }
    None
}

/// Parses the start tag into a node.
fn parse_start_tag(inside: &str) -> Result<Node, RuntimeError> {
    let trimmed = inside.trim();
    let name_end = trimmed
        .find(|c: char| c.is_whitespace())
        .unwrap_or(trimmed.len());
    let mut node = Node {
        name: trimmed[..name_end].to_owned(),
        ..Node::default()
    };
    let mut rest = trimmed[name_end..].trim_start();
    while !rest.is_empty() {
        let equals = rest
            .find('=')
            .ok_or_else(|| xml_error("An attribute has no value."))?;
        let key = rest[..equals].trim().to_owned();
        let after = rest[equals + 1..].trim_start();
        let quote = after
            .chars()
            .next()
            .filter(|c| *c == '"' || *c == '\'')
            .ok_or_else(|| xml_error("An attribute value is not quoted."))?;
        let value_end = after[1..]
            .find(quote)
            .ok_or_else(|| xml_error("An attribute value is not closed."))?;
        node.attributes
            .push((key, decode_entities(&after[1..1 + value_end])));
        rest = after[value_end + 2..].trim_start();
    }
    Ok(node)
}

/// Parses the duration text into ticks.
fn parse_duration(text: &str) -> Option<i64> {
    let body = text.strip_prefix('P')?;
    let (date_part, time_part) = match body.split_once('T') {
        Some((date, time)) => (date, time),
        None => (body, ""),
    };
    let mut seconds = 0f64;
    let mut number = String::new();
    for character in date_part.chars() {
        if character == 'D' {
            seconds += number.parse::<f64>().ok()? * 86_400.0;
            number.clear();
        } else {
            number.push(character);
        }
    }
    number.clear();
    for character in time_part.chars() {
        match character {
            'H' => {
                seconds += number.parse::<f64>().ok()? * 3600.0;
                number.clear();
            }
            'M' => {
                seconds += number.parse::<f64>().ok()? * 60.0;
                number.clear();
            }
            'S' => {
                seconds += number.parse::<f64>().ok()?;
                number.clear();
            }
            other => number.push(other),
        }
    }
    Some(num_traits::AsPrimitive::<i64>::as_(
        (seconds * 10_000_000.0).round(),
    ))
}

struct Reader {
    references: HashMap<String, Value>,
    types: HashMap<String, Vec<String>>,
}

/// Builds the error for the invalid number of the tag.
fn bad_number(tag: &str, text: &str) -> RuntimeError {
    xml_error(&format!(
        "The value '{text}' of the element <{tag}> is not valid."
    ))
}

impl Reader {
    /// Returns the type names of the node.
    fn type_list(&mut self, node: &Node) -> Vec<String> {
        for child in &node.children {
            match child.name.as_str() {
                "TN" => {
                    let names: Vec<String> = child
                        .children
                        .iter()
                        .filter(|t| t.name == "T")
                        .map(|t| t.text.clone())
                        .collect();
                    if let Some(id) = child.attribute("RefId") {
                        self.types.insert(id.to_owned(), names.clone());
                    }
                    return names;
                }
                "TNRef" => {
                    if let Some(id) = child.attribute("RefId")
                        && let Some(names) = self.types.get(id)
                    {
                        return names.clone();
                    }
                }
                _ => {}
            }
        }
        Vec::new()
    }

    /// Returns the name attribute of the node.
    fn named(node: &Node) -> Option<String> {
        node.attribute("N").map(str::to_owned)
    }

    /// Parses the node as a value.
    fn value(&mut self, node: &Node) -> Result<Value, RuntimeError> {
        let text = clixml_decode(&node.text);
        let value = match node.name.as_str() {
            "Nil" => Value::Null,
            "S" | "XD" | "G" | "URI" | "Version" => Value::from(text),
            "B" => Value::Bool(text.trim().eq_ignore_ascii_case("true")),
            "SB" => Value::SByte(text.trim().parse().map_err(|_| bad_number("SB", &text))?),
            "By" => Value::Byte(text.trim().parse().map_err(|_| bad_number("By", &text))?),
            "I16" => Value::Int16(text.trim().parse().map_err(|_| bad_number("I16", &text))?),
            "U16" => Value::UInt16(text.trim().parse().map_err(|_| bad_number("U16", &text))?),
            "I32" => Value::Int32(text.trim().parse().map_err(|_| bad_number("I32", &text))?),
            "U32" => Value::UInt32(text.trim().parse().map_err(|_| bad_number("U32", &text))?),
            "I64" => Value::Int64(text.trim().parse().map_err(|_| bad_number("I64", &text))?),
            "U64" => Value::UInt64(text.trim().parse().map_err(|_| bad_number("U64", &text))?),
            "Sg" => Value::Single(text.trim().parse().map_err(|_| bad_number("Sg", &text))?),
            "Db" => Value::Double(match text.trim() {
                "NaN" => f64::NAN,
                "Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                other => other.parse().map_err(|_| bad_number("Db", &text))?,
            }),
            "D" => Value::Decimal(
                rust_decimal::Decimal::from_str(text.trim()).map_err(|_| bad_number("D", &text))?,
            ),
            "BI" => Value::BigInt(Arc::new(
                num_bigint::BigInt::from_str(text.trim()).map_err(|_| bad_number("BI", &text))?,
            )),
            "C" => Value::Char(text.trim().parse().map_err(|_| bad_number("C", &text))?),
            "DT" => match parse_iso(text.trim()) {
                Some(date) => Value::DateTime(date),
                None => return Err(bad_number("DT", &text)),
            },
            "TS" => match parse_duration(text.trim()) {
                Some(ticks) => Value::TimeSpan(PsTimeSpan::from_ticks(ticks)),
                None => return Err(bad_number("TS", &text)),
            },
            "BA" => match base64_decode(&text) {
                Some(bytes) => Value::array(bytes.into_iter().map(Value::Byte).collect()),
                None => return Err(bad_number("BA", &text)),
            },
            "Ref" => {
                let id = node.attribute("RefId").unwrap_or_default();
                match self.references.get(id) {
                    Some(found) => found.clone(),
                    None => {
                        return Err(xml_error(&format!("The reference '{id}' is not defined.")));
                    }
                }
            }
            "Obj" => self.object(node)?,
            other => {
                return Err(xml_error(&format!(
                    "The element <{other}> is not part of CLIXML."
                )));
            }
        };
        Ok(value)
    }

    /// Parses the node as an object with its properties.
    fn object(&mut self, node: &Node) -> Result<Value, RuntimeError> {
        let names = self.type_list(node);
        let mut result: Option<Value> = None;
        let mut custom: Vec<(String, Value)> = Vec::new();
        let mut to_string: Option<String> = None;
        let mut base: Option<Value> = None;
        for child in &node.children {
            match child.name.as_str() {
                "TN" | "TNRef" => {}
                "MS" | "Props" => {
                    for member in &child.children {
                        let name = Reader::named(member).unwrap_or_default();
                        let stored = self.value(member)?;
                        custom.push((name, stored));
                    }
                }
                "LST" | "IE" | "QUE" | "STK" => {
                    let mut items = Vec::new();
                    for item in &child.children {
                        items.push(self.value(item)?);
                    }
                    result = Some(Value::array(items));
                }
                "DCT" => {
                    let table = PsHashtable::new(false);
                    for entry in &child.children {
                        let mut key = Value::Null;
                        let mut stored = Value::Null;
                        for part in &entry.children {
                            match Reader::named(part).as_deref() {
                                Some("Key") => key = self.value(part)?,
                                Some("Value") => stored = self.value(part)?,
                                _ => {}
                            }
                        }
                        if !key.is_null() {
                            table.insert(key, stored);
                        }
                    }
                    result = Some(Value::Hashtable(table));
                }
                "ToString" => to_string = Some(clixml_decode(&child.text)),
                _ => {
                    base = Some(self.value(child)?);
                }
            }
        }
        let built = if let Some(value) = result {
            value
        } else if !custom.is_empty() || (base.is_none() && to_string.is_none()) {
            let object = PsObject::with_properties(custom);
            let first = names.first().cloned().unwrap_or_default();
            if !first.is_empty() && first != "System.Management.Automation.PSCustomObject" {
                object.insert_type_name(&format!("Deserialized.{first}"));
            }
            Value::Object(Arc::new(object))
        } else if let Some(text) = to_string {
            Value::from(text)
        } else {
            base.unwrap_or(Value::Null)
        };
        if let Some(id) = node.attribute("RefId") {
            self.references.insert(id.to_owned(), built.clone());
        }
        Ok(built)
    }
}

/// Reads the values of a CLIXML document.
///
/// # Errors
///
/// A `System.Xml.XmlException` for text that is not well-formed XML or an
/// element that CLIXML does not define.
pub fn from_clixml(text: &str) -> Result<Vec<Value>, RuntimeError> {
    let root = parse_xml(text)?;
    if root.name != "Objs" {
        return Err(xml_error("The root element of CLIXML must be <Objs>."));
    }
    let mut reader = Reader {
        references: HashMap::new(),
        types: HashMap::new(),
    };
    let mut values = Vec::new();
    for child in &root.children {
        values.push(reader.value(child)?);
    }
    Ok(values)
}

/// A custom member added to a deserialized object, kept for callers that
/// extend the objects they read.
#[must_use]
pub fn note(name: &str, value: Value) -> PsMember {
    PsMember::NoteProperty {
        name: name.to_owned(),
        value,
    }
}

/// The date of a round-trip `DT` element.
#[must_use]
pub fn date_of(text: &str) -> Option<PsDateTime> {
    parse_iso(text)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
