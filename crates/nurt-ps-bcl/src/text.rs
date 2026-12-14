// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::text
// Responsibility:   System.Text.StringBuilder and System.Text.Encoding.
// Dependencies:     nurt-ps-runtime, encoding_rs, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Text.StringBuilder` and `System.Text.Encoding`.

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::culture::current;
use crate::string::{composite_format, find_units};
use crate::sys::newline;
use crate::util::{
    arg_null, arg_range, byte_array, char_array, from_u16, no_overload, plain_i128, text_arg,
    to_bytes, to_char, to_i64, to_usize, u16s, value_list,
};

/// State of a `StringBuilder`.
pub(crate) struct Builder {
    pub(crate) units: Mutex<Vec<u16>>,
    pub(crate) max_capacity: usize,
}

/// A new `StringBuilder` holding `text`.
pub(crate) fn builder_with(text: &str) -> ValueResult {
    make(
        "System.Text.StringBuilder",
        Builder {
            units: Mutex::new(u16s(text)),
            max_capacity: i32::MAX as usize,
        },
    )
}

/// Returns the UTF-16 units of the value for appending.
fn append_text(cx: &mut dyn CallContext, value: &Value) -> Vec<u16> {
    match value {
        Value::Char(c) => vec![*c],
        Value::Null | Value::AutomationNull => Vec::new(),
        Value::Array(array)
            if array
                .element_type
                .as_ref()
                .is_some_and(|t| t.full_name() == "System.Char") =>
        {
            array
                .to_vec()
                .iter()
                .filter_map(|v| match v {
                    Value::Char(c) => Some(*c),
                    _ => None,
                })
                .collect()
        }
        other => u16s(&text_arg(cx, other)),
    }
}

/// `System.Text.StringBuilder`.
pub(crate) struct StringBuilderModule;

impl Module for StringBuilderModule {
    /// Constructs the string builder from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [] => builder_with(""),
            [Value::String(text)] => builder_with(text),
            [Value::String(text), _] => builder_with(text),
            [capacity] | [capacity, _] if plain_i128(capacity).is_some() => {
                let n = to_i64(cx, capacity)?;
                if n < 0 {
                    return Err(arg_range("capacity"));
                }
                let max = match args.get(1) {
                    Some(m) => usize::try_from(to_i64(cx, m)?).unwrap_or(i32::MAX as usize),
                    None => i32::MAX as usize,
                };
                make(
                    "System.Text.StringBuilder",
                    Builder {
                        units: Mutex::new(Vec::new()),
                        max_capacity: max,
                    },
                )
            }
            [Value::Null | Value::AutomationNull] => builder_with(""),
            [one, ..] => builder_with(&text_arg(cx, one)),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(b) = obj.data::<Builder>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "length" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(b.units.lock().len())),
            "capacity" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                b.units.lock().capacity().max(16),
            )),
            "maxcapacity" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                b.max_capacity.min(i32::MAX as usize),
            )),
            _ => return Ok(None),
        }))
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(b) = obj.data::<Builder>() else {
            return Ok(false);
        };
        match name {
            "length" => {
                let n = to_usize(cx, &value, "value")?;
                b.units.lock().resize(n, 0);
                Ok(true)
            }
            "capacity" => Ok(true),
            _ => Ok(false),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(b) = obj.data::<Builder>() else {
            return Ok(None);
        };
        let this = obj.this();
        match name {
            "append" => {
                if args.is_empty() {
                    return Err(no_overload("Append", 0));
                }
                let mut piece = append_text(cx, &arg(args, 0));
                match args.len() {
                    1 => {}
                    2 => {
                        let n = to_usize(cx, &arg(args, 1), "repeatCount")?;
                        let one = piece.clone();
                        piece = Vec::with_capacity(one.len() * n);
                        for _ in 0..n {
                            piece.extend_from_slice(&one);
                        }
                    }
                    3 => {
                        let start = to_usize(cx, &arg(args, 1), "startIndex")?;
                        let count = to_usize(cx, &arg(args, 2), "count")?;
                        if start + count > piece.len() {
                            return Err(arg_range("count"));
                        }
                        piece = piece.get(start..start + count).unwrap_or_default().to_vec();
                    }
                    n => return Err(no_overload("Append", n)),
                }
                b.units.lock().extend(piece);
                Ok(Some(this))
            }
            "appendline" => {
                let mut piece = match args.first() {
                    Some(v) => append_text(cx, v),
                    None => Vec::new(),
                };
                piece.extend(u16s(newline(cx)));
                b.units.lock().extend(piece);
                Ok(Some(this))
            }
            "appendformat" => {
                if args.is_empty() {
                    return Err(no_overload("AppendFormat", 0));
                }
                let (culture_arg, rest) = match args {
                    [first @ Value::Instance(_), tail @ ..] if !tail.is_empty() => {
                        (Some(first), tail)
                    }
                    _ => (None, args),
                };
                let Some((fmt_value, tail)) = rest.split_first() else {
                    return Err(no_overload("AppendFormat", 0));
                };
                let culture = match culture_arg {
                    Some(c) => crate::culture::culture_arg(cx, c)?,
                    None => current(cx),
                };
                let fmt = text_arg(cx, fmt_value);
                let items: Vec<Value> = match tail {
                    [Value::Array(a)] => a.to_vec(),
                    _ => tail.to_vec(),
                };
                let text = composite_format(cx, culture, &fmt, &items)?;
                b.units.lock().extend(u16s(&text));
                Ok(Some(this))
            }
            "appendjoin" => {
                if args.len() != 2 {
                    return Err(no_overload("AppendJoin", args.len()));
                }
                let sep = text_arg(cx, &arg(args, 0));
                let items = value_list(cx, &arg(args, 1));
                let parts: Vec<String> = items.iter().map(|v| text_arg(cx, v)).collect();
                b.units.lock().extend(u16s(&parts.join(&sep)));
                Ok(Some(this))
            }
            "insert" => {
                if args.len() < 2 || args.len() > 3 {
                    return Err(no_overload("Insert", args.len()));
                }
                let at = to_usize(cx, &arg(args, 0), "index")?;
                let piece = append_text(cx, &arg(args, 1));
                let times = if args.len() == 3 {
                    to_usize(cx, &arg(args, 2), "count")?
                } else {
                    1
                };
                let mut guard = b.units.lock();
                if at > guard.len() {
                    return Err(arg_range("index"));
                }
                let mut all = Vec::with_capacity(piece.len() * times);
                for _ in 0..times {
                    all.extend_from_slice(&piece);
                }
                let tail = guard.split_off(at);
                guard.extend(all);
                guard.extend(tail);
                drop(guard);
                Ok(Some(this))
            }
            "remove" => {
                if args.len() != 2 {
                    return Err(no_overload("Remove", args.len()));
                }
                let start = to_usize(cx, &arg(args, 0), "startIndex")?;
                let length = to_usize(cx, &arg(args, 1), "length")?;
                let mut guard = b.units.lock();
                if start + length > guard.len() {
                    return Err(arg_range("length"));
                }
                guard.drain(start..start + length);
                drop(guard);
                Ok(Some(this))
            }
            "replace" => {
                if args.len() != 2 && args.len() != 4 {
                    return Err(no_overload("Replace", args.len()));
                }
                let old = append_text(cx, &arg(args, 0));
                if old.is_empty() {
                    return Err(RuntimeError::argument(
                        "The value cannot be an empty string. (Parameter 'oldValue')",
                    ));
                }
                let new = append_text(cx, &arg(args, 1));
                let mut guard = b.units.lock();
                let (from, to) = if args.len() == 4 {
                    let s = to_usize(cx, &arg(args, 2), "startIndex")?;
                    let c = to_usize(cx, &arg(args, 3), "count")?;
                    if s + c > guard.len() {
                        return Err(arg_range("count"));
                    }
                    (s, s + c)
                } else {
                    (0, guard.len())
                };
                let region = guard.get(from..to).unwrap_or_default().to_vec();
                let mut out: Vec<u16> = Vec::with_capacity(region.len());
                let mut pos = 0;
                while let Some(hit) = find_units(&region, &old, pos, false) {
                    out.extend_from_slice(region.get(pos..hit).unwrap_or_default());
                    out.extend_from_slice(&new);
                    pos = hit + old.len();
                }
                out.extend_from_slice(region.get(pos..).unwrap_or_default());
                guard.splice(from..to, out);
                drop(guard);
                Ok(Some(this))
            }
            "clear" => {
                b.units.lock().clear();
                Ok(Some(this))
            }
            "tostring" => {
                let guard = b.units.lock();
                match args.len() {
                    0 => Ok(Some(Value::string(from_u16(&guard)))),
                    2 => {
                        let s = to_usize(cx, &arg(args, 0), "startIndex")?;
                        let c = to_usize(cx, &arg(args, 1), "length")?;
                        if s + c > guard.len() {
                            return Err(arg_range("length"));
                        }
                        Ok(Some(Value::string(from_u16(
                            guard.get(s..s + c).unwrap_or_default(),
                        ))))
                    }
                    n => Err(no_overload("ToString", n)),
                }
            }
            "equals" if args.len() == 1 => {
                let subject = arg(args, 0);
                let other = state_of::<Builder>(&subject);
                Ok(Some(Value::Bool(match other {
                    Some(o) => *o.units.lock() == *b.units.lock(),
                    None => false,
                })))
            }
            "ensurecapacity" => Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                b.units.lock().capacity().max(16),
            )))),
            "copyto" => Ok(None),
            "chars" => {
                let i = to_usize(cx, &arg(args, 0), "index")?;
                match b.units.lock().get(i) {
                    Some(c) => Ok(Some(Value::Char(*c))),
                    None => Err(arg_range("index")),
                }
            }
            "gethashcode" => Ok(None),
            _ => Ok(None),
        }
    }

    /// Returns the character at the index.
    fn obj_index_get(
        &self,
        obj: &BclObject,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(b) = obj.data::<Builder>() else {
            return Ok(None);
        };
        let i = to_usize(cx, index, "index")?;
        match b.units.lock().get(i) {
            Some(c) => Ok(Some(Value::Char(*c))),
            None => Err(RuntimeError::new(
                "System.IndexOutOfRangeException",
                "Index was outside the bounds of the array.",
            )),
        }
    }

    /// Sets the character at the index.
    fn obj_index_set(
        &self,
        obj: &BclObject,
        index: &Value,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(b) = obj.data::<Builder>() else {
            return Ok(false);
        };
        let i = to_usize(cx, index, "index")?;
        let unit = to_char(cx, &value)?;
        let mut guard = b.units.lock();
        match guard.get_mut(i) {
            Some(slot) => {
                *slot = unit;
                Ok(true)
            }
            None => Err(RuntimeError::new(
                "System.IndexOutOfRangeException",
                "Index was outside the bounds of the array.",
            )),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<Builder>() {
            Some(b) => from_u16(&b.units.lock()),
            None => String::new(),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Capacity", "int Capacity {get;set;}"),
                ("Chars", "char Chars(int index) {get;set;}"),
                ("Length", "int Length {get;set;}"),
                ("MaxCapacity", "int MaxCapacity {get;}"),
                (
                    "Append",
                    "System.Text.StringBuilder Append(string value), System.Text.StringBuilder Append(char value), System.Text.StringBuilder Append(char value, int repeatCount), System.Text.StringBuilder Append(string value, int startIndex, int count), System.Text.StringBuilder Append(System.Object value)",
                ),
                (
                    "AppendFormat",
                    "System.Text.StringBuilder AppendFormat(string format, System.Object arg0), System.Text.StringBuilder AppendFormat(string format, System.Object[] args)",
                ),
                (
                    "AppendJoin",
                    "System.Text.StringBuilder AppendJoin(string separator, System.Object[] values)",
                ),
                (
                    "AppendLine",
                    "System.Text.StringBuilder AppendLine(), System.Text.StringBuilder AppendLine(string value)",
                ),
                ("Clear", "System.Text.StringBuilder Clear()"),
                ("EnsureCapacity", "int EnsureCapacity(int capacity)"),
                ("Equals", "bool Equals(System.Text.StringBuilder sb)"),
                (
                    "Insert",
                    "System.Text.StringBuilder Insert(int index, string value), System.Text.StringBuilder Insert(int index, string value, int count)",
                ),
                (
                    "Remove",
                    "System.Text.StringBuilder Remove(int startIndex, int length)",
                ),
                (
                    "Replace",
                    "System.Text.StringBuilder Replace(string oldValue, string newValue), System.Text.StringBuilder Replace(string oldValue, string newValue, int startIndex, int count)",
                ),
                (
                    "ToString",
                    "string ToString(), string ToString(int startIndex, int length)",
                ),
            ],
            false,
        )
    }
}

/// The text encodings.
#[derive(Clone, Copy)]
pub(crate) enum EncKind {
    Utf8,
    Ascii,
    Latin1,
    Utf16 { big: bool },
    Utf32 { big: bool },
    Other(&'static encoding_rs::Encoding),
}

/// State of an `Encoding`.
#[derive(Clone, Copy)]
pub(crate) struct EncData {
    pub(crate) kind: EncKind,
    pub(crate) bom: bool,
    pub(crate) code_page: i32,
    pub(crate) throw: bool,
}

impl EncData {
    pub(crate) const UTF8: EncData = EncData {
        kind: EncKind::Utf8,
        bom: true,
        code_page: 65001,
        throw: false,
    };

    /// Returns the web name of the encoding.
    fn web_name(&self) -> String {
        match self.kind {
            EncKind::Utf8 => "utf-8".to_owned(),
            EncKind::Ascii => "us-ascii".to_owned(),
            EncKind::Latin1 => "iso-8859-1".to_owned(),
            EncKind::Utf16 { big: false } => "utf-16".to_owned(),
            EncKind::Utf16 { big: true } => "utf-16BE".to_owned(),
            EncKind::Utf32 { big: false } => "utf-32".to_owned(),
            EncKind::Utf32 { big: true } => "utf-32BE".to_owned(),
            EncKind::Other(e) => e.name().to_lowercase(),
        }
    }

    /// Returns the body name of the encoding.
    fn body_name(&self) -> String {
        self.web_name()
    }

    /// Returns the display name of the encoding.
    fn display(&self) -> String {
        match self.kind {
            EncKind::Utf8 => "Unicode (UTF-8)".to_owned(),
            EncKind::Ascii => "US-ASCII".to_owned(),
            EncKind::Latin1 => "Western European (ISO)".to_owned(),
            EncKind::Utf16 { big: false } => "Unicode".to_owned(),
            EncKind::Utf16 { big: true } => "Unicode (Big-Endian)".to_owned(),
            EncKind::Utf32 { big: false } => "Unicode (UTF-32)".to_owned(),
            EncKind::Utf32 { big: true } => "Unicode (UTF-32 Big-Endian)".to_owned(),
            EncKind::Other(e) => e.name().to_owned(),
        }
    }

    /// The byte order mark of the encoding.
    pub(crate) fn preamble(&self) -> Vec<u8> {
        if !self.bom {
            return Vec::new();
        }
        match self.kind {
            EncKind::Utf8 => vec![0xEF, 0xBB, 0xBF],
            EncKind::Utf16 { big: false } => vec![0xFF, 0xFE],
            EncKind::Utf16 { big: true } => vec![0xFE, 0xFF],
            EncKind::Utf32 { big: false } => vec![0xFF, 0xFE, 0x00, 0x00],
            EncKind::Utf32 { big: true } => vec![0x00, 0x00, 0xFE, 0xFF],
            _ => Vec::new(),
        }
    }

    /// Encodes `text`; unmappable characters become `?`.
    pub(crate) fn encode(&self, text: &str) -> Vec<u8> {
        match self.kind {
            EncKind::Utf8 => text.as_bytes().to_vec(),
            EncKind::Ascii => text
                .chars()
                .flat_map(|c| {
                    let n = c.len_utf16();
                    let byte = if c.is_ascii() { c as u8 } else { b'?' };
                    std::iter::repeat_n(byte, n)
                })
                .collect(),
            EncKind::Latin1 => text
                .chars()
                .flat_map(|c| {
                    let n = c.len_utf16();
                    let byte = if (c as u32) < 256 { c as u8 } else { b'?' };
                    std::iter::repeat_n(byte, n)
                })
                .collect(),
            EncKind::Utf16 { big } => text
                .encode_utf16()
                .flat_map(|u| {
                    if big {
                        u.to_be_bytes()
                    } else {
                        u.to_le_bytes()
                    }
                })
                .collect(),
            EncKind::Utf32 { big } => text
                .chars()
                .flat_map(|c| {
                    let n = c as u32;
                    if big {
                        n.to_be_bytes()
                    } else {
                        n.to_le_bytes()
                    }
                })
                .collect(),
            EncKind::Other(e) => e.encode(text).0.into_owned(),
        }
    }

    /// Decodes `bytes`; invalid sequences become U+FFFD.
    pub(crate) fn decode(&self, bytes: &[u8]) -> String {
        match self.kind {
            EncKind::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            EncKind::Ascii => bytes
                .iter()
                .map(|b| if *b < 128 { char::from(*b) } else { '\u{fffd}' })
                .collect(),
            EncKind::Latin1 => bytes.iter().map(|b| char::from(*b)).collect(),
            EncKind::Utf16 { big } => {
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| {
                        if big {
                            u16::from_be_bytes([c[0], c[1]])
                        } else {
                            u16::from_le_bytes([c[0], c[1]])
                        }
                    })
                    .collect();
                let mut text = String::from_utf16_lossy(&units);
                if bytes.len() % 2 == 1 {
                    text.push('\u{fffd}');
                }
                text
            }
            EncKind::Utf32 { big } => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| {
                    let n = if big {
                        u32::from_be_bytes([c[0], c[1], c[2], c[3]])
                    } else {
                        u32::from_le_bytes([c[0], c[1], c[2], c[3]])
                    };
                    char::from_u32(n).unwrap_or('\u{fffd}')
                })
                .collect(),
            EncKind::Other(e) => e.decode_without_bom_handling(bytes).0.into_owned(),
        }
    }

    /// Returns whether the bytes are invalid in the encoding.
    fn invalid_bytes(&self, bytes: &[u8]) -> bool {
        match self.kind {
            EncKind::Utf8 => std::str::from_utf8(bytes).is_err(),
            EncKind::Ascii => bytes.iter().any(|b| *b >= 128),
            EncKind::Other(e) => e.decode_without_bom_handling(bytes).1,
            _ => false,
        }
    }

    /// Number of bytes `encode` would produce.
    pub(crate) fn byte_count(&self, text: &str) -> usize {
        self.encode(text).len()
    }
}

/// Builds the encoding value.
fn enc_value(data: EncData) -> ValueResult {
    make("System.Text.Encoding", data)
}

/// Returns the encoding held by the value.
fn enc_of(value: &Value) -> Option<EncData> {
    state_of::<EncData>(value).copied()
}

/// The encoding of an argument that is an `Encoding` object or a name.
pub(crate) fn encoding_arg(
    cx: &mut dyn CallContext,
    value: &Value,
) -> Result<EncData, RuntimeError> {
    if let Some(data) = enc_of(value) {
        return Ok(data);
    }
    let name = text_arg(cx, value);
    by_name(&name).ok_or_else(|| unsupported(&name))
}

/// Builds the error that reports that the encoding name is not supported.
fn unsupported(name: &str) -> RuntimeError {
    RuntimeError::argument(format!(
        "'{name}' is not a supported encoding name. For information on defining a custom encoding, see the documentation for the Encoding.RegisterProvider method. (Parameter 'name')"
    ))
}

/// Returns the encoding with the code page when it is supported.
fn by_code_page(page: i64) -> Option<EncData> {
    let simple = |kind: EncKind, bom: bool| EncData {
        kind,
        bom,
        code_page: num_traits::AsPrimitive::<i32>::as_(page),
        throw: false,
    };
    Some(match page {
        65001 => simple(EncKind::Utf8, true),
        20127 => simple(EncKind::Ascii, false),
        28591 => simple(EncKind::Latin1, false),
        1200 => simple(EncKind::Utf16 { big: false }, true),
        1201 => simple(EncKind::Utf16 { big: true }, true),
        12000 => simple(EncKind::Utf32 { big: false }, true),
        12001 => simple(EncKind::Utf32 { big: true }, true),
        _ => {
            let label = match page {
                874 => "windows-874",
                932 => "shift_jis",
                936 => "gbk",
                949 => "euc-kr",
                950 => "big5",
                1250..=1258 => {
                    return encoding_rs::Encoding::for_label(format!("windows-{page}").as_bytes())
                        .map(|e| simple(EncKind::Other(e), false));
                }
                20866 => "koi8-r",
                21866 => "koi8-u",
                28592..=28599 | 28603 | 28605 => {
                    return encoding_rs::Encoding::for_label(
                        format!("iso-8859-{}", page - 28590).as_bytes(),
                    )
                    .map(|e| simple(EncKind::Other(e), false));
                }
                51932 => "euc-jp",
                54936 => "gb18030",
                10000 => "macintosh",
                _ => return None,
            };
            return encoding_rs::Encoding::for_label(label.as_bytes())
                .map(|e| simple(EncKind::Other(e), false));
        }
    })
}

/// The encoding named `name`.
pub(crate) fn by_name(name: &str) -> Option<EncData> {
    let lower = name.trim().to_lowercase();
    let page = match lower.as_str() {
        "utf-8" | "utf8" => 65001,
        "us-ascii" | "ascii" | "ansi_x3.4-1968" => 20127,
        "iso-8859-1" | "latin1" | "l1" | "iso_8859-1" => 28591,
        "utf-16" | "utf-16le" | "unicode" | "ucs-2" => 1200,
        "utf-16be" | "unicodefffe" => 1201,
        "utf-32" | "utf-32le" => 12000,
        "utf-32be" => 12001,
        _ => {
            return encoding_rs::Encoding::for_label(lower.as_bytes()).map(|e| EncData {
                kind: EncKind::Other(e),
                bom: false,
                code_page: 0,
                throw: false,
            });
        }
    };
    by_code_page(page)
}

/// `System.Text.Encoding`.
pub(crate) struct EncodingModule;

impl Module for EncodingModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let data = match name {
            "utf8" => EncData::UTF8,
            "ascii" => by_code_page(20127).unwrap_or(EncData::UTF8),
            "latin1" => by_code_page(28591).unwrap_or(EncData::UTF8),
            "unicode" => by_code_page(1200).unwrap_or(EncData::UTF8),
            "bigendianunicode" => by_code_page(1201).unwrap_or(EncData::UTF8),
            "utf32" => by_code_page(12000).unwrap_or(EncData::UTF8),
            "default" => EncData {
                bom: false,
                ..EncData::UTF8
            },
            _ => return Ok(None),
        };
        Ok(Some(enc_value(data)?))
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("getencoding", 1 | 3) => {
                let data = match &arg(args, 0) {
                    Value::String(text) => by_name(text).ok_or_else(|| unsupported(text))?,
                    other => {
                        let n = to_i64(cx, other)?;
                        by_code_page(n).ok_or_else(|| {
                            RuntimeError::new(
                                "System.NotSupportedException",
                                format!("No data is available for encoding {n}. For information on defining a custom encoding, see the documentation for the Encoding.RegisterProvider method."),
                            )
                        })?
                    }
                };
                Ok(Some(enc_value(data)?))
            }
            ("convert", 3 | 5) => {
                let (from, to) = (
                    encoding_arg(cx, &arg(args, 0))?,
                    encoding_arg(cx, &arg(args, 1))?,
                );
                let bytes = to_bytes(cx, &arg(args, 2))?;
                let out = to.encode(&from.decode(&bytes));
                Ok(Some(byte_array(cx, &out)))
            }
            ("registerprovider", 1) => Ok(Some(Value::AutomationNull)),
            ("getencodings", 0) => Ok(Some(Value::array(Vec::new()))),
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(e) = obj.data::<EncData>() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "webname" | "headername" | "bodyname" => Value::string(e.body_name()),
            "encodingname" => Value::string(e.display()),
            "codepage" => Value::Int32(if e.code_page == 0 { 65001 } else { e.code_page }),
            "isbrowserdisplay" | "isbrowsersave" | "ismailnewsdisplay" | "ismailnewssave" => {
                Value::Bool(true)
            }
            "issinglebyte" => Value::Bool(matches!(e.kind, EncKind::Ascii | EncKind::Latin1)),
            "isreadonly" => Value::Bool(true),
            "preamble" => Value::Null,
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(e) = obj.data::<EncData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getbytes", 1) => match &arg(args, 0) {
                Value::Array(_) => {
                    let chars = value_list(cx, &arg(args, 0));
                    let units: Vec<u16> = chars
                        .iter()
                        .filter_map(|c| match c {
                            Value::Char(u) => Some(*u),
                            _ => None,
                        })
                        .collect();
                    Ok(Some(byte_array(cx, &e.encode(&from_u16(&units)))))
                }
                Value::Null | Value::AutomationNull => Err(arg_null("s")),
                other => {
                    let text = text_arg(cx, other);
                    Ok(Some(byte_array(cx, &e.encode(&text))))
                }
            },
            ("getbytes", 3) => {
                let text = text_arg(cx, &arg(args, 0));
                let units = u16s(&text);
                let start = to_usize(cx, &arg(args, 1), "index")?;
                let count = to_usize(cx, &arg(args, 2), "count")?;
                if start + count > units.len() {
                    return Err(arg_range("count"));
                }
                Ok(Some(byte_array(
                    cx,
                    &e.encode(&from_u16(
                        units.get(start..start + count).unwrap_or_default(),
                    )),
                )))
            }
            ("getstring", 1) => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                if e.throw && e.invalid_bytes(&bytes) {
                    return Err(RuntimeError::new(
                        "System.Text.DecoderFallbackException",
                        "Unable to translate bytes to Unicode because of an invalid byte sequence.",
                    ));
                }
                Ok(Some(Value::string(e.decode(&bytes))))
            }
            ("getstring", 3) => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                let start = to_usize(cx, &arg(args, 1), "index")?;
                let count = to_usize(cx, &arg(args, 2), "count")?;
                if start + count > bytes.len() {
                    return Err(arg_range("count"));
                }
                Ok(Some(Value::string(e.decode(
                    bytes.get(start..start + count).unwrap_or_default(),
                ))))
            }
            ("getchars", 1) => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                Ok(Some(char_array(cx, &u16s(&e.decode(&bytes)))))
            }
            ("getbytecount", 1) => {
                let text = match &arg(args, 0) {
                    Value::Array(_) => {
                        let chars = value_list(cx, &arg(args, 0));
                        let units: Vec<u16> = chars
                            .iter()
                            .filter_map(|c| match c {
                                Value::Char(u) => Some(*u),
                                _ => None,
                            })
                            .collect();
                        from_u16(&units)
                    }
                    other => text_arg(cx, other),
                };
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    e.byte_count(&text),
                ))))
            }
            ("getcharcount", 1) => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    u16s(&e.decode(&bytes)).len(),
                ))))
            }
            ("getmaxbytecount", 1) => {
                let n = to_i64(cx, &arg(args, 0))?;
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    n * 3 + 3,
                ))))
            }
            ("getmaxcharcount", 1) => {
                let n = to_i64(cx, &arg(args, 0))?;
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    n + 1,
                ))))
            }
            ("getpreamble", 0) => Ok(Some(byte_array(cx, &e.preamble()))),
            ("clone", 0) => Ok(Some(enc_value(*e)?)),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<EncData>() {
            Some(e) => match e.kind {
                EncKind::Utf8 => "System.Text.UTF8Encoding".to_owned(),
                EncKind::Ascii => "System.Text.ASCIIEncoding".to_owned(),
                EncKind::Latin1 => "System.Text.Latin1Encoding".to_owned(),
                EncKind::Utf16 { .. } => "System.Text.UnicodeEncoding".to_owned(),
                EncKind::Utf32 { .. } => "System.Text.UTF32Encoding".to_owned(),
                EncKind::Other(_) => "System.Text.Encoding".to_owned(),
            },
            None => String::new(),
        }
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<EncData>(), enc_of(other)) {
            (Some(a), Some(b)) => a.code_page == b.code_page && a.bom == b.bom,
            _ => false,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<EncData>()
            .map(|e| format!("enc:{}:{}", e.code_page, e.bom))
    }

    /// Constructs the encoding of the type.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        let _ = (ty, args);
        Err(crate::util::no_ctor("System.Text.Encoding"))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("ASCII", "System.Text.Encoding ASCII {get;}"),
                (
                    "BigEndianUnicode",
                    "System.Text.Encoding BigEndianUnicode {get;}",
                ),
                ("Default", "System.Text.Encoding Default {get;}"),
                ("Latin1", "System.Text.Encoding Latin1 {get;}"),
                ("Unicode", "System.Text.Encoding Unicode {get;}"),
                ("UTF32", "System.Text.Encoding UTF32 {get;}"),
                ("UTF8", "System.Text.Encoding UTF8 {get;}"),
                (
                    "GetEncoding",
                    "System.Text.Encoding GetEncoding(int codepage), System.Text.Encoding GetEncoding(string name)",
                ),
                (
                    "Convert",
                    "byte[] Convert(System.Text.Encoding srcEncoding, System.Text.Encoding dstEncoding, byte[] bytes)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("BodyName", "string BodyName {get;}"),
                ("CodePage", "int CodePage {get;}"),
                ("EncodingName", "string EncodingName {get;}"),
                ("HeaderName", "string HeaderName {get;}"),
                ("IsSingleByte", "bool IsSingleByte {get;}"),
                ("WebName", "string WebName {get;}"),
                ("Clone", "System.Object Clone()"),
                (
                    "GetByteCount",
                    "int GetByteCount(string s), int GetByteCount(char[] chars)",
                ),
                (
                    "GetBytes",
                    "byte[] GetBytes(string s), byte[] GetBytes(char[] chars), byte[] GetBytes(string s, int index, int count)",
                ),
                ("GetCharCount", "int GetCharCount(byte[] bytes)"),
                ("GetChars", "char[] GetChars(byte[] bytes)"),
                ("GetMaxByteCount", "int GetMaxByteCount(int charCount)"),
                ("GetMaxCharCount", "int GetMaxCharCount(int byteCount)"),
                ("GetPreamble", "byte[] GetPreamble()"),
                (
                    "GetString",
                    "string GetString(byte[] bytes), string GetString(byte[] bytes, int index, int count)",
                ),
            ],
            false,
        )
    }
}

/// `System.Text.UTF8Encoding`: a constructor of encodings with a chosen
/// byte order mark behaviour.
pub(crate) struct Utf8EncodingModule;

impl Module for Utf8EncodingModule {
    /// Constructs the encoding object from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let bom = match args.first() {
            Some(v) => crate::util::to_bool(cx, v),
            None => false,
        };
        let throw = match args.get(1) {
            Some(v) => crate::util::to_bool(cx, v),
            None => false,
        };
        enc_value(EncData {
            bom,
            throw,
            ..EncData::UTF8
        })
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        EncodingModule.instance_members()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
