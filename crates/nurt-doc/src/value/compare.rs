// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::value::compare
// Responsibility:   Comparison of document values by meaning, with exact numbers of any size.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::cmp::Ordering;

use nurt_contracts::keypath::{KeyPath, KeySegment};
use nurt_contracts::value::Value;

/// Largest magnitude below which every integer is exact in `f64`.
const EXACT_FLOAT_LIMIT: f64 = 9_007_199_254_740_992.0;

/// Returns `true` for integers and numbers in any representation.
#[must_use]
pub const fn numeric(value: &Value) -> bool {
    matches!(
        value,
        Value::Int(_) | Value::BigInt(_) | Value::Number(_) | Value::Decimal(_)
    )
}

/// Order of two numeric values; `None` when either is not numeric or a
/// value is not a number (`nan`).
///
/// ```
/// use std::cmp::Ordering;
/// use nurt_contracts::value::Value;
/// use nurt_doc::value::compare_numbers;
///
/// let big = Value::BigInt("18446744073709551616".to_owned());
/// assert_eq!(compare_numbers(&Value::Int(3), &big), Some(Ordering::Less));
/// ```
/// The example shows the use of `compare_numbers`.
#[must_use]
pub fn compare_numbers(left: &Value, right: &Value) -> Option<Ordering> {
    if let (Some(left), Some(right)) = (exact_integer(left), exact_integer(right)) {
        return Some(left.cmp(&right));
    }
    if let (Some(left), Some(right)) = (Decimal::of(left), Decimal::of(right)) {
        return Some(left.compare(&right));
    }
    as_float(left)?.partial_cmp(&as_float(right)?)
}

/// Largest exponent of a lexeme compared as an exact decimal; larger ones
/// are compared as floating point numbers.
const MAX_EXACT_EXPONENT: i64 = 1_000_000;

/// Exact value of a finite number of any representation and size, without
/// rounding: `0.DIGITS × 10^order`. `digits` holds no leading and no
/// trailing zeros and is empty for zero, which is never negative.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decimal {
    negative: bool,
    digits: String,
    order: i64,
}

impl Decimal {
    /// Exact value of a numeric `value`; `None` for other values, for
    /// `nan` and infinities, and for lexemes this form does not cover.
    fn of(value: &Value) -> Option<Self> {
        match value {
            Value::Int(number) => Self::parse(&number.to_string()),
            Value::BigInt(digits) => Self::parse(digits),
            Value::Decimal(lexeme) => Self::parse(&lexeme.replace('_', "")),
            Value::Number(number) if number.is_finite() => Self::parse(&format!("{number:?}")),
            _ => None,
        }
    }

    /// Value of `[+-]digits[.digits][(e|E)[+-]digits]`.
    fn parse(text: &str) -> Option<Self> {
        let (negative, unsigned) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
            Some(at) => (&unsigned[..at], unsigned[at + 1..].parse::<i64>().ok()?),
            None => (unsigned, 0),
        };
        if exponent.unsigned_abs() > MAX_EXACT_EXPONENT.unsigned_abs() {
            return None;
        }
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.len() + fraction.len() == 0 || !all_digits(whole) || !all_digits(fraction) {
            return None;
        }
        let joined = format!("{whole}{fraction}");
        let significant = joined.trim_start_matches('0');
        let leading = i64::try_from(joined.len() - significant.len()).ok()?;
        let digits = significant.trim_end_matches('0');
        if digits.is_empty() {
            return Some(Self {
                negative: false,
                digits: String::new(),
                order: 0,
            });
        }
        let order = i64::try_from(whole.len()).ok()? - leading + exponent;
        Some(Self {
            negative,
            digits: digits.to_owned(),
            order,
        })
    }

    /// Compares two numbers by their sign and magnitude.
    fn compare(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (negative, _) => {
                let magnitude = match (self.digits.is_empty(), other.digits.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => self
                        .order
                        .cmp(&other.order)
                        .then_with(|| self.digits.cmp(&other.digits)),
                };
                if negative {
                    magnitude.reverse()
                } else {
                    magnitude
                }
            }
        }
    }
}

/// Returns `true` when two document values mean the same.
///
/// Numbers are compared by value whatever their representation (`1`,
/// `1.0`, `1e0`, `1_000` and `1000`, the lexeme `1.10` and the number
/// `1.1`); two `nan` values are the same. A date is the same as its text.
/// Maps are compared by member name, regardless of the order of members;
/// lists element by element. Other values compare exactly.
///
/// ```
/// use nurt_contracts::value::{Date, DateKind, Value};
/// use nurt_doc::value::equivalent;
///
/// let date = Value::Date(Date { kind: DateKind::LocalDate, text: "2026-11-22".to_owned() });
/// assert!(equivalent(&date, &Value::Text("2026-11-22".to_owned())));
/// assert!(equivalent(&Value::Int(2), &Value::Number(2.0)));
/// assert!(!equivalent(&Value::Int(2), &Value::Text("2".to_owned())));
/// ```
/// The example shows the use of `equivalent`.
#[must_use]
pub fn equivalent(left: &Value, right: &Value) -> bool {
    !differs(left, right, &mut Vec::new())
}

/// Key path of the first place where two values differ, `None` when they
/// are [`equivalent`].
///
/// Members of `left` are visited in order, then members only `right` has.
///
/// ```
/// use nurt_contracts::value::Value;
/// use nurt_doc::value::first_difference;
///
/// let left = Value::List(vec![Value::Int(1), Value::Int(2)]);
/// let right = Value::List(vec![Value::Int(1), Value::Int(3)]);
/// assert_eq!(first_difference(&left, &right).map(|key| key.to_string()).as_deref(), Some("[1]"));
/// ```
/// The example shows the use of `first_difference`.
#[must_use]
pub fn first_difference(left: &Value, right: &Value) -> Option<KeyPath> {
    let mut path = Vec::new();
    differs(left, right, &mut path).then(|| KeyPath::new(None, path).unwrap_or_default())
}

/// Returns `true` when the values differ; `path` then holds the location of
/// the first difference.
fn differs(left: &Value, right: &Value, path: &mut Vec<KeySegment>) -> bool {
    match (left, right) {
        (Value::Map(left), Value::Map(right)) => {
            for (name, value) in left {
                path.push(KeySegment::Key(name.clone()));
                match right.get(name) {
                    Some(item) if !differs(value, item, path) => {}
                    _ => return true,
                }
                path.pop();
            }
            match right.keys().find(|name| !left.contains_key(*name)) {
                Some(name) => {
                    path.push(KeySegment::Key(name.clone()));
                    true
                }
                None => false,
            }
        }
        (Value::List(left), Value::List(right)) => {
            for (index, value) in left.iter().enumerate() {
                path.push(KeySegment::Index(to_index(index)));
                match right.get(index) {
                    Some(item) if !differs(value, item, path) => {}
                    _ => return true,
                }
                path.pop();
            }
            if right.len() > left.len() {
                path.push(KeySegment::Index(to_index(left.len())));
                return true;
            }
            false
        }
        _ => !scalar_equivalent(left, right),
    }
}

/// Converts the position to an index.
fn to_index(position: usize) -> i64 {
    i64::try_from(position).unwrap_or(i64::MAX)
}

/// Reports whether two scalars are equivalent.
fn scalar_equivalent(left: &Value, right: &Value) -> bool {
    if numeric(left) && numeric(right) {
        return compare_numbers(left, right) == Some(Ordering::Equal)
            || (as_float(left).is_some_and(f64::is_nan)
                && as_float(right).is_some_and(f64::is_nan));
    }
    match (text_form(left), text_form(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left == right,
    }
}

/// Text of a text or date value.
fn text_form(value: &Value) -> Option<&str> {
    match value {
        Value::Text(text) => Some(text),
        Value::Date(date) => Some(&date.text),
        _ => None,
    }
}

/// Integer value of an integral number, `None` for fractions and values
/// outside 128 bits.
fn exact_integer(value: &Value) -> Option<i128> {
    match value {
        Value::Int(number) => Some(i128::from(*number)),
        Value::BigInt(digits) => digits.parse().ok(),
        Value::Number(number) => float_integer(*number),
        Value::Decimal(lexeme) => lexeme
            .replace('_', "")
            .parse::<i128>()
            .ok()
            .or_else(|| float_integer(lexeme.parse().ok()?)),
        _ => None,
    }
}

/// Returns the integer of a float, if the float is integral and exact.
fn float_integer(number: f64) -> Option<i128> {
    // Integral and below 2^53 in magnitude, so the conversion is exact.
    (number.fract() == 0.0 && number.abs() < EXACT_FLOAT_LIMIT)
        .then_some(num_traits::AsPrimitive::<i128>::as_(number))
}

/// Returns the float of the value, if it is a number.
fn as_float(value: &Value) -> Option<f64> {
    match value {
        Value::Int(number) => Some(*number as f64),
        Value::BigInt(digits) => digits.parse().ok(),
        Value::Number(number) => Some(*number),
        Value::Decimal(lexeme) => lexeme
            .replace('_', "")
            .to_ascii_lowercase()
            .replace(".inf", "inf")
            .replace(".nan", "nan")
            .parse()
            .ok(),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/compare.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
