// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::mathconv
// Responsibility:   System.Math, System.Convert, System.BitConverter and System.Random.
// Dependencies:     nurt-ps-runtime, base64, rust_decimal
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Math`, `System.Convert`, `System.BitConverter` and `System.Random`.
//!
//! `Random` does not reproduce the number sequence of .NET for a given
//! seed: the generator is splitmix64, so a seeded instance is repeatable
//! within Danaco Nurt only.

use base64::Engine as _;
use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg};
use parking_lot::Mutex;
use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make};
use crate::culture::{culture_arg, current};
use crate::number::{NumKind, num_of, parse_text_kind};
use crate::numfmt::{Style, format_num};
use crate::util::{
    arg_null, arg_range, byte_array, format_error, no_overload, overflow, plain_i128, random_fill,
    set_ref, text_arg, to_bytes, to_f64, to_i64, to_usize,
};

/// Returns the midpoint rounding mode that the value denotes.
fn midpoint_mode(value: &Value) -> Option<i128> {
    match value {
        Value::Enum(e) => Some(e.value),
        other => plain_i128(other),
    }
}

/// Rounds the number to the digits with the mode.
fn round_double(x: f64, digits: i64, mode: i128) -> f64 {
    let scale = 10f64.powi(num_traits::AsPrimitive::<i32>::as_(digits));
    let scaled = if digits == 0 { x } else { x * scale };
    let rounded = match mode {
        1 => scaled.round(),
        2 => scaled.trunc(),
        3 => scaled.floor(),
        4 => scaled.ceil(),
        _ => scaled.round_ties_even(),
    };
    if digits == 0 {
        rounded
    } else {
        rounded / scale
    }
}

/// Rounds the decimal to the digits with the mode.
fn round_decimal(d: Decimal, digits: u32, mode: i128) -> Decimal {
    let strategy = match mode {
        1 => RoundingStrategy::MidpointAwayFromZero,
        2 => RoundingStrategy::ToZero,
        3 => RoundingStrategy::ToNegativeInfinity,
        4 => RoundingStrategy::ToPositiveInfinity,
        _ => RoundingStrategy::MidpointNearestEven,
    };
    d.round_dp_with_strategy(digits, strategy)
}

/// Returns the common numeric kind of the two values.
fn promote(a: &Value, b: &Value) -> NumKind {
    let rank = |v: &Value| -> u8 {
        match v {
            Value::Decimal(_) => 4,
            Value::Double(_) => 3,
            Value::Single(_) => 2,
            _ => 1,
        }
    };
    let top = rank(a).max(rank(b));
    match top {
        4 => NumKind::Decimal,
        3 => NumKind::Double,
        2 => NumKind::Single,
        _ => match (a, b) {
            (Value::Int32(_), Value::Int32(_)) => NumKind::Int32,
            (Value::UInt64(_), _) | (_, Value::UInt64(_)) => NumKind::UInt64,
            (Value::Byte(_), Value::Byte(_)) => NumKind::Byte,
            (Value::Int16(_), Value::Int16(_)) => NumKind::Int16,
            (Value::UInt32(_), Value::UInt32(_)) => NumKind::UInt32,
            _ => NumKind::Int64,
        },
    }
}

/// Returns the smaller or the larger of the two values.
fn pick_extreme(
    cx: &mut dyn CallContext,
    a: &Value,
    b: &Value,
    want_max: bool,
) -> Result<Value, RuntimeError> {
    let kind = promote(a, b);
    let (x, y) = (
        cx.convert_to(a, kind.full())?,
        cx.convert_to(b, kind.full())?,
    );
    let fx = to_f64(cx, &x)?;
    let fy = to_f64(cx, &y)?;
    if fx.is_nan() || fy.is_nan() {
        return Ok(if fx.is_nan() { x } else { y });
    }
    let order = cx.compare(&x, &y, true)?;
    let first = if want_max {
        order != std::cmp::Ordering::Less
    } else {
        order != std::cmp::Ordering::Greater
    };
    Ok(if first { x } else { y })
}

/// `System.Math`.
pub(crate) struct MathModule;

impl Module for MathModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "pi" => Some(Value::Double(std::f64::consts::PI)),
            "e" => Some(Value::Double(std::f64::consts::E)),
            "tau" => Some(Value::Double(std::f64::consts::TAU)),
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
        let unary: Option<fn(f64) -> f64> = match name {
            "acos" => Some(f64::acos),
            "acosh" => Some(f64::acosh),
            "asin" => Some(f64::asin),
            "asinh" => Some(f64::asinh),
            "atan" => Some(f64::atan),
            "atanh" => Some(f64::atanh),
            "cbrt" => Some(f64::cbrt),
            "cos" => Some(f64::cos),
            "cosh" => Some(f64::cosh),
            "exp" => Some(f64::exp),
            "log10" => Some(f64::log10),
            "log2" => Some(f64::log2),
            "sin" => Some(f64::sin),
            "sinh" => Some(f64::sinh),
            "sqrt" => Some(f64::sqrt),
            "tan" => Some(f64::tan),
            "tanh" => Some(f64::tanh),
            _ => None,
        };
        if let Some(f) = unary {
            if args.len() != 1 {
                return Err(no_overload(name, args.len()));
            }
            let x = to_f64(cx, &arg(args, 0))?;
            return Ok(Some(Value::Double(f(x))));
        }
        match (name, args.len()) {
            ("abs", 1) => {
                let out = match &arg(args, 0) {
                    Value::Int32(v) => Value::Int32(v.checked_abs().ok_or_else(negate_min)?),
                    Value::Int64(v) => Value::Int64(v.checked_abs().ok_or_else(negate_min)?),
                    Value::Int16(v) => Value::Int16(v.checked_abs().ok_or_else(negate_min)?),
                    Value::SByte(v) => Value::SByte(v.checked_abs().ok_or_else(negate_min)?),
                    Value::Single(v) => Value::Single(v.abs()),
                    Value::Double(v) => Value::Double(v.abs()),
                    Value::Decimal(v) => Value::Decimal(v.abs()),
                    Value::Byte(_) | Value::UInt16(_) | Value::UInt32(_) | Value::UInt64(_) => {
                        arg(args, 0)
                    }
                    other => Value::Double(to_f64(cx, other)?.abs()),
                };
                Ok(Some(out))
            }
            ("floor" | "ceiling" | "truncate", 1) => {
                if let Value::Decimal(d) = &arg(args, 0) {
                    let r = match name {
                        "floor" => d.floor(),
                        "ceiling" => d.ceil(),
                        _ => d.trunc(),
                    };
                    return Ok(Some(Value::Decimal(r)));
                }
                let x = to_f64(cx, &arg(args, 0))?;
                let r = match name {
                    "floor" => x.floor(),
                    "ceiling" => x.ceil(),
                    _ => x.trunc(),
                };
                Ok(Some(Value::Double(r)))
            }
            ("round", 1..=3) => {
                let mut digits = 0i64;
                let mut mode = 0i128;
                match args.len() {
                    2 => match midpoint_mode(&arg(args, 1)) {
                        Some(m) if matches!(arg(args, 1), Value::Enum(_)) => mode = m,
                        _ => digits = to_i64(cx, &arg(args, 1))?,
                    },
                    3 => {
                        digits = to_i64(cx, &arg(args, 1))?;
                        mode = midpoint_mode(&arg(args, 2)).unwrap_or(0);
                    }
                    _ => {}
                }
                if !(0..=15).contains(&digits) {
                    return Err(RuntimeError::new(
                        "System.ArgumentOutOfRangeException",
                        "Rounding digits must be between 0 and 15, inclusive. (Parameter 'digits')",
                    ));
                }
                if let Value::Decimal(d) = &arg(args, 0) {
                    return Ok(Some(Value::Decimal(round_decimal(
                        *d,
                        num_traits::AsPrimitive::<u32>::as_(digits),
                        mode,
                    ))));
                }
                let x = to_f64(cx, &arg(args, 0))?;
                if !x.is_finite() {
                    return Ok(Some(Value::Double(x)));
                }
                Ok(Some(Value::Double(round_double(x, digits, mode))))
            }
            ("sign", 1) => {
                if let Value::Decimal(d) = &arg(args, 0) {
                    return Ok(Some(Value::Int32(match d.cmp(&Decimal::ZERO) {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    })));
                }
                let x = to_f64(cx, &arg(args, 0))?;
                if x.is_nan() {
                    return Err(RuntimeError::new(
                        "System.ArithmeticException",
                        "Function does not accept floating point Not-a-Number values.",
                    ));
                }
                Ok(Some(Value::Int32(if x > 0.0 {
                    1
                } else if x < 0.0 {
                    -1
                } else {
                    0
                })))
            }
            ("max" | "min", 2) => Ok(Some(pick_extreme(
                cx,
                &arg(args, 0),
                &arg(args, 1),
                name == "max",
            )?)),
            ("clamp", 3) => {
                let low = cx.compare(&arg(args, 0), &arg(args, 1), true)?;
                let high = cx.compare(&arg(args, 0), &arg(args, 2), true)?;
                let min_vs_max = cx.compare(&arg(args, 1), &arg(args, 2), true)?;
                if min_vs_max == std::cmp::Ordering::Greater {
                    return Err(RuntimeError::argument(
                        "The value of 'min' cannot be greater than the value of 'max'.",
                    ));
                }
                Ok(Some(if low == std::cmp::Ordering::Less {
                    arg(args, 1)
                } else if high == std::cmp::Ordering::Greater {
                    arg(args, 2)
                } else {
                    arg(args, 0)
                }))
            }
            ("pow", 2) => {
                let (x, y) = (to_f64(cx, &arg(args, 0))?, to_f64(cx, &arg(args, 1))?);
                Ok(Some(Value::Double(x.powf(y))))
            }
            ("atan2", 2) => {
                let (y, x) = (to_f64(cx, &arg(args, 0))?, to_f64(cx, &arg(args, 1))?);
                Ok(Some(Value::Double(y.atan2(x))))
            }
            ("log", 1) => Ok(Some(Value::Double(to_f64(cx, &arg(args, 0))?.ln()))),
            ("log", 2) => {
                let (x, b) = (to_f64(cx, &arg(args, 0))?, to_f64(cx, &arg(args, 1))?);
                Ok(Some(Value::Double(x.ln() / b.ln())))
            }
            ("ieeeremainder", 2) => {
                let (x, y) = (to_f64(cx, &arg(args, 0))?, to_f64(cx, &arg(args, 1))?);
                Ok(Some(Value::Double(x - y * (x / y).round_ties_even())))
            }
            ("copysign", 2) => {
                let (x, y) = (to_f64(cx, &arg(args, 0))?, to_f64(cx, &arg(args, 1))?);
                Ok(Some(Value::Double(x.copysign(y))))
            }
            ("fusedmultiplyadd", 3) => {
                let (x, y, z) = (
                    to_f64(cx, &arg(args, 0))?,
                    to_f64(cx, &arg(args, 1))?,
                    to_f64(cx, &arg(args, 2))?,
                );
                Ok(Some(Value::Double(x.mul_add(y, z))))
            }
            ("bigmul", 2) => {
                let (a, b) = (to_i64(cx, &arg(args, 0))?, to_i64(cx, &arg(args, 1))?);
                Ok(Some(Value::Int64(a.wrapping_mul(b))))
            }
            ("divrem", 3) => {
                let (a, b) = (to_i64(cx, &arg(args, 0))?, to_i64(cx, &arg(args, 1))?);
                if b == 0 {
                    return Err(RuntimeError::new(
                        "System.DivideByZeroException",
                        "Attempted to divide by zero.",
                    ));
                }
                set_ref(
                    &arg(args, 2),
                    Value::Int32(num_traits::AsPrimitive::<i32>::as_(a % b)),
                );
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    a / b,
                ))))
            }
            ("scaleb", 2) => {
                let (x, n) = (to_f64(cx, &arg(args, 0))?, to_i64(cx, &arg(args, 1))?);
                Ok(Some(Value::Double(
                    x * 2f64.powi(num_traits::AsPrimitive::<i32>::as_(n)),
                )))
            }
            ("maxmagnitude" | "minmagnitude", 2) => {
                let (x, y) = (to_f64(cx, &arg(args, 0))?, to_f64(cx, &arg(args, 1))?);
                let pick_x = if name == "maxmagnitude" {
                    x.abs() > y.abs()
                        || (x.abs().partial_cmp(&y.abs()) == Some(std::cmp::Ordering::Equal)
                            && x > y)
                } else {
                    x.abs() < y.abs()
                        || (x.abs().partial_cmp(&y.abs()) == Some(std::cmp::Ordering::Equal)
                            && x < y)
                };
                Ok(Some(Value::Double(if pick_x { x } else { y })))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("PI", "double PI {get;}"),
                ("E", "double E {get;}"),
                ("Tau", "double Tau {get;}"),
                (
                    "Abs",
                    "double Abs(double value), int Abs(int value), long Abs(long value), decimal Abs(decimal value)",
                ),
                ("Acos", "double Acos(double d)"),
                ("Asin", "double Asin(double d)"),
                ("Atan", "double Atan(double d)"),
                ("Atan2", "double Atan2(double y, double x)"),
                ("Cbrt", "double Cbrt(double d)"),
                (
                    "Ceiling",
                    "double Ceiling(double a), decimal Ceiling(decimal d)",
                ),
                (
                    "Clamp",
                    "double Clamp(double value, double min, double max), int Clamp(int value, int min, int max)",
                ),
                ("Cos", "double Cos(double d)"),
                ("Cosh", "double Cosh(double value)"),
                ("DivRem", "int DivRem(int a, int b, [ref] int result)"),
                ("Exp", "double Exp(double d)"),
                ("Floor", "double Floor(double d), decimal Floor(decimal d)"),
                ("IEEERemainder", "double IEEERemainder(double x, double y)"),
                (
                    "Log",
                    "double Log(double d), double Log(double a, double newBase)",
                ),
                ("Log10", "double Log10(double d)"),
                ("Log2", "double Log2(double x)"),
                (
                    "Max",
                    "double Max(double val1, double val2), int Max(int val1, int val2), long Max(long val1, long val2)",
                ),
                (
                    "Min",
                    "double Min(double val1, double val2), int Min(int val1, int val2), long Min(long val1, long val2)",
                ),
                ("Pow", "double Pow(double x, double y)"),
                (
                    "Round",
                    "double Round(double a), double Round(double value, int digits), double Round(double value, System.MidpointRounding mode), double Round(double value, int digits, System.MidpointRounding mode), decimal Round(decimal d)",
                ),
                ("Sign", "int Sign(double value), int Sign(int value)"),
                ("Sin", "double Sin(double a)"),
                ("Sinh", "double Sinh(double value)"),
                ("Sqrt", "double Sqrt(double d)"),
                ("Tan", "double Tan(double a)"),
                ("Tanh", "double Tanh(double value)"),
                (
                    "Truncate",
                    "double Truncate(double d), decimal Truncate(decimal d)",
                ),
                ("BigMul", "long BigMul(int a, int b)"),
                ("CopySign", "double CopySign(double x, double y)"),
                (
                    "FusedMultiplyAdd",
                    "double FusedMultiplyAdd(double x, double y, double z)",
                ),
                ("ScaleB", "double ScaleB(double x, int n)"),
            ],
            true,
        )
    }
}

/// Builds the error that reports that the minimum value cannot be negated.
fn negate_min() -> RuntimeError {
    RuntimeError::new(
        "System.OverflowException",
        "Negating the minimum value of a twos complement number is invalid.",
    )
}

/// Returns the integer held by the value when it is integral.
fn integer_of(value: &Value) -> Option<i128> {
    match value {
        Value::Double(d) => {
            if d.is_finite() {
                Some(num_traits::AsPrimitive::<i128>::as_(d.round_ties_even()))
            } else {
                None
            }
        }
        Value::Single(s) => {
            let d = f64::from(*s);
            if d.is_finite() {
                Some(num_traits::AsPrimitive::<i128>::as_(d.round_ties_even()))
            } else {
                None
            }
        }
        Value::Decimal(d) => d.round().to_i128(),
        Value::BigInt(b) => b.to_string().parse::<i128>().ok(),
        other => plain_i128(other),
    }
}

/// Parses the text in the radix into a number of the kind.
fn parse_radix(text: &str, radix: u32, kind: NumKind) -> Result<Value, RuntimeError> {
    let trimmed = text.trim();
    let digits = match radix {
        16 => trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed),
        2 => trimmed
            .strip_prefix("0b")
            .or_else(|| trimmed.strip_prefix("0B"))
            .unwrap_or(trimmed),
        _ => trimmed,
    };
    if digits.is_empty() {
        return Err(RuntimeError::argument(
            "Could not find any recognizable digits.",
        ));
    }
    let raw = u64::from_str_radix(digits, radix).map_err(|e| match e.kind() {
        std::num::IntErrorKind::PosOverflow => overflow("Int64"),
        _ => format_error("Could not find any recognizable digits."),
    })?;
    let bits = kind.bits();
    let (low, _) = kind.range();
    let value: i128 = if low < 0 && bits < 64 && raw >> (bits - 1) & 1 == 1 && raw >> bits == 0 {
        i128::from(raw) - (1i128 << bits)
    } else if low < 0 && bits == 64 {
        i128::from(num_traits::AsPrimitive::<i64>::as_(raw))
    } else {
        i128::from(raw)
    };
    kind.wrap(value)
        .ok_or_else(|| overflow(kind.full().trim_start_matches("System.")))
}

/// Converts the argument into a number of the kind.
fn convert_number(
    cx: &mut dyn CallContext,
    kind: NumKind,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let value = &arg(args, 0);
    let mut radix: Option<u32> = None;
    let mut culture = current(cx);
    if let Some(second) = args.get(1) {
        match plain_i128(second) {
            Some(n) if !matches!(second, Value::Enum(_)) => {
                radix =
                    Some(u32::try_from(n).map_err(|_| RuntimeError::argument("Invalid Base."))?);
            }
            _ => culture = culture_arg(cx, second)?,
        }
    }
    if let Some(r) = radix
        && !matches!(r, 2 | 8 | 10 | 16)
    {
        return Err(RuntimeError::argument("Invalid Base."));
    }
    let zero = || kind.wrap(0).unwrap_or(Value::Int32(0));
    match value {
        Value::Null | Value::AutomationNull => Ok(zero()),
        Value::String(text) => match radix {
            Some(r) if r != 10 => {
                if !kind.is_integer() {
                    return Err(RuntimeError::argument("Invalid Base."));
                }
                parse_radix(text, r, kind)
            }
            _ => {
                let style = match kind {
                    NumKind::Single | NumKind::Double => Style::float_default(),
                    NumKind::Decimal => Style::number(),
                    _ => Style::integer(),
                };
                parse_text_kind(kind, text, &style, culture)
            }
        },
        Value::Bool(b) | Value::Switch(b) => {
            if matches!(kind, NumKind::Single | NumKind::Double | NumKind::Decimal)
                || kind.is_integer()
            {
                Ok(kind.wrap(i128::from(*b)).unwrap_or_else(zero))
            } else {
                Ok(zero())
            }
        }
        Value::DateTime(_) | Value::TimeSpan(_) => Err(RuntimeError::new(
            "System.InvalidCastException",
            format!(
                "Unable to cast object of type '{}' to type 'System.IConvertible'.",
                value.type_name().unwrap_or_default()
            ),
        )),
        other => match kind {
            NumKind::Double => Ok(Value::Double(to_f64(cx, other)?)),
            NumKind::Single => Ok(Value::Single(num_traits::AsPrimitive::<f32>::as_(to_f64(
                cx, other,
            )?))),
            NumKind::Decimal => match other {
                Value::Double(d) => Decimal::from_f64(*d)
                    .map(Value::Decimal)
                    .ok_or_else(|| overflow("Decimal")),
                _ => Ok(Value::Decimal(crate::util::to_decimal(cx, other)?)),
            },
            _ => {
                let n = integer_of(other).ok_or_else(|| {
                    RuntimeError::invalid_cast(
                        &cx.to_text(other),
                        &other.type_name().unwrap_or_default(),
                        kind.full(),
                    )
                })?;
                kind.wrap(n)
                    .ok_or_else(|| overflow(kind.full().trim_start_matches("System.")))
            }
        },
    }
}

/// Returns the text of the value in the radix.
fn radix_text(value: &Value, radix: u32) -> Option<String> {
    let n = plain_i128(value)?;
    let bits: u32 = match value {
        Value::Byte(_) | Value::SByte(_) => 8,
        Value::Int16(_) | Value::UInt16(_) => 16,
        Value::Int32(_) | Value::UInt32(_) => 32,
        _ => 64,
    };
    let masked: u128 = if bits >= 128 {
        num_traits::AsPrimitive::<u128>::as_(n)
    } else {
        num_traits::AsPrimitive::<u128>::as_(n) & ((1u128 << bits) - 1)
    };
    Some(match radix {
        2 => format!("{masked:b}"),
        8 => format!("{masked:o}"),
        16 => format!("{masked:x}"),
        _ => n.to_string(),
    })
}

/// `System.Convert`.
pub(crate) struct ConvertModule;

impl Module for ConvertModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let kind = match name {
            "toint16" => Some(NumKind::Int16),
            "toint32" => Some(NumKind::Int32),
            "toint64" => Some(NumKind::Int64),
            "touint16" => Some(NumKind::UInt16),
            "touint32" => Some(NumKind::UInt32),
            "touint64" => Some(NumKind::UInt64),
            "tobyte" => Some(NumKind::Byte),
            "tosbyte" => Some(NumKind::SByte),
            "todouble" => Some(NumKind::Double),
            "tosingle" => Some(NumKind::Single),
            "todecimal" => Some(NumKind::Decimal),
            _ => None,
        };
        if let Some(kind) = kind {
            if args.is_empty() || args.len() > 2 {
                return Err(no_overload(name, args.len()));
            }
            return Ok(Some(convert_number(cx, kind, args)?));
        }
        match (name, args.len()) {
            ("toboolean", 1 | 2) => {
                let result = match &arg(args, 0) {
                    Value::Null | Value::AutomationNull => false,
                    Value::Bool(b) | Value::Switch(b) => *b,
                    Value::String(text) => {
                        let t = text.trim();
                        if t.eq_ignore_ascii_case("true") {
                            true
                        } else if t.eq_ignore_ascii_case("false") {
                            false
                        } else {
                            return Err(format_error(&format!(
                                "String '{text}' was not recognized as a valid Boolean."
                            )));
                        }
                    }
                    other => match num_of(other) {
                        Some(_) => to_f64(cx, other)? != 0.0,
                        None => {
                            return Err(RuntimeError::new(
                                "System.InvalidCastException",
                                "Invalid cast from the value to 'System.Boolean'.",
                            ));
                        }
                    },
                };
                Ok(Some(Value::Bool(result)))
            }
            ("tochar", 1 | 2) => match &arg(args, 0) {
                Value::Char(c) => Ok(Some(Value::Char(*c))),
                Value::String(text) => {
                    let units: Vec<u16> = text.encode_utf16().collect();
                    match units.as_slice() {
                        [unit] => Ok(Some(Value::Char(*unit))),
                        _ => Err(format_error("String must be exactly one character long.")),
                    }
                }
                other => {
                    let n = to_i64(cx, other)?;
                    let unit = u16::try_from(n).map_err(|_| overflow("Char"))?;
                    Ok(Some(Value::Char(unit)))
                }
            },
            ("tostring", 1) => {
                let text = match &arg(args, 0) {
                    Value::Null | Value::AutomationNull => String::new(),
                    Value::Bool(b) => (if *b { "True" } else { "False" }).to_owned(),
                    Value::String(s) => s.to_string(),
                    other => match num_of(other) {
                        Some(num) => format_num(&num, "", current(cx))?,
                        None => cx.to_text(other),
                    },
                };
                Ok(Some(Value::string(text)))
            }
            ("tostring", 2) => {
                if let Some(second) =
                    plain_i128(&arg(args, 1)).filter(|_| !matches!(arg(args, 1), Value::Enum(_)))
                {
                    let radix = u32::try_from(second).unwrap_or(0);
                    if !matches!(radix, 2 | 8 | 10 | 16) {
                        return Err(RuntimeError::argument("Invalid Base."));
                    }
                    return match radix_text(&arg(args, 0), radix) {
                        Some(t) => Ok(Some(Value::string(t))),
                        None => Err(RuntimeError::argument("Invalid Base.")),
                    };
                }
                let culture = culture_arg(cx, &arg(args, 1))?;
                let text = match num_of(&arg(args, 0)) {
                    Some(num) => format_num(&num, "", culture)?,
                    None => cx.to_text(&arg(args, 0)),
                };
                Ok(Some(Value::string(text)))
            }
            ("tobase64string", 1..=4) => {
                if arg(args, 0).is_null() {
                    return Err(arg_null("inArray"));
                }
                let bytes = to_bytes(cx, &arg(args, 0))?;
                let (slice, rest): (&[u8], &[Value]) = if args.len() >= 3
                    && plain_i128(&arg(args, 1)).is_some()
                    && !matches!(arg(args, 1), Value::Enum(_))
                {
                    let offset = to_usize(cx, &arg(args, 1), "offset")?;
                    let length = to_usize(cx, &arg(args, 2), "length")?;
                    if offset + length > bytes.len() {
                        return Err(arg_range("length"));
                    }
                    (
                        bytes.get(offset..offset + length).unwrap_or_default(),
                        args.get(3..).unwrap_or_default(),
                    )
                } else {
                    (&bytes[..], args.get(1..).unwrap_or_default())
                };
                let mut text = base64::engine::general_purpose::STANDARD.encode(slice);
                let line_breaks = rest.first().and_then(plain_i128).is_some_and(|n| n == 1);
                if line_breaks {
                    let mut wrapped = String::new();
                    for (i, ch) in text.chars().enumerate() {
                        if i > 0 && i % 76 == 0 {
                            wrapped.push_str("\r\n");
                        }
                        wrapped.push(ch);
                    }
                    text = wrapped;
                }
                Ok(Some(Value::string(text)))
            }
            ("frombase64string", 1) => {
                if arg(args, 0).is_null() {
                    return Err(arg_null("s"));
                }
                let text = text_arg(cx, &arg(args, 0));
                let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                match base64::engine::general_purpose::STANDARD.decode(cleaned.as_bytes()) {
                    Ok(bytes) => Ok(Some(byte_array(cx, &bytes))),
                    Err(_) => Err(format_error(
                        "The input is not a valid Base-64 string as it contains a non-base 64 character, more than two padding characters, or an illegal character among the padding characters.",
                    )),
                }
            }
            ("tohexstring" | "tohexstringlower", 1) => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                let text: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
                Ok(Some(Value::string(if name == "tohexstringlower" {
                    text.to_lowercase()
                } else {
                    text
                })))
            }
            ("fromhexstring", 1) => {
                let text = text_arg(cx, &arg(args, 0));
                if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(format_error(
                        "The input is not a valid hex string as its length is not a multiple of 2 or it contains an invalid character.",
                    ));
                }
                let mut bytes = Vec::with_capacity(text.len() / 2);
                for i in (0..text.len()).step_by(2) {
                    bytes.push(u8::from_str_radix(&text[i..i + 2], 16).unwrap_or(0));
                }
                Ok(Some(byte_array(cx, &bytes)))
            }
            ("changetype", 2 | 3) => match &arg(args, 1) {
                Value::Type(target) => {
                    if arg(args, 0).is_null() {
                        return Ok(Some(Value::Null));
                    }
                    Ok(Some(cx.convert(&arg(args, 0), target)?))
                }
                other => {
                    let text = text_arg(cx, other);
                    Ok(Some(cx.convert_to(&arg(args, 0), &text)?))
                }
            },
            ("todatetime", 1 | 2) => match &arg(args, 0) {
                Value::DateTime(dt) => Ok(Some(Value::DateTime(*dt))),
                Value::Null | Value::AutomationNull => Ok(Some(Value::DateTime(
                    nurt_ps_runtime::value::PsDateTime::default(),
                ))),
                other => {
                    let text = text_arg(cx, other);
                    let culture = match args.get(1) {
                        Some(v) => culture_arg(cx, v)?,
                        None => current(cx),
                    };
                    match crate::datefmt::parse_flexible(&text, culture, 0) {
                        Some(dt) => Ok(Some(Value::DateTime(dt))),
                        None => Err(format_error(&format!(
                            "The string '{text}' was not recognized as a valid DateTime."
                        ))),
                    }
                }
            },
            ("isdbnull", 1) => Ok(Some(Value::Bool(false))),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "ToInt32",
                    "int ToInt32(System.Object value), int ToInt32(string value, int fromBase)",
                ),
                (
                    "ToInt64",
                    "long ToInt64(System.Object value), long ToInt64(string value, int fromBase)",
                ),
                (
                    "ToInt16",
                    "short ToInt16(System.Object value), short ToInt16(string value, int fromBase)",
                ),
                ("ToUInt16", "ushort ToUInt16(System.Object value)"),
                ("ToUInt32", "uint ToUInt32(System.Object value)"),
                ("ToUInt64", "ulong ToUInt64(System.Object value)"),
                (
                    "ToByte",
                    "byte ToByte(System.Object value), byte ToByte(string value, int fromBase)",
                ),
                ("ToSByte", "sbyte ToSByte(System.Object value)"),
                ("ToDouble", "double ToDouble(System.Object value)"),
                ("ToSingle", "float ToSingle(System.Object value)"),
                ("ToDecimal", "decimal ToDecimal(System.Object value)"),
                ("ToBoolean", "bool ToBoolean(System.Object value)"),
                ("ToChar", "char ToChar(System.Object value)"),
                ("ToDateTime", "datetime ToDateTime(System.Object value)"),
                (
                    "ToString",
                    "string ToString(System.Object value), string ToString(int value, int toBase), string ToString(System.Object value, System.IFormatProvider provider)",
                ),
                (
                    "ToBase64String",
                    "string ToBase64String(byte[] inArray), string ToBase64String(byte[] inArray, System.Base64FormattingOptions options), string ToBase64String(byte[] inArray, int offset, int length)",
                ),
                ("FromBase64String", "byte[] FromBase64String(string s)"),
                ("ToHexString", "string ToHexString(byte[] inArray)"),
                ("FromHexString", "byte[] FromHexString(string s)"),
                (
                    "ChangeType",
                    "System.Object ChangeType(System.Object value, type conversionType)",
                ),
                ("IsDBNull", "bool IsDBNull(System.Object value)"),
            ],
            true,
        )
    }
}

/// Returns the bytes of the value.
fn bytes_for(value: &Value) -> Option<Vec<u8>> {
    Some(match value {
        Value::Bool(b) => vec![u8::from(*b)],
        Value::Char(c) => c.to_le_bytes().to_vec(),
        Value::Int16(n) => n.to_le_bytes().to_vec(),
        Value::UInt16(n) => n.to_le_bytes().to_vec(),
        Value::Int32(n) => n.to_le_bytes().to_vec(),
        Value::UInt32(n) => n.to_le_bytes().to_vec(),
        Value::Int64(n) => n.to_le_bytes().to_vec(),
        Value::UInt64(n) => n.to_le_bytes().to_vec(),
        Value::Single(n) => n.to_le_bytes().to_vec(),
        Value::Double(n) => n.to_le_bytes().to_vec(),
        Value::Byte(n) => vec![*n],
        Value::SByte(n) => n.to_le_bytes().to_vec(),
        _ => return None,
    })
}

fn take<const N: usize>(bytes: &[u8], start: usize) -> Result<[u8; N], RuntimeError> {
    bytes
        .get(start..start + N)
        .and_then(|part| <[u8; N]>::try_from(part).ok())
        .ok_or_else(|| {
            RuntimeError::new(
                "System.ArgumentException",
                "Destination array is not long enough to copy all the items in the collection. Check array index and length.",
            )
        })
}

/// `System.BitConverter`.
pub(crate) struct BitConverterModule;

impl Module for BitConverterModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "islittleendian" => Some(Value::Bool(true)),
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
            ("getbytes", 1) => match bytes_for(&arg(args, 0)) {
                Some(bytes) => Ok(Some(byte_array(cx, &bytes))),
                None => Err(no_overload("GetBytes", 1)),
            },
            (
                "toint16" | "touint16" | "toint32" | "touint32" | "toint64" | "touint64"
                | "tosingle" | "todouble" | "toboolean" | "tochar",
                1 | 2,
            ) => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                let start = if args.len() == 2 {
                    to_usize(cx, &arg(args, 1), "startIndex")?
                } else {
                    0
                };
                let value = match name {
                    "toint16" => Value::Int16(i16::from_le_bytes(take::<2>(&bytes, start)?)),
                    "touint16" => Value::UInt16(u16::from_le_bytes(take::<2>(&bytes, start)?)),
                    "toint32" => Value::Int32(i32::from_le_bytes(take::<4>(&bytes, start)?)),
                    "touint32" => Value::UInt32(u32::from_le_bytes(take::<4>(&bytes, start)?)),
                    "toint64" => Value::Int64(i64::from_le_bytes(take::<8>(&bytes, start)?)),
                    "touint64" => Value::UInt64(u64::from_le_bytes(take::<8>(&bytes, start)?)),
                    "tosingle" => Value::Single(f32::from_le_bytes(take::<4>(&bytes, start)?)),
                    "todouble" => Value::Double(f64::from_le_bytes(take::<8>(&bytes, start)?)),
                    "toboolean" => Value::Bool(take::<1>(&bytes, start)?[0] != 0),
                    _ => Value::Char(u16::from_le_bytes(take::<2>(&bytes, start)?)),
                };
                Ok(Some(value))
            }
            ("tostring", 1..=3) => {
                let bytes = to_bytes(cx, &arg(args, 0))?;
                let start = if args.len() >= 2 {
                    to_usize(cx, &arg(args, 1), "startIndex")?
                } else {
                    0
                };
                let end = if args.len() == 3 {
                    start + to_usize(cx, &arg(args, 2), "length")?
                } else {
                    bytes.len()
                };
                if start > bytes.len() || end > bytes.len() {
                    return Err(arg_range("startIndex"));
                }
                let parts: Vec<String> = bytes
                    .get(start..end)
                    .unwrap_or_default()
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect();
                Ok(Some(Value::string(parts.join("-"))))
            }
            ("doubletoint64bits", 1) => Ok(Some(Value::Int64(
                num_traits::AsPrimitive::<i64>::as_(to_f64(cx, &arg(args, 0))?.to_bits()),
            ))),
            ("int64bitstodouble", 1) => Ok(Some(Value::Double(f64::from_bits(
                num_traits::AsPrimitive::<u64>::as_(to_i64(cx, &arg(args, 0))?),
            )))),
            ("singletoint32bits", 1) => {
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    num_traits::AsPrimitive::<f32>::as_(to_f64(cx, &arg(args, 0))?).to_bits(),
                ))))
            }
            ("int32bitstosingle", 1) => Ok(Some(Value::Single(f32::from_bits(
                num_traits::AsPrimitive::<u32>::as_(to_i64(cx, &arg(args, 0))?),
            )))),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("IsLittleEndian", "bool IsLittleEndian {get;}"),
                (
                    "GetBytes",
                    "byte[] GetBytes(int value), byte[] GetBytes(long value), byte[] GetBytes(double value)",
                ),
                ("ToInt16", "short ToInt16(byte[] value, int startIndex)"),
                ("ToUInt16", "ushort ToUInt16(byte[] value, int startIndex)"),
                ("ToInt32", "int ToInt32(byte[] value, int startIndex)"),
                ("ToUInt32", "uint ToUInt32(byte[] value, int startIndex)"),
                ("ToInt64", "long ToInt64(byte[] value, int startIndex)"),
                ("ToUInt64", "ulong ToUInt64(byte[] value, int startIndex)"),
                ("ToSingle", "float ToSingle(byte[] value, int startIndex)"),
                ("ToDouble", "double ToDouble(byte[] value, int startIndex)"),
                ("ToBoolean", "bool ToBoolean(byte[] value, int startIndex)"),
                ("ToChar", "char ToChar(byte[] value, int startIndex)"),
                (
                    "ToString",
                    "string ToString(byte[] value), string ToString(byte[] value, int startIndex), string ToString(byte[] value, int startIndex, int length)",
                ),
                ("DoubleToInt64Bits", "long DoubleToInt64Bits(double value)"),
                ("Int64BitsToDouble", "double Int64BitsToDouble(long value)"),
                ("SingleToInt32Bits", "int SingleToInt32Bits(float value)"),
                ("Int32BitsToSingle", "float Int32BitsToSingle(int value)"),
            ],
            true,
        )
    }
}

struct RandomState(Mutex<u64>);

/// Returns the next pseudo-random number of the generator.
fn next_u64(state: &RandomState) -> u64 {
    let mut guard = state.0.lock();
    *guard = guard.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *guard;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Builds the random generator value with the optional seed.
fn random_value(seed: Option<i64>) -> ValueResult {
    let start = match seed {
        Some(s) => num_traits::AsPrimitive::<u64>::as_(s),
        None => {
            let mut buf = [0u8; 8];
            random_fill(&mut buf);
            u64::from_le_bytes(buf)
        }
    };
    make("System.Random", RandomState(Mutex::new(start)))
}

/// Returns a random number from the range.
fn bounded(state: &RandomState, min: i64, max: i64) -> i64 {
    let range = num_traits::AsPrimitive::<u128>::as_(max as i128 - min as i128);
    if range == 0 {
        return min;
    }
    let draw = u128::from(next_u64(state)) % range;
    num_traits::AsPrimitive::<i64>::as_(min as i128 + num_traits::AsPrimitive::<i128>::as_(draw))
}

/// `System.Random`.
pub(crate) struct RandomModule;

impl Module for RandomModule {
    /// Constructs the random generator from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args.len() {
            0 => random_value(None),
            1 => random_value(Some(to_i64(cx, &arg(args, 0))?)),
            _ => Err(crate::util::no_ctor("System.Random")),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "shared" => Ok(Some(random_value(None)?)),
            _ => Ok(None),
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
        let Some(state) = obj.data::<RandomState>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("next", 0) => Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                bounded(state, 0, i64::from(i32::MAX)),
            )))),
            ("next", 1) => {
                let max = to_i64(cx, &arg(args, 0))?;
                if max < 0 {
                    return Err(arg_range("maxValue"));
                }
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    bounded(state, 0, max),
                ))))
            }
            ("next", 2) => {
                let (min, max) = (to_i64(cx, &arg(args, 0))?, to_i64(cx, &arg(args, 1))?);
                if min > max {
                    return Err(RuntimeError::new(
                        "System.ArgumentOutOfRangeException",
                        "'minValue' cannot be greater than maxValue. (Parameter 'minValue')",
                    ));
                }
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    bounded(state, min, max),
                ))))
            }
            ("nextint64", 0) => Ok(Some(Value::Int64(bounded(state, 0, i64::MAX)))),
            ("nextint64", 1) => {
                let max = to_i64(cx, &arg(args, 0))?;
                if max < 0 {
                    return Err(arg_range("maxValue"));
                }
                Ok(Some(Value::Int64(bounded(state, 0, max))))
            }
            ("nextint64", 2) => {
                let (min, max) = (to_i64(cx, &arg(args, 0))?, to_i64(cx, &arg(args, 1))?);
                if min > max {
                    return Err(arg_range("minValue"));
                }
                Ok(Some(Value::Int64(bounded(state, min, max))))
            }
            ("nextdouble", 0) => Ok(Some(Value::Double(
                (next_u64(state) >> 11) as f64 / (1u64 << 53) as f64,
            ))),
            ("nextsingle", 0) => Ok(Some(Value::Single(
                (next_u64(state) >> 40) as f32 / (1u64 << 24) as f32,
            ))),
            ("nextbytes", 1) => match &arg(args, 0) {
                Value::Array(array) => {
                    let mut items = array.items.write();
                    for item in items.iter_mut() {
                        *item = Value::Byte((next_u64(state) & 0xff) as u8);
                    }
                    Ok(Some(Value::AutomationNull))
                }
                _ => Err(arg_null("buffer")),
            },
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(&[("Shared", "random Shared {get;}")], true)
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Next",
                    "int Next(), int Next(int maxValue), int Next(int minValue, int maxValue)",
                ),
                ("NextBytes", "void NextBytes(byte[] buffer)"),
                ("NextDouble", "double NextDouble()"),
                (
                    "NextInt64",
                    "long NextInt64(), long NextInt64(long maxValue), long NextInt64(long minValue, long maxValue)",
                ),
                ("NextSingle", "float NextSingle()"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
