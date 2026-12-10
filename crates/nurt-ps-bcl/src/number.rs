// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::number
// Responsibility:   Numeric primitives, Boolean, Char and BigInteger.
// Dependencies:     nurt-ps-runtime, rust_decimal, num-bigint
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Int32` and the other numeric types, `System.Boolean`,
//! `System.Char` and `System.Numerics.BigInteger`.

use std::cmp::Ordering;
use std::sync::Arc;

use num_bigint::{BigInt, Sign};
use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg, fold_case};
use rust_decimal::Decimal;

use crate::base::{BclType, MemberResult, Module, defs};
use crate::culture::{Culture, by_name, culture_arg, current};
use crate::enums::NUMBER_STYLES;
use crate::numfmt::{Num, Style, format_num, parse_number};
use crate::util::{
    enum_arg, format_error, no_overload, overflow, plain_i128, set_ref, text_arg, to_f64, to_i64,
};

/// Numeric kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumKind {
    SByte,
    Byte,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Single,
    Double,
    Decimal,
}

impl NumKind {
    /// Returns the full type name of the numeric kind.
    pub(crate) fn full(self) -> &'static str {
        match self {
            NumKind::SByte => "System.SByte",
            NumKind::Byte => "System.Byte",
            NumKind::Int16 => "System.Int16",
            NumKind::UInt16 => "System.UInt16",
            NumKind::Int32 => "System.Int32",
            NumKind::UInt32 => "System.UInt32",
            NumKind::Int64 => "System.Int64",
            NumKind::UInt64 => "System.UInt64",
            NumKind::Single => "System.Single",
            NumKind::Double => "System.Double",
            NumKind::Decimal => "System.Decimal",
        }
    }

    /// Returns the short type name of the numeric kind.
    fn short(self) -> &'static str {
        match self {
            NumKind::SByte => "sbyte",
            NumKind::Byte => "byte",
            NumKind::Int16 => "short",
            NumKind::UInt16 => "ushort",
            NumKind::Int32 => "int",
            NumKind::UInt32 => "uint",
            NumKind::Int64 => "long",
            NumKind::UInt64 => "ulong",
            NumKind::Single => "float",
            NumKind::Double => "double",
            NumKind::Decimal => "decimal",
        }
    }

    /// Returns the number of bits of the numeric kind.
    pub(crate) fn bits(self) -> u32 {
        match self {
            NumKind::SByte | NumKind::Byte => 8,
            NumKind::Int16 | NumKind::UInt16 => 16,
            NumKind::Int32 | NumKind::UInt32 | NumKind::Single => 32,
            NumKind::Int64 | NumKind::UInt64 | NumKind::Double => 64,
            NumKind::Decimal => 128,
        }
    }

    /// Returns whether the numeric kind is an integer kind.
    pub(crate) fn is_integer(self) -> bool {
        !matches!(self, NumKind::Single | NumKind::Double | NumKind::Decimal)
    }

    /// Returns the smallest and the largest value of the numeric kind.
    pub(crate) fn range(self) -> (i128, i128) {
        match self {
            NumKind::SByte => (i128::from(i8::MIN), i128::from(i8::MAX)),
            NumKind::Byte => (0, i128::from(u8::MAX)),
            NumKind::Int16 => (i128::from(i16::MIN), i128::from(i16::MAX)),
            NumKind::UInt16 => (0, i128::from(u16::MAX)),
            NumKind::Int32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
            NumKind::UInt32 => (0, i128::from(u32::MAX)),
            NumKind::Int64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
            NumKind::UInt64 => (0, i128::from(u64::MAX)),
            _ => (0, 0),
        }
    }

    /// The value of this kind holding `n`, when `n` is in range.
    pub(crate) fn wrap(self, n: i128) -> Option<Value> {
        match self {
            NumKind::SByte => i8::try_from(n).ok().map(Value::SByte),
            NumKind::Byte => u8::try_from(n).ok().map(Value::Byte),
            NumKind::Int16 => i16::try_from(n).ok().map(Value::Int16),
            NumKind::UInt16 => u16::try_from(n).ok().map(Value::UInt16),
            NumKind::Int32 => i32::try_from(n).ok().map(Value::Int32),
            NumKind::UInt32 => u32::try_from(n).ok().map(Value::UInt32),
            NumKind::Int64 => i64::try_from(n).ok().map(Value::Int64),
            NumKind::UInt64 => u64::try_from(n).ok().map(Value::UInt64),
            NumKind::Single => Some(Value::Single(n as f32)),
            NumKind::Double => Some(Value::Double(n as f64)),
            NumKind::Decimal => Some(Value::Decimal(Decimal::from(n))),
        }
    }
}

/// The number of a numeric value.
pub(crate) fn num_of(value: &Value) -> Option<Num> {
    match value {
        Value::Double(v) => Some(Num::Float {
            value: *v,
            single: false,
        }),
        Value::Single(v) => Some(Num::Float {
            value: f64::from(*v),
            single: true,
        }),
        Value::Decimal(v) => Some(Num::Dec(*v)),
        Value::SByte(_) | Value::Byte(_) => {
            plain_i128(value).map(|n| Num::Int { value: n, bits: 8 })
        }
        Value::Int16(_) | Value::UInt16(_) => {
            plain_i128(value).map(|n| Num::Int { value: n, bits: 16 })
        }
        Value::Int32(_) | Value::UInt32(_) => {
            plain_i128(value).map(|n| Num::Int { value: n, bits: 32 })
        }
        Value::Int64(_) | Value::UInt64(_) => {
            plain_i128(value).map(|n| Num::Int { value: n, bits: 64 })
        }
        Value::BigInt(b) => b.to_string().parse::<i128>().ok().map(|n| Num::Int {
            value: n,
            bits: 128,
        }),
        _ => None,
    }
}

enum Fail {
    Format,
    Overflow,
}

/// Parses the hexadecimal text as a number of the kind.
fn parse_hex(text: &str, kind: NumKind, style: &Style) -> Result<Value, Fail> {
    let mut s = text;
    if style.leading_white {
        s = s.trim_start();
    }
    if style.trailing_white {
        s = s.trim_end();
    }
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Fail::Format);
    }
    let raw = u128::from_str_radix(s, 16).map_err(|_| Fail::Overflow)?;
    let bits = kind.bits().min(64);
    if bits < 128 && raw >> bits != 0 {
        return Err(Fail::Overflow);
    }
    let (low, _) = kind.range();
    let signed = low < 0;
    let n: i128 = if signed && (raw >> (bits - 1)) & 1 == 1 {
        num_traits::AsPrimitive::<i128>::as_(raw) - (1i128 << bits)
    } else {
        num_traits::AsPrimitive::<i128>::as_(raw)
    };
    kind.wrap(n).ok_or(Fail::Overflow)
}

/// Parses the special floating point text such as infinity and not a number.
fn parse_special(text: &str) -> Option<f64> {
    let folded = fold_case(text.trim());
    match folded.as_str() {
        "NAN" => Some(f64::NAN),
        "INFINITY" | "+INFINITY" | "\u{221e}" | "+\u{221e}" => Some(f64::INFINITY),
        "-INFINITY" | "-\u{221e}" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

/// Parses the text as a number of the kind with the style and the culture.
fn parse_kind(kind: NumKind, text: &str, style: &Style, c: &Culture) -> Result<Value, Fail> {
    if style.hex && kind.is_integer() {
        return parse_hex(text, kind, style);
    }
    match kind {
        NumKind::Single | NumKind::Double => {
            if let Some(special) = parse_special(text) {
                return Ok(if kind == NumKind::Single {
                    Value::Single(num_traits::AsPrimitive::<f32>::as_(special))
                } else {
                    Value::Double(special)
                });
            }
            let parsed = parse_number(text, c, style).ok_or(Fail::Format)?;
            let number = parsed.to_f64().ok_or(Fail::Format)?;
            Ok(if kind == NumKind::Single {
                Value::Single(num_traits::AsPrimitive::<f32>::as_(number))
            } else {
                Value::Double(number)
            })
        }
        NumKind::Decimal => {
            let parsed = parse_number(text, c, style).ok_or(Fail::Format)?;
            parsed
                .to_decimal()
                .map(Value::Decimal)
                .ok_or(Fail::Overflow)
        }
        _ => {
            let parsed = parse_number(text, c, style).ok_or(Fail::Format)?;
            let n = parsed.to_integer().ok_or(Fail::Format)?;
            kind.wrap(n).ok_or(Fail::Overflow)
        }
    }
}

/// Converts the failure into the runtime error.
fn fail_error(fail: Fail, kind: NumKind, text: &str) -> RuntimeError {
    match fail {
        Fail::Format => format_error(&format!(
            "The input string '{text}' was not in a correct format."
        )),
        Fail::Overflow => overflow(kind.full().trim_start_matches("System.")),
    }
}

/// Style and culture from the optional arguments of `Parse` and
/// `TryParse` that follow the text.
fn parse_options(
    cx: &mut dyn CallContext,
    rest: &[Value],
    default_style: Style,
) -> Result<(Style, &'static Culture), RuntimeError> {
    let mut style = default_style;
    let mut culture = current(cx);
    for arg in rest {
        match arg {
            Value::Enum(e) => style = Style::from_flags(e.value),
            Value::String(text) => {
                if let Some(found) = by_name(text) {
                    culture = found;
                } else if let Some(flags) = enum_arg(arg, NUMBER_STYLES) {
                    style = Style::from_flags(flags);
                } else {
                    culture = culture_arg(cx, arg)?;
                }
            }
            other => {
                if let Some(flags) = plain_i128(other) {
                    style = Style::from_flags(flags);
                } else {
                    culture = culture_arg(cx, other)?;
                }
            }
        }
    }
    Ok((style, culture))
}

/// Parses `text` as a number of `kind`, raising the .NET exception on failure.
pub(crate) fn parse_text_kind(
    kind: NumKind,
    text: &str,
    style: &Style,
    c: &Culture,
) -> Result<Value, RuntimeError> {
    parse_kind(kind, text, style, c).map_err(|f| fail_error(f, kind, text))
}

/// Numeric type.
pub(crate) struct NumModule(pub(crate) NumKind);

impl NumModule {
    /// Returns the default number style of the numeric kind.
    fn default_style(&self) -> Style {
        match self.0 {
            NumKind::Single | NumKind::Double => Style::float_default(),
            NumKind::Decimal => Style::number(),
            _ => Style::integer(),
        }
    }
}

impl Module for NumModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let kind = self.0;
        let value = match name {
            "maxvalue" => match kind {
                NumKind::Single => Value::Single(f32::MAX),
                NumKind::Double => Value::Double(f64::MAX),
                NumKind::Decimal => Value::Decimal(Decimal::MAX),
                _ => match kind.wrap(kind.range().1) {
                    Some(v) => v,
                    None => return Ok(None),
                },
            },
            "minvalue" => match kind {
                NumKind::Single => Value::Single(f32::MIN),
                NumKind::Double => Value::Double(f64::MIN),
                NumKind::Decimal => Value::Decimal(Decimal::MIN),
                _ => match kind.wrap(kind.range().0) {
                    Some(v) => v,
                    None => return Ok(None),
                },
            },
            "epsilon" if kind == NumKind::Double => Value::Double(f64::from_bits(1)),
            "epsilon" if kind == NumKind::Single => Value::Single(f32::from_bits(1)),
            "nan" if kind == NumKind::Double => Value::Double(f64::NAN),
            "nan" if kind == NumKind::Single => Value::Single(f32::NAN),
            "positiveinfinity" if kind == NumKind::Double => Value::Double(f64::INFINITY),
            "positiveinfinity" if kind == NumKind::Single => Value::Single(f32::INFINITY),
            "negativeinfinity" if kind == NumKind::Double => Value::Double(f64::NEG_INFINITY),
            "negativeinfinity" if kind == NumKind::Single => Value::Single(f32::NEG_INFINITY),
            "zero" if kind == NumKind::Decimal => Value::Decimal(Decimal::ZERO),
            "one" if kind == NumKind::Decimal => Value::Decimal(Decimal::ONE),
            "minusone" if kind == NumKind::Decimal => Value::Decimal(Decimal::NEGATIVE_ONE),
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let kind = self.0;
        match name {
            "parse" => {
                if args.is_empty() || args.len() > 3 {
                    return Err(no_overload("Parse", args.len()));
                }
                if arg(args, 0).is_null() {
                    return Err(crate::util::arg_null("s"));
                }
                let text = text_arg(cx, &arg(args, 0));
                let (style, culture) =
                    parse_options(cx, args.get(1..).unwrap_or_default(), self.default_style())?;
                match parse_kind(kind, &text, &style, culture) {
                    Ok(v) => Ok(Some(v)),
                    Err(f) => Err(fail_error(f, kind, &text)),
                }
            }
            "tryparse" => {
                if args.len() < 2 || args.len() > 4 {
                    return Err(no_overload("TryParse", args.len()));
                }
                let last = args.len() - 1;
                let text = match arg(args, 0) {
                    Value::Null | Value::AutomationNull => {
                        set_ref(&arg(args, last), kind.wrap(0).unwrap_or(Value::Int32(0)));
                        return Ok(Some(Value::Bool(false)));
                    }
                    other => text_arg(cx, &other),
                };
                let (style, culture) = parse_options(
                    cx,
                    args.get(1..last).unwrap_or_default(),
                    self.default_style(),
                )?;
                match parse_kind(kind, &text, &style, culture) {
                    Ok(v) => {
                        set_ref(&arg(args, last), v);
                        Ok(Some(Value::Bool(true)))
                    }
                    Err(_) => {
                        set_ref(&arg(args, last), kind.wrap(0).unwrap_or(Value::Int32(0)));
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            "max" | "min" if args.len() == 2 => {
                let order = cx.compare(&arg(args, 0), &arg(args, 1), true)?;
                let pick_first = if name == "max" {
                    order != Ordering::Less
                } else {
                    order != Ordering::Greater
                };
                let chosen = if pick_first {
                    arg(args, 0)
                } else {
                    arg(args, 1)
                };
                Ok(Some(cx.convert_to(&chosen, kind.full())?))
            }
            "abs" if args.len() == 1 => {
                let value = cx.convert_to(&arg(args, 0), kind.full())?;
                let out = match &value {
                    Value::SByte(v) => {
                        Value::SByte(v.checked_abs().ok_or_else(|| overflow("SByte"))?)
                    }
                    Value::Int16(v) => {
                        Value::Int16(v.checked_abs().ok_or_else(|| overflow("Int16"))?)
                    }
                    Value::Int32(v) => {
                        Value::Int32(v.checked_abs().ok_or_else(|| overflow("Int32"))?)
                    }
                    Value::Int64(v) => {
                        Value::Int64(v.checked_abs().ok_or_else(|| overflow("Int64"))?)
                    }
                    Value::Single(v) => Value::Single(v.abs()),
                    Value::Double(v) => Value::Double(v.abs()),
                    Value::Decimal(v) => Value::Decimal(v.abs()),
                    other => other.clone(),
                };
                Ok(Some(out))
            }
            "sign" if args.len() == 1 => {
                let n = to_f64(cx, &arg(args, 0))?;
                if n.is_nan() {
                    return Err(RuntimeError::new(
                        "System.ArithmeticException",
                        "Function does not accept floating point Not-a-Number values.",
                    ));
                }
                let s = if n > 0.0 {
                    1
                } else if n < 0.0 {
                    -1
                } else {
                    0
                };
                Ok(Some(Value::Int32(s)))
            }
            "clamp" if args.len() == 3 => {
                let low = cx.compare(&arg(args, 0), &arg(args, 1), true)?;
                let high = cx.compare(&arg(args, 0), &arg(args, 2), true)?;
                let chosen = if low == Ordering::Less {
                    arg(args, 1)
                } else if high == Ordering::Greater {
                    arg(args, 2)
                } else {
                    arg(args, 0)
                };
                Ok(Some(cx.convert_to(&chosen, kind.full())?))
            }
            "isnan" | "isinfinity" | "ispositiveinfinity" | "isnegativeinfinity" | "isfinite"
                if args.len() == 1 =>
            {
                let n = to_f64(cx, &arg(args, 0))?;
                let r = match name {
                    "isnan" => n.is_nan(),
                    "isinfinity" => n.is_infinite(),
                    "ispositiveinfinity" => n == f64::INFINITY,
                    "isnegativeinfinity" => n == f64::NEG_INFINITY,
                    _ => n.is_finite(),
                };
                Ok(Some(Value::Bool(r)))
            }
            "compare" | "equals" => Ok(None),
            _ => Ok(None),
        }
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
        if name != "tostring" {
            return Ok(None);
        }
        if args.len() > 2 {
            return Err(no_overload("ToString", args.len()));
        }
        let mut fmt = String::new();
        let mut culture = current(cx);
        for (i, arg) in args.iter().enumerate() {
            let is_text = matches!(arg, Value::String(_))
                && (args.len() == 2 && i == 0
                    || args.len() == 1 && by_name(arg.as_str().unwrap_or("#")).is_none());
            if is_text {
                fmt = text_arg(cx, arg);
            } else {
                culture = culture_arg(cx, arg)?;
            }
        }
        let Some(num) = num_of(target) else {
            return Ok(None);
        };
        Ok(Some(Value::string(format_num(&num, &fmt, culture)?)))
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        let short = self.0.short();
        let to_string = "string ToString(), string ToString(string format), string ToString(System.IFormatProvider provider), string ToString(string format, System.IFormatProvider provider)".to_string();
        let compare = format!("int CompareTo({short} value), int CompareTo(System.Object value)");
        let equals = format!("bool Equals({short} obj), bool Equals(System.Object obj)");
        defs(
            &[
                ("CompareTo", compare.as_str()),
                ("Equals", equals.as_str()),
                ("GetHashCode", "int GetHashCode()"),
                ("GetType", "type GetType()"),
                ("ToString", to_string.as_str()),
            ],
            false,
        )
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        let short = self.0.short();
        let parse = format!(
            "{short} Parse(string s), {short} Parse(string s, System.IFormatProvider provider), {short} Parse(string s, System.Globalization.NumberStyles style)"
        );
        let try_parse = format!(
            "bool TryParse(string s, [ref] {short} result), bool TryParse(string s, System.IFormatProvider provider, [ref] {short} result)"
        );
        let max_value = format!("{short} MaxValue {{get;}}");
        let min_value = format!("{short} MinValue {{get;}}");
        let mut rows: Vec<(&str, &str)> = vec![
            ("Parse", parse.as_str()),
            ("TryParse", try_parse.as_str()),
            ("MaxValue", max_value.as_str()),
            ("MinValue", min_value.as_str()),
        ];
        if matches!(self.0, NumKind::Single | NumKind::Double) {
            rows.push(("IsNaN", "bool IsNaN(double d)"));
            rows.push(("IsInfinity", "bool IsInfinity(double d)"));
            rows.push(("Epsilon", "double Epsilon {get;}"));
            rows.push(("NaN", "double NaN {get;}"));
            rows.push(("PositiveInfinity", "double PositiveInfinity {get;}"));
            rows.push(("NegativeInfinity", "double NegativeInfinity {get;}"));
        }
        defs(&rows, true)
    }
}

/// `System.Boolean`.
pub(crate) struct BoolModule;

impl Module for BoolModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "truestring" => Some(Value::string("True")),
            "falsestring" => Some(Value::string("False")),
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
        let parse = |text: &str| -> Option<bool> {
            let t = text.trim();
            if t.eq_ignore_ascii_case("true") {
                Some(true)
            } else if t.eq_ignore_ascii_case("false") {
                Some(false)
            } else {
                None
            }
        };
        match (name, args.len()) {
            ("parse", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                match parse(&text) {
                    Some(b) => Ok(Some(Value::Bool(b))),
                    None => Err(format_error(&format!(
                        "String '{text}' was not recognized as a valid Boolean."
                    ))),
                }
            }
            ("tryparse", 2) => {
                let text = text_arg(cx, &arg(args, 0));
                let result = parse(&text);
                set_ref(&arg(args, 1), Value::Bool(result.unwrap_or(false)));
                Ok(Some(Value::Bool(result.is_some())))
            }
            _ => Ok(None),
        }
    }

    /// Calls the method with the name on the target.
    fn call(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, target, args.len()) {
            ("tostring", Value::Bool(b) | Value::Switch(b), 0 | 1) => {
                Ok(Some(Value::string(if *b { "True" } else { "False" })))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Parse", "bool Parse(string value)"),
                ("TryParse", "bool TryParse(string value, [ref] bool result)"),
                ("TrueString", "string TrueString {get;}"),
                ("FalseString", "string FalseString {get;}"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("CompareTo", "int CompareTo(bool value)"),
                ("Equals", "bool Equals(bool obj)"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// Returns the character given in the arguments.
fn char_of(cx: &mut dyn CallContext, args: &[Value]) -> Result<Option<char>, RuntimeError> {
    let (text_value, index) = match args {
        [one] => (one, 0usize),
        [text, index] => (text, crate::util::to_usize(cx, index, "index")?),
        _ => return Ok(None),
    };
    match text_value {
        Value::Char(unit) => Ok(Some(
            char::decode_utf16([*unit])
                .next()
                .and_then(Result::ok)
                .unwrap_or('\u{fffd}'),
        )),
        Value::String(text) => {
            let units: Vec<u16> = text.encode_utf16().collect();
            let Some(first) = units.get(index) else {
                return Err(crate::util::arg_range("index"));
            };
            let decoded: Vec<char> = char::decode_utf16(
                units
                    .get(index..)
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .take(2),
            )
            .map(|r| r.unwrap_or('\u{fffd}'))
            .collect();
            let _ = first;
            Ok(decoded.first().copied())
        }
        other => {
            let n = to_i64(cx, other)?;
            Ok(u32::try_from(n).ok().and_then(char::from_u32))
        }
    }
}

/// `System.Char`.
pub(crate) struct CharModule;

impl Module for CharModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "maxvalue" => Some(Value::Char(u16::MAX)),
            "minvalue" => Some(Value::Char(0)),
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
        let predicate: Option<fn(char) -> bool> = match name {
            "isdigit" => Some(|c| c.is_numeric() && c.is_ascii_digit() || c.is_ascii_digit()),
            "isletter" => Some(char::is_alphabetic),
            "isletterordigit" => Some(char::is_alphanumeric),
            "isupper" => Some(char::is_uppercase),
            "islower" => Some(char::is_lowercase),
            "iswhitespace" => Some(char::is_whitespace),
            "iscontrol" => Some(char::is_control),
            "isnumber" => Some(char::is_numeric),
            "ispunctuation" => Some(|c| c.is_ascii_punctuation() && !"$+<=>^`|~".contains(c)),
            "issymbol" => Some(|c| "$+<=>^`|~".contains(c)),
            "isseparator" => {
                Some(|c| c == ' ' || c == '\u{a0}' || c == '\u{2028}' || c == '\u{2029}')
            }
            "isascii" => Some(|c| c.is_ascii()),
            _ => None,
        };
        if let Some(test) = predicate {
            if args.is_empty() || args.len() > 2 {
                return Err(no_overload(name, args.len()));
            }
            let ch = char_of(cx, args)?;
            return Ok(Some(Value::Bool(ch.is_some_and(test))));
        }
        match (name, args.len()) {
            ("issurrogate" | "ishighsurrogate" | "islowsurrogate", 1 | 2) => {
                let unit = match &arg(args, 0) {
                    Value::Char(u) => *u,
                    Value::String(s) => {
                        let idx = if args.len() == 2 {
                            crate::util::to_usize(cx, &arg(args, 1), "index")?
                        } else {
                            0
                        };
                        s.encode_utf16().nth(idx).unwrap_or(0)
                    }
                    other => u16::try_from(to_i64(cx, other)?).unwrap_or(0),
                };
                let r = match name {
                    "ishighsurrogate" => (0xD800..0xDC00).contains(&unit),
                    "islowsurrogate" => (0xDC00..0xE000).contains(&unit),
                    _ => (0xD800..0xE000).contains(&unit),
                };
                Ok(Some(Value::Bool(r)))
            }
            ("toupper" | "toupperinvariant" | "tolower" | "tolowerinvariant", 1 | 2) => {
                let upper = name.starts_with("toupper");
                match &arg(args, 0) {
                    Value::Char(u) => {
                        let ch = char::decode_utf16([*u])
                            .next()
                            .and_then(Result::ok)
                            .unwrap_or('\u{fffd}');
                        let mapped: String = if upper {
                            ch.to_uppercase().collect()
                        } else {
                            ch.to_lowercase().collect()
                        };
                        let units: Vec<u16> = mapped.encode_utf16().collect();
                        Ok(Some(Value::Char(match units.as_slice() {
                            [only] => *only,
                            _ => *u,
                        })))
                    }
                    other => {
                        let n = to_i64(cx, other)?;
                        let u = u16::try_from(n).map_err(|_| overflow("Char"))?;
                        let ch = char::from_u32(u32::from(u)).unwrap_or('\u{fffd}');
                        let mapped: String = if upper {
                            ch.to_uppercase().collect()
                        } else {
                            ch.to_lowercase().collect()
                        };
                        let units: Vec<u16> = mapped.encode_utf16().collect();
                        Ok(Some(Value::Char(match units.as_slice() {
                            [only] => *only,
                            _ => u,
                        })))
                    }
                }
            }
            ("parse", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                let units: Vec<u16> = text.encode_utf16().collect();
                if let [unit] = units.as_slice() {
                    Ok(Some(Value::Char(*unit)))
                } else {
                    Err(format_error("String must be exactly one character long."))
                }
            }
            ("tryparse", 2) => {
                let text = text_arg(cx, &arg(args, 0));
                let units: Vec<u16> = text.encode_utf16().collect();
                if let [unit] = units.as_slice() {
                    set_ref(&arg(args, 1), Value::Char(*unit));
                    Ok(Some(Value::Bool(true)))
                } else {
                    set_ref(&arg(args, 1), Value::Char(0));
                    Ok(Some(Value::Bool(false)))
                }
            }
            ("getnumericvalue", 1 | 2) => {
                let ch = char_of(cx, args)?;
                let value = ch.and_then(|c| c.to_digit(10)).map_or(-1.0, f64::from);
                Ok(Some(Value::Double(value)))
            }
            ("convertfromutf32", 1) => {
                let n = to_i64(cx, &arg(args, 0))?;
                match u32::try_from(n).ok().and_then(char::from_u32) {
                    Some(c) => Ok(Some(Value::string(c.to_string()))),
                    None => Err(crate::util::arg_range("utf32")),
                }
            }
            ("converttoutf32", 1 | 2) => {
                let ch = char_of(cx, args)?;
                match ch {
                    Some(c) => Ok(Some(Value::Int32(c as i32))),
                    None => Err(crate::util::arg_range("index")),
                }
            }
            _ => Ok(None),
        }
    }

    /// Calls the method with the name on the target.
    fn call(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, target) {
            ("tostring", Value::Char(u)) if args.is_empty() || args.len() == 1 => {
                Ok(Some(Value::string(String::from_utf16_lossy(&[*u]))))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "IsDigit",
                    "bool IsDigit(char c), bool IsDigit(string s, int index)",
                ),
                (
                    "IsLetter",
                    "bool IsLetter(char c), bool IsLetter(string s, int index)",
                ),
                ("IsLetterOrDigit", "bool IsLetterOrDigit(char c)"),
                ("IsUpper", "bool IsUpper(char c)"),
                ("IsLower", "bool IsLower(char c)"),
                ("IsWhiteSpace", "bool IsWhiteSpace(char c)"),
                ("IsPunctuation", "bool IsPunctuation(char c)"),
                ("IsControl", "bool IsControl(char c)"),
                ("IsSymbol", "bool IsSymbol(char c)"),
                ("IsSeparator", "bool IsSeparator(char c)"),
                ("IsNumber", "bool IsNumber(char c)"),
                ("IsSurrogate", "bool IsSurrogate(char c)"),
                ("ToUpper", "char ToUpper(char c)"),
                ("ToLower", "char ToLower(char c)"),
                ("ToUpperInvariant", "char ToUpperInvariant(char c)"),
                ("ToLowerInvariant", "char ToLowerInvariant(char c)"),
                ("Parse", "char Parse(string s)"),
                ("TryParse", "bool TryParse(string s, [ref] char result)"),
                ("GetNumericValue", "double GetNumericValue(char c)"),
                ("ConvertFromUtf32", "string ConvertFromUtf32(int utf32)"),
                ("ConvertToUtf32", "int ConvertToUtf32(string s, int index)"),
                ("MaxValue", "char MaxValue {get;}"),
                ("MinValue", "char MinValue {get;}"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("CompareTo", "int CompareTo(char value)"),
                ("Equals", "bool Equals(char obj)"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// Returns the big integer held by the value.
fn big_of(cx: &mut dyn CallContext, value: &Value) -> Result<BigInt, RuntimeError> {
    match value {
        Value::BigInt(b) => Ok((**b).clone()),
        Value::Double(d) => Ok(BigInt::from(num_traits::AsPrimitive::<i128>::as_(
            d.trunc(),
        ))),
        other => {
            if let Some(n) = plain_i128(other) {
                return Ok(BigInt::from(n));
            }
            let text = text_arg(cx, other);
            text.trim().parse::<BigInt>().map_err(|_| {
                format_error(&format!(
                    "The input string '{text}' was not in a correct format."
                ))
            })
        }
    }
}

/// Builds the value that holds the big integer.
fn big_value(b: BigInt) -> Value {
    Value::BigInt(Arc::new(b))
}

/// `System.Numerics.BigInteger`.
pub(crate) struct BigModule;

impl Module for BigModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "zero" => Some(big_value(BigInt::from(0))),
            "one" => Some(big_value(BigInt::from(1))),
            "minusone" => Some(big_value(BigInt::from(-1))),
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
            ("parse", 1..=3) => {
                let text = text_arg(cx, &arg(args, 0));
                match text.trim().parse::<BigInt>() {
                    Ok(b) => Ok(Some(big_value(b))),
                    Err(_) => Err(format_error(&format!(
                        "The value could not be parsed. ('{text}')"
                    ))),
                }
            }
            ("tryparse", 2..=4) => {
                let text = text_arg(cx, &arg(args, 0));
                let last = args.len() - 1;
                match text.trim().parse::<BigInt>() {
                    Ok(b) => {
                        set_ref(&arg(args, last), big_value(b));
                        Ok(Some(Value::Bool(true)))
                    }
                    Err(_) => {
                        set_ref(&arg(args, last), big_value(BigInt::from(0)));
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            ("pow", 2) => {
                let base = big_of(cx, &arg(args, 0))?;
                let exponent = u32::try_from(to_i64(cx, &arg(args, 1))?)
                    .map_err(|_| crate::util::arg_range("exponent"))?;
                Ok(Some(big_value(base.pow(exponent))))
            }
            ("abs", 1) => {
                let b = big_of(cx, &arg(args, 0))?;
                Ok(Some(big_value(if b.sign() == Sign::Minus {
                    -b
                } else {
                    b
                })))
            }
            ("negate", 1) => Ok(Some(big_value(-big_of(cx, &arg(args, 0))?))),
            (
                "add"
                | "subtract"
                | "multiply"
                | "divide"
                | "remainder"
                | "max"
                | "min"
                | "greatestcommondivisor"
                | "compare",
                2,
            ) => {
                let a = big_of(cx, &arg(args, 0))?;
                let b = big_of(cx, &arg(args, 1))?;
                let result = match name {
                    "add" => big_value(a + b),
                    "subtract" => big_value(a - b),
                    "multiply" => big_value(a * b),
                    "divide" | "remainder" => {
                        if b.sign() == Sign::NoSign {
                            return Err(RuntimeError::new(
                                "System.DivideByZeroException",
                                "Attempted to divide by zero.",
                            ));
                        }
                        big_value(if name == "divide" { a / b } else { a % b })
                    }
                    "max" => big_value(if a >= b { a } else { b }),
                    "min" => big_value(if a <= b { a } else { b }),
                    "compare" => Value::Int32(match a.cmp(&b) {
                        Ordering::Less => -1,
                        Ordering::Equal => 0,
                        Ordering::Greater => 1,
                    }),
                    _ => {
                        let (mut x, mut y) = (a, b);
                        while y.sign() != Sign::NoSign {
                            let r = &x % &y;
                            x = y;
                            y = r;
                        }
                        big_value(if x.sign() == Sign::Minus { -x } else { x })
                    }
                };
                Ok(Some(result))
            }
            ("modpow", 3) => {
                let base = big_of(cx, &arg(args, 0))?;
                let exponent = big_of(cx, &arg(args, 1))?;
                let modulus = big_of(cx, &arg(args, 2))?;
                if modulus.sign() == Sign::NoSign || exponent.sign() == Sign::Minus {
                    return Err(RuntimeError::new(
                        "System.DivideByZeroException",
                        "Attempted to divide by zero.",
                    ));
                }
                Ok(Some(big_value(base.modpow(&exponent, &modulus))))
            }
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
        let Value::BigInt(b) = target else {
            return Ok(None);
        };
        Ok(match name {
            "iszero" => Some(Value::Bool(b.sign() == Sign::NoSign)),
            "isone" => Some(Value::Bool(**b == BigInt::from(1))),
            "iseven" => Some(Value::Bool((&**b % BigInt::from(2)).sign() == Sign::NoSign)),
            "sign" => Some(Value::Int32(match b.sign() {
                Sign::Minus => -1,
                Sign::NoSign => 0,
                Sign::Plus => 1,
            })),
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
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Value::BigInt(b) = target else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("tostring", 0) => Ok(Some(Value::string(b.to_string()))),
            ("tostring", 1) => {
                if let Value::String(fmt) = &arg(args, 0) {
                    let lower = fmt.to_ascii_lowercase();
                    if lower.starts_with('x') {
                        let (sign, bytes) = b.to_bytes_be();
                        let mut text: String = bytes.iter().map(|v| format!("{v:02x}")).collect();
                        let trimmed = text.trim_start_matches('0').to_owned();
                        text = if trimmed.is_empty() {
                            "0".to_owned()
                        } else {
                            trimmed
                        };
                        if sign == Sign::Minus {
                            text = format!("-{text}");
                        }
                        if fmt.starts_with('X') {
                            text = text.to_uppercase();
                        }
                        return Ok(Some(Value::string(text)));
                    }
                }
                Ok(Some(Value::string(b.to_string())))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Parse", "bigint Parse(string value)"),
                (
                    "TryParse",
                    "bool TryParse(string value, [ref] bigint result)",
                ),
                ("Pow", "bigint Pow(bigint value, int exponent)"),
                ("Abs", "bigint Abs(bigint value)"),
                ("Add", "bigint Add(bigint left, bigint right)"),
                ("Subtract", "bigint Subtract(bigint left, bigint right)"),
                ("Multiply", "bigint Multiply(bigint left, bigint right)"),
                ("Divide", "bigint Divide(bigint dividend, bigint divisor)"),
                (
                    "Remainder",
                    "bigint Remainder(bigint dividend, bigint divisor)",
                ),
                (
                    "ModPow",
                    "bigint ModPow(bigint value, bigint exponent, bigint modulus)",
                ),
                (
                    "GreatestCommonDivisor",
                    "bigint GreatestCommonDivisor(bigint left, bigint right)",
                ),
                ("Zero", "bigint Zero {get;}"),
                ("One", "bigint One {get;}"),
                ("MinusOne", "bigint MinusOne {get;}"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("IsZero", "bool IsZero {get;}"),
                ("IsOne", "bool IsOne {get;}"),
                ("IsEven", "bool IsEven {get;}"),
                ("Sign", "int Sign {get;}"),
                (
                    "ToString",
                    "string ToString(), string ToString(string format)",
                ),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
