// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::builtins::number
// Responsibility:   Numeric functions: remainder, power, quotient, bit operations, the conditional `choose` and the conversions to numbers.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Numeric functions: remainder, power, quotient, bit operations, the
//! conditional `choose` and the conversions to numbers.
//!
//! `a % b` and `a ** b` are written as the calls `mod(a, b)` and
//! `pow(a, b)`; the parser does the rewriting. A `null` argument gives `null`
//! in every function except `choose`, which tests its first argument.

use std::ops::RangeInclusive;

use nurt_contracts::error::Result;
use nurt_contracts::value::Value;

use super::{Args, context};
use crate::arith::MAX_INT;
use crate::errors::{division_by_zero, invalid_argument, overflow, type_error};

/// 2^63 as a float, the first float above every `i64`.
const I64_LIMIT: f64 = 9_223_372_036_854_775_808.0;
/// Bases accepted by `to_int`.
const BASES: RangeInclusive<i64> = 2..=36;
/// Base of the digits of an integer written without a base.
const DECIMAL: u32 = 10;

/// An integer or a float operand.
#[derive(Debug, Clone, Copy)]
enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    /// Returns the number as a float.
    fn float(self) -> f64 {
        match self {
            Self::Int(int) => int as f64,
            Self::Float(float) => float,
        }
    }
}

/// Calls the numeric function `name`; `None` when `name` is not one of them.
pub(super) fn call(name: &str, args: &Args) -> Option<Result<Value>> {
    if name == "choose" {
        return Some(choose(args));
    }
    let result = match name {
        "mod" => remainder(args),
        "pow" => power(args),
        "quotient" => quotient(args),
        "bit_and" => bitwise("bit_and", args, |left, right| left & right),
        "bit_or" => bitwise("bit_or", args, |left, right| left | right),
        "bit_xor" => bitwise("bit_xor", args, |left, right| left ^ right),
        "bit_not" => bit_not(args),
        "shift_left" => shift("shift_left", args, true),
        "shift_right" => shift("shift_right", args, false),
        "to_int" => to_int(args),
        "to_number" => to_number(args),
        _ => return None,
    };
    Some(result.and_then(|value| within_range(name, value)))
}

/// The integer result of a numeric function, which lies within
/// ±(2^53 - 1), the range of an `int` of the language, as the result of an
/// arithmetic operator does; outside it the result is an overflow.
fn within_range(function: &str, value: Value) -> Result<Value> {
    match value {
        Value::Int(int) if !(-MAX_INT..=MAX_INT).contains(&int) => {
            Err(overflow(&context(function), "int"))
        }
        other => Ok(other),
    }
}

/// Converts the value into a number operand of the function.
fn operand(function: &str, value: &Value) -> Result<Num> {
    match value {
        Value::Int(int) => Ok(Num::Int(*int)),
        Value::Number(float) => Ok(Num::Float(*float)),
        other => Err(type_error(&context(function), &["int", "number"], other)),
    }
}

/// The two operands of `function`; `None` when one of them is `null`.
fn operands(function: &str, args: &Args) -> Result<Option<(Num, Num)>> {
    args.exactly(function, 2)?;
    let (left, right) = (args.get(0), args.get(1));
    if left.is_null() || right.is_null() {
        return Ok(None);
    }
    Ok(Some((operand(function, left)?, operand(function, right)?)))
}

/// `mod(a, b)`: the remainder of `a / b` with the sign of `a`.
fn remainder(args: &Args) -> Result<Value> {
    let Some((left, right)) = operands("mod", args)? else {
        return Ok(Value::Null);
    };
    match (left, right) {
        (Num::Int(_), Num::Int(0)) => Err(division_by_zero()),
        (Num::Int(a), Num::Int(b)) => a
            .checked_rem(b)
            .map(Value::Int)
            .ok_or_else(|| overflow("`mod`", "int")),
        (a, b) => {
            let divisor = b.float();
            if divisor == 0.0 {
                Err(division_by_zero())
            } else {
                Ok(Value::Number(a.float() % divisor))
            }
        }
    }
}

/// `pow(a, b)`: an integer for integer operands and a non-negative exponent,
/// a number otherwise.
fn power(args: &Args) -> Result<Value> {
    let Some((base, exponent)) = operands("pow", args)? else {
        return Ok(Value::Null);
    };
    match (base, exponent) {
        (Num::Int(a), Num::Int(b)) if b >= 0 => u32::try_from(b)
            .ok()
            .and_then(|exponent| a.checked_pow(exponent))
            .map(Value::Int)
            .ok_or_else(|| overflow("`pow`", "int")),
        (a, b) => {
            let result = a.float().powf(b.float());
            if result.is_finite() {
                Ok(Value::Number(result))
            } else {
                Err(overflow("`pow`", "number"))
            }
        }
    }
}

/// `quotient(a, b)`: the integer part of `a / b`, truncated towards zero.
fn quotient(args: &Args) -> Result<Value> {
    let Some((left, right)) = operands("quotient", args)? else {
        return Ok(Value::Null);
    };
    match (left, right) {
        (Num::Int(_), Num::Int(0)) => Err(division_by_zero()),
        (Num::Int(a), Num::Int(b)) => a
            .checked_div(b)
            .map(Value::Int)
            .ok_or_else(|| overflow("`quotient`", "int")),
        (a, b) => {
            let divisor = b.float();
            if divisor == 0.0 {
                Err(division_by_zero())
            } else {
                whole("quotient", (a.float() / divisor).trunc())
            }
        }
    }
}

/// The integer of a float that holds a whole number.
fn whole(function: &str, float: f64) -> Result<Value> {
    if float.is_nan() || float < -I64_LIMIT || float >= I64_LIMIT {
        return Err(overflow(&context(function), "int"));
    }
    // The value is a whole number in [-2^63, 2^63), so the conversion is exact.
    Ok(Value::Int(num_traits::AsPrimitive::<i64>::as_(float)))
}

/// A bit operation on two integers.
fn bitwise(function: &str, args: &Args, apply: fn(i64, i64) -> i64) -> Result<Value> {
    args.exactly(function, 2)?;
    match (args.get(0), args.get(1)) {
        (Value::Null, _) | (_, Value::Null) => Ok(Value::Null),
        (Value::Int(left), Value::Int(right)) => Ok(Value::Int(apply(*left, *right))),
        (Value::Int(_), other) | (other, _) => Err(type_error(&context(function), &["int"], other)),
    }
}

/// Implements the bit_not function and returns null for a null argument.
fn bit_not(args: &Args) -> Result<Value> {
    args.exactly("bit_not", 1)?;
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        Value::Int(int) => Ok(Value::Int(!*int)),
        other => Err(type_error(&context("bit_not"), &["int"], other)),
    }
}

/// `shift_left(a, n)` and `shift_right(a, n)`; the count is from 0 to 63 and
/// a left shift that loses a bit of `a` is an overflow.
fn shift(function: &str, args: &Args, left: bool) -> Result<Value> {
    args.exactly(function, 2)?;
    let (value, count) = match (args.get(0), args.get(1)) {
        (Value::Null, _) | (_, Value::Null) => return Ok(Value::Null),
        (Value::Int(value), Value::Int(count)) => (*value, *count),
        (Value::Int(_), other) | (other, _) => {
            return Err(type_error(&context(function), &["int"], other));
        }
    };
    let count = u32::try_from(count)
        .ok()
        .filter(|count| *count < i64::BITS)
        .ok_or_else(|| invalid_argument(function, "the shift count is from 0 to 63"))?;
    if !left {
        return Ok(Value::Int(value >> count));
    }
    value
        .checked_shl(count)
        .filter(|shifted| *shifted >> count == value)
        .map(Value::Int)
        .ok_or_else(|| overflow(&context(function), "int"))
}

/// `choose(condition, then, otherwise)`: both values are evaluated before the
/// call; a `null` condition is `false`.
fn choose(args: &Args) -> Result<Value> {
    args.exactly("choose", 3)?;
    match args.get(0) {
        Value::Bool(true) => Ok(args.get(1).clone()),
        Value::Bool(false) | Value::Null => Ok(args.get(2).clone()),
        other => Err(type_error(&context("choose"), &["bool"], other)),
    }
}

/// `to_int(value)` and `to_int(text, base)`: an integer from an integer, a
/// number (truncated towards zero), a bool or a text of digits.
fn to_int(args: &Args) -> Result<Value> {
    args.between("to_int", 1, 2)?;
    let base = match args.values.get(1) {
        None => DECIMAL,
        Some(Value::Int(base)) if BASES.contains(base) => u32::try_from(*base).unwrap_or(DECIMAL),
        Some(_) => {
            return Err(invalid_argument(
                "to_int",
                "the base is an integer from 2 to 36",
            ));
        }
    };
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        Value::Int(int) => Ok(Value::Int(*int)),
        Value::Bool(truth) => Ok(Value::Int(i64::from(*truth))),
        Value::Number(float) => whole("to_int", float.trunc()),
        other => match other.as_str() {
            Some(text) => parse_int(text, base),
            None => Err(type_error(
                &context("to_int"),
                &["text", "int", "number", "bool"],
                other,
            )),
        },
    }
}

/// Parses the text as an integer in the base.
fn parse_int(text: &str, base: u32) -> Result<Value> {
    i64::from_str_radix(text.trim(), base)
        .map(Value::Int)
        .map_err(|_| invalid_argument("to_int", &format!("`{text}` is not an integer")))
}

/// `to_number(value)`: a number from an integer, a number or a text.
fn to_number(args: &Args) -> Result<Value> {
    args.exactly("to_number", 1)?;
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        Value::Int(int) => Ok(Value::Number(*int as f64)),
        Value::Number(float) => Ok(Value::Number(*float)),
        other => match other.as_str() {
            Some(text) => text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|float| float.is_finite())
                .map(Value::Number)
                .ok_or_else(|| invalid_argument("to_number", &format!("`{text}` is not a number"))),
            None => Err(type_error(
                &context("to_number"),
                &["text", "int", "number"],
                other,
            )),
        },
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
