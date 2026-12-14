// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::string
// Responsibility:   System.String and composite formatting.
// Dependencies:     nurt-ps-runtime, unicode-normalization
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.String`.
//!
//! Strings are stored as UTF-8; every index, length and count a script sees
//! is in UTF-16 code units, as in .NET.

use std::cmp::Ordering;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::instance::NetInstance;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg, fold_case};
use unicode_normalization::UnicodeNormalization;

use crate::base::{BclType, MemberResult, Module, ValueResult, as_obj, defs};
use crate::culture::{Culture, culture_arg, culture_compare, current};
use crate::numfmt::format_num;
use crate::util::{
    arg_null, arg_range, char_array, enum_arg, format_error, from_u16, no_overload, plain_i128,
    string_array, text_arg, to_i64, to_usize, u16s, value_list,
};

/// Folds the UTF-16 unit to its case-insensitive form.
fn fold_unit(unit: u16) -> u16 {
    match char::from_u32(u32::from(unit)) {
        Some(c) => {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(single), None) => {
                    let mut buf = [0u16; 2];
                    let encoded = single.encode_utf16(&mut buf);
                    match encoded {
                        [only] => *only,
                        _ => unit,
                    }
                }
                _ => unit,
            }
        }
        None => unit,
    }
}

/// Maps every code unit to its upper-case form, for ordinal comparisons
/// without regard to case; the length does not change.
pub(crate) fn fold_units(units: &[u16]) -> Vec<u16> {
    units.iter().map(|u| fold_unit(*u)).collect()
}

/// The first position at or after `from` where `needle` occurs in `hay`.
pub(crate) fn find_units(
    hay: &[u16],
    needle: &[u16],
    from: usize,
    ignore_case: bool,
) -> Option<usize> {
    if needle.is_empty() {
        return if from <= hay.len() { Some(from) } else { None };
    }
    if hay.len() < needle.len() || from > hay.len() - needle.len() {
        return None;
    }
    let (h, n) = if ignore_case {
        (fold_units(hay), fold_units(needle))
    } else {
        (hay.to_vec(), needle.to_vec())
    };
    (from..=hay.len() - needle.len()).find(|&i| h.get(i..i + n.len()) == Some(n.as_slice()))
}

/// The last position of `needle` in `hay[..end]`.
pub(crate) fn rfind_units(
    hay: &[u16],
    needle: &[u16],
    end: usize,
    ignore_case: bool,
) -> Option<usize> {
    let end = end.min(hay.len());
    if needle.is_empty() {
        return Some(end);
    }
    if end < needle.len() {
        return None;
    }
    let (h, n) = if ignore_case {
        (fold_units(hay), fold_units(needle))
    } else {
        (hay.to_vec(), needle.to_vec())
    };
    (0..=end - needle.len())
        .rev()
        .find(|&i| h.get(i..i + n.len()) == Some(n.as_slice()))
}

/// Returns the UTF-16 units of the needle value for the parameter.
fn needle_units(
    cx: &mut dyn CallContext,
    value: &Value,
    param: &str,
) -> Result<Vec<u16>, RuntimeError> {
    match value {
        Value::Char(c) => Ok(vec![*c]),
        Value::Null | Value::AutomationNull => Err(arg_null(param)),
        other => Ok(u16s(&text_arg(cx, other))),
    }
}

/// Whether a comparison argument asks to ignore case: a `StringComparison`
/// value or a `bool`.
fn ignore_case_of(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Enum(e) => matches!(e.value, 1 | 3 | 5),
        other => match plain_i128(other) {
            Some(n) => matches!(n, 1 | 3 | 5),
            None => false,
        },
    }
}

/// Returns whether the comparison value selects an ordinal comparison.
fn is_ordinal(value: &Value) -> bool {
    match value {
        Value::Enum(e) => matches!(e.value, 4 | 5),
        _ => false,
    }
}

/// Converts the ordering into minus one, zero or one.
fn sign(order: Ordering) -> i32 {
    match order {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Returns the ordinal difference of the two unit sequences.
fn ordinal_diff(a: &[u16], b: &[u16]) -> i32 {
    for (x, y) in a.iter().zip(b.iter()) {
        if x != y {
            return i32::from(*x) - i32::from(*y);
        }
    }
    num_traits::AsPrimitive::<i32>::as_(a.len()) - num_traits::AsPrimitive::<i32>::as_(b.len())
}

/// Compares two strings with a comparison argument (`None` is culture
/// sensitive and case sensitive).
pub(crate) fn compare_strings(
    a: &str,
    b: &str,
    comparison: Option<&Value>,
    ignore_case: bool,
) -> i32 {
    let ordinal = comparison.is_some_and(is_ordinal);
    if ordinal {
        let (ua, ub) = (u16s(a), u16s(b));
        if ignore_case {
            return ordinal_diff(&fold_units(&ua), &fold_units(&ub));
        }
        return ordinal_diff(&ua, &ub);
    }
    if ignore_case {
        sign(culture_compare(&a.to_lowercase(), &b.to_lowercase()))
    } else {
        sign(culture_compare(a, b))
    }
}

/// One item of a composite format: formats `value` with `spec`.
pub(crate) fn format_value(
    cx: &mut dyn CallContext,
    value: &Value,
    spec: &str,
    culture: &'static Culture,
) -> Result<String, RuntimeError> {
    match value {
        Value::Null | Value::AutomationNull => Ok(String::new()),
        Value::String(text) => Ok(text.to_string()),
        Value::DateTime(dt) => crate::datefmt::format_datetime(*dt, None, spec, culture),
        Value::TimeSpan(ts) => crate::datefmt::format_timespan(*ts, spec, culture),
        Value::Instance(instance) => {
            if spec.is_empty() {
                return Ok(instance.to_text(cx));
            }
            match instance.invoke_method("ToString", &[Value::string(spec)], cx)? {
                Some(Value::String(text)) => Ok(text.to_string()),
                _ => Ok(instance.to_text(cx)),
            }
        }
        Value::Enum(e) => {
            let spec_lower = spec.to_ascii_lowercase();
            if spec_lower == "d" {
                Ok(e.value.to_string())
            } else if spec_lower == "x" {
                let text = format!("{:x}", e.value);
                Ok(if spec == "X" {
                    text.to_uppercase()
                } else {
                    text
                })
            } else {
                Ok(cx.to_text(value))
            }
        }
        other => match crate::number::num_of(other) {
            Some(num) => format_num(&num, spec, culture),
            None => Ok(cx.to_text(other)),
        },
    }
}

/// Composite formatting (`String.Format`).
pub(crate) fn composite_format(
    cx: &mut dyn CallContext,
    culture: &'static Culture,
    fmt: &str,
    args: &[Value],
) -> Result<String, RuntimeError> {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    let bad = || format_error("Input string was not in a correct format.");
    while let Some(&ch) = chars.get(i) {
        if ch == '{' {
            if chars.get(i + 1) == Some(&'{') {
                out.push('{');
                i += 2;
                continue;
            }
            let mut j = i + 1;
            let mut body = String::new();
            let mut closed = false;
            while let Some(&inner) = chars.get(j) {
                if inner == '}' {
                    closed = true;
                    break;
                }
                body.push(inner);
                j += 1;
            }
            if !closed {
                return Err(bad());
            }
            let (head, spec) = match body.split_once(':') {
                Some((h, s)) => (h.to_owned(), s.to_owned()),
                None => (body.clone(), String::new()),
            };
            let (index_text, align_text) = match head.split_once(',') {
                Some((a, b)) => (a.trim().to_owned(), Some(b.trim().to_owned())),
                None => (head.trim().to_owned(), None),
            };
            let index: usize = index_text.parse().map_err(|_| bad())?;
            let Some(arg) = args.get(index) else {
                return Err(format_error(
                    "Index (zero based) must be greater than or equal to zero and less than the size of the argument list.",
                ));
            };
            let mut text = format_value(cx, arg, &spec, culture)?;
            if let Some(a) = align_text {
                let width: i32 = a.parse().map_err(|_| bad())?;
                let len = num_traits::AsPrimitive::<i32>::as_(text.encode_utf16().count());
                let pad = num_traits::AsPrimitive::<usize>::as_((width.abs() - len).max(0));
                if width < 0 {
                    text.push_str(&" ".repeat(pad));
                } else {
                    text.insert_str(0, &" ".repeat(pad));
                }
            }
            out.push_str(&text);
            i = j + 1;
        } else if ch == '}' {
            if chars.get(i + 1) == Some(&'}') {
                out.push('}');
                i += 2;
            } else {
                return Err(bad());
            }
        } else {
            out.push(ch);
            i += 1;
        }
    }
    Ok(out)
}

enum Seps {
    Whitespace,
    Chars(Vec<u16>),
    Strings(Vec<Vec<u16>>),
}

/// Returns the separators given by the value.
fn separators(cx: &mut dyn CallContext, value: Option<&Value>) -> Result<Seps, RuntimeError> {
    let Some(value) = value else {
        return Ok(Seps::Whitespace);
    };
    match value {
        Value::Null | Value::AutomationNull => Ok(Seps::Whitespace),
        Value::Char(c) => Ok(Seps::Chars(vec![*c])),
        Value::String(s) => {
            let units = u16s(s);
            Ok(if units.is_empty() {
                Seps::Chars(Vec::new())
            } else {
                Seps::Strings(vec![units])
            })
        }
        Value::Array(array) => {
            let items = array.to_vec();
            if items.is_empty() {
                return Ok(Seps::Whitespace);
            }
            if items.iter().all(|v| matches!(v, Value::Char(_))) {
                let units: Vec<u16> = items
                    .iter()
                    .filter_map(|v| match v {
                        Value::Char(c) => Some(*c),
                        _ => None,
                    })
                    .collect();
                return Ok(Seps::Chars(units));
            }
            let mut strings = Vec::new();
            for item in &items {
                let units = needle_units(cx, item, "separator")?;
                if !units.is_empty() {
                    strings.push(units);
                }
            }
            Ok(Seps::Strings(strings))
        }
        other => Ok(Seps::Strings(vec![u16s(&cx.to_text(other))])),
    }
}

/// Returns whether the UTF-16 unit is a white space character.
fn is_space_unit(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(char::is_whitespace)
}

/// Splits the units at the separators with the count and the options.
fn split_units(s: &[u16], seps: &Seps, count: i64, options: i128) -> Vec<Vec<u16>> {
    let remove_empty = options & 1 != 0;
    let trim = options & 2 != 0;
    if count == 0 {
        return Vec::new();
    }
    let mut pieces: Vec<Vec<u16>> = Vec::new();
    let finish = |piece: &[u16], pieces: &mut Vec<Vec<u16>>| {
        let mut slice = piece;
        if trim {
            while let Some((first, rest)) = slice.split_first() {
                if is_space_unit(*first) {
                    slice = rest;
                } else {
                    break;
                }
            }
            while let Some((last, rest)) = slice.split_last() {
                if is_space_unit(*last) {
                    slice = rest;
                } else {
                    break;
                }
            }
        }
        if remove_empty && slice.is_empty() {
            return;
        }
        pieces.push(slice.to_vec());
    };
    let match_at = |i: usize| -> Option<usize> {
        match seps {
            Seps::Whitespace => s.get(i).filter(|u| is_space_unit(**u)).map(|_| 1),
            Seps::Chars(cs) => s.get(i).filter(|u| cs.contains(*u)).map(|_| 1),
            Seps::Strings(list) => list
                .iter()
                .find(|sep| s.get(i..i + sep.len()) == Some(sep.as_slice()))
                .map(Vec::len),
        }
    };
    let mut start = 0usize;
    let mut i = 0usize;
    while i < s.len() {
        if count > 0 && num_traits::AsPrimitive::<i64>::as_(pieces.len()) >= count - 1 {
            break;
        }
        match match_at(i) {
            Some(len) => {
                finish(s.get(start..i).unwrap_or_default(), &mut pieces);
                start = i + len;
                i = start;
            }
            None => i += 1,
        }
    }
    finish(s.get(start..).unwrap_or_default(), &mut pieces);
    pieces
}

/// Builds the array of strings from the pieces.
fn string_pieces(cx: &mut dyn CallContext, pieces: Vec<Vec<u16>>) -> Value {
    let owned: Vec<String> = pieces.iter().map(|p| from_u16(p)).collect();
    string_array(cx, &owned)
}

/// Returns the set of the characters to trim given in the arguments.
fn trim_set(cx: &mut dyn CallContext, args: &[Value]) -> Result<Option<Vec<u16>>, RuntimeError> {
    match args.first() {
        None => Ok(None),
        Some(Value::Null | Value::AutomationNull) => Ok(None),
        Some(Value::Char(c)) => Ok(Some(vec![*c])),
        Some(Value::Array(array)) => {
            let items = array.to_vec();
            if items.is_empty() {
                return Ok(None);
            }
            let mut units = Vec::new();
            for item in &items {
                units.extend(needle_units(cx, item, "trimChars")?);
            }
            Ok(Some(units))
        }
        Some(other) => Ok(Some(u16s(&text_arg(cx, other)))),
    }
}

/// Trims the units at the start and the end with the set.
fn trim_units(u: &[u16], set: &Option<Vec<u16>>, start: bool, end: bool) -> Vec<u16> {
    let hit = |unit: u16| match set {
        Some(chars) => chars.contains(&unit),
        None => is_space_unit(unit),
    };
    let mut lo = 0usize;
    let mut hi = u.len();
    if start {
        while lo < hi && u.get(lo).copied().is_some_and(hit) {
            lo += 1;
        }
    }
    if end {
        while hi > lo && u.get(hi - 1).copied().is_some_and(hit) {
            hi -= 1;
        }
    }
    u.get(lo..hi).unwrap_or_default().to_vec()
}

/// Pads the units according to the arguments.
fn pad(
    cx: &mut dyn CallContext,
    u: &[u16],
    args: &[Value],
    left: bool,
) -> Result<Value, RuntimeError> {
    if args.is_empty() || args.len() > 2 {
        return Err(no_overload(
            if left { "PadLeft" } else { "PadRight" },
            args.len(),
        ));
    }
    let width = to_i64(cx, &arg(args, 0))?;
    if width < 0 {
        return Err(arg_range("totalWidth"));
    }
    let fill = if args.len() == 2 {
        crate::util::to_char(cx, &arg(args, 1))?
    } else {
        u16::from(b' ')
    };
    let width = num_traits::AsPrimitive::<usize>::as_(width);
    if width <= u.len() {
        return Ok(Value::string(from_u16(u)));
    }
    let padding = vec![fill; width - u.len()];
    let mut out: Vec<u16> = Vec::with_capacity(width);
    if left {
        out.extend(padding);
        out.extend_from_slice(u);
    } else {
        out.extend_from_slice(u);
        out.extend(padding);
    }
    Ok(Value::string(from_u16(&out)))
}

/// Joins the values with the separator.
fn join_values(cx: &mut dyn CallContext, sep: &str, items: &[Value]) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        parts.push(text_arg(cx, item));
    }
    parts.join(sep)
}

/// `System.String`.
pub(crate) struct StringModule;

impl Module for StringModule {
    /// Constructs the string from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [] => Ok(Value::string("")),
            [Value::Array(array)] => {
                let mut units = Vec::new();
                for item in array.to_vec() {
                    units.push(crate::util::to_char(cx, &item)?);
                }
                Ok(Value::string(from_u16(&units)))
            }
            [Value::Array(array), start, length] => {
                let start = to_usize(cx, start, "startIndex")?;
                let length = to_usize(cx, length, "length")?;
                let mut units = Vec::new();
                for item in array.to_vec() {
                    units.push(crate::util::to_char(cx, &item)?);
                }
                if start + length > units.len() {
                    return Err(arg_range("length"));
                }
                Ok(Value::string(from_u16(
                    units.get(start..start + length).unwrap_or_default(),
                )))
            }
            [ch, count] => {
                let unit = crate::util::to_char(cx, ch)?;
                let count = to_usize(cx, count, "count")?;
                Ok(Value::string(from_u16(&vec![unit; count])))
            }
            [single] => Ok(Value::string(text_arg(cx, single))),
            _ => Err(crate::util::no_ctor("System.String")),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "empty" => Some(Value::string("")),
            _ => None,
        })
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
            ("isnullorempty", 1) => Ok(Some(Value::Bool(match &arg(args, 0) {
                Value::Null | Value::AutomationNull => true,
                Value::String(s) => s.is_empty(),
                _ => false,
            }))),
            ("isnullorwhitespace", 1) => Ok(Some(Value::Bool(match &arg(args, 0) {
                Value::Null | Value::AutomationNull => true,
                Value::String(s) => s.chars().all(char::is_whitespace),
                _ => false,
            }))),
            ("join", n) if n >= 2 => {
                let sep = match &arg(args, 0) {
                    Value::Char(c) => from_u16(&[*c]),
                    other => text_arg(cx, other),
                };
                if n == 4 && matches!(&arg(args, 1), Value::Array(_)) {
                    let items = value_list(cx, &arg(args, 1));
                    let start = to_usize(cx, &arg(args, 2), "startIndex")?;
                    let count = to_usize(cx, &arg(args, 3), "count")?;
                    if start + count > items.len() {
                        return Err(arg_range("count"));
                    }
                    return Ok(Some(Value::string(join_values(
                        cx,
                        &sep,
                        items.get(start..start + count).unwrap_or_default(),
                    ))));
                }
                let items: Vec<Value> = if n == 2 {
                    match &arg(args, 1) {
                        Value::Array(a) => a.to_vec(),
                        Value::Instance(i) => match i.enumerate(cx) {
                            Some(list) => list,
                            None => vec![arg(args, 1)],
                        },
                        Value::Null | Value::AutomationNull => Vec::new(),
                        other => vec![other.clone()],
                    }
                } else {
                    args.get(1..).unwrap_or_default().to_vec()
                };
                Ok(Some(Value::string(join_values(cx, &sep, &items))))
            }
            ("format", n) if n >= 1 => {
                let (culture, rest) = match as_obj(&arg(args, 0)) {
                    Some(_) if n >= 2 => (
                        culture_arg(cx, &arg(args, 0))?,
                        args.get(1..).unwrap_or_default(),
                    ),
                    _ => (current(cx), args),
                };
                let fmt = text_arg(cx, &arg(rest, 0));
                let items: Vec<Value> = if rest.len() == 2 {
                    match &arg(rest, 1) {
                        Value::Array(a) => a.to_vec(),
                        other => vec![other.clone()],
                    }
                } else {
                    rest.get(1..).unwrap_or_default().to_vec()
                };
                Ok(Some(Value::string(composite_format(
                    cx, culture, &fmt, &items,
                )?)))
            }
            ("concat", n) if n >= 1 => {
                let items: Vec<Value> = if n == 1 {
                    match &arg(args, 0) {
                        Value::Array(a) => a.to_vec(),
                        other => vec![other.clone()],
                    }
                } else {
                    args.to_vec()
                };
                Ok(Some(Value::string(join_values(cx, "", &items))))
            }
            ("compare", 2) => Ok(Some(Value::Int32(compare_strings(
                &text_arg(cx, &arg(args, 0)),
                &text_arg(cx, &arg(args, 1)),
                None,
                false,
            )))),
            ("compare", 3) => {
                let ic = ignore_case_of(&arg(args, 2));
                Ok(Some(Value::Int32(compare_strings(
                    &text_arg(cx, &arg(args, 0)),
                    &text_arg(cx, &arg(args, 1)),
                    Some(&arg(args, 2)),
                    ic,
                ))))
            }
            ("compare", 4) => {
                let ic = ignore_case_of(&arg(args, 2));
                Ok(Some(Value::Int32(compare_strings(
                    &text_arg(cx, &arg(args, 0)),
                    &text_arg(cx, &arg(args, 1)),
                    None,
                    ic,
                ))))
            }
            ("compareordinal", 2) => Ok(Some(Value::Int32(ordinal_diff(
                &u16s(&text_arg(cx, &arg(args, 0))),
                &u16s(&text_arg(cx, &arg(args, 1))),
            )))),
            ("equals", 2) => {
                let (a, b) = (text_arg(cx, &arg(args, 0)), text_arg(cx, &arg(args, 1)));
                Ok(Some(Value::Bool(a == b)))
            }
            ("equals", 3) => {
                let (a, b) = (text_arg(cx, &arg(args, 0)), text_arg(cx, &arg(args, 1)));
                let equal = if ignore_case_of(&arg(args, 2)) {
                    fold_case(&a) == fold_case(&b)
                } else {
                    a == b
                };
                Ok(Some(Value::Bool(equal)))
            }
            ("copy" | "intern", 1) => Ok(Some(arg(args, 0))),
            ("isinterned", 1) => Ok(Some(arg(args, 0))),
            _ => Ok(None),
        }
    }

    /// Returns the value of the property of the target.
    fn prop(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Value::String(text) = target else {
            return Ok(None);
        };
        Ok(match name {
            "length" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                text.encode_utf16().count(),
            ))),
            _ => None,
        })
    }

    /// Calls the method with the name on the target.
    fn call(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Value::String(_) = target else {
            return Ok(None);
        };
        for group in STRING_CALL_GROUPS {
            if let Ok(value) = group(target, name, args, cx)? {
                return Ok(value);
            }
        }
        Ok(None)
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Empty", "string Empty {get;}"),
                ("IsNullOrEmpty", "bool IsNullOrEmpty(string value)"),
                (
                    "IsNullOrWhiteSpace",
                    "bool IsNullOrWhiteSpace(string value)",
                ),
                (
                    "Join",
                    "string Join(string separator, string[] value), string Join(string separator, System.Object[] values), string Join(char separator, string[] value)",
                ),
                (
                    "Format",
                    "string Format(string format, System.Object arg0), string Format(string format, System.Object arg0, System.Object arg1), string Format(string format, System.Object[] args)",
                ),
                (
                    "Concat",
                    "string Concat(System.Object arg0), string Concat(string str0, string str1)",
                ),
                (
                    "Compare",
                    "int Compare(string strA, string strB), int Compare(string strA, string strB, bool ignoreCase), int Compare(string strA, string strB, System.StringComparison comparisonType)",
                ),
                (
                    "CompareOrdinal",
                    "int CompareOrdinal(string strA, string strB)",
                ),
                (
                    "Equals",
                    "bool Equals(string a, string b), bool Equals(string a, string b, System.StringComparison comparisonType)",
                ),
                ("Copy", "string Copy(string str)"),
                ("Intern", "string Intern(string str)"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Length", "int Length {get;}"),
                ("Chars", "char Chars(int index) {get;}"),
                (
                    "Substring",
                    "string Substring(int startIndex), string Substring(int startIndex, int length)",
                ),
                (
                    "IndexOf",
                    "int IndexOf(char value), int IndexOf(char value, int startIndex), int IndexOf(string value), int IndexOf(string value, int startIndex), int IndexOf(string value, System.StringComparison comparisonType)",
                ),
                (
                    "LastIndexOf",
                    "int LastIndexOf(char value), int LastIndexOf(string value), int LastIndexOf(string value, int startIndex)",
                ),
                (
                    "IndexOfAny",
                    "int IndexOfAny(char[] anyOf), int IndexOfAny(char[] anyOf, int startIndex)",
                ),
                ("LastIndexOfAny", "int LastIndexOfAny(char[] anyOf)"),
                (
                    "Contains",
                    "bool Contains(string value), bool Contains(char value), bool Contains(string value, System.StringComparison comparisonType)",
                ),
                (
                    "StartsWith",
                    "bool StartsWith(string value), bool StartsWith(char value), bool StartsWith(string value, System.StringComparison comparisonType)",
                ),
                (
                    "EndsWith",
                    "bool EndsWith(string value), bool EndsWith(char value), bool EndsWith(string value, System.StringComparison comparisonType)",
                ),
                (
                    "Replace",
                    "string Replace(char oldChar, char newChar), string Replace(string oldValue, string newValue), string Replace(string oldValue, string newValue, System.StringComparison comparisonType)",
                ),
                (
                    "Split",
                    "string[] Split(char separator, System.StringSplitOptions options), string[] Split(char[] separator), string[] Split(string separator, System.StringSplitOptions options), string[] Split(string[] separator, System.StringSplitOptions options), string[] Split(char[] separator, int count)",
                ),
                (
                    "Trim",
                    "string Trim(), string Trim(char trimChar), string Trim(char[] trimChars)",
                ),
                (
                    "TrimStart",
                    "string TrimStart(), string TrimStart(char trimChar), string TrimStart(char[] trimChars)",
                ),
                (
                    "TrimEnd",
                    "string TrimEnd(), string TrimEnd(char trimChar), string TrimEnd(char[] trimChars)",
                ),
                (
                    "PadLeft",
                    "string PadLeft(int totalWidth), string PadLeft(int totalWidth, char paddingChar)",
                ),
                (
                    "PadRight",
                    "string PadRight(int totalWidth), string PadRight(int totalWidth, char paddingChar)",
                ),
                (
                    "ToUpper",
                    "string ToUpper(), string ToUpper(cultureinfo culture)",
                ),
                (
                    "ToLower",
                    "string ToLower(), string ToLower(cultureinfo culture)",
                ),
                ("ToUpperInvariant", "string ToUpperInvariant()"),
                ("ToLowerInvariant", "string ToLowerInvariant()"),
                ("Insert", "string Insert(int startIndex, string value)"),
                (
                    "Remove",
                    "string Remove(int startIndex), string Remove(int startIndex, int count)",
                ),
                (
                    "ToCharArray",
                    "char[] ToCharArray(), char[] ToCharArray(int startIndex, int length)",
                ),
                (
                    "Normalize",
                    "string Normalize(), string Normalize(System.Text.NormalizationForm normalizationForm)",
                ),
                ("IsNormalized", "bool IsNormalized()"),
                (
                    "CompareTo",
                    "int CompareTo(System.Object value), int CompareTo(string strB)",
                ),
                (
                    "Equals",
                    "bool Equals(System.Object obj), bool Equals(string value), bool Equals(string value, System.StringComparison comparisonType)",
                ),
                ("GetHashCode", "int GetHashCode()"),
                (
                    "ToString",
                    "string ToString(), string ToString(System.IFormatProvider provider)",
                ),
                ("Clone", "System.Object Clone()"),
            ],
            false,
        )
    }
}

/// Handles the members of `string_call` from `substring` onward that belong to this group.
fn string_call_substring(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let len = u.len();
    let argc = args.len();
    let result: Value = match name {
        "substring" => {
            if argc == 0 || argc > 2 {
                return Err(no_overload("Substring", argc));
            }
            let start = to_i64(cx, &arg(args, 0))?;
            if start < 0 {
                return Err(RuntimeError::new(
                    "System.ArgumentOutOfRangeException",
                    "StartIndex cannot be less than zero. (Parameter 'startIndex')",
                ));
            }
            if num_traits::AsPrimitive::<usize>::as_(start) > len {
                return Err(RuntimeError::new(
                    "System.ArgumentOutOfRangeException",
                    "startIndex cannot be larger than length of string. (Parameter 'startIndex')",
                ));
            }
            let start = num_traits::AsPrimitive::<usize>::as_(start);
            let count = if argc == 2 {
                let c = to_i64(cx, &arg(args, 1))?;
                if c < 0 || start + num_traits::AsPrimitive::<usize>::as_(c) > len {
                    return Err(RuntimeError::new(
                        "System.ArgumentOutOfRangeException",
                        "Index and length must refer to a location within the string. (Parameter 'length')",
                    ));
                }
                num_traits::AsPrimitive::<usize>::as_(c)
            } else {
                len - start
            };
            Value::string(from_u16(u.get(start..start + count).unwrap_or_default()))
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `indexof` onward that belong to this group.
fn string_call_indexof(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let len = u.len();
    let argc = args.len();
    let result: Value = match name {
        "indexof" | "lastindexof" => {
            if argc == 0 || argc > 4 {
                return Err(no_overload(name, argc));
            }
            let needle = needle_units(cx, &arg(args, 0), "value")?;
            let mut ic = false;
            let mut numbers: Vec<i64> = Vec::new();
            for arg in args.get(1..).unwrap_or_default() {
                match arg {
                    Value::Enum(_) | Value::Bool(_) => ic = ignore_case_of(arg),
                    other => numbers.push(to_i64(cx, other)?),
                }
            }
            let last = name == "lastindexof";
            let found = if !last {
                let start = numbers.first().copied().unwrap_or(0);
                if start < 0 || num_traits::AsPrimitive::<usize>::as_(start) > len {
                    return Err(arg_range("startIndex"));
                }
                let end = match numbers.get(1) {
                    Some(count) => {
                        let end = num_traits::AsPrimitive::<usize>::as_(start)
                            + num_traits::AsPrimitive::<usize>::as_((*count).max(0));
                        if end > len {
                            return Err(arg_range("count"));
                        }
                        end
                    }
                    None => len,
                };
                find_units(
                    u.get(..end).unwrap_or_default(),
                    &needle,
                    num_traits::AsPrimitive::<usize>::as_(start),
                    ic,
                )
            } else {
                let start = match numbers.first() {
                    Some(s) => {
                        if *s < 0 || num_traits::AsPrimitive::<usize>::as_(*s) >= len.max(1) {
                            if len == 0 && *s <= 0 {
                                0
                            } else {
                                return Err(arg_range("startIndex"));
                            }
                        } else {
                            num_traits::AsPrimitive::<usize>::as_(*s)
                        }
                    }
                    None => len.saturating_sub(1),
                };
                let lower = match numbers.get(1) {
                    Some(count) => (start + 1)
                        .saturating_sub(num_traits::AsPrimitive::<usize>::as_((*count).max(0))),
                    None => 0,
                };
                let end = if len == 0 { 0 } else { start + 1 };
                let lower = lower.min(end);
                rfind_units(
                    u.get(lower..end).unwrap_or_default(),
                    &needle,
                    end - lower,
                    ic,
                )
                .map(|p| p + lower)
            };
            Value::Int32(found.map_or(-1, num_traits::AsPrimitive::<i32>::as_))
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `indexofany` onward that belong to this group.
fn string_call_indexofany(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let len = u.len();
    let argc = args.len();
    let result: Value = match name {
        "indexofany" | "lastindexofany" => {
            if argc == 0 {
                return Err(no_overload(name, argc));
            }
            let set = needle_set(cx, &arg(args, 0))?;
            let start = if argc >= 2 {
                to_usize(cx, &arg(args, 1), "startIndex")?
            } else {
                0
            };
            let found = if name == "indexofany" {
                (start..len).find(|&i| u.get(i).is_some_and(|unit| set.contains(unit)))
            } else {
                (0..len)
                    .rev()
                    .find(|&i| u.get(i).is_some_and(|unit| set.contains(unit)))
            };
            Value::Int32(found.map_or(-1, num_traits::AsPrimitive::<i32>::as_))
        }
        "contains" => {
            if argc == 0 || argc > 2 {
                return Err(no_overload("Contains", argc));
            }
            let needle = needle_units(cx, &arg(args, 0), "value")?;
            let ic = argc == 2 && ignore_case_of(&arg(args, 1));
            Value::Bool(find_units(&u, &needle, 0, ic).is_some())
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `startswith` onward that belong to this group.
fn string_call_startswith(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let argc = args.len();
    let result: Value = match name {
        "startswith" | "endswith" => {
            if argc == 0 || argc > 3 {
                return Err(no_overload(name, argc));
            }
            let needle = needle_units(cx, &arg(args, 0), "value")?;
            let ic = args.get(1).is_some_and(ignore_case_of);
            let (h, n) = if ic {
                (fold_units(&u), fold_units(&needle))
            } else {
                (u.clone(), needle)
            };
            Value::Bool(if name == "startswith" {
                h.starts_with(&n)
            } else {
                h.ends_with(&n)
            })
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `replace` onward that belong to this group.
fn string_call_replace(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let len = u.len();
    let argc = args.len();
    let result: Value = match name {
        "replace" => {
            if !(2..=4).contains(&argc) {
                return Err(no_overload("Replace", argc));
            }
            let old = needle_units(cx, &arg(args, 0), "oldValue")?;
            if old.is_empty() {
                return Err(RuntimeError::argument(
                    "String cannot be of zero length. (Parameter 'oldValue')",
                ));
            }
            let new = match &arg(args, 1) {
                Value::Char(c) => vec![*c],
                other => u16s(&text_arg(cx, other)),
            };
            let ic = args.get(2).is_some_and(ignore_case_of);
            let mut out: Vec<u16> = Vec::with_capacity(len);
            let mut pos = 0usize;
            while let Some(hit) = find_units(&u, &old, pos, ic) {
                out.extend_from_slice(u.get(pos..hit).unwrap_or_default());
                out.extend_from_slice(&new);
                pos = hit + old.len();
            }
            out.extend_from_slice(u.get(pos..).unwrap_or_default());
            Value::string(from_u16(&out))
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `split` onward that belong to this group.
fn string_call_split(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let result: Value = match name {
        "split" => {
            let mut options: i128 = 0;
            let mut count: i64 = -1;
            let mut sep_value: Option<&Value> = None;
            for (i, arg) in args.iter().enumerate() {
                if i == 0 {
                    sep_value = Some(arg);
                    continue;
                }
                match arg {
                    Value::Enum(e) => options = e.value,
                    other => match plain_i128(other) {
                        Some(n)
                            if args.len() >= 2 && i == 1 && !matches!(other, Value::Enum(_)) =>
                        {
                            count = num_traits::AsPrimitive::<i64>::as_(n);
                        }
                        Some(n) => options = n,
                        None => {
                            if let Some(flags) = enum_arg(other, crate::enums::STRING_SPLIT_OPTIONS)
                            {
                                options = flags;
                            }
                        }
                    },
                }
            }
            if args.len() == 3 {
                if let Some(n) = plain_i128(&arg(args, 1)) {
                    count = num_traits::AsPrimitive::<i64>::as_(n);
                }
                if let Some(flags) = enum_arg(&arg(args, 2), crate::enums::STRING_SPLIT_OPTIONS) {
                    options = flags;
                }
            }
            let seps = separators(cx, sep_value)?;
            if matches!(&seps, Seps::Chars(c) if c.is_empty())
                || matches!(&seps, Seps::Strings(s) if s.is_empty())
            {
                return Ok(Ok(Some(string_pieces(cx, vec![u.clone()]))));
            }
            string_pieces(cx, split_units(&u, &seps, count, options))
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `trim` onward that belong to this group.
fn string_call_trim(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let len = u.len();
    let argc = args.len();
    let result: Value = match name {
        "trim" | "trimstart" | "trimend" => {
            let set = trim_set(cx, args)?;
            let start = name != "trimend";
            let end = name != "trimstart";
            Value::string(from_u16(&trim_units(&u, &set, start, end)))
        }
        "padleft" => pad(cx, &u, args, true)?,
        "padright" => pad(cx, &u, args, false)?,
        "toupper" | "toupperinvariant" => Value::string(text.to_uppercase()),
        "tolower" | "tolowerinvariant" => Value::string(text.to_lowercase()),
        "insert" => {
            if argc != 2 {
                return Err(no_overload("Insert", argc));
            }
            let at = to_usize(cx, &arg(args, 0), "startIndex")?;
            if at > len {
                return Err(arg_range("startIndex"));
            }
            let add = u16s(&text_arg(cx, &arg(args, 1)));
            let mut out = u.get(..at).unwrap_or_default().to_vec();
            out.extend(add);
            out.extend_from_slice(u.get(at..).unwrap_or_default());
            Value::string(from_u16(&out))
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `remove` onward that belong to this group.
fn string_call_remove(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let len = u.len();
    let argc = args.len();
    let result: Value = match name {
        "remove" => {
            if argc == 0 || argc > 2 {
                return Err(no_overload("Remove", argc));
            }
            let at = to_usize(cx, &arg(args, 0), "startIndex")?;
            if at > len {
                return Err(arg_range("startIndex"));
            }
            let count = if argc == 2 {
                to_usize(cx, &arg(args, 1), "count")?
            } else {
                len - at
            };
            if at + count > len {
                return Err(arg_range("count"));
            }
            let mut out = u.get(..at).unwrap_or_default().to_vec();
            out.extend_from_slice(u.get(at + count..).unwrap_or_default());
            Value::string(from_u16(&out))
        }
        "tochararray" => {
            if argc == 2 {
                let start = to_usize(cx, &arg(args, 0), "startIndex")?;
                let count = to_usize(cx, &arg(args, 1), "length")?;
                if start + count > len {
                    return Err(arg_range("length"));
                }
                char_array(cx, u.get(start..start + count).unwrap_or_default())
            } else {
                char_array(cx, &u)
            }
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `normalize` onward that belong to this group.
fn string_call_normalize(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let u = u16s(text);
    let len = u.len();
    let argc = args.len();
    let result: Value = match name {
        "normalize" => {
            let form = match args.first() {
                Some(v) => enum_arg(v, crate::enums::NORMALIZATION_FORM).unwrap_or(1),
                None => 1,
            };
            let normalized: String = match form {
                2 => text.nfd().collect(),
                5 => text.nfkc().collect(),
                6 => text.nfkd().collect(),
                _ => text.nfc().collect(),
            };
            Value::string(normalized)
        }
        "isnormalized" => {
            let normalized: String = text.nfc().collect();
            Value::Bool(normalized == **text)
        }
        "chars" => {
            if argc != 1 {
                return Err(no_overload("Chars", argc));
            }
            let i = to_i64(cx, &arg(args, 0))?;
            if i < 0 || num_traits::AsPrimitive::<usize>::as_(i) >= len {
                return Err(RuntimeError::new(
                    "System.IndexOutOfRangeException",
                    "Index was outside the bounds of the array.",
                ));
            }
            Value::Char(
                u.get(num_traits::AsPrimitive::<usize>::as_(i))
                    .copied()
                    .unwrap_or_default(),
            )
        }
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// Handles the members of `string_call` from `equals` onward that belong to this group.
fn string_call_equals(
    target: &Value,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError> {
    let text = match target {
        Value::String(t) => t,
        _ => return Ok(Ok(None)),
    };
    let argc = args.len();
    let result: Value = match name {
        "equals" if argc == 2 => {
            let other = text_arg(cx, &arg(args, 0));
            let equal = if ignore_case_of(&arg(args, 1)) {
                fold_case(text) == fold_case(&other)
            } else {
                **text == *other
            };
            Value::Bool(equal)
        }
        "compareto" if argc == 1 => {
            if arg(args, 0).is_null() {
                return Ok(Ok(Some(Value::Int32(1))));
            }
            let other = text_arg(cx, &arg(args, 0));
            Value::Int32(compare_strings(text, &other, None, false))
        }
        "tostring" | "clone" | "trim_end" if argc <= 1 => target.clone(),
        "getenumerator" | "tolist" => return Ok(Ok(None)),
        "lines" => return Ok(Ok(None)),
        "copyto" => return Ok(Ok(None)),
        _ => return Ok(Err(())),
    };
    Ok(Ok(Some(result)))
}

/// The groups of `string_call`, tried in order until one handles the call.
const STRING_CALL_GROUPS: [fn(
    &Value,
    &str,
    &[Value],
    &mut dyn CallContext,
) -> Result<Result<Option<Value>, ()>, RuntimeError>; 10] = [
    string_call_substring,
    string_call_indexof,
    string_call_indexofany,
    string_call_startswith,
    string_call_replace,
    string_call_split,
    string_call_trim,
    string_call_remove,
    string_call_normalize,
    string_call_equals,
];

/// Returns the set of the units of the needle value.
fn needle_set(cx: &mut dyn CallContext, value: &Value) -> Result<Vec<u16>, RuntimeError> {
    match value {
        Value::Array(array) => {
            let mut units = Vec::new();
            for item in array.to_vec() {
                units.extend(needle_units(cx, &item, "anyOf")?);
            }
            Ok(units)
        }
        other => needle_units(cx, other, "anyOf"),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
